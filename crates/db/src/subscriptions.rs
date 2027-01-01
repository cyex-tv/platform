//! Subscription periods (ADR 0047): days of the subscriber plan an account was given, by a redeem
//! code for now. A grant that lands while a period runs starts when the last one ends, so days
//! add up. Whether an account counts as a subscriber is `account_is_subscriber` in SQL: a
//! running period, or a role with `personal_set_slots` (ADR 0038).
//!
//! A paid or gifted month keeps the account subscribed at least [`MONTH_ACTIVE_DAYS`] (31) days
//! from its start (owner, 2026/12/22; ADR 0049, 0053). `ends_at` is that end of access;
//! `billing_ends_at` is where the paid time ends and the next period stacks from ([`stack_start`]).
//! The extra time is grace the next period overlaps, so renewals stay on the provider's cycle and
//! never drift. Every period a renewal follows has at least [`RENEWAL_GRACE_HOURS`] of it (ADR
//! 0104): a provider charges after the paid time has ended, Stripe about an hour later. Time no
//! renewal follows (codes, staff, gifted years, trials that end) has none: no billing end.
//!
//! Every function here that gives or takes time asks for the next charge to follow it
//! ([`charge_dates::ask`], ADR 0117): free time is used up before anything is paid.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::charge_dates;
use crate::error::DbResult;
use crate::ids::new_id;

/// The plan every period is of. There are no tiers.
pub const PLAN: &str = "subscriber";

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct SubscriptionRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub plan: String,
    pub source: String,
    pub code_id: Option<Uuid>,
    pub batch_id: Option<Uuid>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    /// The gift that gave it (source `gift`, ADR 0053).
    pub gift_id: Option<Uuid>,
    /// Where its paid time ends and the next period stacks from, when `ends_at` runs past it as
    /// grace (a month, owner 2026/12/22). `None`: the same as `ends_at`.
    pub billing_ends_at: Option<DateTime<Utc>>,
}

const ROW: &str = "id, account_id, plan, source, code_id, batch_id, starts_at, ends_at, created_at,
    revoked_at, gift_id, billing_ends_at";

/// Where a new period starts: the latest billing end ([`SubscriptionRow::billing_ends_at`], else
/// `ends_at`) of the account's live periods that haven't ended, or now. A grace day is never
/// stacked on. One SQL fragment for every grant, selecting `at`, for the account in parameter
/// `account` (`$2`).
fn stack_start(account: &str) -> String {
    format!(
        "SELECT greatest(now(), coalesce(max(coalesce(billing_ends_at, ends_at)), now())) AS at
           FROM account_subscriptions
          WHERE account_id = {account} AND revoked_at IS NULL AND ends_at > now()"
    )
}

/// The least days a paid or gifted month keeps an account subscribed, from its start (owner,
/// 2026/12/22): the longest calendar month, so a renewal never leaves a gap.
pub const MONTH_ACTIVE_DAYS: i64 = 31;

/// How long access lasts past the end of the paid time when a renewal is due then: until its
/// payment has come in (ADR 0104).
pub const RENEWAL_GRACE_HOURS: i32 = 24;

fn renewal_grace() -> chrono::Duration {
    chrono::Duration::hours(RENEWAL_GRACE_HOURS.into())
}

/// A period's dates: where it starts, where its paid time ends (the next one stacks from there),
/// and where access ends (at or after the billing end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub starts_at: DateTime<Utc>,
    pub billing_ends_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

impl Span {
    /// The billing end to store: `None` when access ends with it (no grace).
    pub fn stored_billing_end(&self) -> Option<DateTime<Utc>> {
        (self.billing_ends_at != self.ends_at).then_some(self.billing_ends_at)
    }
}

/// Access of a month that starts at `start` and is paid up to `billing_end`: at least
/// [`MONTH_ACTIVE_DAYS`] from its start.
fn month_access(start: DateTime<Utc>, billing_end: DateTime<Utc>) -> DateTime<Utc> {
    billing_end.max(start + chrono::Duration::days(MONTH_ACTIVE_DAYS))
}

