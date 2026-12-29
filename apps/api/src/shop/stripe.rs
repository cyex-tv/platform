//! Stripe's webhook (ADR 0104). Stripe's events are put in the words of Polar's and handled by
//! the same rules (`super::polar::dispatch`): what a payment gives, refunds, second
//! subscriptions and free trials work alike.
//!
//! An event only says that something happened. What is true now is read from Stripe's API with
//! our pinned version before anything is stored, so events that arrive late or in another order
//! can't bring an old state back, and no database connection is held meanwhile. When Stripe
//! doesn't answer, the webhook fails and Stripe sends the event again.
//!
//! Where a payment is named, that is its payment intent (`pi_…`): the one ID a refund, a dispute
//! and an invoice share.

use axum::http::StatusCode;
use chrono::{DateTime, SecondsFormat, Utc};
use cyex_tv_shared::error::{ApiError, ApiResult};
use serde_json::{Value, json};

use super::{polar, provider_error};
use crate::errors::bad;
use crate::state::AppState;
use crate::stripe::{
    Event, Invoice, SignatureError, Stripe, StripeError, Subscription, id_of, verify_signature,
};

/// What the webhook answers: as Polar's (200 for handled and ignored events, 401 for a bad
/// signature, an error for anything to be sent again).
pub async fn webhook(state: &AppState, signature: Option<&str>, body: &[u8]) -> ApiResult<()> {
    let ready = state
        .stripe
        .clone()
        .filter(|s| s.checkout_ready())
        .and_then(|s| s.cfg.webhook_secret.clone().map(|secret| (s, secret)));
    let Some((stripe, secret)) = ready else {
        return Err(ApiError::unavailable("Stripe isn't configured."));
    };
    verify_signature(&secret, signature, body, Utc::now().timestamp()).map_err(|err| {
        tracing::warn!(?err, "stripe webhook refused");
        let (code, message) = match err {
            SignatureError::Stale => ("stale_signature", "Webhook signature is too old."),
            SignatureError::Malformed | SignatureError::Mismatch => {
                ("bad_signature", "Invalid webhook signature.")
            }
        };
        ApiError::new(StatusCode::UNAUTHORIZED, code, message)
    })?;
    let event: Event = serde_json::from_slice(body)
        .map_err(|_| bad("bad_payload", "Invalid Stripe webhook payload."))?;
    if event.id.is_empty() || event.id.len() > 100 {
        return Err(bad("bad_payload", "Invalid Stripe webhook payload."));
    }
    let read = translate(&stripe, &event)
        .await
        .map_err(|e| provider_error(&e))?;
    let Some((event_type, data)) = read else {
        tracing::debug!(event_type = %event.event_type, "stripe event not used");
        return Ok(());
    };
    let done = polar::dispatch(state, "stripe", &event.id, event_type, &data).await;
    // A renewal of a subscription whose start wasn't handled: the start is read and handled first, as
    // its own event may never come. Each payment gives its time once, however often it is told.
    let (Err(err), "invoice.paid") = (&done, event.event_type.as_str()) else {
        return done;
    };
    let Some(checkout) = data["checkout_id"]
        .as_str()
        .filter(|_| err.code == "order_not_ready")
    else {
        return done;
    };
    let start = paid_checkout(&stripe, &json!({ "id": checkout }), None)
        .await
        .map_err(|e| provider_error(&e))?;
    let Some((start_type, start)) = start else {
        return done;
    };
    let id = format!("start:{checkout}");
    polar::dispatch(state, "stripe", &id, start_type, &start).await?;
    // Read again: what was read before the start would count as older than it.
    let read = translate(&stripe, &event)
        .await
        .map_err(|e| provider_error(&e))?;
    let Some((event_type, data)) = read else {
        return Ok(());
    };
    polar::dispatch(state, "stripe", &event.id, event_type, &data).await
}

