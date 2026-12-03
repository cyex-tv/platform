//! Polar's events for the renewing subscription (ADR 0049). A paid subscription order adds one
//! period of the subscriber plan (once per Polar order); `subscription.*` events keep the
//! account's row in step with Polar; a refunded order ends its period at once and revokes the
//! subscription at Polar so it doesn't renew. Anything not tied to a checkout or subscription
//! we stored is another product's (the same Polar organisation may sell other things) and is
//! ignored.

use chrono::{DateTime, Utc};
use cyex_tv_db::polar_subscriptions::{self as db, PolarSubscriptionRow, Seen};
use cyex_tv_db::{ids, subscriptions};
use cyex_tv_shared::error::ApiResult;
use serde_json::{Value, json};
use sqlx::PgConnection;

use crate::catalog::db_error;
use crate::errors::{Audit, record_audit};
use crate::polar::{Polar, PolarError};
use crate::views::time;

/// Polar's subscription ID in an order payload.
pub fn subscription_id(data: &Value) -> Option<&str> {
    data["subscription_id"]
        .as_str()
        .or_else(|| data["subscription"]["id"].as_str())
        .filter(|s| !s.is_empty())
}

/// Whether an order payload is a subscription's.
pub fn is_subscription_order(data: &Value) -> bool {
    subscription_id(data).is_some()
        || data["billing_reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("subscription"))
}

fn at(value: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// Polar statuses are lower-case words; anything else isn't written to the row.
fn status_word(raw: &str) -> Option<&str> {
    (!raw.is_empty() && raw.len() <= 32 && raw.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
        .then_some(raw)
}

/// What a subscription object (an order's `subscription`, or a `subscription.*` event's data)
/// says, over what the row held. `fallback` is the payload around it (an order has the customer).
fn seen(row: &PolarSubscriptionRow, id: &str, sub: &Value, fallback: &Value) -> Seen {
    let status = sub["status"]
        .as_str()
        .and_then(status_word)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if row.status == "pending" {
                "active".to_owned()
            } else {
                row.status.clone()
            }
        });
    Seen {
        polar_subscription_id: id.to_owned(),
        polar_customer_id: sub["customer_id"]
            .as_str()
            .or_else(|| fallback["customer_id"].as_str())
            .or_else(|| fallback["customer"]["id"].as_str())
            .map(str::to_owned),
        status,
        current_period_end: at(&sub["current_period_end"]),
        cancel_at_period_end: sub["cancel_at_period_end"]
            .as_bool()
            .unwrap_or(row.cancel_at_period_end),
    }
}

/// The row a subscription order belongs to, locked: by Polar's subscription ID once we know it,
/// else by the checkout ID stored when the buyer started it. Never by metadata.
async fn row_of(
    conn: &mut PgConnection,
    subscription: &str,
    checkout: Option<&str>,
) -> ApiResult<Option<PolarSubscriptionRow>> {
    if let Some(row) = db::lock_by_subscription(conn, subscription)
        .await
        .map_err(db_error)?
    {
        return Ok(Some(row));
    }
    let Some(checkout) = checkout else {
        return Ok(None);
    };
    Ok(db::lock_by_checkout(conn, checkout)
        .await
        .map_err(db_error)?
        .filter(|r| r.polar_subscription_id.is_none()))
}

/// `order.paid` of a subscription order: the first payment (`subscription_create`) and every
/// renewal (`subscription_cycle`) add one period ending when Polar's billing period does,
/// after a period still running. A replay adds nothing. Proration and one-off orders
/// (`subscription_update`, `purchase`) add nothing.
pub async fn order_paid(conn: &mut PgConnection, data: &Value) -> ApiResult<()> {
    let Some(sub_id) = subscription_id(data) else {
        tracing::debug!("polar subscription order without a subscription; ignored");
        return Ok(());
    };
    if matches!(
        data["billing_reason"].as_str(),
        Some("subscription_update" | "purchase")
    ) {
        tracing::debug!(subscription = %sub_id, "polar order grants no subscription time; ignored");
        return Ok(());
    }
    let Some(order_id) = data["id"].as_str() else {
        return Ok(());
    };
    let Some(row) = row_of(conn, sub_id, data["checkout_id"].as_str()).await? else {
        tracing::debug!(subscription = %sub_id, "polar subscription isn't one of ours; ignored");
        return Ok(());
    };
    let seen = seen(&row, sub_id, &data["subscription"], data);
    db::record(conn, row.id, &seen).await.map_err(db_error)?;
    let Some(period) = subscriptions::grant_polar_order(
        conn,
        row.account_id,
        order_id,
        sub_id,
        seen.current_period_end,
    )
    .await
    .map_err(db_error)?
    else {
        tracing::info!(order = %order_id, "polar subscription order granted before; ignored");
        return Ok(());
    };
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.subscription_paid",
            "account",
            &ids::to_text(row.account_id),
        )
        .change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "reason": data["billing_reason"],
                "starts_at": time(period.starts_at),
                "ends_at": time(period.ends_at),
            })),
        ),
    )
    .await
}