/// The period a paid Polar order buys, from `start` ([`stack_start`]): Polar's billing period
/// ([`period_length`]), never ending before Polar's end of the period (unless that is more than
/// [`MAX_PERIOD_DAYS`] past `start`). Access lasts [`RENEWAL_GRACE_HOURS`] longer, and a monthly
/// one's at least [`MONTH_ACTIVE_DAYS`].
pub fn paid_span(
    plan: Plan,
    start: DateTime<Utc>,
    polar_start: Option<DateTime<Utc>>,
    polar_end: Option<DateTime<Utc>>,
) -> Span {
    let mut billing = start + period_length(plan, polar_start, polar_end);
    if let Some(end) = polar_end
        && end < start + chrono::Duration::days(MAX_PERIOD_DAYS)
    {
        billing = billing.max(end);
    }
    let renewed_by = billing + renewal_grace();
    let ends_at = match plan {
        Plan::Monthly => month_access(start, renewed_by),
        Plan::Yearly => renewed_by,
    };
    Span {
        starts_at: start,
        billing_ends_at: billing,
        ends_at,
    }
}

/// The period a gift of `days` gives from `start` ([`stack_start`]). A gifted month keeps access
/// at least [`MONTH_ACTIVE_DAYS`] like a paid one; gifts stack on each other's 30 days, so n
/// months back to back run 30 x n + 1 days. A year is unchanged.
pub fn gift_span(start: DateTime<Utc>, days: i32, month: bool) -> Span {
    let billing = start + chrono::Duration::days(i64::from(days));
    Span {
        starts_at: start,
        billing_ends_at: billing,
        ends_at: if month {
            month_access(start, billing)
        } else {
            billing
        },
    }
}

/// Where a period came from.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// `code`, `staff` or `purchase` (a gift's period comes from [`grant_gift`]).
    pub kind: &'static str,
    pub code_id: Option<Uuid>,
    pub batch_id: Option<Uuid>,
}

/// Gives an account `days` of the plan: from now, or from the end of the paid time still to
/// come ([`stack_start`]). Days are days: no grace (a code, staff). The account row is locked
/// so two grants can't both start at the same end.
pub async fn grant(
    conn: &mut PgConnection,
    account: Uuid,
    days: i32,
    source: Source,
) -> DbResult<SubscriptionRow> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    let stack = stack_start("$2");
    let row = sqlx::query_as(&format!(
        "WITH start AS ({stack})
         INSERT INTO account_subscriptions (id, account_id, plan, source, code_id, batch_id, starts_at, ends_at)
         SELECT $1, $2, $3, $4, $5, $6, start.at, start.at + make_interval(days => $7)
           FROM start
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(source.kind)
    .bind(source.code_id)
    .bind(source.batch_id)
    .bind(days)
    .fetch_one(&mut *conn)
    .await?;
    charge_dates::ask(conn, account).await?;
    Ok(row)
}

/// Every period of an account, newest first.
pub async fn of_account(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<SubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM account_subscriptions WHERE account_id = $1
          ORDER BY starts_at DESC, id DESC"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// When the account's periods run out, while one runs or is to come.
pub async fn ends_at(conn: &mut PgConnection, account: Uuid) -> DbResult<Option<DateTime<Utc>>> {
    Ok(sqlx::query_scalar(
        "SELECT max(ends_at) FROM account_subscriptions
          WHERE account_id = $1 AND revoked_at IS NULL AND ends_at > now()",
    )
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// Whether the account counts as a subscriber now: a running period or a subscriber role.
pub async fn is_subscriber(conn: &mut PgConnection, account: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar("SELECT account_is_subscriber($1)")
        .bind(account)
        .fetch_one(conn)
        .await?)
}

/// Subscribed time so far, in seconds: every period that wasn't revoked, overlaps once, up to
/// now (gifted time included).
pub async fn subscribed_seconds(conn: &mut PgConnection, account: Uuid) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT account_subscribed_seconds($1, now())")
            .bind(account)
            .fetch_one(conn)
            .await?,
    )
}

/// One started period of an account, for its public sub age (`subscriptionAge`), with the gift
/// that gave it, if any.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct AgePeriod {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    /// Source `gift`.
    pub gifted: bool,
    /// The gift's own choice; true when the gift row is gone too.
    pub anonymous: bool,
    /// Who bought the gift, only while that account is live: not deleted (or erased, which
    /// clears `buyer_id`) and not blocked, the accounts the public `account` read shows.
    pub gifter_id: Option<Uuid>,
}