type Read = Option<(&'static str, Value)>;

/// The event in Polar's words, or nothing when it isn't one we use.
async fn translate(stripe: &Stripe, event: &Event) -> Result<Read, StripeError> {
    let object = &event.data.object;
    match event.event_type.as_str() {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => {
            paid_checkout(stripe, object, event.created).await
        }
        // A payment that was to arrive later and didn't: as if the checkout ran out.
        "checkout.session.expired" | "checkout.session.async_payment_failed" => Ok(Some((
            "checkout.expired",
            json!({ "id": object["id"], "metadata": object["metadata"] }),
        ))),
        "invoice.paid" => renewal(stripe, object, event.created).await,
        "customer.subscription.updated" | "customer.subscription.deleted" => {
            let Some(id) = object["id"].as_str() else {
                return Ok(None);
            };
            let at = Utc::now();
            let now = stripe.subscription(id).await?;
            let next = stripe.scheduled_price(&now).await?;
            let kind = if now.status == "canceled" {
                "subscription.revoked"
            } else {
                "subscription.updated"
            };
            Ok(Some((kind, subscription_json(&now, next, at))))
        }
        "charge.refunded" => refunded_payment(stripe, object).await,
        "refund.created" | "refund.updated" | "refund.failed" => Ok(Some((
            "refund.updated",
            json!({
                "id": object["id"],
                "order_id": id_of(&object["payment_intent"]),
                "status": object["status"],
                "amount": object["amount"],
            }),
        ))),
        "charge.dispute.created" | "charge.dispute.updated" | "charge.dispute.closed" => Ok(
            dispute_status(object["status"].as_str().unwrap_or("")).map(|status| {
                (
                    "dispute.updated",
                    json!({
                        "id": object["id"],
                        "order_id": id_of(&object["payment_intent"]),
                        "status": status,
                        "amount": object["amount"],
                        "currency": object["currency"],
                        "reason": object["reason"],
                        "evidence_due_by": object["evidence_details"]["due_by"]
                            .as_i64()
                            .and_then(rfc3339),
                    }),
                )
            }),
        ),
        _ => Ok(None),
    }
}

/// Stripe's dispute statuses in Polar's. An inquiry closed without a dispute counts as won.
fn dispute_status(raw: &str) -> Option<&'static str> {
    Some(match raw {
        "lost" => "lost",
        "prevented" => "prevented",
        "won" | "warning_closed" => "won",
        "warning_needs_response" | "warning_under_review" => "early_warning",
        "needs_response" | "appeal_needs_response" => "needs_response",
        "under_review" | "appeal_under_review" => "under_review",
        _ => return None,
    })
}

/// A finished checkout: a one-time payment, a subscription's first payment, or a free trial's
/// start. Every subscription starts here and not with its first invoice, because only the
/// checkout ties it to an account. One whose payment is still on its way is left to the event
/// that says it arrived.
///
/// `paid_at` is when a one-time payment arrived: a limited item bought in time keeps its copy,
/// however late the event reaches us.
async fn paid_checkout(
    stripe: &Stripe,
    object: &Value,
    paid_at: Option<i64>,
) -> Result<Read, StripeError> {
    let Some(id) = object["id"].as_str() else {
        return Ok(None);
    };
    let at = Utc::now();
    let session = stripe.checkout(id).await?;
    if session["payment_status"].as_str() == Some("unpaid") {
        return Ok(None);
    }
    if session["mode"].as_str() == Some("payment") {
        let Some(payment) = id_of(&session["payment_intent"]) else {
            tracing::warn!(checkout = %id, "stripe checkout finished without a payment; ignored");
            return Ok(None);
        };
        return Ok(Some((
            "order.paid",
            json!({
                "id": payment,
                "checkout_id": id,
                "product_id": id_of(&session["line_items"]["data"][0]["price"]),
                "currency": session["currency"],
                "total_amount": session["amount_total"],
                "billing_reason": "purchase",
                "created_at": paid_at.and_then(rfc3339),
                "metadata": session["metadata"],
            }),
        )));
    }
    let Some(subscription) = id_of(&session["subscription"]) else {
        return Ok(None);
    };
    let now = stripe.subscription(&subscription).await?;
    let invoice = match id_of(&session["invoice"]) {
        Some(invoice) => Some(stripe.invoice(&invoice).await?),
        None => None,
    };
    // A free start has an invoice of nothing, or none at all.
    if now.trial_end.is_some() && invoice.as_ref().is_none_or(|i| i.amount_paid == 0) {
        let mut data = subscription_json(&now, None, at);
        data["checkout_id"] = json!(id);
        // However late this arrives, it did start as a trial; the status says what it is by now.
        data["started_trialing"] = json!(true);
        if now.status == "canceled" {
            data["status"] = json!("revoked");
        }
        return Ok(Some(("subscription.created", data)));
    }
    let Some(invoice) = invoice else {
        tracing::warn!(checkout = %id, "stripe subscription checkout finished without an invoice; ignored");
        return Ok(None);
    };
    with_payment(&invoice, paid_at)?;
    let mut data = order_json(&now, &invoice, at);
    data["checkout_id"] = json!(id);
    data["metadata"] = session["metadata"].clone();
    Ok(Some(("order.paid", data)))
}

