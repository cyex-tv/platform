//! Uploader karma (ADR 0041): points an account earns when a reviewer approves one of its uploads
//! for public listing, and loses when staff deny or unlist one (-3) or remove one (-10), and by
//! time (-10 for every full 30 days without an upload or import, never below 0; amendment 2).
//! The floor for penalties is -50. At 100 or more its new
//! uploads get their public listing approved on upload ("instant approval"); those earn nothing.
//! Points have no ceiling.
//!
//! The decay is never written by a job: the row keeps the points of its last write and how many
//! 30-day periods since the last upload were already taken off, and every read works out the
//! rest. Every write first folds the decay in, so it is taken once.
//!
//! Amendment 2: a listing verdict on an emote its owner kept unlisted (no listing asked for)
//! never moves karma (a removal by staff still costs), and
//! staff can grant an account instant approval directly (`accounts.instant_approval_at`), which
//! pauses its rating: nothing changes it and no decay runs until the flag is removed, and then
//! the decay clock goes on from where it stood.
//!
//! Amendment 3 (owner, 2026/12/02), replacing "imports never earn": every emote that comes in
//! through an import gives its owner a flat +1 (`imported` in the history), without touching the
//! streak, and not while the rating is paused. Past imports were paid out once by a migration.
//!
//! Amendment 4: those points don't count towards instant approval. The points without them
//! ([`earned`]) go through the same rules beside the points themselves.
//!
//! ADR 0070: every number above is a [`Rules`] field staff with `standing.settings` tune at
//! runtime (`crate::standing`); the numbers in these docs are the defaults. Changing the rules
//! never rewrites stored points: reads work with the rules of the moment (points below a raised
//! floor read as the floor), and the next write of an account stores what they say.

use chrono::{DateTime, Duration, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::{ids, karma};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    ApprovalState, InstantApprovalFlag, KarmaEvent, KarmaEventKind, KarmaHistory, KarmaPoint,
    UploaderKarma,
};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, holds_any, not_found, parse_id, require_any};
use crate::errors::{Audit, record_audit, sqlx_error};
use crate::standing;
use crate::state::AppState;

/// The numbers of the standing (ADR 0070). [`Rules::default`] is what the code used before they
/// could be tuned; `crate::standing` keeps the live ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Points for instant approval. Points go on above it: there is no ceiling.
    pub threshold: i32,
    /// The lowest points go.
    pub floor: i32,
    /// Decay alone never takes points below this (owner, 2026/11/30): at or under it, time takes
    /// nothing. Penalties still go down to `floor`.
    pub decay_floor: i32,
    /// A public listing denied, or an emote unlisted, by staff (amendment 2: was 4).
    pub denied_penalty: i32,
    /// An emote deleted or taken down by staff.
    pub removed_penalty: i32,
    /// Lost for every full `decay_days` since the last upload (any upload or import, approved or
    /// not), never below `decay_floor`.
    pub decay_points: i32,
    pub decay_days: i32,
    /// What an imported emote adds, whatever the streak (amendment 3).
    pub imported_points: i32,
    /// What an approval adds: `step1_points` while it makes the streak 1 to `step1_up_to`,
    /// `step2_points` up to `step2_up_to`, `step3_points` after that.
    pub step1_points: i32,
    pub step1_up_to: i32,
    pub step2_points: i32,
    pub step2_up_to: i32,
    pub step3_points: i32,
    /// The least points that may suggest seasonal links (ADR 0063).
    pub seasonal_min_points: i32,
}

impl Rules {
    /// What the code used before the rules could be tuned, and the table's defaults.
    pub const DEFAULTS: Self = Self {
        threshold: 100,
        floor: -50,
        decay_floor: 0,
        denied_penalty: 3,
        removed_penalty: 10,
        decay_points: 10,
        decay_days: 30,
        imported_points: 1,
        step1_points: 1,
        step1_up_to: 10,
        step2_points: 2,
        step2_up_to: 20,
        step3_points: 3,
        seasonal_min_points: 0,
    };
}

impl Default for Rules {
    fn default() -> Self {
        Self::DEFAULTS
    }
}

/// Which penalty staff gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Penalty {
    /// A public listing denied, or an emote unlisted ([`Rules::denied_penalty`]).
    Denied,
    /// An emote deleted or taken down ([`Rules::removed_penalty`]).
    Removed,
}

impl Penalty {
    fn points(self, r: &Rules) -> i32 {
        match self {
            Self::Denied => r.denied_penalty,
            Self::Removed => r.removed_penalty,
        }
    }
}

/// What an approval adds when it makes the streak `streak`: by default 1 for the 1st to 10th, 2
/// for the 11th to 20th, 3 after that.
pub fn step(r: &Rules, streak: i32) -> i32 {
    if streak <= r.step1_up_to {
        r.step1_points
    } else if streak <= r.step2_up_to {
        r.step2_points
    } else {
        r.step3_points
    }
}

/// Full decay periods between `last` and `now` (0 with no upload yet).
pub fn periods(r: &Rules, last: Option<DateTime<Utc>>, now: DateTime<Utc>) -> i32 {
    let days = i64::from(r.decay_days.max(1));
    last.map_or(0, |at| {
        i32::try_from((now - at).num_days().max(0) / days).unwrap_or(i32::MAX)
    })
}