/// The account's periods that started by `now` and weren't refunded (revoked), oldest first,
/// in one query on `account_subscriptions_account` (an account has a few dozen periods at most:
/// one per renewal, gift, code or grant). Revoked periods are left out as in
/// `account_subscribed_seconds`: refunded time never counts.
pub async fn age_periods(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<AgePeriod>> {
    Ok(sqlx::query_as(
        "SELECT s.starts_at, s.ends_at, s.source = 'gift' AS gifted,
                coalesce(g.anonymous, true) AS anonymous,
                CASE WHEN g.anonymous = false AND b.deleted_at IS NULL AND b.blocked_at IS NULL
                     THEN b.id END AS gifter_id
           FROM account_subscriptions s
           LEFT JOIN subscription_gifts g ON g.id = s.gift_id
           LEFT JOIN accounts b ON b.id = g.buyer_id
          WHERE s.account_id = $1 AND s.revoked_at IS NULL AND s.starts_at <= now()
          ORDER BY s.starts_at, s.id",
    )
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// Whether the account has a running period (roles aside).
pub async fn has_period(conn: &mut PgConnection, account: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar("SELECT account_has_subscription($1)")
        .bind(account)
        .fetch_one(conn)
        .await?)
}

/// Which renewing plan a Polar order is of (ADR 0053): what a period falls back to when Polar's
/// own dates are missing or odd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Monthly,
    Yearly,
}

impl Plan {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        if raw == "yearly" {
            Self::Yearly
        } else {
            Self::Monthly
        }
    }

    /// Days a period lasts when Polar's dates can't be used.
    pub fn fallback_days(self) -> i64 {
        match self {
            Self::Monthly => 30,
            Self::Yearly => 365,
        }
    }
}

/// The longest period a Polar order may set (a year and some slack); a later end is ignored.
pub const MAX_PERIOD_DAYS: i64 = 400;

/// How long a paid order's period lasts: Polar's billing period (`end - start`) when both are
/// there and it is 1 to [`MAX_PERIOD_DAYS`] days, else the plan's length (30 or 365 days).
pub fn period_length(
    plan: Plan,
    polar_start: Option<DateTime<Utc>>,
    polar_end: Option<DateTime<Utc>>,
) -> chrono::Duration {
    if let (Some(start), Some(end)) = (polar_start, polar_end) {
        let len = end - start;
        if len >= chrono::Duration::days(1) && len <= chrono::Duration::days(MAX_PERIOD_DAYS) {
            return len;
        }
    }
    chrono::Duration::days(plan.fallback_days())
}

/// The period a paid Polar order buys (ADR 0049, 0053; [`paid_span`]): from now, or from the
/// end of the paid time still to come (gifted time included), for the length of Polar's billing
/// period, never ending before Polar's end of the period. A renewal queued behind gifted time
/// keeps its full length: a yearly renewal is a year, wherever it starts. Access lasts a little
/// longer (a month's at least 31 days), while the next renewal stacks on the billing end. One
/// period per Polar order: `None` when that order granted already.
pub async fn grant_polar_order(
    conn: &mut PgConnection,
    account: Uuid,
    polar_order_id: &str,
    polar_subscription_id: &str,
    period_start: Option<DateTime<Utc>>,
    period_end: Option<DateTime<Utc>>,
    plan: Plan,
) -> DbResult<Option<SubscriptionRow>> {
    let start = lock_and_stack_start(conn, account).await?;
    let span = paid_span(plan, start, period_start, period_end);
    let row = sqlx::query_as(&format!(
        "INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, billing_ends_at,
                 polar_order_id, polar_subscription_id)
         VALUES ($1, $2, $3, 'purchase', $4, $5, $6, $7, $8)
         ON CONFLICT (polar_order_id) DO NOTHING
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(span.starts_at)
    .bind(span.ends_at)
    .bind(span.stored_billing_end())
    .bind(polar_order_id)
    .bind(polar_subscription_id)
    .fetch_optional(&mut *conn)
    .await?;
    charge_dates::ask(conn, account).await?;
    Ok(row)
}

/// Locks the account row (so two grants can't both start at the same end) and answers where a
/// new period starts ([`stack_start`]), by the database's clock.
async fn lock_and_stack_start(conn: &mut PgConnection, account: Uuid) -> DbResult<DateTime<Utc>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar(&stack_start("$1"))
        .bind(account)
        .fetch_one(conn)
        .await?)
}

