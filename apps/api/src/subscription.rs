//! The renewing monthly subscription sold through Polar (ADR 0049). Subscribing, cancelling and
//! resuming, and Polar's customer portal. The time it pays for is periods of the subscriber
//! plan (`cyex_tv_db::subscriptions`), added by Polar's signed webhook only (`shop::polar_sub`);
//! nothing here grants anything.

use axum::http::StatusCode;
use cyex_tv_auth::Caller;
use cyex_tv_db::polar_subscriptions::{self as db, PolarSubscriptionRow};
use cyex_tv_db::{ids, subscriptions};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{BillingState, SubscriptionBilling, SubscriptionCheckout};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::catalog::db_error;
use crate::errors::{self, conflict};
use crate::limits::AccountLimit;
use crate::polar::Polar;
use crate::shop::{limited, provider_error};
use crate::state::AppState;
use crate::views::time;

fn unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "subscription_unavailable",
        "Subscribing isn't available yet.",
    )
}

fn none() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "no_subscription",
        "There is no subscription to change.",
    )
}

/// Polar's client and the subscription's product, when subscribing is set up: Polar is the
/// payment provider, has its token, and the product is configured.
fn setup(state: &AppState) -> Option<(std::sync::Arc<Polar>, String)> {
    if state.payment_provider != PaymentProvider::Polar {
        return None;
    }
    let polar = state.polar.clone().filter(|p| p.checkout_ready())?;
    let product = polar.cfg.subscription_product_id.clone()?;
    Some((polar, product))
}

/// Where a Polar subscription stands, for the account page.
pub fn state_of(row: Option<&PolarSubscriptionRow>) -> BillingState {
    let Some(row) = row else {
        return BillingState::None;
    };
    if !db::LIVE.contains(&row.status.as_str()) {
        return BillingState::Ended;
    }
    match (row.status.as_str(), row.cancel_at_period_end) {
        ("past_due" | "unpaid", _) => BillingState::PastDue,
        (_, true) => BillingState::Canceling,
        _ => BillingState::Active,
    }
}

pub async fn billing_of(
    state: &AppState,
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<SubscriptionBilling> {
    let row = db::latest_of_account(conn, account)
        .await
        .map_err(db_error)?;
    let paid_until = subscriptions::ends_at(conn, account)
        .await
        .map_err(db_error)?;
    let billing_state = state_of(row.as_ref());
    Ok(SubscriptionBilling {
        available: setup(state).is_some(),
        state: billing_state,
        paid_until: paid_until.map(time),
        renews_at: row
            .as_ref()
            .filter(|_| billing_state == BillingState::Active)
            .and_then(|r| r.current_period_end)
            .map(time),
        can_manage: row.as_ref().is_some_and(|r| r.polar_customer_id.is_some()),
    })
}

/// `mySubscription`.
pub async fn billing(state: &AppState, caller: &Caller) -> ApiResult<SubscriptionBilling> {
    let mut conn = errors::conn(state).await?;
    billing_of(state, &mut conn, caller.account_id).await
}

/// `startSubscriptionCheckout`: a Polar checkout for the subscription product. Nothing is
/// granted until Polar says the first payment went through. While the account's last checkout
/// can still be paid (Polar's `expires_at`, with a margin), that one is handed out again.
pub async fn start(state: &AppState, caller: &Caller) -> ApiResult<SubscriptionCheckout> {
    let (polar, product) = setup(state).ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    if db::live_of_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .is_some()
    {
        return Err(conflict(
            "already_subscribed",
            "You already have a subscription.",
        ));
    }
    // A checkout started before that can still be paid is handed out again, so one account
    // doesn't hold two payable subscription checkouts (two subscriptions billing every month).
    if let Some(open) = db::open_checkout_of_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        && let Some(url) = open.checkout_url
    {
        return Ok(SubscriptionCheckout {
            transaction_id: open.checkout_id,
            checkout_url: url,
            provider: "polar".to_owned(),
        });
    }
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/me/settings/billing?checkout={{CHECKOUT_ID}}");
    let account = ids::to_text(caller.account_id);
    let checkout = polar
        .create_subscription_checkout(&product, &account, &origin, &success)
        .await
        .map_err(|e| provider_error(&e))?;
    let Some(url) = checkout.url else {
        return Err(provider_error(&"no usable checkout link"));
    };
    // The account is found by this ID when the payment arrives. Saved after Polar made the
    // checkout; when saving fails the checkout is never used (a payment would be audited and
    // refunded by hand).
    // Upper case, three letters: what the column takes. Anything else isn't stored (and not
    // checked later).
    let currency = checkout
        .currency
        .as_deref()
        .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()));
    let expires_at = checkout
        .expires_at
        .as_deref()
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .map(|at| at.with_timezone(&chrono::Utc));
    let new = db::NewCheckout {
        checkout_id: &checkout.id,
        currency,
        url: Some(&url),
        expires_at,
    };
    db::insert_pending(&mut conn, caller.account_id, new)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, checkout = %checkout.id, "subscription checkout not saved");
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "checkout_failed",
                "Couldn't start checkout. You weren't charged. Try again in a moment.",
            )
        })?;
    Ok(SubscriptionCheckout {
        transaction_id: checkout.id,
        checkout_url: url,
        provider: "polar".to_owned(),
    })
}

