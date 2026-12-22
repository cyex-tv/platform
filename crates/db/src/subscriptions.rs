//! Subscription periods (ADR 0047): days of the subscriber plan an account was given, by a redeem
//! code for now. A grant that lands while a period runs starts when the last one ends, so days
//! add up. Whether an account counts as a subscriber is `account_is_subscriber` in SQL: a
//! running period, or a role with `personal_set_slots` (ADR 0038).

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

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
}

const ROW: &str = "id, account_id, plan, source, code_id, batch_id, starts_at, ends_at, created_at,
    revoked_at, gift_id";

/// Where a period came from.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// `code`, `staff` or `purchase` (a gift's period comes from [`grant_gift`]).
    pub kind: &'static str,
    pub code_id: Option<Uuid>,
    pub batch_id: Option<Uuid>,
}

/// Gives an account `days` of the plan: from now, or from the end of the last period that hasn't
/// ended. The account row is locked so two grants can't both start at the same end.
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
    Ok(sqlx::query_as(&format!(
        "WITH start AS (
             SELECT greatest(now(), coalesce(max(ends_at), now())) AS at
               FROM account_subscriptions
              WHERE account_id = $2 AND revoked_at IS NULL AND ends_at > now()
         )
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
    .fetch_one(conn)
    .await?)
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

/// The period a paid Polar order buys (ADR 0049, 0053): from now, or from the end of the last
/// period that hasn't ended (gifted time included), for the length of Polar's billing period
/// ([`period_length`]), and never ending before Polar's end of the period (unless that is more
/// than [`MAX_PERIOD_DAYS`] away). A renewal queued behind gifted time keeps its full length:
/// a yearly renewal is a year, wherever it starts. One period per Polar order: `None` when that
/// order granted already.
pub async fn grant_polar_order(
    conn: &mut PgConnection,
    account: Uuid,
    polar_order_id: &str,
    polar_subscription_id: &str,
    period_start: Option<DateTime<Utc>>,
    period_end: Option<DateTime<Utc>>,
    plan: Plan,
) -> DbResult<Option<SubscriptionRow>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    let len_secs = period_length(plan, period_start, period_end).num_seconds() as f64;
    Ok(sqlx::query_as(&format!(
        "WITH start AS (
             SELECT greatest(now(), coalesce(max(ends_at), now())) AS at
               FROM account_subscriptions
              WHERE account_id = $2 AND revoked_at IS NULL AND ends_at > now()
         )
         INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, polar_order_id, polar_subscription_id)
         SELECT $1, $2, $3, 'purchase', start.at,
                greatest(
                    CASE WHEN $4::timestamptz < start.at + make_interval(days => $8)
                         THEN $4::timestamptz END,
                    start.at + make_interval(secs => $7)),
                $5, $6
           FROM start
         ON CONFLICT (polar_order_id) DO NOTHING
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(period_end)
    .bind(polar_order_id)
    .bind(polar_subscription_id)
    .bind(len_secs)
    .bind(i32::try_from(MAX_PERIOD_DAYS).unwrap_or(400))
    .fetch_optional(conn)
    .await?)
}

/// A paid plan change (`subscription_update`, ADR 0053): Polar moved the subscription's period
/// end to `period_end` (a switch to the yearly plan charges for the longer period). The
/// account gets the time from the end of that subscription's paid time to `period_end`, as a
/// period of this order queued after everything it has (so gifted time isn't cut). Nothing when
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
    Ok(sqlx::query_as(&format!(
        "WITH paid AS (
             SELECT greatest(now(), coalesce(max(ends_at), now())) AS until
               FROM account_subscriptions
              WHERE account_id = $2 AND polar_subscription_id = $6 AND revoked_at IS NULL
         ), start AS (
             SELECT greatest(now(), coalesce(max(ends_at), now())) AS at
               FROM account_subscriptions
              WHERE account_id = $2 AND revoked_at IS NULL AND ends_at > now()
         )
         INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, polar_order_id, polar_subscription_id)
         SELECT $1, $2, $3, 'purchase', start.at, start.at + ($4::timestamptz - paid.until), $5, $6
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
    .fetch_optional(conn)
    .await?)
}

/// Gives a gift's days (ADR 0053): from now, or from the end of the last period that hasn't
/// ended, so gifted time comes after paid time and the renewal date at Polar doesn't move. One
/// period per gift: `None` when that gift granted already. The account row is locked.
pub async fn grant_gift(
    conn: &mut PgConnection,
    recipient: Uuid,
    gift_id: Uuid,
    days: i32,
) -> DbResult<Option<SubscriptionRow>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(recipient)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(&format!(
        "WITH start AS (
             SELECT greatest(now(), coalesce(max(ends_at), now())) AS at
               FROM account_subscriptions
              WHERE account_id = $2 AND revoked_at IS NULL AND ends_at > now()
         )
         INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, gift_id)
         SELECT $1, $2, $3, 'gift', start.at, start.at + make_interval(days => $5), $4
           FROM start
         ON CONFLICT (gift_id) DO NOTHING
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(recipient)
    .bind(PLAN)
    .bind(gift_id)
    .bind(days)
    .fetch_optional(conn)
    .await?)
}

/// Gives a campaign's free-trial days (ADR 0056): from now, or after the last period that
/// hasn't ended, source `campaign`. The caller makes sure it happens once per claim. The account
/// row is locked.
pub async fn grant_campaign(
    conn: &mut PgConnection,
    account: Uuid,
    campaign_id: Uuid,
    days: i32,
) -> DbResult<SubscriptionRow> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(&format!(
        "WITH start AS (
             SELECT greatest(now(), coalesce(max(ends_at), now())) AS at
               FROM account_subscriptions
              WHERE account_id = $2 AND revoked_at IS NULL AND ends_at > now()
         )
         INSERT INTO account_subscriptions
                (id, account_id, plan, source, starts_at, ends_at, campaign_id)
         SELECT $1, $2, $3, 'campaign', start.at, start.at + make_interval(days => $5), $4
           FROM start
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(PLAN)
    .bind(campaign_id)
    .bind(days)
    .fetch_one(conn)
    .await?)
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
    // What it took away: the part not used yet.
    sqlx::query(
        "WITH gone AS (
             SELECT greatest($3::timestamptz - greatest($2::timestamptz, now()), interval '0') AS d
         )
         UPDATE account_subscriptions s
            SET starts_at = s.starts_at - gone.d, ends_at = s.ends_at - gone.d
           FROM gone
          WHERE s.account_id = $1 AND s.id <> $4 AND s.revoked_at IS NULL
            AND s.starts_at >= $3::timestamptz AND gone.d > interval '0'",
    )
    .bind(account)
    .bind(period.starts_at)
    .bind(period.ends_at)
    .bind(period.id)
    .execute(&mut *conn)
    .await?;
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
}