/// A paid plan change (`subscription_update`, ADR 0053): Polar moved the subscription's period
/// end to `period_end` (a switch to the yearly plan charges for the longer period). The
/// account gets the time from the end of that subscription's paid time (its billing end, grace
/// left out) to `period_end`, as a period of this order queued after everything it has (so
/// gifted time isn't cut), with the grace of any time a renewal follows. Nothing when
/// `period_end` isn't later, or is more than [`MAX_PERIOD_DAYS`] away. One period per order.
pub async fn extend_polar_order(
    conn: &mut PgConnection,
    account: Uuid,
    polar_order_id: &str,
    polar_subscription_id: &str,
    period_end: DateTime<Utc>,
) -> DbResult<Option<SubscriptionRow>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    let stack = stack_start("$2");
    let row = sqlx::query_as(&format!(
        "WITH paid AS (
             SELECT greatest(now(), coalesce(max(coalesce(billing_ends_at, ends_at)), now())) AS until
               FROM account_subscriptions
              WHERE account_id = $2 AND polar_subscription_id = $6 AND revoked_at IS NULL
         ), start AS ({stack})
         INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, billing_ends_at, polar_order_id,
                 polar_subscription_id)
         SELECT $1, $2, $3, 'purchase', start.at,
                start.at + ($4::timestamptz - paid.until) + make_interval(hours => $8),
                start.at + ($4::timestamptz - paid.until), $5, $6
           FROM start, paid
          WHERE $4::timestamptz > paid.until
            AND $4::timestamptz <= now() + make_interval(days => $7)
         ON CONFLICT (polar_order_id) DO NOTHING
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(period_end)
    .bind(polar_order_id)
    .bind(polar_subscription_id)
    .bind(i32::try_from(MAX_PERIOD_DAYS).unwrap_or(400))
    .bind(RENEWAL_GRACE_HOURS)
    .fetch_optional(&mut *conn)
    .await?;
    charge_dates::ask(conn, account).await?;
    Ok(row)
}