/// A paid invoice of a subscription after its first, which its checkout stands for. The checkout is
/// named too: one of ours that hasn't been handled yet has to come first (`polar_sub::order_paid`).
async fn renewal(
    stripe: &Stripe,
    object: &Value,
    told_at: Option<i64>,
) -> Result<Read, StripeError> {
    let Some(id) = object["id"].as_str() else {
        return Ok(None);
    };
    let at = Utc::now();
    let invoice = stripe.invoice(id).await?;
    let Some(subscription) = invoice
        .subscription
        .as_deref()
        .filter(|_| invoice.billing_reason.as_deref() != Some("subscription_create"))
    else {
        return Ok(None);
    };
    let now = stripe.subscription(subscription).await?;
    with_payment(&invoice, told_at)?;
    let mut data = order_json(&now, &invoice, at);
    data["checkout_id"] = json!(stripe.checkout_id_of("subscription", subscription).await?);
    Ok(Some(("order.paid", data)))
}

/// Money was paid, but Stripe doesn't name the payment (yet): an error, so the event is sent again.
/// Kept under the invoice instead, the payment couldn't be refunded from here. After an hour it isn't
/// coming any more (an invoice marked as paid by hand has none), and the invoice stands in.
fn with_payment(invoice: &Invoice, told_at: Option<i64>) -> Result<(), StripeError> {
    let fresh = told_at.is_some_and(|t| Utc::now().timestamp() - t < 3600);
    if fresh && invoice.amount_paid > 0 && invoice.payment_intent.is_none() {
        tracing::warn!(invoice = %invoice.id, "a paid stripe invoice names no payment");
        return Err(StripeError::Shape);
    }
    Ok(())
}

/// `charge.refunded`: what was given back of a payment so far, and what the payment was for.
async fn refunded_payment(stripe: &Stripe, object: &Value) -> Result<Read, StripeError> {
    let Some(payment) = id_of(&object["payment_intent"]) else {
        return Ok(None);
    };
    let Some(id) = object["id"].as_str() else {
        return Ok(None);
    };
    let (back, paid, all) = stripe.charge(id).await?;
    if back == 0 {
        // That refund failed meanwhile.
        return Ok(None);
    }
    let invoice = stripe.invoice_of_payment(&payment).await?;
    let subscription = invoice.as_ref().and_then(|i| i.subscription.clone());
    let checkout = match &subscription {
        Some(id) => stripe.checkout_id_of("subscription", id).await?,
        None => stripe.checkout_id_of("payment_intent", &payment).await?,
    };
    Ok(Some((
        "order.refunded",
        json!({
            "id": payment,
            "status": if all {
                "refunded"
            } else {
                "partially_refunded"
            },
            "subscription_id": subscription,
            "checkout_id": checkout,
            "product_id": invoice.and_then(|i| i.price),
            "total_amount": paid,
            "refunded_amount": back,
        }),
    )))
}

fn rfc3339(unix: i64) -> Option<String> {
    DateTime::from_timestamp(unix, 0).map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, true))
}

