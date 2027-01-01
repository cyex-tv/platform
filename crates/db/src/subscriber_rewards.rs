//! Subscriber rewards (ADR 0050): bundles of badges and paints given to subscribers with enough
//! subscribed months: the moment it launches (ADR 0114), twice a day (01:00 and 13:00
//! Europe/Berlin), by staff at once, and to a new subscriber when their payment or code is handled.
//!
//! - A month is 30 days of subscribed time in total ([`MONTH_SECONDS`]): the union of the
//!   account's periods, each clipped to now, refunded (revoked) ones left out
//!   ([`subscribed_seconds`]).
//! - A step counts the month the account is in (ADR 0061), [`reward_months`]: subscribing
//!   starts month 1, so the 1 month step comes at once; 30 days in, month 2 starts and the next
//!   run gives the 2 months step. SQL: `account_reward_months`.
//! - Giving is one set-based insert per reward ([`give`]): a record in `subscriber_reward_grants`
//!   where there is none, and an entitlement with source `subscriber` where the account doesn't
//!   own the cosmetic otherwise. Idempotent; an account hears once of a reward, however many of
//!   its cosmetics are new to it ([`granted_note`]).
//! - A refunded or charged-back gift takes back the rewards its time earned
//!   ([`take_back_unearned`]); they come back when the months are earned again. A lapse takes
//!   nothing back.
//! - A reward may end (`ends_at`, ADR 0056): from then on it gives nothing more; what it gave is
//!   kept. A run for a scheduled slot still gives a reward whose end is at or after that slot
//!   ([`is_open`]), so the last run of a window counts.
//! - Whether a held reward cosmetic is locked (no running subscription) is never stored; the
//!   selection reads in `cosmetics` work it out.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use cyex_tv_shared::model::{CosmeticKind, EventType};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::error::{DbError, DbResult, unique_violation};
use crate::ids::new_id;
use crate::{audit, jobs, notifications, outbox};

/// Seconds in one subscribed month.
pub const MONTH_SECONDS: i64 = 30 * 86_400;
/// The highest month step.
pub const MAX_MONTHS: u32 = 1200;
/// Most badges and paints in one reward.
pub const MAX_ITEMS: usize = 20;
/// The worker job that runs a pass.
pub const RUN_JOB: &str = "subscriber_rewards.run";
/// How many accounts one transaction of a run covers (each gets every reward it qualifies for).
pub const BATCH: i64 = 1000;
/// The session advisory lock a run holds ("SubRew" in ASCII).
pub const LOCK_KEY: i64 = 0x5375_6252_6577;
/// A run with no sign of life for this long (queued and never started, or no batch done) is
/// marked failed, so the next can start.
pub const STUCK_AFTER_HOURS: i64 = 2;
/// How long after a launch run that didn't launch its step the next one is queued.
const LAUNCH_RETRY_MINUTES: i32 = 10;

// Pure rules

/// One subscription period, as far as months are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// Ended by a refund: its days don't count.
    pub revoked: bool,
}

/// The union of the periods up to `now`, oldest first: each clipped to `now`, revoked ones left
/// out, overlapping or touching ones merged (a renewal that starts the moment the last period
/// ends, or overlaps it, continues it). The one place the union is worked out, for the months
/// here and for the public sub age (`subscriptionAge`).
pub fn subscribed_spans(
    periods: &[Period],
    now: DateTime<Utc>,
) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    let mut spans: Vec<(DateTime<Utc>, DateTime<Utc>)> = periods
        .iter()
        .filter(|p| !p.revoked && p.starts_at < now && p.ends_at > p.starts_at)
        .map(|p| (p.starts_at, p.ends_at.min(now)))
        .collect();
    spans.sort();
    let mut merged: Vec<(DateTime<Utc>, DateTime<Utc>)> = Vec::with_capacity(spans.len());
    for (start, end) in spans {
        match merged.last_mut() {
            Some((_, e)) if start <= *e => *e = (*e).max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Subscribed time up to `now`, in seconds: the union of the periods (overlaps once), each
/// clipped to `now`, revoked ones left out.
pub fn subscribed_seconds(periods: &[Period], now: DateTime<Utc>) -> i64 {
    subscribed_spans(periods, now)
        .iter()
        .map(|(s, e)| (*e - *s).num_seconds())
        .sum()
}

/// Whether a period that wasn't revoked runs at `now` (started, not ended).
pub fn running_at(periods: &[Period], now: DateTime<Utc>) -> bool {
    periods
        .iter()
        .any(|p| !p.revoked && p.starts_at <= now && p.ends_at > now)
}

/// When the current unbroken run of subscribed time began: the start of the union's last span,
/// while a period runs at `now`; `None` when none does. Any gap between periods ends a run.
pub fn streak_since(periods: &[Period], now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if !running_at(periods, now) {
        return None;
    }
    subscribed_spans(periods, now).last().map(|(s, _)| *s)
}

/// Whole months in `seconds` of subscribed time.
pub fn months_of(seconds: i64) -> u32 {
    u32::try_from(seconds.max(0) / MONTH_SECONDS).unwrap_or(u32::MAX)
}

/// The month an account is in, as the reward steps count it (ADR 0061): with a running period,
/// its finished months + 1 (subscribing starts month 1); without one, the months its time
/// reached, a started one included (so a lapse right at a month's end doesn't count the next
/// one); no time and no period, 0. The same rule as SQL `account_reward_months`.
pub fn reward_months(seconds: i64, running: bool) -> u32 {
    let seconds = seconds.max(0);
    let months = if running {
        seconds / MONTH_SECONDS + 1
    } else {
        (seconds + MONTH_SECONDS - 1) / MONTH_SECONDS
    };
    u32::try_from(months).unwrap_or(u32::MAX)
}

/// Whether an account gets a reward: it is launched, the account has a running subscription,
/// and the month it is in ([`reward_months`]) reaches the step.
pub fn qualifies(launched: bool, running: bool, months: u32, min_months: u32) -> bool {
    launched && running && months >= min_months
}

/// `draft`, `scheduled` or `live`.
pub fn state_of(
    launch_at: Option<DateTime<Utc>>,
    launched_at: Option<DateTime<Utc>>,
) -> &'static str {
    match (launched_at, launch_at) {
        (Some(_), _) => "live",
        (None, Some(_)) => "scheduled",
        (None, None) => "draft",
    }
}

/// [`state_of`] with the reward's end (ADR 0056): `ended` once `ends_at` has passed, whatever
/// it was before.
pub fn state_at(
    launch_at: Option<DateTime<Utc>>,
    launched_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> &'static str {
    if ends_at.is_some_and(|e| e <= now) {
        return "ended";
    }
    state_of(launch_at, launched_at)
}

/// Whether a reward still gives at `at`: launched, and its end (if any) not before `at`. A run
/// passes its slot as `at` (a scheduled run), or now.
pub fn is_open(launched: bool, ends_at: Option<DateTime<Utc>>, at: DateTime<Utc>) -> bool {
    launched && ends_at.is_none_or(|e| e >= at)
}

/// The first instant of the month after `at`'s month in Europe/Berlin: "midnight at the end of
/// the month", the default end of a new step. In UTC.
pub fn berlin_month_end(at: DateTime<Utc>) -> DateTime<Utc> {
    let local = at + Duration::hours(berlin_offset_hours(at));
    let (y, m) = if local.month() == 12 {
        (local.year() + 1, 1)
    } else {
        (local.year(), local.month() + 1)
    };
    let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(NaiveDate::MAX);
    berlin_to_utc(first, 0)
}

fn last_sunday(year: i32, month: u32) -> NaiveDate {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .unwrap_or(NaiveDate::MIN);
    let mut day = next.pred_opt().unwrap_or(NaiveDate::MIN);
    while day.weekday() != Weekday::Sun {
        day = day.pred_opt().unwrap_or(NaiveDate::MIN);
    }
    day
}

/// Whether Berlin is on summer time at `at`: from the last Sunday of March to the last Sunday of
/// October, 01:00 UTC both (the EU rule).
pub fn berlin_is_summer(at: DateTime<Utc>) -> bool {
    let year = at.year();
    let start = Utc.from_utc_datetime(
        &last_sunday(year, 3)
            .and_hms_opt(1, 0, 0)
            .unwrap_or_default(),
    );
    let end = Utc.from_utc_datetime(
        &last_sunday(year, 10)
            .and_hms_opt(1, 0, 0)
            .unwrap_or_default(),
    );
    at >= start && at < end
}

/// Berlin's offset from UTC at `at`, in hours (1 in winter, 2 in summer).
pub fn berlin_offset_hours(at: DateTime<Utc>) -> i64 {
    if berlin_is_summer(at) { 2 } else { 1 }
}

/// The UTC instant of a Berlin wall-clock time. Only for times the clocks never skip or repeat
/// (01:00 and 13:00 are never in the 02:00 to 03:00 change).
fn berlin_to_utc(date: NaiveDate, hour: u32) -> DateTime<Utc> {
    let local = Utc.from_utc_datetime(&date.and_hms_opt(hour, 0, 0).unwrap_or_default());
    let summer = local - Duration::hours(2);
    if berlin_is_summer(summer) {
        summer
    } else {
        local - Duration::hours(1)
    }
}

/// The Berlin hours of the runs (ADR 0102): an hour after midnight and noon, so a step scheduled
/// for the start of a day is given by that day's first run.
const RUN_HOURS: [u32; 2] = [1, 13];

/// A step that ends as planned up to this long before a scheduled run is still given by it: the
/// run an hour after midnight closes the window that ended at midnight.
const CLOSING_HOURS: i32 = 1;

fn slots_around(now: DateTime<Utc>) -> Vec<DateTime<Utc>> {
    let today = now.date_naive();
    let mut out = Vec::with_capacity(8);
    for offset in -1..=2 {
        let day = today + Duration::days(offset);
        for hour in RUN_HOURS {
            out.push(berlin_to_utc(day, hour));
        }
    }
    out.sort();
    out
}

/// The latest 01:00 or 13:00 Europe/Berlin at or before `now`: the run that should have happened.
pub fn due_slot(now: DateTime<Utc>) -> DateTime<Utc> {
    slots_around(now)
        .into_iter()
        .filter(|s| *s <= now)
        .max()
        .unwrap_or(now)
}

/// The next 01:00 or 13:00 Europe/Berlin after `now`.
pub fn next_slot(now: DateTime<Utc>) -> DateTime<Utc> {
    slots_around(now)
        .into_iter()
        .find(|s| *s > now)
        .unwrap_or(now + Duration::hours(12))
}

// Rewards

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct RewardRow {
    pub id: Uuid,
    pub min_months: i32,
    pub note: Option<String>,
    pub launch_at: Option<DateTime<Utc>>,
    pub launched_at: Option<DateTime<Utc>>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// When it stops giving (ADR 0056); null: no end.
    pub ends_at: Option<DateTime<Utc>>,
}

impl RewardRow {
    /// Whether it gives at `at` ([`is_open`]): from its launch time on, also in the seconds before
    /// the worker has marked it launched (ADR 0114).
    pub fn open_at(&self, at: DateTime<Utc>) -> bool {
        let launched = self.launched_at.is_some() || self.launch_at.is_some_and(|l| l <= at);
        is_open(launched, self.ends_at, at)
    }
}

/// Seconds from `now` until the open steps change next (one launches or ends), rounded up; `None`
/// when nothing changes within a day.
pub fn changes_in(rows: &[RewardRow], now: DateTime<Utc>) -> Option<u32> {
    rows.iter()
        .flat_map(|r| {
            // A draft has neither time to wait for.
            let starts = r.launch_at.filter(|_| r.launched_at.is_none());
            let live = r.launched_at.is_some() || r.launch_at.is_some();
            [starts, r.ends_at.filter(|_| live)]
        })
        .flatten()
        .filter(|at| *at > now && *at - now <= Duration::days(1))
        .min()
        .and_then(|at| u32::try_from((at - now).num_milliseconds().div_euclid(1000) + 1).ok())
}

const REWARD: &str =
    "id, min_months, note, launch_at, launched_at, created_by, created_at, updated_at, ends_at";

/// One badge or paint of a reward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub reward_id: Uuid,
    pub kind: CosmeticKind,
    pub cosmetic_id: Uuid,
    /// Kept out of "This month's cosmetics" on the hub; the reward still gives it.
    pub hidden: bool,
}

