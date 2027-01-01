//! The Polar webhook (ADR 0049): the same fulfilment and refund rules for every provider, fed from
//! Polar's signed events. Standard Webhooks signature; each event is handled once by its
//! `webhook-id` (stored as `polar:<id>` in `payment_events`). [`dispatch`] and
//! everything under it also takes Stripe's events, which `shop::stripe` puts in Polar's words
//! (ADR 0104).

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_db::shop::{self as db, OrderRow};
use cyex_tv_db::subscription_gifts::Kind;
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_db::{ids, polar_subscriptions, subscription_gifts};
use cyex_tv_shared::error::{ApiError, ApiResult};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::polar_gift;
use super::polar_sub::{self, Products};
use super::{
    Adjustment, Paid, apply_adjustment, order_json, paid_unfulfilled, refund_sold_out, settle,
    time_in,
};
use crate::catalog::db_error;
use crate::errors::{self, Audit, bad, record_audit, sqlx_error};
use crate::merchant::Merchant;
use crate::polar::{Event, SignatureError, WebhookHeaders, verify_signature};
use crate::state::AppState;

/// What the webhook answers: handled or ignored events are 200, so Polar stops retrying;
/// signature problems are 401, and errors on our side 500 (Polar retries those).
pub async fn webhook(state: &AppState, headers: WebhookHeaders<'_>, body: &[u8]) -> ApiResult<()> {
    let Some(secret) = state
        .polar
        .as_ref()
        .and_then(|p| p.cfg.webhook_secret.clone())
    else {
        return Err(ApiError::unavailable("Polar isn't configured."));
    };
    verify_signature(&secret, headers, body, Utc::now().timestamp()).map_err(|err| {
        tracing::warn!(?err, "polar webhook refused");
        let (code, message) = match err {
            SignatureError::Stale => ("stale_signature", "Webhook signature is too old."),
            SignatureError::Malformed | SignatureError::Mismatch => {
                ("bad_signature", "Invalid webhook signature.")
            }
        };
        ApiError::new(StatusCode::UNAUTHORIZED, code, message)
    })?;
    let event: Event = serde_json::from_slice(body)
        .map_err(|_| bad("bad_payload", "Invalid Polar webhook payload."))?;
    let id = headers.id.unwrap_or_default();
    if id.is_empty() || id.len() > 100 {
        return Err(bad("bad_payload", "Invalid Polar webhook payload."));
    }
    dispatch(state, "polar", id, &event.event_type, &event.data).await
}

/// Handles one event of `provider`, once by its `id`, in one transaction.
pub(super) async fn dispatch(
    state: &AppState,
    provider: &'static str,
    id: &str,
    event_type: &str,
    data: &Value,
) -> ApiResult<()> {
    // The renewing plans' products (their orders have to be for one of them) and the gifts'
    // (an order of one that names no gift of ours is told to staff). Read from the settings even
    // when only the webhook secret is set.
    let polar = state.polar.clone().map(Merchant::Polar);
    let stripe = state.stripe.clone().map(Merchant::Stripe);
    let merchant = if provider == "stripe" { stripe } else { polar };
    let plan = |plan| merchant.as_ref().and_then(|m| m.plan_product(plan));
    let products = Products {
        provider,
        monthly: plan(Plan::Monthly),
        yearly: plan(Plan::Yearly),
    };
    let gift_products: Vec<&str> = [Kind::Month, Kind::Year]
        .into_iter()
        .filter_map(|kind| merchant.as_ref().and_then(|m| m.gift_product(kind)))
        .collect();
    let mut conn = errors::conn(state).await?;
    // Subscriptions to revoke at the provider, and a payment to refund: only after the commit,
    // never while rows are locked.
    let mut after = Vec::new();
    let mut sold_out = None;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !db::record_event(&mut tx, &format!("{provider}:{id}"), event_type)
        .await
        .map_err(db_error)?
    {
        tracing::info!(event = id, provider, "payment event seen before; ignored");
        return Ok(());
    }
    match event_type {
        "order.paid" => {
            sold_out = fulfil(state, &mut tx, data, products, &gift_products, &mut after).await?
        }
        "checkout.expired" => expired(&mut tx, data, provider).await?,
        "order.refunded" => {
            order_refunded(&mut tx, data, products, &gift_products, &mut after).await?
        }
        // `created` and `active` are only needed for a redeem code's free trial (ADR 0055).
        "subscription.created"
        | "subscription.active"
        | "subscription.updated"
        | "subscription.canceled"
        | "subscription.uncanceled"
        | "subscription.revoked" => {
            polar_sub::subscription_event(state, &mut tx, event_type, data, products, &mut after)
                .await?
        }
        "refund.created" | "refund.updated" => refund(&mut tx, data, provider).await?,
        "dispute.created" | "dispute.updated" => {
            dispute(&mut tx, data, products, &gift_products, &mut after).await?
        }
        other => tracing::debug!(event_type = other, "payment event not used"),
    }
    let after = polar_sub::queue_revokes(&mut tx, after).await?;
    tx.commit().await.map_err(sqlx_error)?;
    drop(conn);
    polar_sub::revoke_after_commit(state, after).await;
    refund_sold_out(state, sold_out).await;
    Ok(())
}

