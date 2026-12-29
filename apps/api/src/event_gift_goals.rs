//! Event gift goals (ADR 0053): cosmetics an account earns by gifting subscription months during
//! an event. Staff (`events.manage`) set the goals; [`recount`] runs wherever a buyer's paid
//! gifts change (a gift paid, a gift refunded) and when a goal is created or changed.
//!
//! - A goal counts the months of the buyer's paid gifts (a year is 12, anonymous ones too) whose
//!   `paid_at` is inside `[counts_from, counts_until)`.
//! - Reaching it gives the goal's badges and paints (source `gift_goal`, the event's ID on the
//!   row). A refund that drops the buyer below takes back only what source `gift_goal` holds.
//! - The public event page lists the goals; counts and buyers are never public.

use std::collections::HashMap;

use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::event_gift_goals::{self as db, GoalFields, GoalRow};
use cyex_tv_db::ids;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    CosmeticKind, EventGiftGoal, EventGiftGoalInput, EventGiftGoalItem, EventGiftGoalItemRef,
    EventGiftProgress, GiftGoalProgress, PublicGiftGoal,
};
use cyex_tv_shared::{permissions, text};
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::errors::{self, Audit, bad, record_audit, sqlx_error};
use crate::shop::timestamp;
use crate::state::AppState;
use crate::views::time;

/// Longest staff note.
pub const NOTE_MAX: usize = 200;

const MANAGE: &[&str] = &[permissions::EVENTS_MANAGE, permissions::EVENTS_GIFT_GOALS];

// Checks (pure)

/// Gifts needed: 1 to 1000.
pub fn needed(raw: u32) -> ApiResult<i32> {
    if !(1..=db::MAX_NEEDED).contains(&raw) {
        return Err(bad(
            "bad_goal",
            "Gifts needed must be between 1 and 1000 months.",
        ));
    }
    Ok(i32::try_from(raw).unwrap_or(1))
}

/// The counting window: both ends set, the end after the start.
pub fn window(
    from: &str,
    until: &str,
) -> ApiResult<(chrono::DateTime<Utc>, chrono::DateTime<Utc>)> {
    let (Some(from), Some(until)) = (timestamp(Some(from))?, timestamp(Some(until))?) else {
        return Err(bad("bad_goal", "Set when counting starts and ends."));
    };
    if until <= from {
        return Err(bad("bad_goal", "Counting must end after it starts."));
    }
    Ok((from, until))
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

/// The cosmetics of a goal: up to 20, no repeats (a repeat is dropped).
pub fn items(raw: &[EventGiftGoalItemRef]) -> ApiResult<Vec<(CosmeticKind, Uuid)>> {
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
                "A gift goal holds up to 20 badges and paints.",
                u32::try_from(db::MAX_ITEMS).unwrap_or(20),
                cyex_tv_shared::limit_errors::n(raw.len()),
            ));
        }
    }
    Ok(out)
}

fn int(n: i32) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

// Counting

/// Brings `buyer`'s gift goal cosmetics in line with their paid gifts, in the caller's
/// transaction. Idempotent. Two recounts of one buyer wait for each other (a per-buyer lock in
/// the database), so the later one always sees the earlier one's result.
pub async fn recount(conn: &mut PgConnection, buyer: Uuid) -> ApiResult<()> {
    let changes = db::recount_buyers(conn, &[buyer], None, false)
        .await
        .map_err(db_error)?;
    published(conn, &changes).await
}

/// Tells chat clients what accounts that lost a cosmetic now show.
async fn published(conn: &mut PgConnection, changes: &db::Changes) -> ApiResult<()> {
    let mut accounts: Vec<Uuid> = changes.taken.iter().map(|(a, _, _)| *a).collect();
    accounts.sort();
    accounts.dedup();
    for account in accounts {
        crate::cosmetics::publish_selection(conn, account).await?;
    }
    Ok(())
}

/// Recounts every buyer a goal may concern (paid gifts in its window, or holding it), a page of
/// 1000 per transaction. Run after a goal is created or changed.
async fn recount_goal(state: &AppState, goal: Uuid) -> ApiResult<()> {
    let mut after = None;
    loop {
        let mut conn = errors::conn(state).await?;
        let mut tx = conn.begin().await.map_err(sqlx_error)?;
        let buyers = db::buyers_of(&mut tx, goal, after, db::BATCH)
            .await
            .map_err(db_error)?;
        let Some(last) = buyers.last().copied() else {
            return Ok(());
        };
        let changes = db::recount_buyers(&mut tx, &buyers, Some(goal), true)
            .await
            .map_err(db_error)?;
        published(&mut tx, &changes).await?;
        tx.commit().await.map_err(sqlx_error)?;
        after = Some(last);
        if i64::try_from(buyers.len()).unwrap_or(0) < db::BATCH {
            return Ok(());
        }
    }
}

// Views

