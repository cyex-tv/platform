//! Gifted subscriptions (ADR 0053): a month or a year of the subscriber plan one account buys
//! for another through a one-time Polar checkout. The row is made when the checkout is, and
//! holds everything the payment decides: who gets it, whether the buyer stays anonymous, and
//! which product it is. Polar's webhook finds the row by the stored checkout ID; nothing in the
//! webhook's metadata is ever read as one of those.
//!
//! The gifted time itself is a period (`subscriptions::grant_gift`, source `gift`).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::Platform;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct GiftRow {
    pub id: Uuid,
    /// `None` once the buyer's account row is gone (accounts are never deleted today).
    pub buyer_id: Option<Uuid>,
    pub recipient_id: Option<Uuid>,
    /// `month` or `year`.
    pub kind: String,
    /// What it counts as for event gift goals: 1 or 12.
    pub months: i16,
    /// What it gives: 30 or 365.
    pub days: i32,
    pub anonymous: bool,
    pub product_id: String,
    pub checkout_id: String,
    pub checkout_url: Option<String>,
    pub checkout_expires_at: Option<DateTime<Utc>>,
    pub currency: Option<String>,
    /// `pending`, `paid`, `refunded`, `expired`, `mismatch` or `undeliverable`.
    pub status: String,
    pub polar_order_id: Option<String>,
    pub amount_cents: Option<i64>,
    pub paid_at: Option<DateTime<Utc>>,
    pub refund_requested_at: Option<DateTime<Utc>>,
    pub polar_refund_id: Option<String>,
    pub refunded_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Who takes the payment: `polar` or `stripe` (ADR 0104).
    pub provider: String,
}

const ROW: &str = "id, buyer_id, recipient_id, kind, months, days, anonymous, product_id,
    checkout_id, checkout_url, checkout_expires_at, currency, status, polar_order_id,
    amount_cents, paid_at, refund_requested_at, polar_refund_id, refunded_at, created_at,
    updated_at, provider";

pub const PENDING: &str = "pending";
pub const PAID: &str = "paid";
pub const REFUNDED: &str = "refunded";
pub const EXPIRED: &str = "expired";
pub const MISMATCH: &str = "mismatch";
pub const UNDELIVERABLE: &str = "undeliverable";

/// What a gift is: a month (1 counted, 30 days) or a year (12 counted, 365 days).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Month,
    Year,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    pub fn from_db(raw: &str) -> Self {
        if raw == "year" {
            Self::Year
        } else {
            Self::Month
        }
    }

    /// What it counts as for event gift goals (a year counts as 12, though it costs 10).
    pub fn months(self) -> i16 {
        match self {
            Self::Month => 1,
            Self::Year => 12,
        }
    }

    pub fn days(self) -> i32 {
        match self {
            Self::Month => 30,
            Self::Year => 365,
        }
    }
}

/// A checkout is handed out again only while it stays payable at least this long.
pub const REUSE_MARGIN_MINUTES: i32 = 10;
/// Open checkouts one buyer may hold at once.
pub const MAX_OPEN: i64 = 3;

/// A gift whose checkout Polar just made.
#[derive(Clone, Copy, Debug)]
pub struct NewGift<'a> {
    pub id: Uuid,
    pub provider: &'a str,
    pub buyer: Uuid,
    pub recipient: Uuid,
    pub kind: Kind,
    pub anonymous: bool,
    pub product_id: &'a str,
    pub checkout_id: &'a str,
    pub checkout_url: Option<&'a str>,
    pub checkout_expires_at: Option<DateTime<Utc>>,
    pub currency: Option<&'a str>,
}

pub async fn insert(conn: &mut PgConnection, g: NewGift<'_>) -> DbResult<GiftRow> {
    let row = sqlx::query_as(&format!(
        "INSERT INTO subscription_gifts
                (id, buyer_id, recipient_id, kind, months, days, anonymous, product_id,
                 checkout_id, checkout_url, checkout_expires_at, currency, provider)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING {ROW}"
    ))
    .bind(g.id)
    .bind(g.buyer)
    .bind(g.recipient)
    .bind(g.kind.as_str())
    .bind(g.kind.months())
    .bind(g.kind.days())
    .bind(g.anonymous)
    .bind(g.product_id)
    .bind(g.checkout_id)
    .bind(g.checkout_url)
    .bind(g.checkout_expires_at)
    .bind(g.currency)
    .bind(g.provider)
    .fetch_one(&mut *conn)
    .await?;
    crate::polar_subscriptions::close_if_closed(conn, g.buyer, g.provider, g.checkout_id).await?;
    Ok(row)
}

/// Serialises gift checkouts of one buyer until the transaction ends (the checks and the row
/// insert can't interleave with another start). `false` when another start holds it.
pub async fn try_lock_buyer(conn: &mut PgConnection, buyer: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT pg_try_advisory_xact_lock(hashtextextended('subscription_gift:' || $1::text, 0))",
    )
    .bind(buyer)
    .fetch_one(conn)
    .await?)
}