fn webhook_of(provider: &str) -> &'static str {
    if provider == "stripe" {
        "stripe_webhook"
    } else {
        "polar_webhook"
    }
}

fn refund_label(provider: &str) -> &'static str {
    if provider == "stripe" {
        "Stripe refund"
    } else {
        "Polar refund"
    }
}

/// What an audit row about a payment itself is about.
fn payment_kind(provider: &str) -> &'static str {
    if provider == "stripe" {
        "stripe_payment"
    } else {
        "polar_order"
    }
}

/// The order a checkout belongs to, locked. Found only by the checkout ID stored when the
/// checkout was made, never by our order ID in `metadata` alone; that, when present, has to
/// agree.
async fn order_of(
    conn: &mut PgConnection,
    checkout: &str,
    tagged: Option<&str>,
    provider: &str,
) -> ApiResult<Option<OrderRow>> {
    let Some(order) = db::lock_order_by_transaction(conn, checkout)
        .await
        .map_err(db_error)?
    else {
        // The Polar organisation may sell other things too: not ours, nothing to do.
        tracing::debug!(%checkout, order = tagged, "polar checkout isn't one of ours; ignored");
        return Ok(None);
    };
    if order.provider != provider {
        tracing::debug!(%checkout, "checkout names another provider's order; ignored");
        return Ok(None);
    }
    if tagged.is_some_and(|t| ids::from_text(t) != Some(order.id)) {
        tracing::debug!(%checkout, "polar checkout names another order; ignored");
        return Ok(None);
    }
    Ok(Some(order))
}

/// Whether a paid order is what the checkout made: the order's Polar product, in the order's
/// currency, and not less than the order's price (tax comes on top; discounts
/// aren't allowed at checkout).
pub fn matches_order(order: &OrderRow, data: &Value) -> Result<(), &'static str> {
    // A Stripe checkout is priced by us and sells nothing of the catalogue (ADR 0104).
    if order.provider == "polar" {
        let expected = order
            .polar_product_id
            .as_deref()
            .ok_or("order has no product")?;
        let product = data["product_id"]
            .as_str()
            .or_else(|| data["product"]["id"].as_str());
        if product != Some(expected) {
            return Err("another product");
        }
    }
    // The order's own currency: the price is in it, so a checkout Polar priced in another
    // currency (a misconfigured product) can't pass by its number alone.
    let currency = order.currency.to_ascii_uppercase();
    if data["currency"]
        .as_str()
        .map(str::to_ascii_uppercase)
        .as_deref()
        != Some(&currency)
    {
        return Err("another currency");
    }
    match data["total_amount"].as_i64() {
        Some(total) if total >= i64::from(order.amount_cents) => Ok(()),
        Some(_) => Err("less than the price"),
        None => Err("no amount"),
    }
}

