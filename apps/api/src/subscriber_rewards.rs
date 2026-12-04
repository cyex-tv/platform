//! Subscriber rewards (ADR 0050): staff bundle existing badges and paints into one reward per
//! month step, launch them, and give them out at once; the worker gives them twice a day.
//!
//! - `cosmetics.subscriber_rewards`: see the board, create, change, launch and remove rewards.
//! - `cosmetics.subscriber_run`: "Run now" and "Push now" (pushing a reward that isn't live
//!   also launches it, which needs `cosmetics.subscriber_rewards` too).
//! - A new subscriber gets what they qualify for in the transaction that gave the period
//!   ([`give_now`]), through the same give the runs use.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::subscriber_rewards::{self as db, RewardFields, RewardRow, RunRow};
use cyex_tv_db::{ids, reads, subscriptions};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    CosmeticKind, SubscriberProgress, SubscriberReward, SubscriberRewardBoard,
    SubscriberRewardInput, SubscriberRewardItem, SubscriberRewardItemRef, SubscriberRewardLaunch,
    SubscriberRewardPreview, SubscriberRewardRun, SubscriberRewardState, SubscriberRunState,
    SubscriberRunTrigger,
};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views::time;

/// Longest staff note.
pub const NOTE_MAX: usize = 200;

const VIEW: [&str; 2] = [
    permissions::COSMETICS_SUBSCRIBER_REWARDS,
    permissions::COSMETICS_SUBSCRIBER_RUN,
];

// Checks (pure)

/// A month step: 0 to 1200.
pub fn months(raw: u32) -> ApiResult<i32> {
    if raw > db::MAX_MONTHS {
        return Err(bad(
            "bad_months",
            "Months must be between 0 (every subscriber) and 1200.",
        ));
    }
    Ok(i32::try_from(raw).unwrap_or(0))
}

/// A staff note: blank is none, else up to 200 characters with nothing hidden.
pub fn note(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(n) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if n.chars().count() > NOTE_MAX || text::has_unsafe(n, false) {
        return Err(bad("bad_note", "Keep the note under 200 characters."));
    }
    Ok(Some(n.to_owned()))
}

/// The cosmetics of a reward: up to 20, no repeats (a repeat is dropped). A long list stops at
/// the 21st distinct cosmetic, so the work done for a request stays small.
pub fn items(raw: &[SubscriberRewardItemRef]) -> ApiResult<Vec<(CosmeticKind, Uuid)>> {
    let mut out: Vec<(CosmeticKind, Uuid)> = Vec::new();
    for item in raw {
        let id = parse_id(&item.id)?;
        if out.contains(&(item.kind, id)) {
            continue;
        }
        out.push((item.kind, id));
        if out.len() > db::MAX_ITEMS {
            return Err(ApiError::limit(
                "too_many",
                "A reward holds up to 20 badges and paints.",
                u32::try_from(db::MAX_ITEMS).unwrap_or(20),
                cyex_tv_shared::limit_errors::n(raw.len()),
            ));
        }
    }
    Ok(out)
}

/// What a launch choice means for a reward: (`launch_at`, launch now). `current` is the
/// reward's `(launch_at, launched)` on a change, `None` on create.
pub fn launch(
    choice: Option<SubscriberRewardLaunch>,
    at: Option<&str>,
    current: Option<(Option<DateTime<Utc>>, bool)>,
    now: DateTime<Utc>,
) -> ApiResult<(Option<DateTime<Utc>>, bool)> {
    let launched = current.is_some_and(|c| c.1);
    let kept = current.and_then(|c| c.0);
    match choice {
        None => Ok((kept, false)),
        Some(SubscriberRewardLaunch::Now) => Ok((kept, !launched)),
        Some(_) if launched => Err(conflict(
            "reward_launched",
            "This reward is live already and has given cosmetics. It can't go back to a draft or a launch time.",
        )),
        Some(SubscriberRewardLaunch::Draft) => Ok((None, false)),
        Some(SubscriberRewardLaunch::At) => {
            let at = at
                .and_then(|a| DateTime::parse_from_rfc3339(a.trim()).ok())
                .map(|a| a.with_timezone(&Utc))
                .filter(|a| *a > now)
                .ok_or_else(|| bad("bad_time", "Pick a launch time in the future."))?;
            Ok((Some(at), false))
        }
    }
}

