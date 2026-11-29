//! Uploader karma (ADR 0041): points an account earns when a reviewer approves one of its uploads
//! for public listing, and loses when staff deny or unlist one (-4) or remove one (-10), and by
//! time (-10 for every full 30 days since the last approval). At 100 or more its new uploads get
//! their public listing approved on upload ("instant approval"); those earn nothing.
//!
//! The decay is never written by a job: the row keeps the points of its last write and how many
//! 30-day periods since the last approval were already taken off, and every read works out the
//! rest. Every write first folds the decay in, so it is taken once.

use chrono::{DateTime, Duration, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::{ids, karma};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    ApprovalState, KarmaEvent, KarmaEventKind, KarmaHistory, KarmaPoint, UploaderKarma,
};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, forbidden, holds_any, not_found, parse_id};
use crate::errors::{Audit, record_audit, sqlx_error};
use crate::state::AppState;

/// Points for instant approval.
pub const THRESHOLD: i32 = 100;
/// The lowest points go.
pub const FLOOR: i32 = -50;
/// A public listing denied, or an emote unlisted, by staff.
pub const DENIED: i32 = 4;
/// An emote deleted or taken down by staff.
pub const REMOVED: i32 = 10;
/// Lost for every full [`DECAY_DAYS`] since the last reviewer approval.
pub const DECAY: i32 = 10;
pub const DECAY_DAYS: i64 = 30;

/// What an approval adds when it makes the streak `streak`: 1 for the 1st to 10th, 2 for the
/// 11th to 20th, 3 after that.
pub fn step(streak: i32) -> i32 {
    match streak {
        ..=10 => 1,
        11..=20 => 2,
        _ => 3,
    }
}

/// Full decay periods between `last` and `now` (0 with no approval yet).
pub fn periods(last: Option<DateTime<Utc>>, now: DateTime<Utc>) -> i32 {
    last.map_or(0, |at| {
        i32::try_from((now - at).num_days().max(0) / DECAY_DAYS).unwrap_or(i32::MAX)
    })
}

/// The points now: the stored ones less the decay not yet taken off, never below [`FLOOR`].
pub fn current(k: &karma::Karma, now: DateTime<Utc>) -> i32 {
    let due = (periods(k.last_approved_at, now) - k.decayed_periods).max(0);
    k.points
        .saturating_sub(due.saturating_mul(DECAY))
        .max(FLOOR)
}

/// `k` with the decay up to `now` taken off and recorded as taken.
pub fn folded(k: &karma::Karma, now: DateTime<Utc>) -> karma::Karma {
    karma::Karma {
        points: current(k, now),
        decayed_periods: periods(k.last_approved_at, now).max(k.decayed_periods),
        ..k.clone()
    }
}

/// `k` after a reviewer approved one of its uploads at `now`.
pub fn approved(k: &karma::Karma, now: DateTime<Utc>) -> karma::Karma {
    let k = folded(k, now);
    let streak = k.streak.saturating_add(1);
    karma::Karma {
        points: k.points.saturating_add(step(streak)),
        streak,
        last_approved_at: Some(now),
        decayed_periods: 0,
    }
}

/// `k` after losing `points` at `now`: the streak starts again.
pub fn penalized(k: &karma::Karma, points: i32, now: DateTime<Utc>) -> karma::Karma {
    let k = folded(k, now);
    karma::Karma {
        points: k.points.saturating_sub(points).max(FLOOR),
        streak: 0,
        ..k
    }
}

/// The view of `k` at `now`.
pub fn view(k: &karma::Karma, now: DateTime<Utc>) -> UploaderKarma {
    let points = current(k, now);
    let next_decay_at = k.last_approved_at.filter(|_| points > FLOOR).map(|at| {
        let n = i64::from(periods(Some(at), now)) + 1;
        (at + Duration::days(DECAY_DAYS * n)).to_rfc3339()
    });
    UploaderKarma {
        points,
        streak: k.streak,
        next_approval_adds: step(k.streak.saturating_add(1)),
        threshold: THRESHOLD,
        floor: FLOOR,
        instant_approval: points >= THRESHOLD,
        last_approved_at: k.last_approved_at.map(|t| t.to_rfc3339()),
        next_decay_at,
    }
}