/// `order.paid`: A gift's checkout (found by the
/// checkout ID stored with the gift, ADR 0053) gives the gift; a subscription's order adds time
/// to the subscriber plan; anything else is a shop order's.
async fn fulfil(
    state: &AppState,
    conn: &mut PgConnection,
    data: &Value,
    products: Products<'_>,
    gift_products: &[&str],
    after: &mut Vec<polar_sub::Revoke>,
) -> ApiResult<Option<Uuid>> {
    // Checkout IDs are Polar's and unique: a gift's checkout is never a subscription's or an
    // order's. Looked up first so a gift checkout paid in an unexpected shape still lands on its
    // gift (which then refuses it as a mismatch) instead of going unnoticed.
    if let Some(checkout) = data["checkout_id"].as_str()
        && let Some(gift) = polar_gift::lock_by_checkout(conn, checkout).await?
    {
        polar_gift::order_paid(conn, gift, data).await?;
        return Ok(None);
    }
    if polar_sub::is_subscription_order(data) {
        polar_sub::order_paid(state, conn, data, products, after).await?;
        return Ok(None);
    }
    let Some(checkout) = data["checkout_id"].as_str() else {
        return Ok(None);
    };
    let tagged = data["metadata"]["cyex_tv_order_id"].as_str();
    db::lock_stock_of(conn, checkout).await.map_err(db_error)?;
    let Some(order) = order_of(conn, checkout, tagged, products.provider).await? else {
        if polar_gift::looks_like_gift(data, gift_products) {
            polar_gift::unknown_order(conn, data).await?;
        } else {
            unsaved_checkout(conn, checkout, tagged, data, products.provider).await?;
        }
        return Ok(None);
    };
    let check = matches_order(&order, data);
    let paid = Paid {
        reference: json!(checkout),
        total: data["total_amount"].as_i64(),
        currency: data["currency"].as_str().map(str::to_ascii_uppercase),
        provider_order_id: data["id"].as_str().map(str::to_owned),
        at: time_in(&data["created_at"]),
        detail: json!({
            "product_id": data["product_id"],
            "currency": data["currency"],
            "total_amount": data["total_amount"],
        }),
    };
    settle(conn, order, check, paid).await
}

/// A paid checkout no order stores, tagged with one of our orders that has no checkout: saving
/// it failed after Polar made it. Never fulfilled from the tag; audited for staff, with what
/// was paid. The tag is unsigned metadata (another product's checkout in the same organisation
/// could carry it), so the order has to be a Polar one and the payment has to match it (its
/// product, currency and price) before staff are told to check it.
async fn unsaved_checkout(
    conn: &mut PgConnection,
    checkout: &str,
    tagged: Option<&str>,
    data: &Value,
    provider: &str,
) -> ApiResult<()> {
    let Some(tagged) = tagged.and_then(ids::from_text) else {
        return Ok(());
    };
    let Some(order) = db::get_order(conn, tagged).await.map_err(db_error)? else {
        return Ok(());
    };
    if order.provider_transaction_id.is_some() || order.provider != provider {
        return Ok(());
    }
    if let Err(why) = matches_order(&order, data) {
        tracing::debug!(%checkout, why, "polar checkout tagged with one of our orders doesn't match it; ignored");
        return Ok(());
    }
    paid_unfulfilled(
        conn,
        &order,
        &json!({
            "checkout_id": checkout,
            "polar_order_id": data["id"],
            "product_id": data["product_id"],
            "currency": data["currency"],
            "total_amount": data["total_amount"],
        }),
        &order.status,
        db::failed::TRANSACTION_NOT_SAVED,
    )
    .await
}