fn months_error(err: sqlx::Error) -> DbError {
    match unique_violation(&err) {
        Some("subscriber_rewards_months" | "subscriber_rewards_months_open") => {
            DbError::MonthsTaken
        }
        Some(c) if c.starts_with("subscriber_reward_items_") => DbError::CosmeticInReward,
        _ => match err.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound,
            _ => err.into(),
        },
    }
}

/// Every reward, by month step.
pub async fn list(conn: &mut PgConnection) -> DbResult<Vec<RewardRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REWARD} FROM subscriber_rewards ORDER BY min_months, id"
    ))
    .fetch_all(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<RewardRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REWARD} FROM subscriber_rewards WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Every reward's badges and paints (or one reward's), in the order they were added.
pub async fn items(conn: &mut PgConnection, reward: Option<Uuid>) -> DbResult<Vec<Item>> {
    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>, bool)> = sqlx::query_as(
        "SELECT reward_id, badge_id, paint_id, NOT in_hub FROM subscriber_reward_items
          WHERE $1::uuid IS NULL OR reward_id = $1
          ORDER BY added_at, badge_id NULLS LAST, paint_id",
    )
    .bind(reward)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(reward_id, badge, paint, hidden)| match (badge, paint) {
            (Some(id), _) => Some(Item {
                reward_id,
                kind: CosmeticKind::Badge,
                cosmetic_id: id,
                hidden,
            }),
            (None, Some(id)) => Some(Item {
                reward_id,
                kind: CosmeticKind::Paint,
                cosmetic_id: id,
                hidden,
            }),
            _ => None,
        })
        .collect())
}

/// What a reward is to be.
#[derive(Clone, Debug)]
pub struct RewardFields<'a> {
    pub min_months: i32,
    pub note: Option<&'a str>,
    pub launch_at: Option<DateTime<Utc>>,
    /// Launch it now (sets `launched_at` when not launched yet).
    pub launch_now: bool,
    /// When it stops giving; `None`: no end (ADR 0056).
    pub ends_at: Option<DateTime<Utc>>,
}

/// Makes a reward. `MonthsTaken` when the step has one.
pub async fn create(
    conn: &mut PgConnection,
    fields: &RewardFields<'_>,
    created_by: Uuid,
) -> DbResult<RewardRow> {
    sqlx::query_as(&format!(
        "INSERT INTO subscriber_rewards
                (id, min_months, note, launch_at, launched_at, created_by, ends_at)
         VALUES ($1, $2, $3, $4, CASE WHEN $5 THEN now() END, $6, $7)
         RETURNING {REWARD}"
    ))
    .bind(new_id())
    .bind(fields.min_months)
    .bind(fields.note)
    .bind(fields.launch_at)
    .bind(fields.launch_now)
    .bind(created_by)
    .bind(fields.ends_at)
    .fetch_one(conn)
    .await
    .map_err(months_error)
}

/// Changes a reward. A launched one stays launched. `None` when it doesn't exist.
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    fields: &RewardFields<'_>,
) -> DbResult<Option<RewardRow>> {
    sqlx::query_as(&format!(
        "UPDATE subscriber_rewards SET min_months = $2, note = $3,
                launch_at = CASE WHEN launched_at IS NULL THEN $4 ELSE launch_at END,
                launched_at = CASE WHEN launched_at IS NULL AND $5 THEN now() ELSE launched_at END,
                ends_at = $6,
                updated_at = now()
          WHERE id = $1
          RETURNING {REWARD}"
    ))
    .bind(id)
    .bind(fields.min_months)
    .bind(fields.note)
    .bind(fields.launch_at)
    .bind(fields.launch_now)
    .bind(fields.ends_at)
    .fetch_optional(conn)
    .await
    .map_err(months_error)
}