/// Whether `account`'s new uploads skip the review of their public listing.
pub async fn has_instant_approval(conn: &mut PgConnection, account: Uuid) -> ApiResult<bool> {
    let k = karma::get(conn, account).await.map_err(db_error)?;
    Ok(current(&k, Utc::now()) >= THRESHOLD)
}

/// The decay `k` has not taken off yet at `now`, as history: one change per full period not
/// folded in, dated at the end of it, until the floor. The same arithmetic as [`current`].
pub fn decay_events(k: &karma::Karma, now: DateTime<Utc>) -> Vec<karma::NewEvent> {
    let Some(last) = k.last_approved_at else {
        return Vec::new();
    };
    let mut points = k.points;
    let mut out = Vec::new();
    for n in k.decayed_periods.saturating_add(1)..=periods(Some(last), now) {
        if points <= FLOOR {
            break;
        }
        let after = points.saturating_sub(DECAY).max(FLOOR);
        out.push(karma::NewEvent {
            at: last + Duration::days(DECAY_DAYS * i64::from(n)),
            kind: KarmaEventKind::Decay.as_str(),
            delta: after - points,
            points_after: after,
            streak_after: k.streak,
            emote_id: None,
            actor: None,
        });
        points = after;
    }
    out
}

/// What a change from `before` (the row [`karma::lock`] read) to `after` at `now` writes to the
/// history: the decay that folding took off first, then the change itself.
pub fn change_events(
    before: &karma::Karma,
    after: &karma::Karma,
    now: DateTime<Utc>,
    kind: KarmaEventKind,
    emote: Option<Uuid>,
    actor: Option<Uuid>,
) -> Vec<karma::NewEvent> {
    let mut events = decay_events(before, now);
    events.push(karma::NewEvent {
        at: now,
        kind: kind.as_str(),
        delta: after.points - current(before, now),
        points_after: after.points,
        streak_after: after.streak,
        emote_id: emote,
        actor,
    });
    events
}

/// Saves `after` and appends `events` ([`change_events`]) to the history, in one go.
async fn write(
    conn: &mut PgConnection,
    owner: Uuid,
    after: &karma::Karma,
    events: &[karma::NewEvent],
) -> ApiResult<()> {
    karma::save(&mut *conn, owner, after)
        .await
        .map_err(db_error)?;
    karma::record(conn, owner, events).await.map_err(db_error)
}

/// A reviewer approved `emote`'s public listing: its owner earns, once per emote. An emote that
/// already counted (approved before, or approved automatically) earns nothing, nor does an owner
/// approving their own upload.
async fn reviewer_approved(
    conn: &mut PgConnection,
    owner: Uuid,
    emote: Uuid,
    actor: Uuid,
) -> ApiResult<()> {
    if owner == actor {
        return Ok(());
    }
    if !karma::count_emote(&mut *conn, emote)
        .await
        .map_err(db_error)?
    {
        return Ok(());
    }
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    let now = Utc::now();
    let after = approved(&k, now);
    let events = change_events(
        &k,
        &after,
        now,
        KarmaEventKind::Approved,
        Some(emote),
        Some(actor),
    );
    write(conn, owner, &after, &events).await
}

/// `owner` loses `points` ([`DENIED`] or [`REMOVED`]) because of what `actor` did to `emote`
/// (nothing when it is the owner).
pub async fn penalize(
    conn: &mut PgConnection,
    owner: Option<Uuid>,
    emote: Option<Uuid>,
    actor: Uuid,
    points: i32,
) -> ApiResult<()> {
    let Some(owner) = owner.filter(|o| *o != actor) else {
        return Ok(());
    };
    let kind = if points >= REMOVED {
        KarmaEventKind::Removed
    } else {
        KarmaEventKind::Denied
    };
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    let now = Utc::now();
    let after = penalized(&k, points, now);
    let events = change_events(&k, &after, now, kind, emote, Some(actor));
    write(conn, owner, &after, &events).await
}

