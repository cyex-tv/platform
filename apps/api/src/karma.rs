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
use cyex_tv_shared::model::{ApprovalState, UploaderKarma};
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
    karma::save(conn, owner, &approved(&k, Utc::now()))
        .await
        .map_err(db_error)
}

/// `owner` loses `points` because of what `actor` did (nothing when it is the owner).
pub async fn penalize(
    conn: &mut PgConnection,
    owner: Option<Uuid>,
    actor: Uuid,
    points: i32,
) -> ApiResult<()> {
    let Some(owner) = owner.filter(|o| *o != actor) else {
        return Ok(());
    };
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    karma::save(conn, owner, &penalized(&k, points, Utc::now()))
        .await
        .map_err(db_error)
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
        ApprovalState::Denied => penalize(conn, Some(owner), actor, DENIED).await,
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
    karma::save(&mut tx, id, &after).await.map_err(db_error)?;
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
}