async fn item_views(
    state: &AppState,
    conn: &mut PgConnection,
    goals: &[Uuid],
) -> ApiResult<HashMap<Uuid, Vec<EventGiftGoalItem>>> {
    let all = db::items(conn, Some(goals)).await.map_err(db_error)?;
    let badge_ids: Vec<Uuid> = all
        .iter()
        .filter(|i| i.kind == CosmeticKind::Badge)
        .map(|i| i.cosmetic_id)
        .collect();
    let paint_ids: Vec<Uuid> = all
        .iter()
        .filter(|i| i.kind == CosmeticKind::Paint)
        .map(|i| i.cosmetic_id)
        .collect();
    let (badges, paints) =
        crate::cosmetics::build(conn, &state.cdn_url, Some(&badge_ids), Some(&paint_ids)).await?;
    let mut out: HashMap<Uuid, Vec<EventGiftGoalItem>> = HashMap::new();
    for i in all {
        let id = ids::to_text(i.cosmetic_id);
        let view = match i.kind {
            CosmeticKind::Badge => badges
                .iter()
                .find(|b| b.id == id)
                .map(|b| EventGiftGoalItem {
                    kind: i.kind,
                    name: b.name.clone(),
                    id: id.clone(),
                    badge: Some(b.clone()),
                    paint: None,
                }),
            CosmeticKind::Paint => paints
                .iter()
                .find(|p| p.id == id)
                .map(|p| EventGiftGoalItem {
                    kind: i.kind,
                    name: p.name.clone(),
                    id: id.clone(),
                    badge: None,
                    paint: Some(p.clone()),
                }),
        };
        if let Some(view) = view {
            out.entry(i.goal_id).or_default().push(view);
        }
    }
    Ok(out)
}

/// The goals of events as the public sees them, by event.
pub async fn public_goals(
    state: &AppState,
    conn: &mut PgConnection,
    events: &[Uuid],
) -> ApiResult<HashMap<Uuid, Vec<PublicGiftGoal>>> {
    let rows = db::list(conn, events).await.map_err(db_error)?;
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let goal_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut items = item_views(state, conn, &goal_ids).await?;
    let mut out: HashMap<Uuid, Vec<PublicGiftGoal>> = HashMap::new();
    for r in rows {
        out.entry(r.event_id).or_default().push(PublicGiftGoal {
            gifts_needed: int(r.gifts_needed),
            counts_from: time(r.counts_from),
            counts_until: time(r.counts_until),
            cosmetics: items.remove(&r.id).unwrap_or_default(),
        });
    }
    Ok(out)
}

async fn goal_views(
    state: &AppState,
    conn: &mut PgConnection,
    rows: Vec<GoalRow>,
) -> ApiResult<Vec<EventGiftGoal>> {
    let goal_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut items = item_views(state, conn, &goal_ids).await?;
    let reached = db::reached(conn, &goal_ids).await.map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|r| EventGiftGoal {
            id: ids::to_text(r.id),
            event_id: ids::to_text(r.event_id),
            gifts_needed: int(r.gifts_needed),
            counts_from: time(r.counts_from),
            counts_until: time(r.counts_until),
            note: r.note.clone(),
            items: items.remove(&r.id).unwrap_or_default(),
            reached: reached
                .get(&r.id)
                .and_then(|n| u32::try_from(*n).ok())
                .unwrap_or(0),
            created_at: time(r.created_at),
            updated_at: time(r.updated_at),
        })
        .collect())
}

fn audit_after(row: &GoalRow, items: &[(CosmeticKind, Uuid)]) -> serde_json::Value {
    json!({
        "event_id": ids::to_text(row.event_id),
        "gifts_needed": row.gifts_needed,
        "counts_from": time(row.counts_from),
        "counts_until": time(row.counts_until),
        "note": row.note,
        "cosmetics": items
            .iter()
            .map(|(k, id)| json!({ "kind": k.as_str(), "id": ids::to_text(*id) }))
            .collect::<Vec<_>>(),
    })
}

// Staff

/// An event's gift goals, by gifts needed. Needs `events.manage`.
pub async fn goals(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
) -> ApiResult<Vec<EventGiftGoal>> {
    let event = parse_id(event_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, MANAGE).await?;
    let rows = db::list(&mut conn, &[event]).await.map_err(db_error)?;
    goal_views(state, &mut conn, rows).await
}