/// [`try_lock_buyer`], waiting for the lock: gift starts of one buyer save one at a time.
pub async fn lock_buyer(conn: &mut PgConnection, buyer: Uuid) -> DbResult<()> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('subscription_gift:' || $1::text, 0))",
    )
    .bind(buyer)
    .execute(conn)
    .await?;
    Ok(())
}

/// The days of `buyer`'s gifts to `recipient` that are still open for payment.
pub async fn pending_days_for(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(sum(days), 0)::bigint FROM subscription_gifts
          WHERE buyer_id = $1 AND recipient_id = $2 AND status = 'pending'
            AND coalesce(checkout_expires_at, created_at + interval '1 day') > now()",
    )
    .bind(buyer)
    .bind(recipient)
    .fetch_one(conn)
    .await?)
}

/// The buyer's pending gift for the same recipient, kind and anonymity whose checkout can
/// still be paid for a while: handed out again instead of a second checkout.
pub async fn reusable(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    kind: Kind,
    anonymous: bool,
    product_id: &str,
) -> DbResult<Option<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts
          WHERE buyer_id = $1 AND recipient_id = $2 AND kind = $3 AND anonymous = $4
            AND product_id = $5 AND status = 'pending' AND checkout_url IS NOT NULL
            AND checkout_expires_at > now() + make_interval(mins => $6)
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(buyer)
    .bind(recipient)
    .bind(kind.as_str())
    .bind(anonymous)
    .bind(product_id)
    .bind(REUSE_MARGIN_MINUTES)
    .fetch_optional(conn)
    .await?)
}

/// The buyer's pending gifts whose checkout may still be paid (one without an expiry counts for
/// a day after it was made).
pub async fn open_count(conn: &mut PgConnection, buyer: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM subscription_gifts
          WHERE buyer_id = $1 AND status = 'pending'
            AND coalesce(checkout_expires_at, created_at + interval '1 day') > now()",
    )
    .bind(buyer)
    .fetch_one(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// By id, locked.
pub async fn lock(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// By the checkout ID stored when the checkout was made, locked.
pub async fn lock_by_checkout(
    conn: &mut PgConnection,
    checkout_id: &str,
) -> DbResult<Option<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts WHERE checkout_id = $1 FOR UPDATE"
    ))
    .bind(checkout_id)
    .fetch_optional(conn)
    .await?)
}

/// By the Polar order that paid it, locked.
pub async fn lock_by_order(
    conn: &mut PgConnection,
    polar_order_id: &str,
) -> DbResult<Option<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts WHERE polar_order_id = $1 FOR UPDATE"
    ))
    .bind(polar_order_id)
    .fetch_optional(conn)
    .await?)
}

/// What Polar's paid order said, for a pending gift.
#[derive(Clone, Copy, Debug)]
pub struct Paid<'a> {
    pub polar_order_id: &'a str,
    pub amount_cents: Option<i64>,
    pub currency: Option<&'a str>,
}

/// Settles a gift no order settled yet (pending, or expired before its payment arrived) with
/// Polar's order: `paid`, or a status for a payment that gave nothing (`mismatch`,
/// `undeliverable`, `refunded`). The order ID is kept either way, so the same order is a replay
/// and staff can refund it. `false` when another order settled it already.
pub async fn settle(
    conn: &mut PgConnection,
    id: Uuid,
    status: &str,
    paid: Paid<'_>,
) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE subscription_gifts
            SET status = $2, polar_order_id = $3, amount_cents = $4,
                currency = coalesce(currency, $5),
                paid_at = now(),
                refunded_at = CASE WHEN $2 = 'refunded' THEN now() END,
                checkout_url = NULL, updated_at = now()
          WHERE id = $1 AND status IN ('pending', 'expired') AND polar_order_id IS NULL",
    )
    .bind(id)
    .bind(status)
    .bind(paid.polar_order_id)
    .bind(paid.amount_cents)
    .bind(paid.currency)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// Polar's `checkout.expired`: a gift not paid yet can't be any more.
pub async fn expire(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE subscription_gifts
            SET status = 'expired', checkout_url = NULL, updated_at = now()
          WHERE id = $1 AND status = 'pending'",
    )
    .bind(id)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// Polar's `order.refunded` in full: the gift is refunded. `false` when it was already.
pub async fn mark_refunded(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE subscription_gifts
            SET status = 'refunded', refunded_at = now(), updated_at = now()
          WHERE id = $1 AND status <> 'refunded'",
    )
    .bind(id)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// A staff refund was asked of Polar (before the call).