fn state_of(row: &RewardRow) -> SubscriberRewardState {
    match db::state_of(row.launch_at, row.launched_at) {
        "live" => SubscriberRewardState::Live,
        "scheduled" => SubscriberRewardState::Scheduled,
        _ => SubscriberRewardState::Draft,
    }
}

fn count(n: Option<&i64>) -> u32 {
    n.and_then(|n| u32::try_from(*n).ok()).unwrap_or(0)
}

fn int(n: i32) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

// Views

async fn reward_views(
    state: &AppState,
    conn: &mut PgConnection,
    rows: Vec<RewardRow>,
) -> ApiResult<Vec<SubscriberReward>> {
    let items = db::items(conn, None).await.map_err(db_error)?;
    let badge_ids: Vec<Uuid> = items
        .iter()
        .filter(|i| i.kind == CosmeticKind::Badge)
        .map(|i| i.cosmetic_id)
        .collect();
    let paint_ids: Vec<Uuid> = items
        .iter()
        .filter(|i| i.kind == CosmeticKind::Paint)
        .map(|i| i.cosmetic_id)
        .collect();
    let (badges, paints) =
        crate::cosmetics::build(conn, &state.cdn_url, Some(&badge_ids), Some(&paint_ids)).await?;
    let holders = db::holders(conn).await.map_err(db_error)?;
    let waiting = db::waiting(conn).await.map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let items = items
                .iter()
                .filter(|i| i.reward_id == r.id)
                .filter_map(|i| {
                    let id = ids::to_text(i.cosmetic_id);
                    match i.kind {
                        CosmeticKind::Badge => {
                            let b = badges.iter().find(|b| b.id == id)?;
                            Some(SubscriberRewardItem {
                                kind: i.kind,
                                name: b.name.clone(),
                                id,
                                badge: Some(b.clone()),
                                paint: None,
                            })
                        }
                        CosmeticKind::Paint => {
                            let p = paints.iter().find(|p| p.id == id)?;
                            Some(SubscriberRewardItem {
                                kind: i.kind,
                                name: p.name.clone(),
                                id,
                                badge: None,
                                paint: Some(p.clone()),
                            })
                        }
                    }
                })
                .collect();
            SubscriberReward {
                id: ids::to_text(r.id),
                min_months: int(r.min_months),
                note: r.note.clone(),
                state: state_of(&r),
                launch_at: r.launch_at.map(time),
                launched_at: r.launched_at.map(time),
                items,
                holders: count(holders.get(&r.id)),
                waiting: count(waiting.get(&r.id)),
                created_at: time(r.created_at),
                updated_at: time(r.updated_at),
            }
        })
        .collect())
}

async fn reward_view(
    state: &AppState,
    conn: &mut PgConnection,
    id: Uuid,
) -> ApiResult<SubscriberReward> {
    let row = db::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    reward_views(state, conn, vec![row])
        .await?
        .pop()
        .ok_or_else(not_found)
}

async fn run_views(
    conn: &mut PgConnection,
    rows: Vec<RunRow>,
) -> ApiResult<Vec<SubscriberRewardRun>> {
    let who: Vec<Uuid> = rows.iter().filter_map(|r| r.requested_by).collect();
    let summaries: HashMap<Uuid, reads::Summary> = if who.is_empty() {
        HashMap::new()
    } else {
        reads::summaries(conn, &who).await.map_err(db_error)?
    };
    Ok(rows
        .into_iter()
        .map(|r| SubscriberRewardRun {
            id: ids::to_text(r.id),
            trigger: match r.trigger.as_str() {
                "schedule" => SubscriberRunTrigger::Schedule,
                "push" => SubscriberRunTrigger::Push,
                _ => SubscriberRunTrigger::Manual,
            },
            state: match r.state.as_str() {
                "queued" => SubscriberRunState::Queued,
                "running" => SubscriberRunState::Running,
                "failed" => SubscriberRunState::Failed,
                _ => SubscriberRunState::Done,
            },
            reward_id: r.reward_id.map(ids::to_text),
            requested_by: r
                .requested_by
                .map(|id| crate::cosmetics::summary(&summaries, id)),
            launched: int(r.launched),
            given: int(r.given),
            accounts: int(r.accounts),
            error: r.error,
            created_at: time(r.created_at),
            started_at: r.started_at.map(time),
            finished_at: r.finished_at.map(time),
        })
        .collect())
}