/// `checkout.expired`: a pending order failed. A replaced or expired one
/// can't be paid any more once its checkout is gone, so it takes no late payment.
async fn expired(conn: &mut PgConnection, data: &Value, provider: &str) -> ApiResult<()> {
    let Some(checkout) = data["id"].as_str() else {
        return Ok(());
    };
    if let Some(gift) = polar_gift::lock_by_checkout(conn, checkout).await? {
        return polar_gift::checkout_expired(conn, &gift).await;
    }
    // A subscription's makes room for another; a code's free trial also lets go of the use it held
    // (ADR 0055).
    polar_subscriptions::close_checkout(conn, provider, checkout)
        .await
        .map_err(db_error)?;
    crate::codes::trial_expired(conn, checkout).await?;
    let Some(order) = order_of(
        conn,
        checkout,
        data["metadata"]["cyex_tv_order_id"].as_str(),
        provider,
    )
    .await?
    else {
        return Ok(());
    };
    if order.status == "pending" {
        db::mark_failed(conn, order.id, db::failed::CANCELED)
            .await
            .map_err(db_error)?;
        return record_audit(
            conn,
            None,
            Audit::new("shop.order_failed", "shop_order", &ids::to_text(order.id)).change(
                Some(order_json(&order)),
                Some(json!({ "status": "failed", "reason": db::failed::CANCELED })),
            ),
        )
        .await;
    }
    if order.takes_payment() {
        db::mark_canceled(conn, order.id).await.map_err(db_error)?;
    }
    Ok(())
}

/// `order.refunded`: a full refund takes the cosmetics back; a partial one is audited only.
async fn order_refunded(
    conn: &mut PgConnection,
    data: &Value,
    products: Products<'_>,
    gift_products: &[&str],
    after: &mut Vec<polar_sub::Revoke>,
) -> ApiResult<()> {
    let known = match data["id"].as_str() {
        Some(id) => polar_subscriptions::payment(conn, id)
            .await
            .map_err(db_error)?,
        None => None,
    };
    if let Some(payment) = known {
        // Its subscription is known here also when the event doesn't name it.
        let mut data = data.clone();
        if data["subscription_id"].as_str().is_none() {
            data["subscription_id"] = json!(payment.polar_subscription_id);
        }
        return polar_sub::order_refunded(conn, &data, products, after).await;
    }
    if polar_sub::is_subscription_order(data) {
        return polar_sub::order_refunded(conn, data, products, after).await;
    }
    if let Some(gift) = polar_gift::for_refund(conn, data).await? {
        return polar_gift::order_refunded(conn, gift, data).await;
    }
    let status = data["status"].as_str().unwrap_or("");
    if !matches!(status, "refunded" | "partially_refunded") {
        return Ok(());
    }
    let mut found = None;
    if let Some(id) = data["id"].as_str() {
        found = db::lock_order_by_provider_order(conn, id)
            .await
            .map_err(db_error)?;
    }
    if found.is_none()
        && let Some(checkout) = data["checkout_id"].as_str()
    {
        found = db::lock_order_by_transaction(conn, checkout)
            .await
            .map_err(db_error)?;
    }
    let Some(order) = found.filter(|o| o.provider == products.provider) else {
        // A gift's order Polar refunded before its payment reached us: remembered.
        polar_gift::refunded_unknown(conn, data, gift_products).await?;
        return Ok(());
    };
    apply_adjustment(
        conn,
        &order,
        &Adjustment {
            id: None,
            action: "refund",
            rejected: false,
            full: status == "refunded",
            totals: &json!({
                "total_amount": data["total_amount"],
                "refunded_amount": data["refunded_amount"],
            }),
            via: webhook_of(products.provider),
            label: refund_label(products.provider).to_owned(),
        },
    )
    .await
}