/// Puts exactly these cosmetics in a reward. Taken-out ones stay with whoever got them.
/// `CosmeticInReward` when one is in another reward, `NotFound` for an unknown one.
pub async fn set_items(
    conn: &mut PgConnection,
    reward: Uuid,
    wanted: &[(CosmeticKind, Uuid)],
) -> DbResult<()> {
    let badges: Vec<Uuid> = wanted
        .iter()
        .filter(|(k, _)| *k == CosmeticKind::Badge)
        .map(|(_, id)| *id)
        .collect();
    let paints: Vec<Uuid> = wanted
        .iter()
        .filter(|(k, _)| *k == CosmeticKind::Paint)
        .map(|(_, id)| *id)
        .collect();
    sqlx::query(
        "DELETE FROM subscriber_reward_items
          WHERE reward_id = $1
            AND NOT (coalesce(badge_id = ANY($2), false) OR coalesce(paint_id = ANY($3), false))",
    )
    .bind(reward)
    .bind(&badges)
    .bind(&paints)
    .execute(&mut *conn)
    .await?;
    for (kind, id) in wanted {
        let (badge, paint) = match kind {
            CosmeticKind::Badge => (Some(*id), None),
            CosmeticKind::Paint => (None, Some(*id)),
        };
        // Already in this reward: kept as it is (with its `added_at`).
        let here: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM subscriber_reward_items
                             WHERE reward_id = $1 AND (badge_id = $2 OR paint_id = $3))",
        )
        .bind(reward)
        .bind(badge)
        .bind(paint)
        .fetch_one(&mut *conn)
        .await?;
        if here {
            continue;
        }
        sqlx::query(
            "INSERT INTO subscriber_reward_items (reward_id, badge_id, paint_id) VALUES ($1, $2, $3)",
        )
        .bind(reward)
        .bind(badge)
        .bind(paint)
        .execute(&mut *conn)
        .await
        .map_err(months_error)?;
    }
    Ok(())
}

/// Hides or shows one item of a reward in "This month's cosmetics". False when the reward
/// doesn't hold it.
pub async fn set_item_hidden(
    conn: &mut PgConnection,
    reward: Uuid,
    kind: CosmeticKind,
    cosmetic: Uuid,
    hidden: bool,
) -> DbResult<bool> {
    let (badge, paint) = match kind {
        CosmeticKind::Badge => (Some(cosmetic), None),
        CosmeticKind::Paint => (None, Some(cosmetic)),
    };
    let done = sqlx::query(
        "UPDATE subscriber_reward_items SET in_hub = $4
          WHERE reward_id = $1 AND (badge_id = $2 OR paint_id = $3)",
    )
    .bind(reward)
    .bind(badge)
    .bind(paint)
    .bind(!hidden)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Removes a reward. What it gave stays (the records lose their reward). False when it didn't
/// exist.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query("DELETE FROM subscriber_rewards WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Ends a reward at `at` (now, or the start of the step that replaces it): it gives nothing
/// after that. A reward already ending earlier keeps its end. `None` when it doesn't exist.
pub async fn end_at(
    conn: &mut PgConnection,
    id: Uuid,
    at: DateTime<Utc>,
) -> DbResult<Option<RewardRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE subscriber_rewards
            SET ends_at = CASE WHEN ends_at IS NOT NULL AND ends_at <= $2 THEN ends_at ELSE $2 END,
                updated_at = now()
          WHERE id = $1
          RETURNING {REWARD}"
    ))
    .bind(id)
    .bind(at)
    .fetch_optional(conn)
    .await?)
}

/// Launches a reward now. `None` when it doesn't exist; `Some(false)` when it was live already.
pub async fn launch_now(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<bool>> {
    let before: Option<Option<DateTime<Utc>>> =
        sqlx::query_scalar("SELECT launched_at FROM subscriber_rewards WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    match before {
        None => Ok(None),
        Some(Some(_)) => Ok(Some(false)),
        Some(None) => {
            sqlx::query(
                "UPDATE subscriber_rewards SET launched_at = now(), updated_at = now() WHERE id = $1",
            )
            .bind(id)
            .execute(conn)
            .await?;
            Ok(Some(true))
        }
    }
}

/// Launches the scheduled rewards whose time has come (all, or only `one`). Returns their IDs.
pub async fn launch_due(conn: &mut PgConnection, one: Option<Uuid>) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE subscriber_rewards SET launched_at = now(), updated_at = now()
          WHERE launched_at IS NULL AND launch_at <= now() AND ($1::uuid IS NULL OR id = $1)
          RETURNING id",
    )
    .bind(one)
    .fetch_all(conn)
    .await?)
}

// Who qualifies

/// Live accounts with a running subscription period, with the month they are in
/// ([`reward_months`]; `$1`: one account or all). The SQL every count and every give starts from.
const ELIGIBLE: &str = "SELECT a.id AS account_id, account_reward_months(a.id) AS months
       FROM accounts a
      WHERE a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
        AND ($1::uuid IS NULL OR a.id = $1)
        AND a.id IN (SELECT s.account_id FROM account_subscriptions s
                      WHERE s.revoked_at IS NULL AND s.starts_at <= now() AND s.ends_at > now())";

/// One page of [`ELIGIBLE`] for a run, by account ID after `$1` (none: from the start), at most
/// `$2` accounts. Months are worked out only for the accounts of the page.
const ELIGIBLE_PAGE: &str = "SELECT p.id AS account_id, account_reward_months(p.id) AS months
       FROM (SELECT a.id FROM accounts a
              WHERE a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
                AND ($1::uuid IS NULL OR a.id > $1)
                AND EXISTS (SELECT 1 FROM account_subscriptions s
                             WHERE s.account_id = a.id AND s.revoked_at IS NULL
                               AND s.starts_at <= now() AND s.ends_at > now())
              ORDER BY a.id
              LIMIT $2) p
      ORDER BY p.id";

/// Whether the account has given record for the item `i`.
const NOT_GIVEN: &str = "NOT EXISTS (SELECT 1 FROM subscriber_reward_grants g
                    WHERE g.account_id = e.account_id
                      AND (g.badge_id = i.badge_id OR g.paint_id = i.paint_id))";

/// Accounts with a running subscription now.
pub async fn running_subscribers(conn: &mut PgConnection) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(DISTINCT s.account_id) FROM account_subscriptions s
           JOIN accounts a ON a.id = s.account_id AND a.deleted_at IS NULL
          WHERE s.revoked_at IS NULL AND s.starts_at <= now() AND s.ends_at > now()",
    )
    .fetch_one(conn)
    .await?)
}

/// Per reward: accounts it gave something to.
pub async fn holders(conn: &mut PgConnection) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT reward_id, count(DISTINCT account_id) FROM subscriber_reward_grants
          WHERE reward_id IS NOT NULL GROUP BY reward_id",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Per reward (launched or not): accounts that qualify by months now and miss one of its
/// cosmetics.
pub async fn waiting(conn: &mut PgConnection) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
        "WITH e AS ({ELIGIBLE})
         SELECT r.id, count(DISTINCT e.account_id)
           FROM subscriber_rewards r
           JOIN subscriber_reward_items i ON i.reward_id = r.id
           JOIN e ON e.months >= r.min_months
          WHERE (r.ends_at IS NULL OR r.ends_at > now()) AND {NOT_GIVEN}
          GROUP BY r.id"
    ))
    .bind(None::<Uuid>)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Accounts a launched reward is waiting to give something to.
pub async fn waiting_total(conn: &mut PgConnection) -> DbResult<i64> {
    Ok(sqlx::query_scalar(&format!(
        "WITH e AS ({ELIGIBLE})
         SELECT count(DISTINCT e.account_id)
           FROM subscriber_rewards r
           JOIN subscriber_reward_items i ON i.reward_id = r.id
           JOIN e ON e.months >= r.min_months
          WHERE (r.launched_at IS NOT NULL OR r.launch_at <= now())
            AND (r.ends_at IS NULL OR r.ends_at > now())
            AND {NOT_GIVEN}"
    ))
    .bind(None::<Uuid>)
    .fetch_one(conn)
    .await?)
}

/// What a reward of `min_months` with these cosmetics would give now: (accounts, cosmetics).
pub async fn preview(
    conn: &mut PgConnection,
    min_months: i32,
    wanted: &[(CosmeticKind, Uuid)],
) -> DbResult<(i64, i64)> {
    let badges: Vec<Uuid> = wanted
        .iter()
        .filter(|(k, _)| *k == CosmeticKind::Badge)
        .map(|(_, id)| *id)
        .collect();
    let paints: Vec<Uuid> = wanted
        .iter()
        .filter(|(k, _)| *k == CosmeticKind::Paint)
        .map(|(_, id)| *id)
        .collect();
    Ok(sqlx::query_as(&format!(
        "WITH e AS ({ELIGIBLE}),
              i AS (SELECT b AS badge_id, NULL::uuid AS paint_id FROM unnest($3::uuid[]) b
                    UNION ALL
                    SELECT NULL::uuid, p FROM unnest($4::uuid[]) p)
         SELECT count(DISTINCT e.account_id), count(*)
           FROM e CROSS JOIN i
          WHERE e.months >= $2 AND {NOT_GIVEN}"
    ))
    .bind(None::<Uuid>)
    .bind(min_months)
    .bind(&badges)
    .bind(&paints)
    .fetch_one(conn)
    .await?)
}