/// Makes a goal, then gives its cosmetics to everyone who already reached it. Needs
/// `events.manage`. Audited.
pub async fn create(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
    input: &EventGiftGoalInput,
) -> ApiResult<EventGiftGoal> {
    let event = parse_id(event_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, MANAGE).await?;
    let gifts = needed(input.gifts_needed)?;
    let (from, until) = window(&input.counts_from, &input.counts_until)?;
    let note = note(input.note.as_deref())?;
    let wanted = items(&input.items)?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let row = db::create(
        &mut tx,
        event,
        &GoalFields {
            gifts_needed: gifts,
            counts_from: from,
            counts_until: until,
            note: note.as_deref(),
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
            "event_gift_goal.created",
            "event_gift_goal",
            &ids::to_text(row.id),
        )
        .change(None, Some(audit_after(&row, &wanted))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    // The recount takes connections of its own.
    drop(conn);
    recount_goal(state, row.id).await?;
    let mut conn = errors::conn(state).await?;
    one(state, &mut conn, row.id).await
}

/// Changes a goal and recounts everyone it concerns: new cosmetics reach those who hold it, and
/// a goal made harder takes back what only it gave. Needs `events.manage`. Audited.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &EventGiftGoalInput,
) -> ApiResult<EventGiftGoal> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, MANAGE).await?;
    let gifts = needed(input.gifts_needed)?;
    let (from, until) = window(&input.counts_from, &input.counts_until)?;
    let note = note(input.note.as_deref())?;
    let wanted = items(&input.items)?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::get(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before_items: Vec<(CosmeticKind, Uuid)> = db::items(&mut tx, Some(&[id]))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| (i.kind, i.cosmetic_id))
        .collect();
    let row = db::update(
        &mut tx,
        id,
        &GoalFields {
            gifts_needed: gifts,
            counts_from: from,
            counts_until: until,
            note: note.as_deref(),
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
            "event_gift_goal.updated",
            "event_gift_goal",
            &ids::to_text(id),
        )
        .change(
            Some(audit_after(&before, &before_items)),
            Some(audit_after(&row, &wanted)),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    // The recount takes connections of its own.
    drop(conn);
    recount_goal(state, id).await?;
    let mut conn = errors::conn(state).await?;
    one(state, &mut conn, id).await
}

/// Removes a goal. Whoever got its cosmetics keeps them. Needs `events.manage`. Audited.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, MANAGE).await?;
    crate::cosmetics::rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(before) = db::get(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    let items: Vec<(CosmeticKind, Uuid)> = db::items(&mut tx, Some(&[id]))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| (i.kind, i.cosmetic_id))
        .collect();
    let done = db::delete(&mut tx, id).await.map_err(db_error)?;
    if done {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "event_gift_goal.deleted",
                "event_gift_goal",
                &ids::to_text(id),
            )
            .change(Some(audit_after(&before, &items)), None),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(done)
}

async fn one(state: &AppState, conn: &mut PgConnection, id: Uuid) -> ApiResult<EventGiftGoal> {
    let row = db::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    goal_views(state, conn, vec![row])
        .await?
        .pop()
        .ok_or_else(not_found)
}

// Own account

/// The caller's gifting progress toward an event's goals. Only theirs.
pub async fn progress(
    state: &AppState,
    caller: &Caller,
    event_id: &str,
) -> ApiResult<EventGiftProgress> {
    let event = parse_id(event_id)?;
    let mut conn = errors::conn(state).await?;
    let rows = db::list(&mut conn, &[event]).await.map_err(db_error)?;
    let goal_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let months = db::months_for(&mut conn, caller.account_id, &goal_ids)
        .await
        .map_err(db_error)?;
    let mut top = 0u32;
    let goals = rows
        .iter()
        .map(|r| {
            let gifts = months
                .get(&r.id)
                .and_then(|n| u32::try_from(*n).ok())
                .unwrap_or(0);
            top = top.max(gifts);
            GiftGoalProgress {
                goal_id: ids::to_text(r.id),
                gifts_needed: int(r.gifts_needed),
                gifts,
                reached: gifts >= int(r.gifts_needed),
            }
        })
        .collect();
    Ok(EventGiftProgress {
        event_id: ids::to_text(event),
        gifts: top,
        goals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needed_is_one_to_a_thousand() {
        assert!(needed(0).is_err());
        assert_eq!(needed(1).unwrap(), 1);
        assert_eq!(needed(1000).unwrap(), 1000);
        assert!(needed(1001).is_err());
    }

    #[test]
    fn window_must_end_after_it_starts() {
        assert!(window("2027-01-01T00:00:00Z", "2027-02-01T00:00:00Z").is_ok());
        assert!(window("2027-02-01T00:00:00Z", "2027-02-01T00:00:00Z").is_err());
        assert!(window("2027-02-01T00:00:00Z", "2027-01-01T00:00:00Z").is_err());
        assert!(window("", "2027-01-01T00:00:00Z").is_err());
        assert!(window("soon", "2027-01-01T00:00:00Z").is_err());
    }

    #[test]
    fn items_drop_repeats_and_stop_at_twenty() {
        let one = Uuid::from_u128(1);
        let r = |id: Uuid| EventGiftGoalItemRef {
            kind: CosmeticKind::Badge,
            id: ids::to_text(id),
        };
        assert_eq!(items(&[r(one), r(one)]).unwrap().len(), 1);
        let many: Vec<_> = (1..=21).map(|n| r(Uuid::from_u128(n))).collect();
        assert!(items(&many).is_err());
    }
}