async fn one_run(conn: &mut PgConnection, row: RunRow) -> ApiResult<SubscriberRewardRun> {
    run_views(conn, vec![row])
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

// Reads

/// The Subscribers admin page: every reward with its cosmetics and counts, the running
/// subscribers, the next run and the last ten. Needs either subscriber permission.
pub async fn board(state: &AppState, caller: &Caller) -> ApiResult<SubscriberRewardBoard> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &VIEW).await?;
    let rows = db::list(&mut conn).await.map_err(db_error)?;
    let rewards = reward_views(state, &mut conn, rows).await?;
    let subscribers = db::running_subscribers(&mut conn).await.map_err(db_error)?;
    let waiting = db::waiting_total(&mut conn).await.map_err(db_error)?;
    let open = db::open_run(&mut conn).await.map_err(db_error)?;
    let open_run = match open {
        Some(r) => Some(one_run(&mut conn, r).await?),
        None => None,
    };
    let runs = db::runs(&mut conn, 10).await.map_err(db_error)?;
    let runs = run_views(&mut conn, runs).await?;
    Ok(SubscriberRewardBoard {
        rewards,
        subscribers: count(Some(&subscribers)),
        waiting: count(Some(&waiting)),
        next_run_at: time(db::next_slot(Utc::now())),
        open_run,
        runs,
    })
}

/// What a reward of `min_months` with these cosmetics would give now. Needs
/// `cosmetics.subscriber_rewards`.
pub async fn preview(
    state: &AppState,
    caller: &Caller,
    min_months: u32,
    raw_items: &[SubscriberRewardItemRef],
) -> ApiResult<SubscriberRewardPreview> {
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::COSMETICS_SUBSCRIBER_REWARDS],
    )
    .await?;
    let min = months(min_months)?;
    let wanted = items(raw_items)?;
    let (accounts, cosmetics) = db::preview(&mut conn, min, &wanted)
        .await
        .map_err(db_error)?;
    Ok(SubscriberRewardPreview {
        accounts: count(Some(&accounts)),
        cosmetics: count(Some(&cosmetics)),
    })
}