/// The month an account is in now, as the reward steps count it ([`reward_months`]).
pub async fn months_of_account(conn: &mut PgConnection, account: Uuid) -> DbResult<u32> {
    let months: i32 = sqlx::query_scalar("SELECT account_reward_months($1)")
        .bind(account)
        .fetch_one(conn)
        .await?;
    Ok(u32::try_from(months).unwrap_or(0))
}

/// The launched steps that haven't ended, ascending, each once.
pub async fn launched_steps(conn: &mut PgConnection) -> DbResult<Vec<u32>> {
    let rows: Vec<i32> = sqlx::query_scalar(
        "SELECT DISTINCT min_months FROM subscriber_rewards
          WHERE (launched_at IS NOT NULL OR launch_at <= now())
            AND (ends_at IS NULL OR ends_at > now())
          ORDER BY min_months",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|m| u32::try_from(m).ok())
        .collect())
}

// Giving

/// One cosmetic a reward gave an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    pub account_id: Uuid,
    pub kind: CosmeticKind,
    pub cosmetic_id: Uuid,
    /// The account's months then.
    pub months: i32,
    /// It made an entitlement (the account didn't own it otherwise): notified.
    pub new: bool,
}

/// One ledger row a run wrote: account, badge, paint, months, newly held.
type GivenRow = (Uuid, Option<Uuid>, Option<Uuid>, i32, bool);

/// Accounts that qualify for rewards, with their months: (account, months).
pub type Eligible = Vec<(Uuid, i32)>;

/// One account's [`Eligible`] row (none without a running period).
pub async fn eligible_account(conn: &mut PgConnection, account: Uuid) -> DbResult<Eligible> {
    Ok(sqlx::query_as(ELIGIBLE)
        .bind(account)
        .fetch_all(conn)
        .await?)
}

/// One page of the accounts that qualify, by account ID after `after`, at most `limit`.
pub async fn eligible_page(
    conn: &mut PgConnection,
    after: Option<Uuid>,
    limit: i64,
) -> DbResult<Eligible> {
    Ok(sqlx::query_as(ELIGIBLE_PAGE)
        .bind(after)
        .bind(limit)
        .fetch_all(conn)
        .await?)
}

/// Gives one launched reward to the accounts of `eligible` whose months reach it, when it is
/// still open at `at` ([`is_open`]). Records first, then the entitlements; an account that got
/// anything new gets one notification for all of it. Safe to run twice and side by side (`ON CONFLICT DO NOTHING`).
pub async fn give(
    conn: &mut PgConnection,
    reward: &RewardRow,
    eligible: &[(Uuid, i32)],
    at: DateTime<Utc>,
) -> DbResult<Vec<Given>> {
    if !reward.open_at(at) || eligible.is_empty() {
        return Ok(Vec::new());
    }
    let (accounts, months): (Vec<Uuid>, Vec<i32>) = eligible.iter().copied().unzip();
    let reason = if reward.min_months == 0 {
        "Subscriber reward".to_owned()
    } else {
        format!("Subscriber reward: {} months", reward.min_months)
    };
    let rows: Vec<GivenRow> = sqlx::query_as(&format!(
        "WITH e AS (SELECT * FROM unnest($1::uuid[], $4::int[]) AS e(account_id, months)),
         want AS (
             SELECT e.account_id, e.months, i.badge_id, i.paint_id
               FROM e JOIN subscriber_reward_items i ON i.reward_id = $2
              WHERE e.months >= $3 AND {NOT_GIVEN}
         ),
         given AS (
             INSERT INTO subscriber_reward_grants (account_id, badge_id, paint_id, reward_id, months)
             SELECT account_id, badge_id, paint_id, $2, months FROM want
             ON CONFLICT DO NOTHING
             RETURNING account_id, badge_id, paint_id, months
         ),
         nb AS (
             INSERT INTO badge_entitlements (account_id, badge_id, source, reason)
             SELECT account_id, badge_id, 'subscriber', $5 FROM given WHERE badge_id IS NOT NULL
             ON CONFLICT DO NOTHING
             RETURNING account_id, badge_id
         ),
         np AS (
             INSERT INTO paint_entitlements (account_id, paint_id, source, reason)
             SELECT account_id, paint_id, 'subscriber', $5 FROM given WHERE paint_id IS NOT NULL
             ON CONFLICT DO NOTHING
             RETURNING account_id, paint_id
         )
         SELECT g.account_id, g.badge_id, g.paint_id, g.months,
                (nb.account_id IS NOT NULL OR np.account_id IS NOT NULL) AS new
           FROM given g
           LEFT JOIN nb ON nb.account_id = g.account_id AND nb.badge_id = g.badge_id
           LEFT JOIN np ON np.account_id = g.account_id AND np.paint_id = g.paint_id"
    ))
    .bind(&accounts)
    .bind(reward.id)
    .bind(reward.min_months)
    .bind(&months)
    .bind(&reason)
    .fetch_all(&mut *conn)
    .await?;
    let given: Vec<Given> = rows
        .into_iter()
        .filter_map(|(account_id, badge, paint, months, new)| {
            let (kind, cosmetic_id) = match (badge, paint) {
                (Some(id), _) => (CosmeticKind::Badge, id),
                (None, Some(id)) => (CosmeticKind::Paint, id),
                _ => return None,
            };
            Some(Given {
                account_id,
                kind,
                cosmetic_id,
                months,
                new,
            })
        })
        .collect();
    tell(conn, reward, &given).await?;
    Ok(given)
}

/// The payload of the one `cosmetic.granted` notification about everything a reward newly gave an
/// account: the first cosmetic by name in the fields every such notification has, and, when there
/// are more, all of them in `items`. `None` when nothing is new.
fn granted_note(months: i32, mut new: Vec<(String, CosmeticKind, Uuid)>) -> Option<Value> {
    new.sort_by(|a, b| (&a.0, a.2).cmp(&(&b.0, b.2)));
    let item = |(name, kind, id): &(String, CosmeticKind, Uuid)| {
        json!({
            "kind": kind.as_str(),
            "cosmetic_id": crate::ids::to_text(*id),
            "name": name,
        })
    };
    let mut note = item(new.first()?);
    note["via"] = json!("subscriber_reward");
    note["months"] = json!(months);
    if new.len() > 1 {
        note["items"] = new.iter().map(item).collect();
    }
    Some(note)
}

/// Notifies each account once of its new entitlements, and announces cosmetics held for the first
/// time on the public topic (clients add them to their catalog).
async fn tell(conn: &mut PgConnection, reward: &RewardRow, given: &[Given]) -> DbResult<()> {
    let mut names: HashMap<(CosmeticKind, Uuid), String> = HashMap::new();
    let mut fresh: HashMap<(CosmeticKind, Uuid), i64> = HashMap::new();
    for g in given.iter().filter(|g| g.new) {
        *fresh.entry((g.kind, g.cosmetic_id)).or_default() += 1;
    }
    for (kind, id) in fresh.keys() {
        let (parent, table, column) = match kind {
            CosmeticKind::Badge => ("badges", "badge_entitlements", "badge_id"),
            CosmeticKind::Paint => ("paints", "paint_entitlements", "paint_id"),
        };
        let (name, held): (String, i64) = sqlx::query_as(&format!(
            "SELECT c.name, (SELECT count(*) FROM {table} e WHERE e.{column} = c.id)
               FROM {parent} c WHERE c.id = $1"
        ))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .unwrap_or_default();
        names.insert((*kind, *id), name);
        if held > 0 && held == fresh[&(*kind, *id)] {
            outbox::publish(
                conn,
                &outbox::NewEvent {
                    event_type: EventType::CosmeticUpdated,
                    topics: vec![outbox::COSMETICS_TOPIC.to_owned()],
                    set_id: None,
                    payload: json!({ "cosmetic_kind": kind.as_str(), "cosmetic_id": crate::ids::to_text(*id) }),
                },
            )
            .await?;
            crate::cosmetics::announce_first(conn, *kind, *id, &names[&(*kind, *id)], None).await?;
        }
    }
    let mut by_account: BTreeMap<Uuid, Vec<(String, CosmeticKind, Uuid)>> = BTreeMap::new();
    for g in given.iter().filter(|g| g.new) {
        let name = names.get(&(g.kind, g.cosmetic_id)).cloned();
        by_account.entry(g.account_id).or_default().push((
            name.unwrap_or_default(),
            g.kind,
            g.cosmetic_id,
        ));
    }
    for (account, new) in by_account {
        if let Some(payload) = granted_note(reward.min_months, new) {
            notifications::create(conn, account, "cosmetic.granted", &payload).await?;
        }
    }
    Ok(())
}