/// The moment decay is worked out at: `now`, or when the rating was paused (the staff flag).
pub fn clock(now: DateTime<Utc>, paused: Option<DateTime<Utc>>) -> DateTime<Utc> {
    paused.map_or(now, |p| p.min(now))
}

/// The points now: the stored ones less the decay not yet taken off. Decay stops at
/// `decay_floor`, and takes nothing from points already at or below it. Never below `floor`.
pub fn current(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> i32 {
    decayed(r, k, k.points, now)
}

/// What [`current`] would be without imports: the points that count towards instant approval
/// (amendment 4).
pub fn earned(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> i32 {
    decayed(r, k, k.points - k.from_imports, now)
}

/// `points` less the decay `k` hasn't taken off yet at `now`.
fn decayed(r: &Rules, k: &karma::Karma, points: i32, now: DateTime<Utc>) -> i32 {
    if points <= r.decay_floor {
        return points.max(r.floor);
    }
    let due = (periods(r, k.decay_from, now) - k.decayed_periods).max(0);
    points
        .saturating_sub(due.saturating_mul(r.decay_points))
        .max(r.decay_floor)
}

/// Whether `k` has the points to suggest seasonal links at `now` (ADR 0063; ADR 0070: at least
/// `seasonal_min_points`, by default 0).
pub fn seasonal_standing(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> bool {
    current(r, k, now) >= r.seasonal_min_points
}

/// `k` with the decay up to `now` taken off and recorded as taken.
pub fn folded(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> karma::Karma {
    let points = current(r, k, now);
    karma::Karma {
        points,
        from_imports: (points - earned(r, k, now)).max(0),
        decayed_periods: periods(r, k.decay_from, now).max(k.decayed_periods),
        ..k.clone()
    }
}

/// `k` after a reviewer approved one of its uploads at `now`. The decay clock runs on: only an
/// upload starts it again.
pub fn approved(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> karma::Karma {
    let k = folded(r, k, now);
    let streak = k.streak.saturating_add(1);
    karma::Karma {
        points: k.points.saturating_add(step(r, streak)),
        streak,
        last_approved_at: Some(now),
        ..k
    }
}

/// `k` after its account uploaded at `now`: the decay clock starts again.
pub fn uploaded(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> karma::Karma {
    karma::Karma {
        decay_from: Some(now),
        decayed_periods: 0,
        ..folded(r, k, now)
    }
}

/// `k` after one of its emotes came in through an import at `now` (amendment 3): the decay clock
/// starts again as for an upload, and the points go up by a flat `imported_points`, which don't
/// count towards instant approval. The streak stays.
pub fn imported(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> karma::Karma {
    let k = uploaded(r, k, now);
    karma::Karma {
        points: k.points.saturating_add(r.imported_points),
        from_imports: k.from_imports.saturating_add(r.imported_points),
        ..k
    }
}

/// `k` after losing `points` at `now`: the streak starts again.
pub fn penalized(r: &Rules, k: &karma::Karma, points: i32, now: DateTime<Utc>) -> karma::Karma {
    let k = folded(r, k, now);
    let less = |from: i32| from.saturating_sub(points).max(r.floor);
    let (left, earned) = (less(k.points), less(k.points - k.from_imports));
    karma::Karma {
        points: left,
        from_imports: (left - earned).max(0),
        streak: 0,
        ..k
    }
}

/// `k` when the rating resumes at `now` after a pause that began at `since`: the decay clock
/// moves on by the time paused, so the paused days never count.
pub fn resumed(k: &karma::Karma, since: DateTime<Utc>, now: DateTime<Utc>) -> karma::Karma {
    let paused = (now - since).max(Duration::zero());
    karma::Karma {
        decay_from: k.decay_from.map(|from| from + paused),
        ..k.clone()
    }
}

/// The view of `k` at `now`; `paused` is when staff granted instant approval, if they did.
pub fn view(
    r: &Rules,
    k: &karma::Karma,
    now: DateTime<Utc>,
    paused: Option<DateTime<Utc>>,
) -> UploaderKarma {
    let at = clock(now, paused);
    let points = current(r, k, at);
    let earned = earned(r, k, at);
    let next_decay_at = k
        .decay_from
        .filter(|_| points > r.decay_floor && r.decay_points > 0 && paused.is_none())
        .map(|from| {
            let n = i64::from(periods(r, Some(from), at)) + 1;
            (from + Duration::days(i64::from(r.decay_days) * n)).to_rfc3339()
        });
    UploaderKarma {
        points,
        earned_points: earned,
        streak: k.streak,
        next_approval_adds: step(r, k.streak.saturating_add(1)),
        threshold: r.threshold,
        floor: r.floor,
        instant_approval: paused.is_some() || earned >= r.threshold,
        last_approved_at: k.last_approved_at.map(|t| t.to_rfc3339()),
        next_decay_at,
        paused: paused.is_some(),
    }
}

/// When staff granted `account` instant approval (its rating paused since), if they did.
async fn paused_since(conn: &mut PgConnection, account: Uuid) -> ApiResult<Option<DateTime<Utc>>> {
    Ok(karma::instant_flag(conn, account)
        .await
        .map_err(db_error)?
        .map(|(at, _)| at))
}

/// Why `account`'s new uploads skip the review of their public listing, if they do: the staff
/// flag (`"instant_approval"`) or [`earned`] points at the threshold (`"karma"`). Audited as `via`.
pub async fn instant_approval_via(
    state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<Option<&'static str>> {
    if paused_since(&mut *conn, account).await?.is_some() {
        return Ok(Some("instant_approval"));
    }
    let r = standing::rules(state, &mut *conn).await?;
    let k = karma::get(conn, account).await.map_err(db_error)?;
    Ok((earned(&r, &k, Utc::now()) >= r.threshold).then_some("karma"))
}

/// Whether `account`'s new uploads skip the review of their public listing.
pub async fn has_instant_approval(
    state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<bool> {
    Ok(instant_approval_via(state, conn, account).await?.is_some())
}

/// Whether karma moves for `owner` because of `emote` at all: not while the rating is paused by
/// the staff flag, and, for a `listing` verdict (an approval, a denial or an unlisting), never
/// for an emote its owner kept unlisted (amendment 2). A removal by staff counts either way.
async fn counts(
    conn: &mut PgConnection,
    owner: Uuid,
    emote: Option<Uuid>,
    listing: bool,
) -> ApiResult<bool> {
    if paused_since(&mut *conn, owner).await?.is_some() {
        return Ok(false);
    }
    match emote {
        Some(e) if listing => karma::listing_requested(conn, e).await.map_err(db_error),
        _ => Ok(true),
    }
}

/// The decay `k` has not taken off yet at `now`, as history: one change per full period not
/// folded in, dated at the end of it, until `decay_floor`. The same arithmetic as [`current`].
/// Nothing when the rules take no points for time.
pub fn decay_events(r: &Rules, k: &karma::Karma, now: DateTime<Utc>) -> Vec<karma::NewEvent> {
    let Some(from) = k.decay_from.filter(|_| r.decay_points > 0) else {
        return Vec::new();
    };
    let mut points = k.points;
    let mut out = Vec::new();
    for n in k.decayed_periods.saturating_add(1)..=periods(r, Some(from), now) {
        if points <= r.decay_floor {
            break;
        }
        let after = points.saturating_sub(r.decay_points).max(r.decay_floor);
        out.push(karma::NewEvent {
            at: from + Duration::days(i64::from(r.decay_days) * i64::from(n)),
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
    r: &Rules,
    before: &karma::Karma,
    after: &karma::Karma,
    now: DateTime<Utc>,
    kind: KarmaEventKind,
    emote: Option<Uuid>,
    actor: Option<Uuid>,
) -> Vec<karma::NewEvent> {
    let mut events = decay_events(r, before, now);
    events.push(karma::NewEvent {
        at: now,
        kind: kind.as_str(),
        delta: after.points - current(r, before, now),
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

/// `owner` got an upload (any upload, approved or not, kept unlisted too): the decay clock starts
/// again, after the decay due so far is folded in and written. Nothing while the rating is
/// paused. In the upload's transaction.
pub async fn upload_made(state: &AppState, conn: &mut PgConnection, owner: Uuid) -> ApiResult<()> {
    if paused_since(&mut *conn, owner).await?.is_some() {
        return Ok(());
    }
    let r = standing::rules(state, &mut *conn).await?;
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    let now = Utc::now();
    let events = decay_events(&r, &k, now);
    write(conn, owner, &uploaded(&r, &k, now), &events).await
}

/// `emote` came in through an import (amendment 3): `owner` earns a flat +1 and the decay clock
/// starts again, after the decay due so far is folded in and written. Nothing while the rating is
/// paused. In the import's transaction.
pub async fn import_made(
    state: &AppState,
    conn: &mut PgConnection,
    owner: Uuid,
    emote: Uuid,
) -> ApiResult<()> {
    if paused_since(&mut *conn, owner).await?.is_some() {
        return Ok(());
    }
    let r = standing::rules(state, &mut *conn).await?;
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    let now = Utc::now();
    let after = imported(&r, &k, now);
    let events = change_events(
        &r,
        &k,
        &after,
        now,
        KarmaEventKind::Imported,
        Some(emote),
        None,
    );
    write(conn, owner, &after, &events).await
}

/// A reviewer approved `emote`'s public listing: its owner earns, once per emote. An emote that
/// already counted (approved before, or approved automatically) earns nothing, nor does an owner
/// approving their own upload, an emote kept unlisted, or anything while the rating is paused.
async fn reviewer_approved(
    state: &AppState,
    conn: &mut PgConnection,
    owner: Uuid,
    emote: Uuid,
    actor: Uuid,
) -> ApiResult<()> {
    if owner == actor || !counts(&mut *conn, owner, Some(emote), true).await? {
        return Ok(());
    }
    if !karma::count_emote(&mut *conn, emote)
        .await
        .map_err(db_error)?
    {
        return Ok(());
    }
    let r = standing::rules(state, &mut *conn).await?;
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    let now = Utc::now();
    let after = approved(&r, &k, now);
    let events = change_events(
        &r,
        &k,
        &after,
        now,
        KarmaEventKind::Approved,
        Some(emote),
        Some(actor),
    );
    write(conn, owner, &after, &events).await
}

/// `owner` gets `penalty` because of what `actor` did to `emote` (nothing when it is the owner, or
/// while paused; a denial or unlisting of an emote the owner kept unlisted costs nothing, a
/// removal costs as for any emote).
pub async fn penalize(
    state: &AppState,
    conn: &mut PgConnection,
    owner: Option<Uuid>,
    emote: Option<Uuid>,
    actor: Uuid,
    penalty: Penalty,
) -> ApiResult<()> {
    let Some(owner) = owner.filter(|o| *o != actor) else {
        return Ok(());
    };
    if !counts(&mut *conn, owner, emote, penalty == Penalty::Denied).await? {
        return Ok(());
    }
    let kind = match penalty {
        Penalty::Removed => KarmaEventKind::Removed,
        Penalty::Denied => KarmaEventKind::Denied,
    };
    let r = standing::rules(state, &mut *conn).await?;
    let k = karma::lock(&mut *conn, owner).await.map_err(db_error)?;
    let now = Utc::now();
    let after = penalized(&r, &k, penalty.points(&r), now);
    let events = change_events(&r, &k, &after, now, kind, emote, Some(actor));
    write(conn, owner, &after, &events).await
}

/// An emote's public listing went from `before` to `after` because of `actor` (a reviewer or a
/// moderator): approving earns (once per emote), denying or unlisting costs the denied penalty.
pub async fn listing_moved(
    state: &AppState,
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
        ApprovalState::Approved => reviewer_approved(state, conn, owner, emote, actor).await,
        ApprovalState::Denied => {
            penalize(
                state,
                conn,
                Some(owner),
                Some(emote),
                actor,
                Penalty::Denied,
            )
            .await
        }
        ApprovalState::Pending => Ok(()),
    }
}

/// Your own standing. Signed in.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let k = karma::get(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let paused = paused_since(&mut conn, caller.account_id).await?;
    let r = standing::rules(state, &mut conn).await?;
    Ok(view(&r, &k, Utc::now(), paused))
}

/// Who may read everything of someone else's standing beyond the public view (the names of
/// private emotes in its history too): staff with `users.karma` (ADR 0010, amendment
/// 2026/11/30). Resetting needs `users.karma_reset`.
const READ: &[&str] = &[permissions::USERS_KARMA];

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

/// The account `raw` names as `caller` may read its standing, and whether they see all of it: the
/// account itself and [`READ`] do. To everyone else a deleted or blocked account isn't there.
async fn readable(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    raw: &str,
) -> ApiResult<(Uuid, bool)> {
    let id = parse_id(raw)?;
    let account = cyex_tv_db::accounts::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let full = match caller {
        Some(c) if c.account_id == id => true,
        Some(c) => holds_any(conn, c, READ).await?,
        None => false,
    };
    if !full && (account.deleted_at.is_some() || account.blocked_at.is_some()) {
        return Err(not_found());
    }
    Ok((id, full))
}

/// An account's standing. Public (amendment 2): anyone, signed in or not ([`readable`]).
pub async fn account(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let (id, _) = readable(&mut conn, caller, account_id).await?;
    standing_of(state, &mut conn, id).await
}

/// The standing of an account the caller was shown already (`User.karma`).
pub async fn of_account(state: &AppState, account_id: &str) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let id = account_of(&mut conn, account_id).await?;
    standing_of(state, &mut conn, id).await
}

async fn standing_of(
    state: &AppState,
    conn: &mut PgConnection,
    id: Uuid,
) -> ApiResult<UploaderKarma> {
    let k = karma::get(&mut *conn, id).await.map_err(db_error)?;
    let paused = paused_since(&mut *conn, id).await?;
    let r = standing::rules(state, conn).await?;
    Ok(view(&r, &k, Utc::now(), paused))
}

/// How many changes a history lists by default, and at most.
pub const HISTORY_DEFAULT: i32 = 50;
pub const HISTORY_MAX: i32 = 200;

/// The history of `k` at `now` from its stored changes (newest first): the decay not stored yet
/// on top (up to `paused`, while the rating is paused), at most `first` changes in all, and the
/// points over that time. Without `full` (the public view), emotes that are private or not
/// approved stay unnamed.
pub fn history_of(
    r: &Rules,
    k: &karma::Karma,
    stored: Vec<karma::Event>,
    first: usize,
    now: DateTime<Utc>,
    paused: Option<DateTime<Utc>>,
    full: bool,
) -> KarmaHistory {
    let at = clock(now, paused);
    let derived = decay_events(r, k, at)
        .into_iter()
        .rev()
        .map(|e| KarmaEvent {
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
        let hidden = !full && e.emote_hidden;
        Some(KarmaEvent {
            at: e.at.to_rfc3339(),
            kind: KarmaEventKind::parse(&e.kind)?,
            delta: e.delta,
            points_after: e.points_after,
            streak_after: e.streak_after,
            emote_id: e
                .emote_id
                .filter(|_| !e.emote_deleted && !hidden)
                .map(ids::to_text),
            emote_name: e.emote_name.filter(|_| !hidden),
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
        points: current(r, k, at),
    });
    KarmaHistory { events, series }
}

async fn history_for(
    state: &AppState,
    conn: &mut PgConnection,
    id: Uuid,
    first: Option<i32>,
    full: bool,
) -> ApiResult<KarmaHistory> {
    let first = first.unwrap_or(HISTORY_DEFAULT).clamp(1, HISTORY_MAX);
    let r = standing::rules(state, &mut *conn).await?;
    let k = karma::get(&mut *conn, id).await.map_err(db_error)?;
    let paused = paused_since(&mut *conn, id).await?;
    let stored = karma::history(conn, id, i64::from(first))
        .await
        .map_err(db_error)?;
    Ok(history_of(
        &r,
        &k,
        stored,
        usize::try_from(first).unwrap_or(0),
        Utc::now(),
        paused,
        full,
    ))
}

/// Your own karma history. Signed in. `first` is 1 to 200, default 50.
pub async fn my_history(
    state: &AppState,
    caller: &Caller,
    first: Option<i32>,
) -> ApiResult<KarmaHistory> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    history_for(state, &mut conn, caller.account_id, first, true).await
}

/// An account's karma history. Public (amendment 2, [`readable`]); the account itself and staff who
/// may read karma (`users.karma`) also see the names of its emotes that are private or not
/// approved. Never who did what.
pub async fn account_history(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
    first: Option<i32>,
) -> ApiResult<KarmaHistory> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let (id, full) = readable(&mut conn, caller, account_id).await?;
    history_for(state, &mut conn, id, first, full).await
}

/// `owner_protected` for the standing of the site's owner.
const OWNER_STANDING: &str = "The owner's upload standing can't be changed.";

/// Staff reset an account's standing to nothing: 0 points, no streak, no approval or upload to
/// decay from. Needs `users.karma_reset`, for an account below your highest role
/// (`editors::staff_target`). Audited (`account.karma_reset`, the standing before and after).
pub async fn reset(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<UploaderKarma> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::USERS_KARMA_RESET]).await?;
    let id = account_of(&mut tx, account_id).await?;
    crate::editors::staff_target(state, &mut tx, caller, id, OWNER_STANDING).await?;
    let now = Utc::now();
    let paused = paused_since(&mut tx, id).await?;
    let r = standing::rules(state, &mut tx).await?;
    let before = karma::lock(&mut tx, id).await.map_err(db_error)?;
    let after = karma::Karma::default();
    let events = change_events(
        &r,
        &before,
        &after,
        clock(now, paused),
        KarmaEventKind::Reset,
        None,
        Some(caller.account_id),
    );
    write(&mut tx, id, &after, &events).await?;
    let snap = |k: &karma::Karma| {
        json!({
            "points": current(&r, k, clock(now, paused)),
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
    Ok(view(&r, &after, now, paused))
}

/// Who may read the staff flag: who sets it, and who reads karma.
const FLAG_READ: &[&str] = &[permissions::UPLOADS_GRANT_INSTANT, permissions::USERS_KARMA];

fn flag_view(account: Uuid, flag: Option<(DateTime<Utc>, Option<Uuid>)>) -> InstantApprovalFlag {
    InstantApprovalFlag {
        account_id: ids::to_text(account),
        enabled: flag.is_some(),
        since: flag.map(|(at, _)| at.to_rfc3339()),
        by: flag.and_then(|(_, by)| by).map(ids::to_text),
    }
}

/// An account's "Instant approval" flag. Needs `uploads.grant_instant`, or a permission that
/// reads karma (`users.karma`).
pub async fn instant_flag(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<InstantApprovalFlag> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, FLAG_READ).await?;
    let id = account_of(&mut conn, account_id).await?;
    let flag = karma::instant_flag(&mut conn, id).await.map_err(db_error)?;
    Ok(flag_view(id, flag))
}

/// Turns an account's "Instant approval" on or off (amendment 2). On: its uploads are approved
/// instantly whatever its points, and its rating pauses (the decay due so far is folded in and
/// written first). Off: the rating resumes where it was, the paused time not counted for decay.
/// Needs `uploads.grant_instant`, for an account below your highest role
/// (`editors::staff_target`). Audited (`account.instant_approval_granted` / `_removed`); the
/// account is told (`account.instant_approval`).
pub async fn set_instant(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    enabled: bool,
) -> ApiResult<InstantApprovalFlag> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::UPLOADS_GRANT_INSTANT]).await?;
    let id = parse_id(account_id)?;
    let live = cyex_tv_db::accounts::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none());
    if !live {
        return Err(not_found());
    }
    crate::editors::staff_target(state, &mut conn, caller, id, OWNER_STANDING).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let now = Utc::now();
    let r = standing::rules(state, &mut tx).await?;
    let before = karma::lock(&mut tx, id).await.map_err(db_error)?;
    let flag = karma::instant_flag(&mut tx, id).await.map_err(db_error)?;
    let changed = match (enabled, flag) {
        (true, None) => {
            let events = decay_events(&r, &before, now);
            write(&mut tx, id, &folded(&r, &before, now), &events).await?;
            karma::set_instant_flag(&mut tx, id, Some((now, caller.account_id)))
                .await
                .map_err(db_error)?
        }
        (false, Some((since, _))) => {
            karma::save(&mut tx, id, &resumed(&before, since, now))
                .await
                .map_err(db_error)?;
            karma::set_instant_flag(&mut tx, id, None)
                .await
                .map_err(db_error)?
        }
        _ => false,
    };
    if changed {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                if enabled {
                    "account.instant_approval_granted"
                } else {
                    "account.instant_approval_removed"
                },
                "account",
                &ids::to_text(id),
            )
            .change(
                Some(json!({ "instant_approval": !enabled })),
                Some(json!({ "instant_approval": enabled })),
            )
            .subject(Some(id)),
        )
        .await?;
        crate::account::notify(
            &mut tx,
            id,
            "account.instant_approval",
            &json!({ "enabled": enabled }),
        )
        .await?;
    }
    let flag = karma::instant_flag(&mut tx, id).await.map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(flag_view(id, flag))
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: &Rules = &Rules::DEFAULTS;

    fn at(days: i64) -> DateTime<Utc> {
        DateTime::<Utc>::from_timestamp(1_800_000_000, 0).unwrap() + Duration::days(days)
    }

    fn k(points: i32, streak: i32, from: Option<i64>) -> karma::Karma {
        karma::Karma {
            points,
            streak,
            last_approved_at: None,
            decayed_periods: 0,
            decay_from: from.map(at),
            from_imports: 0,
        }
    }

    #[test]
    fn steps_follow_the_streak() {
        assert_eq!(step(R, 1), 1);
        assert_eq!(step(R, 10), 1);
        assert_eq!(step(R, 11), 2);
        assert_eq!(step(R, 20), 2);
        assert_eq!(step(R, 21), 3);
        assert_eq!(step(R, 500), 3);
        let mut k = karma::Karma::default();
        for _ in 0..21 {
            k = approved(R, &k, at(0));
        }
        // 10 x 1 + 10 x 2 + 1 x 3
        assert_eq!((k.points, k.streak), (33, 21));
    }

    #[test]
    fn points_go_past_the_threshold() {
        let mut k = k(99, 30, None);
        for _ in 0..10 {
            k = approved(R, &k, at(0));
        }
        assert_eq!(k.points, 129);
        assert!(view(R, &k, at(0), None).instant_approval);
        // Above 100, one unlisting doesn't take instant approval away.
        let k = penalized(R, &k, R.denied_penalty, at(0));
        assert_eq!(k.points, 126);
        assert!(view(R, &k, at(0), None).instant_approval);
    }

    #[test]
    fn an_import_adds_one_and_keeps_the_streak() {
        let now = at(35);
        let after = imported(R, &k(40, 12, Some(0)), now);
        assert_eq!(
            (after.points, after.streak),
            (40 - R.decay_points + R.imported_points, 12)
        );
        assert_eq!(after.decay_from, Some(now));
        assert_eq!(after.decayed_periods, 0);
        let fresh = imported(R, &k(0, 0, None), now);
        assert_eq!((fresh.points, fresh.streak), (1, 0));
        let below = imported(R, &k(-5, 0, None), now);
        assert_eq!(below.points, -4);
    }

    #[test]
    fn points_from_imports_never_reach_instant_approval() {
        // 200 imports: plenty of points, none of them earned.
        let mut s = karma::Karma::default();
        for _ in 0..200 {
            s = imported(R, &s, at(0));
        }
        let v = view(R, &s, at(0), None);
        assert_eq!((v.points, v.earned_points), (200, 0));
        assert!(!v.instant_approval);
        // What is earned beside them counts, and decays and is lost as if there were no imports.
        let mut both = imported(R, &k(99, 30, Some(0)), at(0));
        assert!(!view(R, &both, at(0), None).instant_approval);
        both = approved(R, &both, at(0));
        let mut alone = approved(R, &k(99, 30, Some(0)), at(0));
        assert!(view(R, &both, at(0), None).instant_approval);
        for day in [0, 31, 400] {
            let (b, a) = (
                view(R, &both, at(day), None),
                view(R, &alone, at(day), None),
            );
            assert_eq!(b.earned_points, a.points);
            assert_eq!(b.instant_approval, a.instant_approval);
            both = penalized(R, &both, R.removed_penalty, at(day));
            alone = penalized(R, &alone, R.removed_penalty, at(day));
            assert_eq!(both.points - both.from_imports, alone.points);
        }
    }

    #[test]
    fn an_import_writes_the_decay_then_one_imported_change() {
        let now = at(35);
        let before = k(20, 3, Some(0));
        let events = change_events(
            R,
            &before,
            &imported(R, &before, now),
            now,
            KarmaEventKind::Imported,
            None,
            None,
        );
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "decay");
        assert_eq!((events[1].kind, events[1].delta), ("imported", 1));
        assert_eq!(events[1].points_after, 11);
    }

    #[test]
    fn penalties_reset_the_streak_and_stop_at_the_floor() {
        let k = approved(R, &approved(R, &karma::Karma::default(), at(0)), at(0));
        let k = penalized(R, &k, R.denied_penalty, at(0));
        assert_eq!((k.points, k.streak), (-1, 0));
        let mut k = k;
        for _ in 0..10 {
            k = penalized(R, &k, R.removed_penalty, at(0));
        }
        assert_eq!(k.points, R.floor);
    }

    #[test]
    fn decay_runs_from_the_last_upload_not_the_last_approval() {
        let k = k(120, 30, Some(0));
        assert_eq!(current(R, &k, at(29)), 120);
        assert_eq!(current(R, &k, at(30)), 110);
        assert_eq!(current(R, &k, at(61)), 100);
        // A penalty folds the decay in; reading later takes only what is new.
        let p = penalized(R, &k, R.denied_penalty, at(61));
        assert_eq!((p.points, p.decayed_periods), (97, 2));
        assert_eq!(current(R, &p, at(61)), 97);
        assert_eq!(current(R, &p, at(90)), 87);
        // An approval doesn't start the clock again (a long queue costs nothing, but only an
        // upload keeps the standing).
        let a = approved(R, &p, at(90));
        assert_eq!((a.points, a.decayed_periods), (88, 3));
        assert_eq!(current(R, &a, at(120)), 78);
        // An upload does, approved or not.
        let u = uploaded(R, &p, at(90));
        assert_eq!(
            (u.points, u.decayed_periods, u.decay_from),
            (87, 0, Some(at(90)))
        );
        assert_eq!(current(R, &u, at(119)), 87);
        assert_eq!(current(R, &u, at(120)), 77);
        // Decay alone stops at 0.
        assert_eq!(current(R, &k, at(3000)), R.decay_floor);
        assert_eq!(current(R, &karma::Karma::default(), at(3000)), 0);
    }

    #[test]
    fn uploads_keep_the_decay_away_however_long_review_takes() {
        // Upload every 25 days; nothing is approved for 200 days: no decay at all.
        let mut s = k(100, 12, Some(0));
        for d in (25..=200).step_by(25) {
            assert!(decay_events(R, &s, at(d)).is_empty());
            s = uploaded(R, &s, at(d));
        }
        assert_eq!(current(R, &s, at(220)), 100);
    }

    #[test]
    fn the_view_says_what_comes_next() {
        let k = k(100, 10, Some(0));
        let v = view(R, &k, at(5), None);
        assert!(v.instant_approval);
        assert!(!v.paused);
        assert_eq!(v.next_approval_adds, 2);
        assert_eq!(v.next_decay_at, Some(at(30).to_rfc3339()));
        let v = view(R, &k, at(31), None);
        assert!(!v.instant_approval);
        assert_eq!(v.points, 90);
        assert_eq!(v.next_decay_at, Some(at(60).to_rfc3339()));
        assert_eq!(
            view(R, &karma::Karma::default(), at(0), None).next_decay_at,
            None
        );
    }

    #[test]
    fn a_pause_freezes_the_standing_and_resumes_where_it_stood() {
        // 20 days into a period, staff grant instant approval (the flag folds decay in first).
        let s = folded(R, &k(40, 3, Some(0)), at(20));
        let v = view(R, &s, at(400), Some(at(20)));
        assert!(v.paused && v.instant_approval);
        assert_eq!(v.points, 40);
        assert_eq!(v.next_decay_at, None);
        assert!(
            history_of(R, &s, Vec::new(), 50, at(400), Some(at(20)), true)
                .events
                .is_empty()
        );
        // Removed at day 400: the clock moves on by the 380 paused days, so the next decay is 10
        // days later, not at once.
        let r = resumed(&s, at(20), at(400));
        assert_eq!(r.decay_from, Some(at(380)));
        let v = view(R, &r, at(400), None);
        assert_eq!(v.points, 40);
        assert!(!v.instant_approval && !v.paused);
        assert_eq!(v.next_decay_at, Some(at(410).to_rfc3339()));
        assert_eq!(current(R, &r, at(410)), 30);
    }

    #[test]
    fn folding_writes_one_decay_change_per_period_before_the_change() {
        let k = k(25, 4, Some(0));
        let after = penalized(R, &k, R.denied_penalty, at(65));
        let events = change_events(R, &k, &after, at(65), KarmaEventKind::Denied, None, None);
        let got: Vec<_> = events
            .iter()
            .map(|e| (e.at, e.kind, e.delta, e.points_after, e.streak_after))
            .collect();
        assert_eq!(
            got,
            vec![
                (at(30), "decay", -10, 15, 4),
                (at(60), "decay", -10, 5, 4),
                (at(65), "denied", -3, 2, 0),
            ]
        );
        // Already folded periods aren't written again; decay stops at 0.
        assert!(decay_events(R, &after, at(89)).is_empty());
        let low = super::tests::k(7, 0, Some(0));
        let d = decay_events(R, &low, at(1000));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].delta, d[0].points_after), (-7, 0));
        // Below 0 already: time takes nothing (penalties put it there, and only they go lower).
        let under = super::tests::k(-45, 0, Some(0));
        assert!(decay_events(R, &under, at(1000)).is_empty());
        assert_eq!(current(R, &under, at(1000)), -45);
        assert_eq!(view(R, &under, at(1000), None).next_decay_at, None);
        assert_eq!(
            penalized(R, &under, R.removed_penalty, at(1000)).points,
            R.floor
        );
        assert!(decay_events(R, &karma::Karma::default(), at(1000)).is_empty());
    }

    /// Rules unlike the defaults in every number.
    const TUNED: &Rules = &Rules {
        threshold: 50,
        floor: -200,
        decay_floor: 5,
        denied_penalty: 7,
        removed_penalty: 40,
        decay_points: 4,
        decay_days: 7,
        imported_points: 3,
        step1_points: 2,
        step1_up_to: 3,
        step2_points: 5,
        step2_up_to: 5,
        step3_points: 9,
        seasonal_min_points: 10,
    };

    #[test]
    fn tuned_rules_move_the_step_bands() {
        let steps: Vec<_> = (1..=7).map(|s| step(TUNED, s)).collect();
        assert_eq!(steps, vec![2, 2, 2, 5, 5, 9, 9]);
        let mut s = karma::Karma::default();
        for _ in 0..6 {
            s = approved(TUNED, &s, at(0));
        }
        // 3 x 2 + 2 x 5 + 1 x 9
        assert_eq!((s.points, s.streak), (25, 6));
        assert_eq!(view(TUNED, &s, at(0), None).next_approval_adds, 9);
        assert_eq!(imported(TUNED, &s, at(0)).points, 28);
    }

    #[test]
    fn tuned_rules_move_the_threshold_and_the_floor() {
        let s = k(60, 0, None);
        assert!(!view(R, &s, at(0), None).instant_approval);
        let v = view(TUNED, &s, at(0), None);
        assert!(v.instant_approval);
        assert_eq!((v.threshold, v.floor), (50, -200));
        // Penalties go down to the tuned floor.
        let mut p = s;
        for _ in 0..10 {
            p = penalized(TUNED, &p, TUNED.removed_penalty, at(0));
        }
        assert_eq!(p.points, -200);
        assert_eq!(
            penalized(TUNED, &k(60, 4, None), TUNED.denied_penalty, at(0)).points,
            53
        );
        // Stored points below a raised floor read as the floor; the next write stores it.
        let deep = k(-150, 0, None);
        assert_eq!(current(R, &deep, at(0)), -50);
        assert_eq!(current(TUNED, &deep, at(0)), -150);
    }

    #[test]
    fn tuned_rules_move_the_seasonal_minimum() {
        assert!(seasonal_standing(R, &k(0, 0, None), at(0)));
        assert!(!seasonal_standing(R, &k(-1, 0, None), at(0)));
        assert!(!seasonal_standing(TUNED, &k(9, 0, None), at(0)));
        assert!(seasonal_standing(TUNED, &k(10, 0, None), at(0)));
    }

    #[test]
    fn tuned_rules_change_the_decay() {
        let s = k(30, 0, Some(0));
        assert_eq!(current(TUNED, &s, at(6)), 30);
        assert_eq!(current(TUNED, &s, at(7)), 26);
        assert_eq!(current(TUNED, &s, at(21)), 18);
        // Decay alone stops at the tuned decay floor.
        assert_eq!(current(TUNED, &s, at(700)), 5);
        let events = decay_events(TUNED, &s, at(14));
        let got: Vec<_> = events.iter().map(|e| (e.at, e.delta)).collect();
        assert_eq!(got, vec![(at(7), -4), (at(14), -4)]);
        assert_eq!(
            view(TUNED, &s, at(8), None).next_decay_at,
            Some(at(14).to_rfc3339())
        );
        // No points for time: no decay, nothing to show.
        let none = Rules {
            decay_points: 0,
            ..TUNED.clone()
        };
        assert_eq!(current(&none, &s, at(700)), 30);
        assert!(decay_events(&none, &s, at(700)).is_empty());
        assert_eq!(view(&none, &s, at(8), None).next_decay_at, None);
    }

    fn event(
        day: i64,
        delta: i32,
        after: i32,
        name: &str,
        deleted: bool,
        private: bool,
    ) -> karma::Event {
        karma::Event {
            at: at(day),
            kind: "approved".into(),
            delta,
            points_after: after,
            streak_after: 1,
            emote_id: Some(Uuid::nil()),
            emote_name: Some(name.into()),
            emote_deleted: deleted,
            emote_hidden: private,
        }
    }

    #[test]
    fn the_history_puts_unstored_decay_on_top_and_draws_the_series() {
        let k = k(12, 2, Some(10));
        let stored = vec![
            event(10, 2, 12, "catJam", false, false),
            event(5, 1, 10, "gone", true, false),
        ];
        let h = history_of(R, &k, stored, 50, at(45), None, false);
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
        let h = history_of(R, &k, Vec::new(), 1, at(45), None, false);
        assert_eq!(h.events.len(), 1);
        assert_eq!(
            h.series.iter().map(|p| p.points).collect::<Vec<_>>(),
            vec![12, 2, 2]
        );
        // Nothing yet: one point, now.
        let h = history_of(
            R,
            &karma::Karma::default(),
            Vec::new(),
            50,
            at(0),
            None,
            false,
        );
        assert!(h.events.is_empty());
        assert_eq!(h.series.len(), 1);
    }

    #[test]
    fn the_public_history_leaves_private_emotes_unnamed() {
        let k = k(1, 1, Some(0));
        let stored = || vec![event(0, 1, 1, "secret", false, true)];
        let public = history_of(R, &k, stored(), 50, at(1), None, false);
        assert_eq!(public.events[0].emote_name, None);
        assert_eq!(public.events[0].emote_id, None);
        assert_eq!(public.events[0].delta, 1);
        let full = history_of(R, &k, stored(), 50, at(1), None, true);
        assert_eq!(full.events[0].emote_name.as_deref(), Some("secret"));
        assert!(full.events[0].emote_id.is_some());
    }
}