/// `subscription.updated`, `.canceled`, `.uncanceled` and `.revoked`: the row follows Polar. A
/// cancel never touches paid time (periods stay); an unknown subscription is ignored.
pub async fn subscription_event(
    conn: &mut PgConnection,
    event_type: &str,
    data: &Value,
) -> ApiResult<()> {
    let Some(sub_id) = data["id"].as_str() else {
        return Ok(());
    };
    let Some(row) = db::lock_by_subscription(conn, sub_id)
        .await
        .map_err(db_error)?
    else {
        tracing::debug!(subscription = %sub_id, "polar subscription isn't one of ours; ignored");
        return Ok(());
    };
    let mut seen = seen(&row, sub_id, data, data);
    match event_type {
        "subscription.canceled" if data["cancel_at_period_end"].as_bool().is_none() => {
            seen.cancel_at_period_end = true;
        }
        "subscription.uncanceled" if data["cancel_at_period_end"].as_bool().is_none() => {
            seen.cancel_at_period_end = false;
        }
        "subscription.revoked" => "revoked".clone_into(&mut seen.status),
        _ => {}
    }
    db::record(conn, row.id, &seen).await.map_err(db_error)
}

/// `order.refunded` of a subscription order, refunded in full: its period ends now and the
/// subscription is revoked at Polar so it doesn't renew. Time the other orders paid for stays.
/// A partial refund changes nothing. When Polar can't be told (its error is logged and
/// audited for staff), the period is still ended: a refunded buyer doesn't keep the time.
pub async fn order_refunded(
    conn: &mut PgConnection,
    polar: Option<&Polar>,
    data: &Value,
) -> ApiResult<()> {
    if data["status"].as_str() != Some("refunded") {
        return Ok(());
    }
    let Some(order_id) = data["id"].as_str() else {
        return Ok(());
    };
    let Some((account, subscription)) = subscriptions::end_polar_order(conn, order_id)
        .await
        .map_err(db_error)?
    else {
        tracing::debug!(order = %order_id, "polar refund names no subscription period of ours; ignored");
        return Ok(());
    };
    let subscription = subscription.or_else(|| subscription_id(data).map(str::to_owned));
    let mut revoke = json!("not_needed");
    if let Some(sub_id) = subscription.as_deref() {
        if let Some(row) = db::lock_by_subscription(conn, sub_id)
            .await
            .map_err(db_error)?
        {
            let mut seen = seen(&row, sub_id, &Value::Null, &Value::Null);
            "revoked".clone_into(&mut seen.status);
            seen.cancel_at_period_end = false;
            db::record(conn, row.id, &seen).await.map_err(db_error)?;
        }
        revoke = match polar {
            None => json!("polar_not_set_up"),
            Some(polar) => match polar.revoke_subscription(sub_id).await {
                Ok(()) => json!("revoked"),
                // Already ended there.
                Err(PolarError::Api { status: 404, .. }) => json!("already_gone"),
                Err(err) => {
                    tracing::error!(error = %err, subscription = %sub_id, "revoking a refunded polar subscription failed");
                    json!("failed")
                }
            },
        };
    }
    record_audit(
        conn,
        None,
        Audit::new("shop.subscription_ended", "account", &ids::to_text(account)).change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "polar_subscription_id": subscription,
                "via": "polar_refund",
                "revoke": revoke,
            })),
        ),
    )
    .await
}