/// Gives one account everything launched it qualifies for, now (a payment or a code just gave
/// it a period). The same give the runs use, narrowed to the account. Call it in the
/// transaction that made the period.
/// How many cosmetics of `rewards` the account has no grant of yet (the next run gives them).
pub async fn missing_grants(
    conn: &mut PgConnection,
    account: Uuid,
    rewards: &[Uuid],
) -> DbResult<u32> {
    if rewards.is_empty() {
        return Ok(0);
    }
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM subscriber_reward_items i
          WHERE i.reward_id = ANY($2)
            AND NOT EXISTS (SELECT 1 FROM subscriber_reward_grants g
                             WHERE g.account_id = $1
                               AND (g.badge_id = i.badge_id OR g.paint_id = i.paint_id))",
    )
    .bind(account)
    .bind(rewards)
    .fetch_one(conn)
    .await?;
    Ok(u32::try_from(n).unwrap_or(0))
}

pub async fn give_account(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Given>> {
    let eligible = eligible_account(conn, account).await?;
    let mut out = Vec::new();
    if eligible.is_empty() {
        return Ok(out);
    }
    let now = Utc::now();
    for reward in list(conn).await? {
        out.extend(give(conn, &reward, &eligible, now).await?);
    }
    Ok(out)
}

// Taking back (ADR 0050, changed 2026/12/04)

/// Whether an account still has earned a reward of `min_months`: its months reach the step,
/// and it has real subscribed time at all (time so far, or a running period). Without either,
/// not even the "every subscriber" step (0) is earned.
pub fn still_earned(min_months: i32, months: i32, seconds: i64, running: bool) -> bool {
    months >= min_months && (seconds > 0 || running)
}

/// One cosmetic [`take_back_unearned`] took back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakenBack {
    pub kind: CosmeticKind,
    pub cosmetic_id: Uuid,
    pub reward_id: Uuid,
    pub min_months: i32,
    /// The account's entitlement was the reward's own (source `subscriber`) and was removed;
    /// `false` when another source (a grant, a purchase, an event, a code) holds it, which stays.
    pub removed: bool,
}

/// After a gifted subscription was refunded or charged back: the subscriber rewards the account
/// no longer earns with the periods it has left ([`still_earned`], months as the runs count
/// them) are taken back, and so is a limited-time one (`ends_at`) given when none of those
/// periods ran. Their record in `subscriber_reward_grants` is deleted, so the runs give
/// the reward again once the account earns the months honestly (a staff revoke keeps the record
/// and the reward never comes back). The entitlement goes only when it is the reward's own
/// (source `subscriber`); a selection of a removed cosmetic is cleared. Rewards whose reward row
/// is gone (no step to compare) are left alone. Call it in the transaction that revoked the
/// period, after the revoke. Idempotent.
pub async fn take_back_unearned(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Vec<TakenBack>> {
    let (months, seconds, running): (i32, i64, bool) = sqlx::query_as(
        "SELECT account_reward_months($1), account_subscribed_seconds($1, now()),
                EXISTS (SELECT 1 FROM account_subscriptions s
                         WHERE s.account_id = $1 AND s.revoked_at IS NULL
                           AND s.starts_at <= now() AND s.ends_at > now())",
    )
    .bind(account)
    .fetch_one(&mut *conn)
    .await?;
    let has_time = seconds > 0 || running;
    // The same rule as `still_earned`, in SQL. A limited-time reward was for being subscribed
    // when it was given, whatever time came before or since.
    let rows: Vec<(Option<Uuid>, Option<Uuid>, Uuid, i32)> = sqlx::query_as(
        "DELETE FROM subscriber_reward_grants g
          USING subscriber_rewards r
          WHERE g.account_id = $1 AND g.reward_id = r.id
            AND (r.min_months > $2 OR NOT $3
                 OR (r.ends_at IS NOT NULL AND NOT EXISTS (
                         SELECT 1 FROM account_subscriptions s
                          WHERE s.account_id = $1 AND s.revoked_at IS NULL
                            AND s.starts_at <= g.given_at AND s.ends_at > g.given_at)))
          RETURNING g.badge_id, g.paint_id, r.id, r.min_months",
    )
    .bind(account)
    .bind(months)
    .bind(has_time)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for (badge, paint, reward_id, min_months) in rows {
        let (kind, cosmetic_id, table, column) = match (badge, paint) {
            (Some(id), _) => (CosmeticKind::Badge, id, "badge_entitlements", "badge_id"),
            (None, Some(id)) => (CosmeticKind::Paint, id, "paint_entitlements", "paint_id"),
            _ => continue,
        };
        let removed = sqlx::query(&format!(
            "DELETE FROM {table}
              WHERE account_id = $1 AND {column} = $2 AND source = 'subscriber'"
        ))
        .bind(account)
        .bind(cosmetic_id)
        .execute(&mut *conn)
        .await?
        .rows_affected()
            > 0;
        if removed {
            crate::cosmetics::clear_selection_if_unowned(conn, kind, account, cosmetic_id).await?;
        }
        out.push(TakenBack {
            kind,
            cosmetic_id,
            reward_id,
            min_months,
            removed,
        });
    }
    Ok(out)
}

// Runs

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct RunRow {
    pub id: Uuid,
    pub trigger: String,
    pub slot: Option<DateTime<Utc>>,
    pub reward_id: Option<Uuid>,
    pub requested_by: Option<Uuid>,
    pub state: String,
    pub launched: i32,
    pub given: i32,
    pub accounts: i32,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    /// Last sign of life: set when it starts and after every batch.
    pub heartbeat_at: Option<DateTime<Utc>>,
}

const RUN: &str = "id, trigger, slot, reward_id, requested_by, state, launched, given, accounts, \
                   error, created_at, started_at, finished_at, heartbeat_at";

/// Records a run and queues its job. `None` when a run is queued or running already (or the
/// slot has its run). Call it in a transaction.
pub async fn request_run(
    conn: &mut PgConnection,
    trigger: &str,
    slot: Option<DateTime<Utc>>,
    reward: Option<Uuid>,
    requested_by: Option<Uuid>,
) -> DbResult<Option<RunRow>> {
    let run: Option<RunRow> = sqlx::query_as(&format!(
        "INSERT INTO subscriber_reward_runs (id, trigger, slot, reward_id, requested_by)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT DO NOTHING
         RETURNING {RUN}"
    ))
    .bind(new_id())
    .bind(trigger)
    .bind(slot)
    .bind(reward)
    .bind(requested_by)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(run) = &run {
        jobs::enqueue(
            conn,
            RUN_JOB,
            &json!({ "run_id": crate::ids::to_text(run.id) }),
            3,
        )
        .await?;
    }
    Ok(run)
}

/// The scheduler's tick: marks stuck runs failed (no sign of life for [`STUCK_AFTER_HOURS`]),
/// then records the run of the latest due slot
/// when it has none (a slot missed while the worker was down is caught up here). Returns the
/// run it queued.
pub async fn tick(conn: &mut PgConnection, now: DateTime<Utc>) -> DbResult<Option<RunRow>> {
    sqlx::query(
        "UPDATE subscriber_reward_runs
            SET state = 'failed', error = coalesce(error, 'stuck'), finished_at = now()
          WHERE state IN ('queued', 'running')
            AND coalesce(heartbeat_at, created_at) < now() - make_interval(hours => $1)",
    )
    .bind(i32::try_from(STUCK_AFTER_HOURS).unwrap_or(2))
    .execute(&mut *conn)
    .await?;
    let slot = due_slot(now);
    let has: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM subscriber_reward_runs WHERE slot = $1)")
            .bind(slot)
            .fetch_one(&mut *conn)
            .await?;
    if has {
        return Ok(None);
    }
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    let run = request_run(&mut tx, "schedule", Some(slot), None, None).await?;
    tx.commit().await?;
    Ok(run)
}