/// An emote's public listing went from `before` to `after` because of `actor` (a reviewer or a
/// moderator): approving earns (once per emote), denying or unlisting costs [`DENIED`].
pub async fn listing_moved(
    conn: &mut PgConnection,
    owner: Option<Uuid>,
    emote: Uuid,
    actor: Uuid,
    before: ApprovalState,
    after: ApprovalState,
) -> ApiResult<()> {
    let Some(owner) = owner else {
        return Ok(());
    };
    if before == after {
        return Ok(());
    }
    match after {
        ApprovalState::Approved => reviewer_approved(conn, owner, emote, actor).await,
        ApprovalState::Denied => penalize(conn, Some(owner), Some(emote), actor, DENIED).await,
        ApprovalState::Pending => Ok(()),
    }
}

/// Your own standing. Signed in.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let k = karma::get(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    Ok(view(&k, Utc::now()))
}

/// Who may read someone else's standing, and who may reset it.
const READ: &[&str] = &[
    permissions::USERS_VIEW,
    permissions::USERS_RESTRICT,
    permissions::USERS_RESTRICT_UPLOADS,
];
const RESET: &[&str] = &[
    permissions::USERS_RESTRICT,
    permissions::USERS_RESTRICT_UPLOADS,
];

async fn account_of(conn: &mut PgConnection, raw: &str) -> ApiResult<Uuid> {
    let id = parse_id(raw)?;
    if cyex_tv_db::accounts::get(conn, id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Err(not_found());
    }
    Ok(id)
}

/// An account's standing: the account itself, or staff with `users.view`, `users.restrict` or
/// `users.restrict_uploads`.
pub async fn of_account(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let own = parse_id(account_id)? == caller.account_id;
    if !own && !holds_any(&mut conn, caller, READ).await? {
        return Err(forbidden(
            "Requires users.view, users.restrict, or users.restrict_uploads.",
        ));
    }
    let id = account_of(&mut conn, account_id).await?;
    let k = karma::get(&mut conn, id).await.map_err(db_error)?;
    Ok(view(&k, Utc::now()))
}

/// How many changes a history lists by default, and at most.
pub const HISTORY_DEFAULT: i32 = 50;
pub const HISTORY_MAX: i32 = 200;

/// The history of `k` at `now` from its stored changes (newest first): the decay not stored yet
/// on top, at most `first` changes in all, and the points over that time.
pub fn history_of(
    k: &karma::Karma,
    stored: Vec<karma::Event>,
    first: usize,
    now: DateTime<Utc>,
) -> KarmaHistory {
    let derived = decay_events(k, now).into_iter().rev().map(|e| KarmaEvent {
        at: e.at.to_rfc3339(),
        kind: KarmaEventKind::Decay,
        delta: e.delta,
        points_after: e.points_after,
        streak_after: e.streak_after,
        emote_id: None,
        emote_name: None,
        derived: true,
    });
    let stored = stored.into_iter().filter_map(|e| {
        Some(KarmaEvent {
            at: e.at.to_rfc3339(),
            kind: KarmaEventKind::parse(&e.kind)?,
            delta: e.delta,
            points_after: e.points_after,
            streak_after: e.streak_after,
            emote_id: e.emote_id.filter(|_| !e.emote_deleted).map(ids::to_text),
            emote_name: e.emote_name,
            derived: false,
        })
    });
    let events: Vec<KarmaEvent> = derived.chain(stored).take(first).collect();
    let mut series = Vec::with_capacity(events.len() + 2);
    if let Some(oldest) = events.last() {
        series.push(KarmaPoint {
            at: oldest.at.clone(),
            points: oldest.points_after - oldest.delta,
        });
    }
    series.extend(events.iter().rev().map(|e| KarmaPoint {
        at: e.at.clone(),
        points: e.points_after,
    }));
    series.push(KarmaPoint {
        at: now.to_rfc3339(),
        points: current(k, now),
    });
    KarmaHistory { events, series }
}

async fn history_for(
    conn: &mut PgConnection,
    id: Uuid,
    first: Option<i32>,
) -> ApiResult<KarmaHistory> {
    let first = first.unwrap_or(HISTORY_DEFAULT).clamp(1, HISTORY_MAX);
    let k = karma::get(&mut *conn, id).await.map_err(db_error)?;
    let stored = karma::history(conn, id, i64::from(first))
        .await
        .map_err(db_error)?;
    Ok(history_of(
        &k,
        stored,
        usize::try_from(first).unwrap_or(0),
        Utc::now(),
    ))
}