/// The caller's subscribed months and the launched steps. Drafts and scheduled steps never show.
pub async fn progress(state: &AppState, caller: &Caller) -> ApiResult<SubscriberProgress> {
    let mut conn = errors::conn(state).await?;
    let subscribed = subscriptions::has_period(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let months = db::months_of_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let steps = db::launched_steps(&mut conn).await.map_err(db_error)?;
    let next_step = steps.iter().copied().find(|s| *s > months);
    let seconds = subscriptions::subscribed_seconds(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let current_cosmetics = if subscribed {
        current_cosmetics(state, &mut conn, months).await?
    } else {
        Vec::new()
    };
    Ok(SubscriberProgress {
        subscribed,
        months,
        steps,
        next_step,
        total_days: u32::try_from(seconds / 86_400).unwrap_or(0),
        current_cosmetics,
    })
}

/// The launched rewards "this month" is about: the every-subscriber one (0 months) and the
/// highest step reached at `months`.
pub fn current_steps(launched: &[RewardRow], months: u32) -> Vec<Uuid> {
    let live = || launched.iter().filter(|r| r.launched_at.is_some());
    let base = live().find(|r| r.min_months == 0).map(|r| r.id);
    let top = live()
        .filter(|r| r.min_months > 0 && u32::try_from(r.min_months).is_ok_and(|m| m <= months))
        .max_by_key(|r| r.min_months)
        .map(|r| r.id);
    base.into_iter().chain(top).collect()
}

/// The cosmetics of [`current_steps`], as the rewards list them.
async fn current_cosmetics(
    state: &AppState,
    conn: &mut PgConnection,
    months: u32,
) -> ApiResult<Vec<SubscriberRewardItem>> {
    let rows = db::list(conn).await.map_err(db_error)?;
    let wanted = current_steps(&rows, months);
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let items: Vec<_> = db::items(conn, None)
        .await
        .map_err(db_error)?
        .into_iter()
        .filter(|i| wanted.contains(&i.reward_id))
        .collect();
    let of = |k: CosmeticKind| -> Vec<Uuid> {
        items
            .iter()
            .filter(|i| i.kind == k)
            .map(|i| i.cosmetic_id)
            .collect()
    };
    let (badges, paints) = crate::cosmetics::build(
        conn,
        &state.cdn_url,
        Some(&of(CosmeticKind::Badge)),
        Some(&of(CosmeticKind::Paint)),
    )
    .await?;
    Ok(items
        .iter()
        .filter_map(|i| {
            let id = ids::to_text(i.cosmetic_id);
            match i.kind {
                CosmeticKind::Badge => {
                    let b = badges.iter().find(|b| b.id == id)?;
                    Some(SubscriberRewardItem {
                        kind: i.kind,
                        name: b.name.clone(),
                        id,
                        badge: Some(b.clone()),
                        paint: None,
                    })
                }
                CosmeticKind::Paint => {
                    let p = paints.iter().find(|p| p.id == id)?;
                    Some(SubscriberRewardItem {
                        kind: i.kind,
                        name: p.name.clone(),
                        id,
                        badge: None,
                        paint: Some(p.clone()),
                    })
                }
            }
        })
        .collect())
}

// Writes

fn audit_after(row: &RewardRow, wanted: &[(CosmeticKind, Uuid)]) -> serde_json::Value {
    json!({
        "min_months": row.min_months,
        "note": row.note,
        "launch_at": row.launch_at.map(time),
        "launched_at": row.launched_at.map(time),
        "items": wanted
            .iter()
            .map(|(k, id)| json!({ "kind": k.as_str(), "cosmetic_id": ids::to_text(*id) }))
            .collect::<Vec<_>>(),
    })
}

/// Makes a reward. Needs `cosmetics.subscriber_rewards`. Audited.
pub async fn create(
    state: &AppState,
    caller: &Caller,
    input: &SubscriberRewardInput,
) -> ApiResult<SubscriberReward> {
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::COSMETICS_SUBSCRIBER_REWARDS],
    )
    .await?;
    let min = months(input.min_months)?;
    let note = note(input.note.as_deref())?;
    let wanted = items(&input.items)?;
    let (launch_at, launch_now) = launch(
        Some(input.launch.unwrap_or(SubscriberRewardLaunch::Draft)),
        input.launch_at.as_deref(),
        None,
        Utc::now(),
    )?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = db::create(
        &mut tx,
        &RewardFields {
            min_months: min,
            note: note.as_deref(),
            launch_at,
            launch_now,
        },
        caller.account_id,
    )
    .await
    .map_err(db_error)?;
    db::set_items(&mut tx, row.id, &wanted)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "subscriber_reward.created",
            "subscriber_reward",
            &ids::to_text(row.id),
        )
        .change(None, Some(audit_after(&row, &wanted))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    reward_view(state, &mut conn, row.id).await
}

/// Changes a reward: its step, note, cosmetics and launch. Nothing given is taken back. Needs
/// `cosmetics.subscriber_rewards`. Audited.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &SubscriberRewardInput,
) -> ApiResult<SubscriberReward> {
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::COSMETICS_SUBSCRIBER_REWARDS],
    )
    .await?;
    let id = parse_id(id)?;
    let min = months(input.min_months)?;
    let note = note(input.note.as_deref())?;
    let wanted = items(&input.items)?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::get(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before_items: Vec<(CosmeticKind, Uuid)> = db::items(&mut tx, Some(id))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| (i.kind, i.cosmetic_id))
        .collect();
    let (launch_at, launch_now) = launch(
        input.launch,
        input.launch_at.as_deref(),
        Some((before.launch_at, before.launched_at.is_some())),
        Utc::now(),
    )?;
    let row = db::update(
        &mut tx,
        id,
        &RewardFields {
            min_months: min,
            note: note.as_deref(),
            launch_at,
            launch_now,
        },
    )
    .await
    .map_err(db_error)?
    .ok_or_else(not_found)?;
    db::set_items(&mut tx, id, &wanted)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "subscriber_reward.updated",
            "subscriber_reward",
            &ids::to_text(id),
        )
        .change(
            Some(audit_after(&before, &before_items)),
            Some(audit_after(&row, &wanted)),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    reward_view(state, &mut conn, id).await
}

/// Removes a reward; what it gave stays. False when it didn't exist. Needs
/// `cosmetics.subscriber_rewards`. Audited.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::COSMETICS_SUBSCRIBER_REWARDS],
    )
    .await?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(before) = db::get(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    let before_items: Vec<(CosmeticKind, Uuid)> = db::items(&mut tx, Some(id))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| (i.kind, i.cosmetic_id))
        .collect();
    db::delete(&mut tx, id).await.map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "subscriber_reward.deleted",
            "subscriber_reward",
            &ids::to_text(id),
        )
        .change(Some(audit_after(&before, &before_items)), None),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