/// Queues the run of a step that has just launched, by its time or by staff ("Launch now"), so its
/// subscribers get it within seconds instead of at the next of the two daily runs (ADR 0114). One
/// step at a time; the others follow at the next look. A step that already had a run of its own
/// around its launch isn't queued again: if that run failed, the next daily one gives it. A
/// scheduled step still not launched is tried again after [`LAUNCH_RETRY_MINUTES`].
pub async fn queue_launched(conn: &mut PgConnection) -> DbResult<Option<RunRow>> {
    let due: Option<Uuid> = sqlx::query_scalar(
        "SELECT r.id FROM subscriber_rewards r
          WHERE (r.ends_at IS NULL OR r.ends_at > now())
            AND ((r.launched_at IS NULL AND r.launch_at <= now())
                 OR r.launched_at > now() - interval '1 hour')
            AND NOT EXISTS (
                SELECT 1 FROM subscriber_reward_runs u
                 WHERE u.reward_id = r.id
                   AND u.created_at > coalesce(r.launched_at, now()) - make_interval(mins => $1))
            AND NOT EXISTS (
                SELECT 1 FROM subscriber_reward_runs u WHERE u.state IN ('queued', 'running'))
          ORDER BY coalesce(r.launched_at, r.launch_at), r.id
          LIMIT 1",
    )
    .bind(LAUNCH_RETRY_MINUTES)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(reward) = due else {
        return Ok(None);
    };
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    let run = request_run(&mut tx, "launch", None, Some(reward), None).await?;
    tx.commit().await?;
    Ok(run)
}

pub async fn get_run(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<RunRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RUN} FROM subscriber_reward_runs WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The run queued or running now, if any.
pub async fn open_run(conn: &mut PgConnection) -> DbResult<Option<RunRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RUN} FROM subscriber_reward_runs WHERE state IN ('queued', 'running')"
    ))
    .fetch_optional(conn)
    .await?)
}

/// The latest runs, newest first.
pub async fn runs(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<RunRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RUN} FROM subscriber_reward_runs ORDER BY created_at DESC, id DESC LIMIT $1"
    ))
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// What a run did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub launched: i32,
    pub given: i32,
    pub accounts: i32,
}

/// Runs a recorded run: launches scheduled rewards whose time has passed (a run of one reward only
/// that one, so another due one keeps its own run), gives every launched reward (or that one) in
/// batches of [`BATCH`], and writes one audit entry with the counts. Holds a session advisory lock throughout;
/// `Ok(None)` when another run holds it (try again later) or the run isn't open.
pub async fn execute(pool: &PgPool, run_id: Uuid, last_try: bool) -> DbResult<Option<Outcome>> {
    // The lock lives on a connection of its own, taken out of the pool: closing it releases the
    // lock whatever happens.
    let mut lock = pool.acquire().await?.detach();
    let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(LOCK_KEY)
        .fetch_one(&mut lock)
        .await?;
    if !got {
        let _ = sqlx::Connection::close(lock).await;
        return Ok(None);
    }
    let result = execute_locked(pool, run_id).await;
    let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(LOCK_KEY)
        .execute(&mut lock)
        .await;
    let _ = sqlx::Connection::close(lock).await;
    if let Err(err) = &result {
        let mut conn = pool.acquire().await?;
        sqlx::query(
            "UPDATE subscriber_reward_runs
                SET error = $2,
                    state = CASE WHEN $3 THEN 'failed' ELSE state END,
                    finished_at = CASE WHEN $3 THEN now() ELSE finished_at END
              WHERE id = $1",
        )
        .bind(run_id)
        .bind(err.to_string())
        .bind(last_try)
        .execute(&mut *conn)
        .await?;
    }
    result
}

/// Marks the run alive. False when it isn't running any more (failed as stuck meanwhile).
async fn beat(conn: &mut PgConnection, run: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE subscriber_reward_runs SET heartbeat_at = now() WHERE id = $1 AND state = 'running'",
    )
    .bind(run)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Ends a run that has nothing to do as failed, with why.
async fn fail_run(conn: &mut PgConnection, run: Uuid, why: &str) -> DbResult<()> {
    sqlx::query(
        "UPDATE subscriber_reward_runs SET state = 'failed', error = $2, finished_at = now()
          WHERE id = $1 AND state = 'running'",
    )
    .bind(run)
    .bind(why)
    .execute(conn)
    .await?;
    Ok(())
}

/// The steps that ended as planned within [`CLOSING_HOURS`] before `slot`. One that staff ended
/// by hand (its last change is no earlier than its end) is not among them: it stops at once.
async fn closing_at(conn: &mut PgConnection, slot: DateTime<Utc>) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM subscriber_rewards
          WHERE ends_at < $1 AND ends_at >= $1 - make_interval(hours => $2)
            AND updated_at < ends_at",
    )
    .bind(slot)
    .bind(CLOSING_HOURS)
    .fetch_all(conn)
    .await?)
}

/// Those of `eligible` who had a running period right before `end`.
async fn subscribed_at(
    conn: &mut PgConnection,
    eligible: &[(Uuid, i32)],
    end: DateTime<Utc>,
) -> DbResult<Eligible> {
    let accounts: Vec<Uuid> = eligible.iter().map(|(id, _)| *id).collect();
    let then: std::collections::HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
        "SELECT DISTINCT account_id FROM account_subscriptions
          WHERE account_id = ANY($1) AND revoked_at IS NULL AND starts_at < $2 AND ends_at >= $2",
    )
    .bind(&accounts)
    .bind(end)
    .fetch_all(conn)
    .await?
    .into_iter()
    .collect();
    Ok(eligible
        .iter()
        .copied()
        .filter(|(id, _)| then.contains(id))
        .collect())
}