pub async fn mark_refund_requested(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE subscription_gifts
            SET refund_requested_at = now(), polar_refund_id = NULL, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Polar refused the refund: it can be asked again. Nothing when it is refunded meanwhile.
pub async fn clear_refund_request(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE subscription_gifts SET refund_requested_at = NULL, updated_at = now()
          WHERE id = $1 AND refunded_at IS NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A refund of the gift failed after all, so staff can try again. One whose days were taken back
/// already is `undeliverable` from now on: paid, with nothing given. `None` when nothing changed: it
/// wasn't being refunded, or by another refund.
pub async fn refund_rejected(
    conn: &mut PgConnection,
    provider: &str,
    polar_order_id: &str,
    refund_id: Option<&str>,
) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE subscription_gifts
            SET status = CASE WHEN status = 'refunded' THEN 'undeliverable' ELSE status END,
                refunded_at = NULL, refund_requested_at = NULL, polar_refund_id = NULL,
                updated_at = now()
          WHERE polar_order_id = $1 AND provider = $2
            AND (refunded_at IS NOT NULL OR refund_requested_at IS NOT NULL)
            AND (polar_refund_id IS NULL OR polar_refund_id = $3)
          RETURNING id",
    )
    .bind(polar_order_id)
    .bind(provider)
    .bind(refund_id)
    .fetch_optional(conn)
    .await?)
}

/// Polar took the refund: its ID, kept with the gift.
/// `None` when we were told meanwhile that the refund failed ([`refund_rejected`]).
pub async fn set_refund_id(
    conn: &mut PgConnection,
    id: Uuid,
    refund_id: &str,
) -> DbResult<Option<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE subscription_gifts
            SET polar_refund_id = $2, refund_requested_at = coalesce(refund_requested_at, now()),
                updated_at = now()
          WHERE id = $1 AND (refund_requested_at IS NOT NULL OR refunded_at IS NOT NULL)
          RETURNING {ROW}"
    ))
    .bind(id)
    .bind(refund_id)
    .fetch_optional(conn)
    .await?)
}

/// Gifts an account bought, newest first.
pub async fn sent(conn: &mut PgConnection, buyer: Uuid, limit: i64) -> DbResult<Vec<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts WHERE buyer_id = $1
          ORDER BY created_at DESC, id DESC LIMIT $2"
    ))
    .bind(buyer)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Gifts an account got (paid, or paid and refunded since), newest first. Only gifts that gave
/// time: a recipient never learns of a pending gift, or of a payment that granted nothing.
pub async fn received(
    conn: &mut PgConnection,
    recipient: Uuid,
    limit: i64,
) -> DbResult<Vec<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts g
          WHERE g.recipient_id = $1 AND g.status IN ('paid', 'refunded')
            AND EXISTS (SELECT 1 FROM account_subscriptions s WHERE s.gift_id = g.id)
          ORDER BY g.paid_at DESC NULLS LAST, g.id DESC LIMIT $2"
    ))
    .bind(recipient)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// A received gift with the period it gave.
#[derive(Clone, Debug, FromRow)]
pub struct ReceivedRow {
    #[sqlx(flatten)]
    pub gift: GiftRow,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// [`received`] with each gift's period, in one query.
pub async fn received_with_periods(
    conn: &mut PgConnection,
    recipient: Uuid,
    limit: i64,
) -> DbResult<Vec<ReceivedRow>> {
    let cols: String = ROW
        .split(',')
        .map(|c| format!("g.{}", c.trim()))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(sqlx::query_as(&format!(
        "SELECT {cols}, s.starts_at, s.ends_at, s.revoked_at
           FROM subscription_gifts g JOIN account_subscriptions s ON s.gift_id = g.id
          WHERE g.recipient_id = $1 AND g.status IN ('paid', 'refunded')
          ORDER BY g.paid_at DESC NULLS LAST, g.id DESC LIMIT $2"
    ))
    .bind(recipient)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Every gift an account bought or got, any status, newest first (staff).
pub async fn of_account(
    conn: &mut PgConnection,
    account: Uuid,
    limit: i64,
) -> DbResult<Vec<GiftRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM subscription_gifts WHERE buyer_id = $1 OR recipient_id = $1
          ORDER BY created_at DESC, id DESC LIMIT $2"
    ))
    .bind(account)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// `subscription.gift_received` notifications an account got in the last 24 hours.
pub async fn received_notices_today(conn: &mut PgConnection, recipient: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM notifications
          WHERE account_id = $1 AND kind = 'subscription.gift_received'
            AND created_at > now() - interval '24 hours'",
    )
    .bind(recipient)
    .fetch_one(conn)
    .await?)
}

/// Who a gift names, as the site shows a person: name, login, platform and picture of the
/// identity the account goes by. Deleted accounts are left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub account_id: Uuid,
    pub display_name: String,
    pub login: String,
    pub platform: Platform,
    pub avatar: Option<String>,
}

pub async fn parties(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<HashMap<Uuid, Party>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT ON (i.account_id) i.account_id, i.display_name, i.login,
                i.platform::text, i.avatar
           FROM identities i
           JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL
          WHERE i.account_id = ANY($1)
          ORDER BY i.account_id, i.platform IS NOT DISTINCT FROM a.display_platform DESC,
                   i.platform DESC",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(account_id, display_name, login, platform, avatar)| {
            let platform = platform.parse().ok()?;
            Some((
                account_id,
                Party {
                    account_id,
                    display_name,
                    login,
                    platform,
                    avatar,
                },
            ))
        })
        .collect())
}