/// Gives a gift's days (ADR 0053; [`gift_span`]): from now, or from the end of the paid time
/// still to come, so gifted time comes after paid time; the next charge waits for its end (ADR
/// 0117). A gifted `month` keeps access 31 days, like a paid one (owner, 2026/12/22). One period
/// per gift: `None` when that gift granted already. The account row is locked.
pub async fn grant_gift(
    conn: &mut PgConnection,
    recipient: Uuid,
    gift_id: Uuid,
    days: i32,
    month: bool,
) -> DbResult<Option<SubscriptionRow>> {
    let start = lock_and_stack_start(conn, recipient).await?;
    let span = gift_span(start, days, month);
    let row = sqlx::query_as(&format!(
        "INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, billing_ends_at, gift_id)
         VALUES ($1, $2, $3, 'gift', $4, $5, $6, $7)
         ON CONFLICT (gift_id) DO NOTHING
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(recipient)
    .bind(PLAN)
    .bind(span.starts_at)
    .bind(span.ends_at)
    .bind(span.stored_billing_end())
    .bind(gift_id)
    .fetch_optional(&mut *conn)
    .await?;
    charge_dates::ask(conn, recipient).await?;
    Ok(row)
}

/// Gives the days a shop sale sold (ADR 0117): from now, or from the end of the time still to come.
/// Days are days: no grace. `sale` is the one-item order or the cart line. One period per sale:
/// `None` when it granted already. The account row is locked.
pub async fn grant_sale(
    conn: &mut PgConnection,
    account: Uuid,
    sale: Uuid,
    days: i32,
) -> DbResult<Option<SubscriptionRow>> {
    let start = lock_and_stack_start(conn, account).await?;
    let row = sqlx::query_as(&format!(
        "INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, shop_sale_id)
         VALUES ($1, $2, $3, 'purchase', $4, $4 + make_interval(days => $5), $6)
         ON CONFLICT (shop_sale_id) DO NOTHING
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(start)
    .bind(days)
    .bind(sale)
    .fetch_optional(&mut *conn)
    .await?;
    charge_dates::ask(conn, account).await?;
    Ok(row)
}

/// Ends the period a shop sale gave ([`revoke_period`]), if it gave one that wasn't ended yet.
pub async fn end_sale(conn: &mut PgConnection, sale: Uuid) -> DbResult<Option<SubscriptionRow>> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM account_subscriptions WHERE shop_sale_id = $1 AND revoked_at IS NULL",
    )
    .bind(sale)
    .fetch_optional(&mut *conn)
    .await?;
    match id {
        Some(id) => revoke_period(conn, id).await,
        None => Ok(None),
    }
}

/// Where a period given now would start ([`stack_start`]): the end of the paid or given time the
/// account has running, or now. Read only; a grant locks and reads it again.
pub async fn next_start(conn: &mut PgConnection, account: Uuid) -> DbResult<DateTime<Utc>> {
    Ok(sqlx::query_scalar(&stack_start("$1"))
        .bind(account)
        .fetch_one(conn)
        .await?)
}

/// Gives a campaign's free-trial days (ADR 0056): from now, or after the paid time still to
/// come, source `campaign`. A trial keeps its nominal length (one that renews gets its grace from
/// [`cover_renewal`]). With `until` (a Polar
/// trial put after running time, ADR 0085: when Polar's trial ends) the period runs at least to
/// then, so access lasts until the first charge. The caller makes sure it happens once per
/// claim. The account row is locked.
pub async fn grant_campaign(
    conn: &mut PgConnection,
    account: Uuid,
    campaign_id: Uuid,
    days: i32,
    until: Option<DateTime<Utc>>,
) -> DbResult<SubscriptionRow> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    let stack = stack_start("$2");
    let row = sqlx::query_as(&format!(
        "WITH start AS ({stack})
         INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, campaign_id)
         SELECT $1, $2, $3, 'campaign', start.at,
                greatest(start.at + make_interval(days => $5), coalesce($6, start.at)), $4
           FROM start
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(campaign_id)
    .bind(days)
    .bind(until)
    .fetch_one(&mut *conn)
    .await?;
    charge_dates::ask(conn, account).await?;
    Ok(row)
}

/// Keeps access until a renewal due at `renews_at` has been paid: when the account's time runs out
/// about then, its last period gets the grace a paid one has ([`RENEWAL_GRACE_HOURS`]). For time
/// given without a payment (a trial, a subscription that moved) and one resumed. What comes next
/// stacks where it would have, and asking again changes nothing. The account row is locked.
pub async fn cover_renewal(
    conn: &mut PgConnection,
    account: Uuid,
    renews_at: DateTime<Utc>,
) -> DbResult<()> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "WITH last AS (
             SELECT id, coalesce(billing_ends_at, ends_at) AS paid_until
               FROM account_subscriptions
              WHERE account_id = $1 AND revoked_at IS NULL AND ends_at > now()
              ORDER BY paid_until DESC, id DESC LIMIT 1
         )
         UPDATE account_subscriptions s
            SET billing_ends_at = last.paid_until,
                ends_at = last.paid_until + make_interval(hours => $3)
           FROM last
          WHERE s.id = last.id
            AND s.ends_at < last.paid_until + make_interval(hours => $3)
            AND last.paid_until < $2::timestamptz + make_interval(hours => $3)",
    )
    .bind(account)
    .bind(renews_at)
    .bind(RENEWAL_GRACE_HOURS)
    .execute(conn)
    .await?;
    Ok(())
}

/// Lets the account's last period run to `until`, when a free trial put after its time ends up to a
/// day later (whole days are rounded up, ADR 0112), so access lasts until the first payment.
/// Anything further apart is left alone. The caller holds the account row.
pub async fn round_up_to(
    conn: &mut PgConnection,
    account: Uuid,
    until: DateTime<Utc>,
) -> DbResult<()> {
    sqlx::query(
        "WITH last AS (
             SELECT id, coalesce(billing_ends_at, ends_at) AS paid_until
               FROM account_subscriptions
              WHERE account_id = $1 AND revoked_at IS NULL AND ends_at > now()
              ORDER BY paid_until DESC, id DESC LIMIT 1
         )
         UPDATE account_subscriptions s
            SET ends_at = greatest(s.ends_at, $2),
                billing_ends_at = CASE WHEN s.billing_ends_at IS NOT NULL THEN $2 END
           FROM last
          WHERE s.id = last.id AND last.paid_until < $2
            AND last.paid_until > $2 - interval '25 hours'",
    )
    .bind(account)
    .bind(until)
    .execute(conn)
    .await?;
    Ok(())
}

