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
}

const ROW: &str =
    "id, account_id, plan, source, code_id, batch_id, starts_at, ends_at, created_at, revoked_at";

/// Where a period came from.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// `code`, `staff` or `purchase`.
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

/// Whether the account has a running period (roles aside).
pub async fn has_period(conn: &mut PgConnection, account: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar("SELECT account_has_subscription($1)")
        .bind(account)
        .fetch_one(conn)
        .await?)
}

/// The period a paid Polar order buys (ADR 0049): from now, or from the end of the last period
/// that hasn't ended, up to `period_end` (Polar's end of the billing period). A period that
/// would not be longer than a day (Polar's date missing or odd) lasts a month instead. One
/// period per Polar order: `None` when that order granted already.
pub async fn grant_polar_order(
    conn: &mut PgConnection,
    account: Uuid,
    polar_order_id: &str,
    polar_subscription_id: &str,
    period_end: Option<DateTime<Utc>>,
) -> DbResult<Option<SubscriptionRow>> {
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
                (id, account_id, plan, source, starts_at, ends_at, polar_order_id, polar_subscription_id)
         SELECT $1, $2, $3, 'purchase', start.at,
                CASE WHEN $4::timestamptz > start.at + interval '1 day'
                          AND $4::timestamptz < start.at + interval '400 days'
                     THEN $4::timestamptz ELSE start.at + interval '1 month' END,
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
    .fetch_optional(conn)
    .await?)
}

/// Ends the period a Polar order bought, at once (a refund). Returns the account and Polar
/// subscription of a period that was running or to come; `None` when no period of that order
/// exists or it was ended already.
pub async fn end_polar_order(
    conn: &mut PgConnection,
    polar_order_id: &str,
) -> DbResult<Option<(Uuid, Option<String>)>> {
    Ok(sqlx::query_as(
        "UPDATE account_subscriptions SET revoked_at = now()
          WHERE polar_order_id = $1 AND revoked_at IS NULL
          RETURNING account_id, polar_subscription_id",
    )
    .bind(polar_order_id)
    .fetch_optional(conn)
    .await?)
}