/// `refund.created` and `refund.updated`: a succeeded refund of what was paid takes the
/// cosmetics back; one that failed or was canceled flags an order already refunded here, and lets
/// staff refund a subscription's payment or a gift again (what was taken back stays so).
async fn refund(conn: &mut PgConnection, data: &Value, provider: &str) -> ApiResult<()> {
    let status = data["status"].as_str().unwrap_or("");
    if !matches!(status, "succeeded" | "failed" | "canceled") {
        return Ok(());
    }
    // A cart line's refund (ADR 0073) that failed or was canceled after its cosmetics were taken
    // back: the line is flagged for staff.
    if status != "succeeded"
        && let Some(refund_id) = data["id"].as_str()
        && db::mark_line_refund_rejected(conn, refund_id)
            .await
            .map_err(db_error)?
    {
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.refund_rejected",
                "shop_order",
                data["order_id"].as_str().unwrap_or_default(),
            )
            .change(
                None,
                Some(json!({ "provider_adjustment_id": refund_id, "action": "refund", "line": true, "flagged": true })),
            ),
        )
        .await;
    }
    let Some(polar_order) = data["order_id"].as_str() else {
        return Ok(());
    };
    if status != "succeeded"
        && let Some((kind, target)) =
            refund_undone(conn, provider, polar_order, data["id"].as_str()).await?
    {
        return record_audit(
            conn,
            None,
            Audit::new("shop.refund_rejected", kind, &target).change(
                None,
                Some(json!({
                    "polar_order_id": polar_order,
                    "provider_adjustment_id": data["id"],
                    "action": "refund",
                    "flagged": true,
                })),
            ),
        )
        .await;
    }
    let Some(order) = db::lock_order_by_provider_order(conn, polar_order)
        .await
        .map_err(db_error)?
        .filter(|o| o.provider == provider)
    else {
        return Ok(());
    };
    let full = data["amount"]
        .as_i64()
        .zip(order.paid_total_cents)
        .is_some_and(|(refunded, paid)| refunded >= paid);
    apply_adjustment(
        conn,
        &order,
        &Adjustment {
            id: data["id"].as_str(),
            action: "refund",
            rejected: status != "succeeded",
            full,
            totals: &json!({ "amount": data["amount"], "tax_amount": data["tax_amount"] }),
            via: webhook_of(provider),
            label: refund_label(provider).to_owned(),
        },
    )
    .await
}

/// Makes a subscription's payment or a gift refundable again after its refund failed; what the audit
/// row is about when there was one.
async fn refund_undone(
    conn: &mut PgConnection,
    provider: &str,
    order: &str,
    refund: Option<&str>,
) -> ApiResult<Option<(&'static str, String)>> {
    if let Some(account) = polar_subscriptions::refund_rejected(conn, provider, order, refund)
        .await
        .map_err(db_error)?
    {
        return Ok(Some(match account {
            Some(account) => ("account", ids::to_text(account)),
            None => (payment_kind(provider), order.to_owned()),
        }));
    }
    Ok(
        subscription_gifts::refund_rejected(conn, provider, order, refund)
            .await
            .map_err(db_error)?
            .map(|gift| ("subscription_gift", ids::to_text(gift))),
    )
}