/// Ends the period a campaign gave, if it hasn't ended ([`revoke_period`]).
pub async fn end_campaign(
    conn: &mut PgConnection,
    account: Uuid,
    campaign_id: Uuid,
) -> DbResult<()> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM account_subscriptions
          WHERE account_id = $1 AND campaign_id = $2 AND revoked_at IS NULL AND ends_at > now()",
    )
    .bind(account)
    .bind(campaign_id)
    .fetch_all(&mut *conn)
    .await?;
    for id in ids {
        revoke_period(conn, id).await?;
    }
    Ok(())
}

/// The period a gift gave, if any.
pub async fn of_gift(conn: &mut PgConnection, gift_id: Uuid) -> DbResult<Option<SubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM account_subscriptions WHERE gift_id = $1"
    ))
    .bind(gift_id)
    .fetch_optional(conn)
    .await?)
}

/// The Discord user IDs linked to accounts that are subscribers now (`account_is_subscriber`:
/// paid, gifted, by code or through a subscriber role), blocked accounts and ones waiting to be
/// erased left out.
pub async fn discord_subscribers(conn: &mut PgConnection) -> DbResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT i.platform_user_id FROM identities i
           JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL
                          AND (a.blocked_at IS NULL OR a.blocked_until <= now())
          WHERE i.platform = 'discord' AND account_is_subscriber(i.account_id)",
    )
    .fetch_all(conn)
    .await?)
}