/// `cancelSubscription` and `resumeSubscription`: stop renewing at the end of the paid time, or
/// start again before it ends. The paid time is never cut short.
pub async fn set_cancel(
    state: &AppState,
    caller: &Caller,
    cancel: bool,
) -> ApiResult<SubscriptionBilling> {
    let polar = state
        .polar
        .clone()
        .filter(|p| p.checkout_ready())
        .ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    let row = db::live_of_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(none)?;
    let id = row.polar_subscription_id.as_deref().ok_or_else(none)?;
    if row.cancel_at_period_end != cancel {
        polar
            .set_cancel_at_period_end(id, cancel)
            .await
            .map_err(|e| provider_error(&e))?;
        // Polar's `subscription.updated` says the same; this makes the page right at once.
        db::set_cancel_flag(&mut conn, row.id, cancel)
            .await
            .map_err(db_error)?;
    }
    billing_of(state, &mut conn, caller.account_id).await
}

/// `subscriptionPortal`: a link to Polar's customer portal (payment method, invoices).
pub async fn portal(state: &AppState, caller: &Caller) -> ApiResult<String> {
    let polar = state
        .polar
        .clone()
        .filter(|p| p.checkout_ready())
        .ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    let row = db::latest_of_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .filter(|r| r.polar_customer_id.is_some())
        .ok_or_else(none)?;
    drop(conn);
    let back = format!("{}/me/settings/billing", state.auth.config().site_origin());
    polar
        .customer_portal(&ids::to_text(row.account_id), &back)
        .await
        .map_err(|e| provider_error(&e))?
        .ok_or_else(|| provider_error(&"no usable portal link"))
}

/// Stops a live subscription renewing when its account is scheduled for deletion: the paid time
/// runs out, and the 30 days to undo it still apply. When Polar can't be told, the worker tries
/// again; the erase at the end of the 30 days revokes it at Polar in any case.
pub async fn stop_renewing_for_deletion(state: &AppState, account: Uuid) {
    let Some(polar) = state.polar.clone().filter(|p| p.checkout_ready()) else {
        return;
    };
    let Ok(mut conn) = state.db.acquire().await else {
        return;
    };
    let Ok(Some(row)) = db::live_of_account(&mut conn, account).await else {
        return;
    };
    let Some(id) = row.polar_subscription_id.as_deref() else {
        return;
    };
    if let Err(err) = polar.set_cancel_at_period_end(id, true).await {
        // The worker tries again until Polar answers (and audits it); the erase after the 30
        // days revokes the subscription in any case.
        tracing::warn!(error = %err, "stopping a subscription for a deleted account failed; queued");
        if let Err(err) =
            db::queue_revoke(&mut conn, account, id, "account_deletion", "cancel", None).await
        {
            tracing::error!(error = %err, "queueing the subscription stop failed");
        }
    } else {
        let _ = db::set_cancel_flag(&mut conn, row.id, true).await;
    }
}