/// Your own karma history. Signed in. `first` is 1 to 200, default 50.
pub async fn my_history(
    state: &AppState,
    caller: &Caller,
    first: Option<i32>,
) -> ApiResult<KarmaHistory> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    history_for(&mut conn, caller.account_id, first).await
}

/// An account's karma history: whoever may read its standing ([`of_account`]).
pub async fn account_history(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    first: Option<i32>,
) -> ApiResult<KarmaHistory> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let own = parse_id(account_id)? == caller.account_id;
    if !own && !holds_any(&mut conn, caller, READ).await? {
        return Err(forbidden(
            "Requires users.view, users.restrict, or users.restrict_uploads.",
        ));
    }
    let id = account_of(&mut conn, account_id).await?;
    history_for(&mut conn, id, first).await
}

/// Staff reset an account's standing to nothing: 0 points, no streak, no approval to decay
/// from. Needs `users.restrict` or `users.restrict_uploads`. Audited (`account.karma_reset`, the
/// standing before and after).
pub async fn reset(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !holds_any(&mut tx, caller, RESET).await? {
        return Err(forbidden(
            "Requires users.restrict or users.restrict_uploads.",
        ));
    }
    let id = account_of(&mut tx, account_id).await?;
    let now = Utc::now();
    let before = karma::lock(&mut tx, id).await.map_err(db_error)?;
    let after = karma::Karma::default();
    let events = change_events(
        &before,
        &after,
        now,
        KarmaEventKind::Reset,
        None,
        Some(caller.account_id),
    );
    write(&mut tx, id, &after, &events).await?;
    let snap = |k: &karma::Karma| {
        json!({
            "points": current(k, now),
            "streak": k.streak,
            "last_approved_at": k.last_approved_at.map(|t| t.to_rfc3339()),
        })
    };
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("account.karma_reset", "account", &ids::to_text(id))
            .change(Some(snap(&before)), Some(snap(&after)))
            .subject(Some(id)),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(&after, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(days: i64) -> DateTime<Utc> {
        DateTime::<Utc>::from_timestamp(1_800_000_000, 0).unwrap() + Duration::days(days)
    }

    #[test]
    fn steps_follow_the_streak() {
        assert_eq!(step(1), 1);
        assert_eq!(step(10), 1);
        assert_eq!(step(11), 2);
        assert_eq!(step(20), 2);
        assert_eq!(step(21), 3);
        assert_eq!(step(500), 3);
        let mut k = karma::Karma::default();
        for _ in 0..21 {
            k = approved(&k, at(0));
        }
        // 10 x 1 + 10 x 2 + 1 x 3
        assert_eq!((k.points, k.streak), (33, 21));
    }

    #[test]
    fn penalties_reset_the_streak_and_stop_at_the_floor() {
        let k = approved(&approved(&karma::Karma::default(), at(0)), at(0));
        let k = penalized(&k, DENIED, at(0));
        assert_eq!((k.points, k.streak), (-2, 0));
        let mut k = k;
        for _ in 0..10 {
            k = penalized(&k, REMOVED, at(0));
        }
        assert_eq!(k.points, FLOOR);
    }

    #[test]
    fn decay_is_taken_once_per_full_period() {
        let k = karma::Karma {
            points: 120,
            streak: 30,
            last_approved_at: Some(at(0)),
            decayed_periods: 0,
        };
        assert_eq!(current(&k, at(29)), 120);
        assert_eq!(current(&k, at(30)), 110);
        assert_eq!(current(&k, at(61)), 100);
        // A penalty folds the decay in; reading later takes only what is new.
        let p = penalized(&k, DENIED, at(61));
        assert_eq!((p.points, p.decayed_periods), (96, 2));
        assert_eq!(current(&p, at(61)), 96);
        assert_eq!(current(&p, at(90)), 86);
        // An approval starts the clock again.
        let a = approved(&p, at(90));
        assert_eq!((a.points, a.decayed_periods), (87, 0));
        assert_eq!(current(&a, at(119)), 87);
        assert_eq!(current(&k, at(3000)), FLOOR);
        assert_eq!(current(&karma::Karma::default(), at(3000)), 0);
    }

    #[test]
    fn the_view_says_what_comes_next() {
        let k = karma::Karma {
            points: 100,
            streak: 10,
            last_approved_at: Some(at(0)),
            decayed_periods: 0,
        };
        let v = view(&k, at(5));
        assert!(v.instant_approval);
        assert_eq!(v.next_approval_adds, 2);
        assert_eq!(v.next_decay_at, Some(at(30).to_rfc3339()));
        let v = view(&k, at(31));
        assert!(!v.instant_approval);
        assert_eq!(v.points, 90);
        assert_eq!(v.next_decay_at, Some(at(60).to_rfc3339()));
        assert_eq!(view(&karma::Karma::default(), at(0)).next_decay_at, None);
    }

    #[test]
    fn folding_writes_one_decay_change_per_period_before_the_change() {
        let k = karma::Karma {
            points: 25,
            streak: 4,
            last_approved_at: Some(at(0)),
            decayed_periods: 0,
        };
        let after = penalized(&k, DENIED, at(65));
        let events = change_events(&k, &after, at(65), KarmaEventKind::Denied, None, None);
        let got: Vec<_> = events
            .iter()
            .map(|e| (e.at, e.kind, e.delta, e.points_after, e.streak_after))
            .collect();
        assert_eq!(
            got,
            vec![
                (at(30), "decay", -10, 15, 4),
                (at(60), "decay", -10, 5, 4),
                (at(65), "denied", -4, 1, 0),
            ]
        );
        // Already folded periods aren't written again; decay stops at the floor.
        assert!(decay_events(&after, at(89)).is_empty());
        let low = karma::Karma {
            points: -45,
            streak: 0,
            last_approved_at: Some(at(0)),
            decayed_periods: 0,
        };
        let d = decay_events(&low, at(1000));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].delta, d[0].points_after), (-5, FLOOR));
        assert!(decay_events(&karma::Karma::default(), at(1000)).is_empty());
    }

    #[test]
    fn the_history_puts_unstored_decay_on_top_and_draws_the_series() {
        let k = karma::Karma {
            points: 12,
            streak: 2,
            last_approved_at: Some(at(10)),
            decayed_periods: 0,
        };
        let stored = vec![
            karma::Event {
                at: at(10),
                kind: "approved".into(),
                delta: 2,
                points_after: 12,
                streak_after: 2,
                emote_id: Some(Uuid::nil()),
                emote_name: Some("catJam".into()),
                emote_deleted: false,
            },
            karma::Event {
                at: at(5),
                kind: "approved".into(),
                delta: 1,
                points_after: 10,
                streak_after: 1,
                emote_id: Some(Uuid::nil()),
                emote_name: Some("gone".into()),
                emote_deleted: true,
            },
        ];
        let h = history_of(&k, stored, 50, at(45));
        let kinds: Vec<_> = h.events.iter().map(|e| (e.kind, e.derived)).collect();
        assert_eq!(
            kinds,
            vec![
                (KarmaEventKind::Decay, true),
                (KarmaEventKind::Approved, false),
                (KarmaEventKind::Approved, false),
            ]
        );
        assert_eq!(h.events[0].points_after, 2);
        assert_eq!(h.events[0].at, at(40).to_rfc3339());
        assert!(h.events[1].emote_id.is_some());
        // A deleted emote keeps its name but loses its link.
        assert_eq!(h.events[2].emote_id, None);
        assert_eq!(h.events[2].emote_name.as_deref(), Some("gone"));
        let series: Vec<_> = h.series.iter().map(|p| p.points).collect();
        assert_eq!(series, vec![9, 10, 12, 2, 2]);
        assert_eq!(h.series.last().unwrap().at, at(45).to_rfc3339());
        // `first` caps the changes; the series follows them.
        let h = history_of(&k, Vec::new(), 1, at(45));
        assert_eq!(h.events.len(), 1);
        assert_eq!(
            h.series.iter().map(|p| p.points).collect::<Vec<_>>(),
            vec![12, 2, 2]
        );
        // Nothing yet: one point, now.
        let h = history_of(&karma::Karma::default(), Vec::new(), 50, at(0));
        assert!(h.events.is_empty());
        assert_eq!(h.series.len(), 1);
    }
}