async fn execute_locked(pool: &PgPool, run_id: Uuid) -> DbResult<Option<Outcome>> {
    let mut conn = pool.acquire().await?;
    let run: Option<RunRow> = sqlx::query_as(&format!(
        "UPDATE subscriber_reward_runs
            SET state = 'running', started_at = coalesce(started_at, now()), heartbeat_at = now()
          WHERE id = $1 AND state IN ('queued', 'running')
          RETURNING {RUN}"
    ))
    .bind(run_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(run) = run else {
        return Ok(None);
    };
    // One reward's run whose reward was deleted before it started: never a run of everything.
    if matches!(run.trigger.as_str(), "push" | "launch") && run.reward_id.is_none() {
        fail_run(&mut conn, run.id, "the pushed reward was deleted").await?;
        return Ok(None);
    }
    // Read before launching: a launch touches `updated_at`.
    let closing = match run.slot {
        Some(slot) => closing_at(&mut conn, slot).await?,
        None => Vec::new(),
    };
    let launched = launch_due(&mut conn, run.reward_id).await?;
    // A scheduled run gives what was open at its slot, and what ended as planned just before it;
    // any other run what is open now.
    let at = run.slot.map_or_else(Utc::now, |slot| slot.min(Utc::now()));
    let wanted: Vec<Uuid> = list(&mut conn)
        .await?
        .into_iter()
        .filter(|r| r.open_at(at) || closing.contains(&r.id))
        .filter(|r| run.reward_id.is_none() || run.reward_id == Some(r.id))
        .map(|r| r.id)
        .collect();
    let mut outcome = Outcome {
        launched: i32::try_from(launched.len()).unwrap_or(i32::MAX),
        ..Outcome::default()
    };
    // Months are worked out once per account per run: one page of accounts at a time, each
    // given every reward it qualifies for in one short transaction.
    let mut after = None;
    while !wanted.is_empty() {
        let page = eligible_page(&mut conn, after, BATCH).await?;
        let Some(last) = page.last() else {
            break;
        };
        after = Some(last.0);
        let mut tx = sqlx::Connection::begin(&mut *conn).await?;
        if !beat(&mut tx, run.id).await? {
            return Ok(None);
        }
        // The rewards as they are now; a reward deleted meanwhile is skipped, and the key share
        // lock keeps it from going away under this batch.
        let rewards: Vec<RewardRow> = sqlx::query_as(&format!(
            "SELECT {REWARD} FROM subscriber_rewards
              WHERE id = ANY($1) AND launched_at IS NOT NULL
              ORDER BY min_months, id
              FOR KEY SHARE"
        ))
        .bind(&wanted)
        .fetch_all(&mut *tx)
        .await?;
        let mut accounts = std::collections::HashSet::new();
        for reward in &rewards {
            // A step that has just ended goes to whoever was subscribed when it did.
            let ended = reward
                .ends_at
                .filter(|end| *end < at && closing.contains(&reward.id));
            let given = match ended {
                Some(end) => {
                    let then = subscribed_at(&mut tx, &page, end).await?;
                    give(&mut tx, reward, &then, end).await?
                }
                None => give(&mut tx, reward, &page, at).await?,
            };
            for g in given {
                outcome.given += 1;
                accounts.insert(g.account_id);
            }
        }
        tx.commit().await?;
        outcome.accounts += i32::try_from(accounts.len()).unwrap_or(i32::MAX);
        if i64::try_from(page.len()).unwrap_or(i64::MAX) < BATCH {
            break;
        }
    }
    // Emote slots grow with subscribed months (ADR 0057): every run but one reward's raises whoever's
    // time unlocked more since, a running subscription or not.
    let set_slots_raised = if run.reward_id.is_none() {
        crate::set_slots::raise_due(&mut conn, BATCH).await?
    } else {
        0
    };
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    let ended = sqlx::query(
        "UPDATE subscriber_reward_runs
            SET state = 'done', launched = $2, given = $3, accounts = $4, error = NULL,
                finished_at = now(), heartbeat_at = now()
          WHERE id = $1 AND state = 'running'",
    )
    .bind(run.id)
    .bind(outcome.launched)
    .bind(outcome.given)
    .bind(outcome.accounts)
    .execute(&mut *tx)
    .await?;
    if ended.rows_affected() == 0 {
        // Failed as stuck meanwhile: what was given stays given, the run stays failed.
        return Ok(None);
    }
    let after: Value = json!({
        "trigger": run.trigger,
        "reward_id": run.reward_id.map(crate::ids::to_text),
        "launched": outcome.launched,
        "launched_ids": launched.iter().map(|id| crate::ids::to_text(*id)).collect::<Vec<_>>(),
        "given": outcome.given,
        "accounts": outcome.accounts,
        "set_slots_raised": set_slots_raised,
    });
    audit::write(
        &mut tx,
        &audit::NewEntry {
            actor: run.requested_by,
            action: "subscriber_rewards.run",
            target_kind: "subscriber_reward_run",
            target_id: &crate::ids::to_text(run.id),
            before: None,
            after: Some(after),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Some(outcome))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn one_note_names_everything_new_in_the_same_order() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(granted_note(0, Vec::new()), None);
        let one = granted_note(0, vec![("Thaw".into(), CosmeticKind::Paint, a)]).unwrap();
        assert_eq!((&one["name"], &one["months"]), (&json!("Thaw"), &json!(0)));
        assert!(one.get("items").is_none());
        let two = vec![
            ("Thaw".to_owned(), CosmeticKind::Paint, a),
            ("Sleigh".to_owned(), CosmeticKind::Badge, b),
        ];
        let note = granted_note(3, two.clone()).unwrap();
        assert_eq!(
            note,
            granted_note(3, two.into_iter().rev().collect()).unwrap()
        );
        assert_eq!(
            (&note["name"], &note["kind"]),
            (&json!("Sleigh"), &json!("badge"))
        );
        assert_eq!(note["items"][1]["name"], "Thaw");
        assert_eq!(note["items"].as_array().unwrap().len(), 2);
    }

    fn p(start: &str, end: &str) -> Period {
        Period {
            starts_at: at(start),
            ends_at: at(end),
            revoked: false,
        }
    }

    #[test]
    fn months_count_total_time_once_across_gaps_and_overlaps() {
        let now = at("2027-06-01T00:00:00Z");
        // 30 days, a gap, then 30 more: two months, not in a row.
        let gaps = [
            p("2027-01-01T00:00:00Z", "2027-01-31T00:00:00Z"),
            p("2027-03-01T00:00:00Z", "2027-03-31T00:00:00Z"),
        ];
        assert_eq!(months_of(subscribed_seconds(&gaps, now)), 2);
        // Overlapping periods count once: 1 Jan to 15 Feb is 45 days, one month.
        let overlap = [
            p("2027-01-01T00:00:00Z", "2027-01-31T00:00:00Z"),
            p("2027-01-20T00:00:00Z", "2027-02-15T00:00:00Z"),
        ];
        assert_eq!(subscribed_seconds(&overlap, now), 45 * 86_400);
        assert_eq!(months_of(45 * 86_400), 1);
        // A period still running counts up to now only; one to come counts nothing.
        let running = [
            p("2027-05-02T00:00:00Z", "2027-07-01T00:00:00Z"),
            p("2027-07-01T00:00:00Z", "2027-08-01T00:00:00Z"),
        ];
        assert_eq!(subscribed_seconds(&running, now), 30 * 86_400);
        assert_eq!(months_of(30 * 86_400 - 1), 0);
        assert_eq!(subscribed_seconds(&[], now), 0);
    }

    #[test]
    fn a_refunded_period_counts_nothing() {
        let now = at("2027-06-01T00:00:00Z");
        let mut refunded = p("2027-02-01T00:00:00Z", "2027-03-03T00:00:00Z");
        refunded.revoked = true;
        let periods = [p("2027-01-01T00:00:00Z", "2027-01-31T00:00:00Z"), refunded];
        assert_eq!(subscribed_seconds(&periods, now), 30 * 86_400);
    }

    /// Owner, 2026/12/22: a paid month is active 31 days, rewards count 30-day months of the
    /// time actually subscribed, grace and overlaps once.
    #[test]
    fn grace_days_and_trials_count_their_real_time_once() {
        // A 7-day trial, then a paid month (31 days active) right after: 30 days in, one month.
        let periods = [
            p("2027-01-01T00:00:00Z", "2027-01-08T00:00:00Z"),
            p("2027-01-08T00:00:00Z", "2027-02-08T00:00:00Z"),
        ];
        let day30 = at("2027-01-31T00:00:00Z");
        assert_eq!(subscribed_seconds(&periods, day30), 30 * 86_400);
        assert_eq!(months_of(subscribed_seconds(&periods, day30)), 1);
        assert_eq!(
            months_of(subscribed_seconds(&periods, at("2027-01-30T23:59:59Z"))),
            0
        );
        // A renewal on the month's billing end overlaps its grace day: counted once, 61 days.
        let renewed = [
            p("2027-01-01T00:00:00Z", "2027-02-01T00:00:00Z"),
            p("2027-01-31T00:00:00Z", "2027-03-03T00:00:00Z"),
        ];
        assert_eq!(
            subscribed_seconds(&renewed, at("2027-06-01T00:00:00Z")),
            61 * 86_400
        );
        // A lapse after the grace: only the time that was active counts.
        let lapsed = [p("2027-04-01T00:00:00Z", "2027-05-02T00:00:00Z")];
        assert_eq!(
            subscribed_seconds(&lapsed, at("2027-06-01T00:00:00Z")),
            31 * 86_400
        );
        // A refunded month counts nothing, its grace day included.
        let mut refunded = p("2027-01-08T00:00:00Z", "2027-02-08T00:00:00Z");
        refunded.revoked = true;
        let periods = [p("2027-01-01T00:00:00Z", "2027-01-08T00:00:00Z"), refunded];
        assert_eq!(subscribed_seconds(&periods, day30), 7 * 86_400);
    }

    #[test]
    fn a_step_counts_the_month_someone_is_in() {
        // Subscribing starts month 1: the 1 month step comes at once.
        assert_eq!(reward_months(0, true), 1);
        assert_eq!(reward_months(MONTH_SECONDS - 1, true), 1);
        // 30 days in (the first renewal), month 2; 60 days, month 3.
        assert_eq!(reward_months(MONTH_SECONDS, true), 2);
        assert_eq!(reward_months(2 * MONTH_SECONDS + 86_400, true), 3);
        assert!(qualifies(true, true, reward_months(0, true), 1));
        assert!(!qualifies(true, true, reward_months(0, true), 2));
        // Lapsed: the months the time reached, a started one included, never the next one.
        assert_eq!(reward_months(86_400, false), 1);
        assert_eq!(reward_months(MONTH_SECONDS, false), 1);
        assert_eq!(reward_months(MONTH_SECONDS + 1, false), 2);
        // No time and no period: none.
        assert_eq!(reward_months(0, false), 0);
    }

    #[test]
    fn who_qualifies() {
        assert!(qualifies(true, true, 6, 6));
        assert!(qualifies(true, true, 7, 0));
        assert!(!qualifies(true, true, 5, 6));
        assert!(!qualifies(false, true, 12, 6), "not launched");
        assert!(!qualifies(true, false, 12, 6), "no running subscription");
    }

    #[test]
    fn a_reward_stays_earned_only_with_the_months_and_real_time() {
        // The step's months are there.
        assert!(still_earned(3, 3, 3 * MONTH_SECONDS, false));
        assert!(still_earned(0, 0, 86_400, false), "some real time, lapsed");
        assert!(still_earned(0, 0, 0, true), "a period just started");
        // Not enough months left.
        assert!(!still_earned(3, 2, 2 * MONTH_SECONDS, true));
        assert!(!still_earned(1, 0, 86_400, true));
        // No real time at all: not even the "every subscriber" step.
        assert!(!still_earned(0, 0, 0, false));
    }

    #[test]
    fn states_follow_the_two_times() {
        let t = Some(at("2027-01-01T00:00:00Z"));
        assert_eq!(state_of(None, None), "draft");
        assert_eq!(state_of(t, None), "scheduled");
        assert_eq!(state_of(t, t), "live");
        assert_eq!(state_of(None, t), "live");
    }

    #[test]
    fn berlin_summer_time_follows_the_eu_rule() {
        // 2027: summer time from Sunday 28 March to Sunday 31 October, 01:00 UTC.
        assert!(!berlin_is_summer(at("2027-03-28T00:59:59Z")));
        assert!(berlin_is_summer(at("2027-03-28T01:00:00Z")));
        assert!(berlin_is_summer(at("2027-10-31T00:59:59Z")));
        assert!(!berlin_is_summer(at("2027-10-31T01:00:00Z")));
        assert_eq!(berlin_offset_hours(at("2027-01-15T12:00:00Z")), 1);
        assert_eq!(berlin_offset_hours(at("2027-07-15T12:00:00Z")), 2);
        // 2026: 29 March and 25 October.
        assert!(berlin_is_summer(at("2026-03-29T01:00:00Z")));
        assert!(!berlin_is_summer(at("2026-10-25T01:00:00Z")));
    }

    #[test]
    fn runs_are_at_one_and_thirteen_in_berlin() {
        let next = |now: &str, slot: &str| assert_eq!(next_slot(at(now)), at(slot), "{now}");
        let due = |now: &str, slot: &str| assert_eq!(due_slot(at(now)), at(slot), "{now}");
        // Winter: UTC+1.
        next("2026-12-03T09:00:00Z", "2026-12-03T12:00:00Z");
        next("2026-12-03T12:00:00Z", "2026-12-04T00:00:00Z");
        due("2026-12-03T12:00:00Z", "2026-12-03T12:00:00Z");
        due("2026-12-03T11:59:59Z", "2026-12-03T00:00:00Z");
        // Summer: UTC+2.
        next("2027-07-01T09:00:00Z", "2027-07-01T11:00:00Z");
        due("2027-07-01T22:59:00Z", "2027-07-01T11:00:00Z");
        next("2027-07-01T22:59:00Z", "2027-07-01T23:00:00Z");
        // A step for the new year, 00:01 in Berlin: given an hour later, not at 13:00.
        next("2026-12-31T23:01:00Z", "2027-01-01T00:00:00Z");
    }

    #[test]
    fn runs_follow_both_clock_changes() {
        let next = |now: &str, slot: &str| assert_eq!(next_slot(at(now)), at(slot), "{now}");
        // Spring forward, Sunday 28 March 2027: 01:00 is still winter time, 13:00 is summer.
        next("2027-03-27T13:00:00Z", "2027-03-28T00:00:00Z");
        next("2027-03-28T00:00:00Z", "2027-03-28T11:00:00Z");
        next("2027-03-28T11:00:00Z", "2027-03-28T23:00:00Z");
        // Fall back, Sunday 31 October 2027: 01:00 is summer time, 13:00 is winter.
        next("2027-10-30T13:00:00Z", "2027-10-30T23:00:00Z");
        next("2027-10-30T23:00:00Z", "2027-10-31T12:00:00Z");
        next("2027-10-31T12:00:00Z", "2027-11-01T00:00:00Z");
        // Every slot is 01:00 or 13:00 local, never twice and never skipped, all year.
        let mut t = at("2027-01-01T00:00:00Z");
        let end = at("2028-01-01T00:00:00Z");
        let mut count = 0;
        while t < end {
            let next = next_slot(t);
            let local = next + Duration::hours(berlin_offset_hours(next));
            assert!(
                matches!(
                    local.format("%H:%M").to_string().as_str(),
                    "01:00" | "13:00"
                ),
                "{next}"
            );
            assert!(next > t && next - t <= Duration::hours(13), "{t} -> {next}");
            t = next;
            count += 1;
        }
        assert_eq!(count, 2 * 365);
    }

    fn row(launch: Option<&str>, launched: Option<&str>, ends: Option<&str>) -> RewardRow {
        RewardRow {
            id: Uuid::from_u128(1),
            min_months: 0,
            note: None,
            launch_at: launch.map(at),
            launched_at: launched.map(at),
            created_by: None,
            created_at: at("2026-12-01T00:00:00Z"),
            updated_at: at("2026-12-01T00:00:00Z"),
            ends_at: ends.map(at),
        }
    }

    #[test]
    fn a_scheduled_step_is_open_from_its_launch_time_on() {
        let new_year = row(
            Some("2026-12-31T23:01:00Z"),
            None,
            Some("2027-01-31T23:00:00Z"),
        );
        assert!(!new_year.open_at(at("2026-12-31T23:00:59Z")));
        assert!(new_year.open_at(at("2026-12-31T23:01:00Z")));
        assert!(!new_year.open_at(at("2027-01-31T23:00:01Z")), "ended");
        assert!(
            !row(None, None, None).open_at(at("2099-01-01T00:00:00Z")),
            "a draft"
        );
    }

    #[test]
    fn the_next_change_is_the_nearest_launch_or_end_within_a_day() {
        let now = at("2026-12-31T22:59:00Z");
        let old = row(
            None,
            Some("2026-12-01T00:00:00Z"),
            Some("2026-12-31T23:00:00Z"),
        );
        let new = row(
            Some("2026-12-31T23:01:00Z"),
            None,
            Some("2027-01-31T23:00:00Z"),
        );
        let rows = [new.clone(), old];
        assert_eq!(changes_in(&rows, now), Some(61));
        // Never early: once it says so, the step is there.
        let after =
            |from: DateTime<Utc>| from + Duration::seconds(changes_in(&rows, from).unwrap().into());
        let ended = after(now);
        assert!(!rows[1].open_at(ended));
        assert!(rows[0].open_at(after(ended)));
        // Nothing to say about what is far away, past, or a draft (its end included).
        assert_eq!(changes_in(&[new], at("2026-12-29T00:00:00Z")), None);
        assert_eq!(changes_in(&rows, at("2027-01-02T00:00:00Z")), None);
        assert_eq!(
            changes_in(&[row(None, None, Some("2026-12-31T23:00:00Z"))], now),
            None
        );
        assert_eq!(changes_in(&[], now), None);
    }

    #[test]
    fn a_step_ends_at_its_end_and_the_last_slot_still_counts() {
        let end = at("2027-01-31T23:00:00Z");
        assert_eq!(
            state_at(None, Some(end), Some(end), at("2027-01-31T22:59:59Z")),
            "live"
        );
        assert_eq!(state_at(None, Some(end), Some(end), end), "ended");
        assert_eq!(
            state_at(None, None, Some(end), at("2027-02-01T00:00:00Z")),
            "ended"
        );
        assert_eq!(
            state_at(Some(end), None, None, at("2027-02-01T00:00:00Z")),
            "scheduled"
        );
        // A run for the slot at the end still gives; one after it doesn't; no end gives always.
        assert!(is_open(true, Some(end), end));
        assert!(!is_open(true, Some(end), end + Duration::seconds(1)));
        assert!(is_open(true, None, at("2099-01-01T00:00:00Z")));
        assert!(!is_open(false, None, end), "not launched");
    }

    #[test]
    fn the_end_of_the_month_is_midnight_in_berlin() {
        // Winter: 1 February 00:00 Berlin is 31 January 23:00 UTC.
        assert_eq!(
            berlin_month_end(at("2027-01-15T12:00:00Z")),
            at("2027-01-31T23:00:00Z")
        );
        // Summer: 1 August 00:00 Berlin is 31 July 22:00 UTC.
        assert_eq!(
            berlin_month_end(at("2027-07-01T00:00:00Z")),
            at("2027-07-31T22:00:00Z")
        );
        // Late on the last evening in UTC is already the next month in Berlin.
        assert_eq!(
            berlin_month_end(at("2027-01-31T23:30:00Z")),
            at("2027-02-28T23:00:00Z")
        );
        // December runs into the next year; March ends after the clocks went forward.
        assert_eq!(
            berlin_month_end(at("2026-12-06T10:00:00Z")),
            at("2026-12-31T23:00:00Z")
        );
        assert_eq!(
            berlin_month_end(at("2027-03-10T10:00:00Z")),
            at("2027-03-31T22:00:00Z")
        );
        assert_eq!(
            berlin_month_end(at("2027-10-10T10:00:00Z")),
            at("2027-10-31T23:00:00Z")
        );
    }
}