/// A subscription as Polar's events describe one. `at` is when Stripe was asked: the state is at
/// least that new.
fn subscription_json(now: &Subscription, next: Option<(String, i64)>, at: DateTime<Utc>) -> Value {
    json!({
        "id": now.id,
        "status": now.status,
        "customer_id": now.customer,
        "product_id": now.price,
        "current_period_start": now.period_start.and_then(rfc3339),
        "current_period_end": now.period_end.and_then(rfc3339),
        "cancel_at_period_end": now.canceling,
        "modified_at": at.to_rfc3339_opts(SecondsFormat::Micros, true),
        "trial_start": now.trial_start.and_then(rfc3339),
        "trial_end": now.trial_end.and_then(rfc3339),
        "pending_update": next.map(|(price, start)| {
            json!({ "product_id": price, "applies_at": rfc3339(start) })
        }),
    })
}

/// A paid invoice as Polar's paid order. The time bought is the invoice's own, which the
/// subscription may be past already.
fn order_json(now: &Subscription, invoice: &Invoice, at: DateTime<Utc>) -> Value {
    let mut subscription = subscription_json(now, None, at);
    subscription["current_period_start"] = json!(invoice.period_start.and_then(rfc3339));
    subscription["current_period_end"] = json!(invoice.period_end.and_then(rfc3339));
    json!({
        // Paid without a payment (from a balance): the invoice stands in, and can't be refunded
        // from here.
        "id": invoice.payment_intent.as_deref().unwrap_or(&invoice.id),
        "subscription_id": now.id,
        "customer_id": now.customer,
        "product_id": invoice.price,
        "currency": invoice.currency,
        "total_amount": invoice.settled,
        "billing_reason": invoice.billing_reason,
        "subscription": subscription,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscription() -> Subscription {
        Subscription {
            id: "sub_1".into(),
            customer: Some("cus_1".into()),
            status: "active".into(),
            price: Some("price_m".into()),
            period_start: Some(1_798_000_000),
            period_end: Some(1_800_600_000),
            canceling: true,
            cancel_at_only: false,
            trial_start: None,
            trial_end: None,
            schedule: None,
        }
    }

    #[test]
    fn a_renewal_buys_the_invoices_time() {
        let at = DateTime::from_timestamp(1_798_000_100, 0).unwrap();
        let invoice = Invoice {
            id: "in_1".into(),
            subscription: Some("sub_1".into()),
            billing_reason: Some("subscription_cycle".into()),
            amount_paid: 431,
            settled: 431,
            currency: Some("usd".into()),
            price: Some("price_m".into()),
            period_start: Some(1_795_000_000),
            period_end: Some(1_797_600_000),
            payment_intent: Some("pi_1".into()),
        };
        let order = order_json(&subscription(), &invoice, at);
        assert_eq!(order["id"], "pi_1");
        assert_eq!(order["total_amount"], 431);
        assert_eq!(
            order["subscription"]["current_period_end"],
            json!(rfc3339(1_797_600_000))
        );
        assert_eq!(order["subscription"]["cancel_at_period_end"], true);
        let unpaid = Invoice {
            payment_intent: None,
            ..invoice
        };
        assert_eq!(order_json(&subscription(), &unpaid, at)["id"], "in_1");
        // Only when nothing was charged: otherwise the payment has to be named.
        let now = Utc::now().timestamp();
        assert!(with_payment(&unpaid, Some(now)).is_err());
        assert!(with_payment(&unpaid, Some(now - 3700)).is_ok());
        let from_balance = Invoice {
            amount_paid: 0,
            ..unpaid
        };
        assert!(with_payment(&from_balance, Some(now)).is_ok());
    }

    #[test]
    fn a_scheduled_switch_is_a_pending_update() {
        let at = Utc::now();
        let none = subscription_json(&subscription(), None, at);
        assert!(none["pending_update"].is_null() && none.get("pending_update").is_some());
        let next = Some(("price_y".to_owned(), 1_800_600_000));
        let data = subscription_json(&subscription(), next, at);
        assert_eq!(data["pending_update"]["product_id"], "price_y");
        assert_eq!(
            data["pending_update"]["applies_at"],
            json!(rfc3339(1_800_600_000))
        );
    }

    #[test]
    fn disputes_in_the_shared_words() {
        assert_eq!(dispute_status("lost"), Some("lost"));
        assert_eq!(dispute_status("warning_closed"), Some("won"));
        assert_eq!(dispute_status("appeal_under_review"), Some("under_review"));
        assert_eq!(dispute_status("something_new"), None);
    }
}