fn busy() -> ApiError {
    conflict(
        "reward_run_busy",
        "A run is going already. Try again when it has finished.",
    )
}

/// "Run now": queues a run of everything pending. Needs `cosmetics.subscriber_run`. Audited.
pub async fn run_now(state: &AppState, caller: &Caller) -> ApiResult<SubscriberRewardRun> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::COSMETICS_SUBSCRIBER_RUN]).await?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let run = db::request_run(&mut tx, "manual", None, None, Some(caller.account_id))
        .await
        .map_err(db_error)?
        .ok_or_else(busy)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "subscriber_rewards.run_requested",
            "subscriber_reward_run",
            &ids::to_text(run.id),
        )
        .change(None, Some(json!({ "trigger": "manual" }))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    one_run(&mut conn, run).await
}

/// "Push now": launches the reward if it isn't live (that needs `cosmetics.subscriber_rewards`
/// too) and queues a run of it alone. Needs `cosmetics.subscriber_run`. Audited.
pub async fn push(state: &AppState, caller: &Caller, id: &str) -> ApiResult<SubscriberRewardRun> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::COSMETICS_SUBSCRIBER_RUN]).await?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let reward = db::get(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if reward.launched_at.is_none() {
        require_any(
            &mut tx,
            caller,
            &[permissions::COSMETICS_SUBSCRIBER_REWARDS],
        )
        .await?;
        db::launch_now(&mut tx, id).await.map_err(db_error)?;
    }
    let run = db::request_run(&mut tx, "push", None, Some(id), Some(caller.account_id))
        .await
        .map_err(db_error)?
        .ok_or_else(busy)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "subscriber_reward.pushed",
            "subscriber_reward",
            &ids::to_text(id),
        )
        .change(
            None,
            Some(json!({
                "run_id": ids::to_text(run.id),
                "launched": reward.launched_at.is_none(),
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    one_run(&mut conn, run).await
}

/// Gives `account` the launched rewards it qualifies for, in the caller's transaction (a payment
/// or a code just gave it a period). Returns how many cosmetics it got.
pub async fn give_now(conn: &mut PgConnection, account: Uuid) -> ApiResult<usize> {
    let given = db::give_account(conn, account).await.map_err(db_error)?;
    Ok(given.iter().filter(|g| g.new).count())
}

/// Shown with each cosmetic a refunded gift takes back.
const TAKEN_BACK_REASON: &str = "The gifted subscription that earned it was refunded.";

/// After a gift's period was revoked (a refund or a chargeback), in the same transaction: takes
/// back the subscriber rewards `account` no longer earns ([`db::take_back_unearned`]), publishes
/// a changed selection and tells the account of each cosmetic it lost. Returns what was taken,
/// for the refund's audit row.
pub async fn take_back_unearned(
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<serde_json::Value> {
    let before = cyex_tv_db::cosmetics::selection(&mut *conn, account)
        .await
        .map_err(db_error)?;
    let taken = db::take_back_unearned(conn, account)
        .await
        .map_err(db_error)?;
    if taken.is_empty() {
        return Ok(json!([]));
    }
    let after = cyex_tv_db::cosmetics::selection(&mut *conn, account)
        .await
        .map_err(db_error)?;
    if after != before {
        crate::cosmetics::publish_selection(conn, account).await?;
    }
    let mut out = Vec::with_capacity(taken.len());
    for t in &taken {
        out.push(json!({
            "kind": t.kind.as_str(),
            "cosmetic_id": ids::to_text(t.cosmetic_id),
            "reward_id": ids::to_text(t.reward_id),
            "min_months": t.min_months,
            "entitlement_removed": t.removed,
        }));
        if !t.removed {
            continue;
        }
        let name = crate::cosmetics::cosmetic_display_name(conn, t.kind, t.cosmetic_id).await?;
        crate::account::notify(
            conn,
            account,
            "cosmetic.revoked",
            &json!({
                "kind": t.kind.as_str(),
                "cosmetic_id": ids::to_text(t.cosmetic_id),
                "name": name,
                "reason": TAKEN_BACK_REASON,
            }),
        )
        .await?;
    }
    Ok(json!(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_months_cosmetics_are_the_base_and_the_highest_step_reached() {
        let now = Utc::now();
        let reward =
            |n: u128, min_months: i32, launched: bool| cyex_tv_db::subscriber_rewards::RewardRow {
                id: Uuid::from_u128(n),
                min_months,
                note: None,
                launch_at: None,
                launched_at: launched.then_some(now),
                created_by: None,
                created_at: now,
                updated_at: now,
            };
        let rows = [
            reward(1, 0, true),
            reward(2, 1, true),
            reward(3, 3, true),
            reward(4, 6, false),
            reward(5, 12, true),
        ];
        let ids = |v: &[u128]| v.iter().map(|n| Uuid::from_u128(*n)).collect::<Vec<_>>();
        assert_eq!(current_steps(&rows, 0), ids(&[1]));
        assert_eq!(current_steps(&rows, 2), ids(&[1, 2]));
        // A step not launched yet doesn't count; the highest launched one reached does.
        assert_eq!(current_steps(&rows, 7), ids(&[1, 3]));
        assert_eq!(current_steps(&rows, 40), ids(&[1, 5]));
        assert_eq!(current_steps(&rows[1..], 4), ids(&[3]));
    }

    #[test]
    fn months_and_notes_are_checked() {
        assert_eq!(months(0).unwrap(), 0);
        assert_eq!(months(1200).unwrap(), 1200);
        assert_eq!(months(1201).unwrap_err().code, "bad_months");
        assert_eq!(note(Some("  ")).unwrap(), None);
        assert_eq!(note(Some(" Ladder ")).unwrap().as_deref(), Some("Ladder"));
        assert_eq!(note(Some(&"x".repeat(201))).unwrap_err().code, "bad_note");
    }

    #[test]
    fn items_drop_repeats_and_stop_at_twenty() {
        let one = SubscriberRewardItemRef {
            kind: CosmeticKind::Badge,
            id: ids::to_text(Uuid::nil()),
        };
        assert_eq!(items(&[one.clone(), one.clone()]).unwrap().len(), 1);
        let many: Vec<SubscriberRewardItemRef> = (0..21u128)
            .map(|n| SubscriberRewardItemRef {
                kind: CosmeticKind::Paint,
                id: ids::to_text(Uuid::from_u128(n + 1)),
            })
            .collect();
        assert_eq!(items(&many).unwrap_err().code, "too_many");
        // It stops at the 21st: a bad id further on is never read.
        let mut long = many.clone();
        long.push(SubscriberRewardItemRef {
            kind: CosmeticKind::Paint,
            id: "not an id".to_owned(),
        });
        assert_eq!(items(&long).unwrap_err().code, "too_many");
    }

    #[test]
    fn launch_choices() {
        let now = Utc::now();
        let later = (now + chrono::Duration::hours(3)).to_rfc3339();
        let earlier = (now - chrono::Duration::hours(3)).to_rfc3339();
        // Create.
        assert_eq!(
            launch(Some(SubscriberRewardLaunch::Draft), None, None, now).unwrap(),
            (None, false)
        );
        assert_eq!(
            launch(Some(SubscriberRewardLaunch::Now), None, None, now).unwrap(),
            (None, true)
        );
        let (at, now_flag) =
            launch(Some(SubscriberRewardLaunch::At), Some(&later), None, now).unwrap();
        assert!(at.is_some() && !now_flag);
        assert_eq!(
            launch(Some(SubscriberRewardLaunch::At), Some(&earlier), None, now)
                .unwrap_err()
                .code,
            "bad_time"
        );
        assert_eq!(
            launch(Some(SubscriberRewardLaunch::At), None, None, now)
                .unwrap_err()
                .code,
            "bad_time"
        );
        // Change: left out keeps the time; a live one can't go back.
        let t = Some(now + chrono::Duration::hours(1));
        assert_eq!(
            launch(None, None, Some((t, false)), now).unwrap(),
            (t, false)
        );
        assert_eq!(
            launch(
                Some(SubscriberRewardLaunch::Draft),
                None,
                Some((None, true)),
                now
            )
            .unwrap_err()
            .code,
            "reward_launched"
        );
        assert_eq!(
            launch(
                Some(SubscriberRewardLaunch::Now),
                None,
                Some((None, true)),
                now
            )
            .unwrap(),
            (None, false)
        );
    }
}