/// Ends a period at once and moves the account's later live periods earlier by the time it
/// took away, so no gap is left (a refunded gift, and since 2026/12/04 a refunded payment
/// through [`end_polar_order`], ADR 0053). A running period gives back what was left of it, one
/// still to come all of it, an ended one nothing. Nothing is extended: the later periods keep
/// their lengths and only start and end earlier. Returns the period as it was;
/// `None` when it doesn't exist or was ended already. The account row is locked.
pub async fn revoke_period(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<SubscriptionRow>> {
    let Some(account) =
        sqlx::query_scalar::<_, Uuid>("SELECT account_id FROM account_subscriptions WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?
    else {
        return Ok(None);
    };
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    let Some(period) = sqlx::query_as::<_, SubscriptionRow>(&format!(
        "UPDATE account_subscriptions SET revoked_at = now()
          WHERE id = $1 AND revoked_at IS NULL
          RETURNING {ROW}"
    ))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    // What it took away: the paid part not used yet. Later periods stacked on its billing end,
    // so that is what they move up by; its grace was never paid time (owner, 2026/12/22).
    let billing_end = period.billing_ends_at.unwrap_or(period.ends_at);
    sqlx::query(
        "WITH gone AS (
             SELECT greatest($3::timestamptz - greatest($2::timestamptz, now()), interval '0') AS d
         )
         UPDATE account_subscriptions s
            SET starts_at = s.starts_at - gone.d, ends_at = s.ends_at - gone.d,
                billing_ends_at = s.billing_ends_at - gone.d
           FROM gone
          WHERE s.account_id = $1 AND s.id <> $4 AND s.revoked_at IS NULL
            AND s.starts_at >= $3::timestamptz AND gone.d > interval '0'",
    )
    .bind(account)
    .bind(period.starts_at)
    .bind(billing_end)
    .bind(period.id)
    .execute(&mut *conn)
    .await?;
    charge_dates::ask(conn, account).await?;
    Ok(Some(period))
}

/// Ends the period a Polar order bought, at once (a refund), through [`revoke_period`]: the
/// account's later periods move up by the time it took away, as for a refunded gift (ADR 0053,
/// changed 2026/12/04). Returns the account and Polar subscription of the period; `None` when no
/// period of that order exists or it was ended already.
pub async fn end_polar_order(
    conn: &mut PgConnection,
    polar_order_id: &str,
) -> DbResult<Option<(Uuid, Option<String>)>> {
    let Some((id, subscription)) = sqlx::query_as::<_, (Uuid, Option<String>)>(
        "SELECT id, polar_subscription_id FROM account_subscriptions
          WHERE polar_order_id = $1 AND revoked_at IS NULL",
    )
    .bind(polar_order_id)
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    Ok(revoke_period(conn, id)
        .await?
        .map(|period| (period.account_id, subscription)))
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn a_period_is_polars_billing_period_or_the_plans_length() {
        let start = Utc::now();
        let days = |plan, s, e| period_length(plan, s, e).num_days();
        // Polar's own period, whatever the plan.
        assert_eq!(
            days(Plan::Monthly, Some(start), Some(start + Duration::days(31))),
            31
        );
        assert_eq!(
            days(Plan::Yearly, Some(start), Some(start + Duration::days(366))),
            366
        );
        // Missing, too short or too long: the plan's length.
        assert_eq!(
            days(Plan::Monthly, None, Some(start + Duration::days(31))),
            30
        );
        assert_eq!(days(Plan::Yearly, None, None), 365);
        assert_eq!(
            days(Plan::Yearly, Some(start), Some(start + Duration::hours(2))),
            365
        );
        assert_eq!(
            days(Plan::Monthly, Some(start), Some(start - Duration::days(30))),
            30
        );
        assert_eq!(
            days(
                Plan::Yearly,
                Some(start),
                Some(start + Duration::days(MAX_PERIOD_DAYS + 1))
            ),
            365
        );
        assert_eq!(Plan::from_db("yearly"), Plan::Yearly);
        assert_eq!(Plan::from_db("anything"), Plan::Monthly);
    }

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    /// A paid month that starts on Polar's own period start.
    fn month(start: &str, end: &str) -> Span {
        paid_span(Plan::Monthly, at(start), Some(at(start)), Some(at(end)))
    }

    #[test]
    fn a_paid_month_outlasts_its_renewal_and_bills_polars_period() {
        // February: 28 days billed, active to 4 March.
        let feb = month("2027-02-01T00:00:00Z", "2027-03-01T00:00:00Z");
        assert_eq!(feb.billing_ends_at, at("2027-03-01T00:00:00Z"));
        assert_eq!(feb.ends_at, at("2027-03-04T00:00:00Z"));
        assert_eq!(feb.stored_billing_end(), Some(at("2027-03-01T00:00:00Z")));
        // April: 30 days billed, a grace day.
        let apr = month("2027-04-01T00:00:00Z", "2027-05-01T00:00:00Z");
        assert_eq!(apr.ends_at, at("2027-05-02T00:00:00Z"));
        // July: 31 days billed, a grace day as well.
        let jul = month("2027-07-01T00:00:00Z", "2027-08-01T00:00:00Z");
        assert_eq!(jul.ends_at, at("2027-08-02T00:00:00Z"));
        assert_eq!(jul.stored_billing_end(), Some(at("2027-08-01T00:00:00Z")));
        // No dates from Polar: 30 days billed, 31 active.
        let bare = paid_span(Plan::Monthly, at("2027-04-01T00:00:00Z"), None, None);
        assert_eq!(bare.billing_ends_at, at("2027-05-01T00:00:00Z"));
        assert_eq!(bare.ends_at, at("2027-05-02T00:00:00Z"));
    }

    #[test]
    fn twelve_monthly_renewals_stay_on_polars_cycle() {
        // Each renewal stacks on the last billing end (what `stack_start` does), as Polar's
        // `order.paid` comes in at its period start.
        let first = at("2027-01-31T00:00:00Z");
        let mut start = first;
        let mut access = first;
        for n in 1..=12u32 {
            let polar_end = first.checked_add_months(chrono::Months::new(n)).unwrap();
            let span = paid_span(Plan::Monthly, start, Some(start), Some(polar_end));
            // No gap: each month starts before the last one's access ends.
            assert!(span.starts_at <= access, "month {n}");
            assert_eq!(span.billing_ends_at, polar_end, "month {n}");
            access = access.max(span.ends_at);
            start = span.billing_ends_at;
        }
        // A year paid, a year billed; access runs at most the last month's grace past it.
        assert_eq!(start, at("2028-01-31T00:00:00Z"));
        assert!(access - start <= Duration::days(3));
        assert!(access > start - Duration::days(1));
    }

    #[test]
    fn an_early_or_late_renewal_leaves_no_gap_and_no_growing_drift() {
        let first = month("2027-04-01T00:00:00Z", "2027-05-01T00:00:00Z");
        // Early: delivered before the month ends, it still starts on the billing end.
        let early = paid_span(
            Plan::Monthly,
            first.billing_ends_at,
            Some(at("2027-05-01T00:00:00Z")),
            Some(at("2027-06-01T00:00:00Z")),
        );
        assert_eq!(early.starts_at, at("2027-05-01T00:00:00Z"));
        assert_eq!(early.billing_ends_at, at("2027-06-01T00:00:00Z"));
        // Late: handled 12 hours into the grace day, it starts then; the grace covered the
        // wait, so access never stopped.
        let late_start = at("2027-05-01T12:00:00Z");
        assert!(late_start < first.ends_at);
        let late = paid_span(
            Plan::Monthly,
            late_start,
            Some(at("2027-05-01T00:00:00Z")),
            Some(at("2027-06-01T00:00:00Z")),
        );
        assert_eq!(late.billing_ends_at, at("2027-06-01T12:00:00Z"));
        assert_eq!(late.ends_at, at("2027-06-02T12:00:00Z"));
        // The next one, on time, stacks there: the 12 hours stay 12 hours, they don't grow.
        let next = paid_span(
            Plan::Monthly,
            late.billing_ends_at,
            Some(at("2027-06-01T00:00:00Z")),
            Some(at("2027-07-01T00:00:00Z")),
        );
        assert_eq!(next.billing_ends_at, at("2027-07-01T12:00:00Z"));
        assert_eq!(next.ends_at, at("2027-07-02T12:00:00Z"));
    }

    #[test]
    fn a_year_bills_a_year_and_outlasts_its_renewal() {
        let start = at("2027-01-01T00:00:00Z");
        let end = at("2028-01-01T00:00:00Z");
        let year = paid_span(Plan::Yearly, start, Some(start), Some(end));
        assert_eq!(year.ends_at, at("2028-01-02T00:00:00Z"));
        assert_eq!(year.stored_billing_end(), Some(end));
        let bare = paid_span(Plan::Yearly, start, None, None);
        assert_eq!(bare.billing_ends_at, end);
    }

    #[test]
    fn renewals_paid_an_hour_late_leave_no_gap_and_gain_no_time() {
        // Stripe finishes a renewal's invoice about an hour after the paid time ended.
        let first = at("2027-01-31T00:00:00Z");
        let late = Duration::hours(1);
        for (plan, months) in [(Plan::Monthly, 1u32), (Plan::Yearly, 12)] {
            let mut last = paid_span(
                plan,
                first,
                Some(first),
                first.checked_add_months(chrono::Months::new(months)),
            );
            for n in 1..24u32 {
                let begins = first
                    .checked_add_months(chrono::Months::new(n * months))
                    .unwrap();
                let ends = first
                    .checked_add_months(chrono::Months::new((n + 1) * months))
                    .unwrap();
                let paid_at = begins + late;
                assert!(paid_at < last.ends_at, "{plan:?} {n}: a gap");
                // As `stack_start`: the billing end, or now when that has passed.
                let start = paid_at.max(last.billing_ends_at);
                last = paid_span(plan, start, Some(begins), Some(ends));
                // The hour stays an hour; the grace is never added up.
                assert_eq!(last.billing_ends_at, ends + late, "{plan:?} {n}");
            }
        }
    }

    #[test]
    fn a_gift_behind_a_paid_month_starts_on_its_billing_end() {
        let paid = month("2027-04-01T00:00:00Z", "2027-05-01T00:00:00Z");
        let gift = gift_span(paid.billing_ends_at, 30, true);
        assert_eq!(gift.starts_at, at("2027-05-01T00:00:00Z"));
        // The paid month's grace day sits inside the gift: no gap, nothing doubled.
        assert!(paid.ends_at <= gift.ends_at);
        assert_eq!(gift.ends_at, at("2027-06-01T00:00:00Z"));
        assert_eq!(gift.billing_ends_at, at("2027-05-31T00:00:00Z"));
        // A second gifted month stacks on the first's 30 days: 30 x 2 + 1 days in all.
        let second = gift_span(gift.billing_ends_at, 30, true);
        assert_eq!(second.ends_at - gift.starts_at, Duration::days(61));
        // A gifted year is a year.
        let year = gift_span(at("2027-01-01T00:00:00Z"), 365, false);
        assert_eq!(year.ends_at, at("2028-01-01T00:00:00Z"));
        assert_eq!(year.stored_billing_end(), None);
    }
}