/// `dispute.created` and `dispute.updated`: the buyer's bank asks for the money back. While it is
/// open staff only see it in the audit log; once the money is gone (`lost`, or `prevented` by
/// giving it back) the order counts as refunded in full, whatever it paid for. One already
/// refunded here stays as it is.
async fn dispute(
    conn: &mut PgConnection,
    data: &Value,
    products: Products<'_>,
    gift_products: &[&str],
    after: &mut Vec<polar_sub::Revoke>,
) -> ApiResult<()> {
    let status = data["status"].as_str().unwrap_or("");
    let Some(order_id) = data["order_id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
    else {
        return Ok(());
    };
    let action = match status {
        "lost" | "prevented" => "shop.dispute_lost",
        "won" => "shop.dispute_won",
        "early_warning" | "needs_response" | "under_review" => "shop.dispute_open",
        _ => return Ok(()),
    };
    // The Polar organisation may sell other things too: only orders we know.
    // Not locked: the subscription's row comes first, as for any refund.
    let subscription = polar_subscriptions::payment(conn, order_id)
        .await
        .map_err(db_error)?;
    let refund = json!({ "id": order_id, "status": "refunded" });
    let gift = polar_gift::for_refund(conn, &refund).await?;
    let order = db::lock_order_by_provider_order(conn, order_id)
        .await
        .map_err(db_error)?
        .filter(|o| o.provider == products.provider);
    if subscription.is_none() && gift.is_none() && order.is_none() {
        tracing::debug!(order = %order_id, "polar dispute names no order of ours; ignored");
        return Ok(());
    }
    record_audit(
        conn,
        None,
        Audit::new(action, payment_kind(products.provider), order_id).change(
            None,
            Some(json!({
                "status": status,
                "dispute_id": data["id"],
                "amount": data["amount"],
                "currency": data["currency"],
                "reason": data["reason"],
                "evidence_due_by": data["evidence_due_by"],
            })),
        ),
    )
    .await?;
    if action != "shop.dispute_lost" {
        return Ok(());
    }
    if let Some(payment) = subscription {
        if payment.refunded_at.is_some() {
            return Ok(());
        }
        let refund = json!({
            "id": order_id,
            "status": "refunded",
            "subscription_id": payment.polar_subscription_id,
        });
        return polar_sub::order_refunded(conn, &refund, products, after).await;
    }
    order_refunded(conn, &refund, products, gift_products, after).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRODUCT: &str = "3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b90";

    fn order() -> OrderRow {
        let now = Utc::now();
        OrderRow {
            id: ids::new_id(),
            account_id: None,
            recipient_id: None,
            item_id: ids::new_id(),
            item_name: "x".into(),
            status: "pending".into(),
            amount_cents: 499,
            currency: "EUR".into(),
            provider: "polar".into(),
            provider_transaction_id: Some("checkout_1".into()),
            polar_product_id: Some(PRODUCT.into()),
            provider_order_id: None,
            provider_currency: Some("EUR".into()),
            paid_total_cents: None,
            paid_currency: None,
            provider_adjustment_id: None,
            refund_reason: None,
            created_at: now,
            updated_at: now,
            paid_at: None,
            refunded_at: None,
            failed_at: None,
            checkout_url: None,
            failed_reason: None,
            refund_requested_at: None,
            refund_rejected_at: None,
            badge_ids: None,
            paint_ids: None,
            is_gift: false,
            provider_canceled_at: None,
            cancel_failed_at: None,
            is_cart: false,
            polar_product_one_off: false,
            unfulfilled_reason: None,
            subscription_days: None,
        }
    }

    #[test]
    fn a_payment_has_to_be_the_checkouts() {
        let paid = |product: &str, currency: &str, total: i64| json!({ "product_id": product, "currency": currency, "total_amount": total });
        assert_eq!(matches_order(&order(), &paid(PRODUCT, "eur", 499)), Ok(()));
        // Tax on top is fine.
        assert_eq!(matches_order(&order(), &paid(PRODUCT, "eur", 604)), Ok(()));
        assert_eq!(
            matches_order(&order(), &paid("another", "eur", 499)),
            Err("another product")
        );
        assert_eq!(
            matches_order(&order(), &paid(PRODUCT, "usd", 499)),
            Err("another currency")
        );
        assert_eq!(
            matches_order(&order(), &paid(PRODUCT, "eur", 100)),
            Err("less than the price")
        );
        assert_eq!(
            matches_order(
                &order(),
                &json!({ "product": { "id": PRODUCT }, "currency": "eur" })
            ),
            Err("no amount")
        );
        // The checkout's currency doesn't decide: the order's does.
        let mut yen = order();
        yen.provider_currency = Some("JPY".into());
        assert_eq!(
            matches_order(&yen, &paid(PRODUCT, "jpy", 500)),
            Err("another currency")
        );
        // Stripe's are priced by us: no product to compare, the currency and price still count.
        let mut stripe = order();
        stripe.provider = "stripe".into();
        stripe.polar_product_id = None;
        assert_eq!(matches_order(&stripe, &paid("price_x", "eur", 499)), Ok(()));
        assert_eq!(
            matches_order(&stripe, &paid("price_x", "eur", 498)),
            Err("less than the price")
        );
        let mut unpriced = order();
        unpriced.polar_product_id = None;
        assert_eq!(
            matches_order(&unpriced, &paid(PRODUCT, "eur", 499)),
            Err("order has no product")
        );
    }
}
