//! Polar's events for the renewing subscription (ADR 0049). A paid subscription order adds one
//! period of the subscriber plan (once per Polar order); `subscription.*` events keep the
//! account's row in step with Polar; a refunded order ends its period at once and revokes the
//! subscription at Polar so it doesn't renew. Anything not tied to a checkout or subscription
//! we stored is another product's (the same Polar organisation may sell other things) and is
//! ignored.
//!
//! A redeem code's free trial (ADR 0055): the checkout's row names the code. When Polar says the
//! subscription is `trialing`, the code's rewards and the trial's days are given; the first
//! paid order after the trial is an ordinary renewal.
//!
//! A campaign's free trial (ADR 0056) works the same way: the checkout's row names the
//! campaign, and the trial's start marks the claim, gives the days and, when the campaign
//! doesn't renew (or a code's batch says so), asks Polar to end the subscription with the trial.
//!
//! A checkout that moves a subscription to another provider (ADR 0105): its row names the one it
//! takes over. When the new one starts, free until the paid time ends, the old row reads `moved`
//! and is revoked at its provider. Nothing is granted: the paid time is there already.

use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_db::polar_subscriptions::{self as db, PendingSeen, PolarSubscriptionRow, Seen};
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_db::{charge_dates, ids, subscriptions};
use cyex_tv_shared::error::{ApiError, ApiResult};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::catalog::db_error;
use crate::errors::{Audit, record_audit, sqlx_error};
use crate::merchant::Merchant;
use crate::state::AppState;
use crate::views::time;

/// The configured products of the renewing plans (ADR 0053) at the provider an event is from.
#[derive(Clone, Copy, Debug)]
pub struct Products<'a> {
    pub provider: &'static str,
    pub monthly: Option<&'a str>,
    pub yearly: Option<&'a str>,
}

impl Products<'_> {
    /// Which plan a product is, when it is one of these.
    pub fn plan_of(&self, product: &str) -> Option<Plan> {
        if self.monthly == Some(product) {
            Some(Plan::Monthly)
        } else if self.yearly == Some(product) {
            Some(Plan::Yearly)
        } else {
            None
        }
    }

    pub fn contains(&self, product: Option<&str>) -> bool {
        product.is_some_and(|p| self.plan_of(p).is_some())
    }
}

fn ordered_product(data: &Value) -> Option<&str> {
    data["product_id"]
        .as_str()
        .or_else(|| data["product"]["id"].as_str())
}

/// The plan an order of `row` is of: by the configured product it names, else the row's own
/// (an order of the row's product that is no longer configured).
pub fn plan_of_order(row: &PolarSubscriptionRow, products: Products<'_>, data: &Value) -> Plan {
    ordered_product(data)
        .and_then(|p| products.plan_of(p))
        .unwrap_or_else(|| Plan::from_db(&row.plan))
}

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
        current_period_end: crate::polar::charged_at(sub).and_then(|raw| at(&json!(raw))),
        cancel_at_period_end: sub["cancel_at_period_end"]
            .as_bool()
            .unwrap_or(row.cancel_at_period_end),
        modified_at: at(&sub["modified_at"]),
        pending: None,
    }
}

/// The scheduled plan change a subscription object reports (`pending_update`). `None` when the
/// object has no such key (the row keeps what it has); `null` or an update with no known
/// product clears it. A product that isn't one of the configured plans is logged and read as
/// no change.
fn pending_of(sub: &Value, products: Products<'_>) -> Option<PendingSeen> {
    let update = sub.get("pending_update")?;
    if update.is_null() {
        return Some(PendingSeen::default());
    }
    let plan = update["product_id"].as_str().and_then(|product| {
        let plan = products.plan_of(product);
        if plan.is_none() {
            tracing::warn!(
                product,
                "polar pending update names a product that isn't a plan; ignored"
            );
        }
        plan
    });
    Some(PendingSeen {
        applies_at: plan.and_then(|_| at(&update["applies_at"])),
        plan: plan.map(|p| p.as_str().to_owned()),
    })
}

/// Whether a subscription payload is older than the state the row already holds (Polar may
/// deliver events out of order). One never modified is as old as its `created_at`; one with
/// neither time is never taken as older.
pub fn is_stale(row: &PolarSubscriptionRow, sub: &Value) -> bool {
    at(&sub["modified_at"])
        .or_else(|| at(&sub["created_at"]))
        .zip(row.polar_modified_at)
        .is_some_and(|(event, stored)| event < stored)
}

/// Whether a paid order says less than the row knows: it [`is_stale`], or it is a Stripe invoice of
/// an earlier period that was paid, or told, late. A switch of plan never shortens a period there.
fn is_behind(row: &PolarSubscriptionRow, data: &Value) -> bool {
    is_stale(row, &data["subscription"])
        || (row.provider == "stripe"
            && row.polar_subscription_id.is_some()
            && at(&data["subscription"]["current_period_end"])
                .zip(row.current_period_end)
                .is_some_and(|(paid, known)| paid < known))
}

/// The row a subscription order belongs to, locked: by Polar's subscription ID once we know it,
/// else by the checkout ID stored when the buyer started it. Never by metadata. Another event of
/// the same subscription may name the row while this one waits for it.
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
        .filter(|r| {
            r.polar_subscription_id
                .as_deref()
                .is_none_or(|id| id == subscription)
        }))
}

/// Whether a paid subscription order is what we sell: the row's own product or either
/// configured subscription product (Polar's portal may switch monthly and yearly), in the
/// currency Polar gave the checkout (when stored), and more than nothing (a 100 % discount or a
/// free plan of the same organisation buys no time).
pub fn matches_subscription(
    row: &PolarSubscriptionRow,
    products: Products<'_>,
    data: &Value,
) -> Result<(), &'static str> {
    if row.product_id.is_none() && products.monthly.is_none() && products.yearly.is_none() {
        return Err("no subscription product set up");
    }
    let ordered = ordered_product(data);
    if !(products.contains(ordered) || (ordered.is_some() && ordered == row.product_id.as_deref()))
    {
        return Err("another product");
    }
    if let Some(currency) = row.currency.as_deref()
        && data["currency"]
            .as_str()
            .map(str::to_ascii_uppercase)
            .as_deref()
            != Some(currency)
    {
        return Err("another currency");
    }
    match data["total_amount"].as_i64() {
        Some(total) if total > 0 => Ok(()),
        Some(_) => Err("nothing paid"),
        None => Err("no amount"),
    }
}

/// `order.paid` of a subscription order: the first payment (`subscription_create`) and every
/// renewal (`subscription_cycle`) add one period ending when Polar's billing period does,
/// after a period still running. A paid plan change (`subscription_update`) adds the time up to
/// Polar's new period end, if later. A replay adds nothing; one-off orders (`purchase`) add
/// nothing.
///
/// An order Polar refunded in full before its payment was handled here grants nothing (audited
/// as `shop.subscription_paid_after_refund`); its subscription is revoked if it wasn't yet.
/// An order that isn't for `product` (the configured subscription product), in the checkout's
/// currency and for more than nothing grants nothing either (`shop.subscription_mismatch`).
/// One that arrives after a newer state of its subscription gives its time and leaves the state.
/// A renewal at Stripe that arrives before the checkout its subscription started with is answered
/// 503 (`super::stripe` then reads that checkout and tries again): its account, its trial and what it
/// moved come with the start.
pub async fn order_paid(
    state: &AppState,
    conn: &mut PgConnection,
    data: &Value,
    products: Products<'_>,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    let Some(sub_id) = subscription_id(data) else {
        tracing::debug!("polar subscription order without a subscription; ignored");
        return Ok(());
    };
    let free_update = data["billing_reason"].as_str() == Some("subscription_update")
        && data["total_amount"].as_i64().is_none_or(|t| t <= 0);
    if data["billing_reason"].as_str() == Some("purchase") || free_update {
        tracing::debug!(subscription = %sub_id, "polar order grants no subscription time; ignored");
        return Ok(());
    }
    let Some(order_id) = data["id"].as_str() else {
        return Ok(());
    };
    let Some(row) = row_of(conn, sub_id, data["checkout_id"].as_str()).await? else {
        return unknown_subscription_paid(conn, data, sub_id, order_id, products).await;
    };
    if products.provider == "stripe"
        && row.polar_subscription_id.is_none()
        && data["billing_reason"].as_str() != Some("subscription_create")
        // One that isn't what we sell never starts: it's audited below, not sent again for ever.
        && matches_subscription(&row, products, data).is_ok()
    {
        tracing::warn!(order = %order_id, subscription = %sub_id, checkout = %row.checkout_id, "a renewal arrived before its subscription's start; it has to be sent again");
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "order_not_ready",
            "This subscription hasn't started yet. Retry the payment later.",
        ));
    }
    if db::was_refunded(conn, order_id).await.map_err(db_error)? {
        return paid_after_refund(conn, &row, sub_id, order_id, after).await;
    }
    let free = row.trial_code_id.is_some()
        || row.campaign_id.is_some()
        || row.status == "trialing"
        || row.put_off_from().is_some();
    if free && data["total_amount"].as_i64() == Some(0) {
        // The order of free time's start, if the provider makes one: of a free trial, whose days
        // the `trialing` subscription event gives, or of a charge put off for days given already
        // (ADR 0117). Nothing was paid and nothing is wrong.
        tracing::debug!(order = %order_id, "order of free time's start; ignored");
        return Ok(());
    }
    if let Err(why) = matches_subscription(&row, products, data) {
        tracing::warn!(order = %order_id, why, "polar subscription order doesn't match; nothing granted");
        if data["total_amount"].as_i64().is_some_and(|t| t > 0) {
            // Staff see it and can give it back.
            remember_payment(conn, &row, sub_id, order_id, data, false).await?;
        }
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.subscription_mismatch",
                "account",
                &ids::to_text(row.account_id),
            )
            .change(
                None,
                Some(json!({
                    "polar_order_id": order_id,
                    "polar_subscription_id": sub_id,
                    "reason": why,
                    "product_id": data["product_id"],
                    "currency": data["currency"],
                    "total_amount": data["total_amount"],
                })),
            ),
        )
        .await;
    }
    if row.status == db::MOVED {
        if !paid_past_move(&row, data) {
            // Paid before the move and only heard of now: it bought the time that was moved.
            return grant_paid(state, conn, &row, sub_id, order_id, data, products).await;
        }
        // Renewed there although it was moved: nothing is granted, and it is ended again.
        after.push(Revoke {
            provider: row.provider.clone(),
            account: row.account_id,
            subscription: sub_id.to_owned(),
            polar_order_id: order_id.to_owned(),
            reason: "moved",
        });
        return duplicate_paid(conn, &row, sub_id, order_id, data, None).await;
    }
    if row.status == db::DUPLICATE {
        // A renewal of a second subscription whose revoke hasn't gone through: asked again.
        after.push(Revoke {
            provider: row.provider.clone(),
            account: row.account_id,
            subscription: sub_id.to_owned(),
            polar_order_id: order_id.to_owned(),
            reason: "duplicate_subscription",
        });
        return duplicate_paid(conn, &row, sub_id, order_id, data, None).await;
    }
    if row.polar_subscription_id.is_none()
        && let Some(from) = row.moves_from
    {
        // A move whose checkout charged at once instead of starting free: what was paid is
        // granted below, after the time the old subscription paid for.
        take_over(conn, &row, from, sub_id, None, after).await?;
    }
    if row.polar_subscription_id.is_none()
        && let Some(live) = db::other_live(conn, row.account_id, row.id)
            .await
            .map_err(db_error)?
    {
        // The first payment of a second subscription (an older checkout paid, or two at once):
        // one account renews once. This one grants nothing and is revoked at Polar.
        let mut seen = seen(&row, sub_id, &data["subscription"], data);
        db::DUPLICATE.clone_into(&mut seen.status);
        seen.cancel_at_period_end = false;
        db::record(conn, row.id, &seen).await.map_err(db_error)?;
        after.push(Revoke {
            provider: row.provider.clone(),
            account: row.account_id,
            subscription: sub_id.to_owned(),
            polar_order_id: order_id.to_owned(),
            reason: "duplicate_subscription",
        });
        return duplicate_paid(
            conn,
            &row,
            sub_id,
            order_id,
            data,
            live.polar_subscription_id.as_deref(),
        )
        .await;
    }
    let stale = is_behind(&row, data);
    let seen = seen(&row, sub_id, &data["subscription"], data);
    if !stale {
        db::record(conn, row.id, &seen).await.map_err(db_error)?;
    }
    grant_paid(state, conn, &row, sub_id, order_id, data, products).await
}

/// Whether an order of a moved subscription pays for time after the time that was moved (the row
/// keeps the end it had then).
fn paid_past_move(row: &PolarSubscriptionRow, data: &Value) -> bool {
    at(&data["subscription"]["current_period_end"])
        .zip(row.current_period_end)
        .is_some_and(|(paid, moved)| paid > moved + chrono::Duration::hours(1))
}

/// What a paid order of `row` that matched gives: its time, its plan and the rewards. `row` is as
/// it was before this order: one that arrives after a newer state leaves that state.
async fn grant_paid(
    state: &AppState,
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    sub_id: &str,
    order_id: &str,
    data: &Value,
    products: Products<'_>,
) -> ApiResult<()> {
    let stale = is_behind(row, data);
    let period_end = at(&data["subscription"]["current_period_end"]);
    if row.polar_subscription_id.is_none()
        && let Some(code) = row.trial_code_id
    {
        // A trial checkout whose first period was paid: Polar gave no trial (it gives one per
        // customer when its trial-abuse setting is on). The order adds the paid time below;
        // the code gives the rest and its use is counted.
        crate::codes::trial_completed(state, conn, row.account_id, code, None).await?;
    }
    if row.polar_subscription_id.is_none() && !stale {
        db::stop_if_closed(conn, row.account_id, sub_id)
            .await
            .map_err(db_error)?;
        // Promised not to renew: that holds for a first period that was paid, too.
        if row.auto_renew == Some(false) {
            let reason = "trial_no_renew";
            db::queue_revoke(conn, row.account_id, sub_id, reason, "cancel", None)
                .await
                .map_err(db_error)?;
        }
    }
    if row.polar_subscription_id.is_none()
        && let Some(campaign) = row.campaign_id
    {
        // A campaign's trial checkout whose first month was paid: Polar gave no trial. The
        // order adds the paid time below; the claim is marked as claimed by payment.
        crate::campaigns::paid_instead(conn, row.account_id, campaign, sub_id, &row.checkout_id)
            .await?;
    }
    // The plan follows the ordered product (a switch in Polar's portal shows here).
    let plan = plan_of_order(row, products, data);
    if let Some(ordered) = ordered_product(data).filter(|_| !stale) {
        db::set_plan(conn, row.id, plan, ordered)
            .await
            .map_err(db_error)?;
    }
    remember_payment(conn, row, sub_id, order_id, data, true).await?;
    let granted = if data["billing_reason"].as_str() == Some("subscription_update") {
        // A paid plan change: the time up to Polar's new period end (ADR 0053). Polar's
        // proration isn't verified against the live API.
        match period_end {
            Some(end) => {
                subscriptions::extend_polar_order(conn, row.account_id, order_id, sub_id, end).await
            }
            None => Ok(None),
        }
    } else {
        subscriptions::grant_polar_order(
            conn,
            row.account_id,
            order_id,
            sub_id,
            at(&data["subscription"]["current_period_start"]),
            period_end,
            plan,
        )
        .await
    };
    let Some(period) = granted.map_err(db_error)? else {
        tracing::info!(order = %order_id, "polar subscription order granted before; ignored");
        return Ok(());
    };
    // The launched subscriber rewards the account qualifies for, at once (ADR 0050).
    let rewards = crate::subscriber_rewards::give_now(conn, row.account_id).await?;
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
                "plan": plan.as_str(),
                "starts_at": time(period.starts_at),
                "ends_at": time(period.ends_at),
                "subscriber_rewards": rewards,
            })),
        ),
    )
    .await
}

/// A checkout made to take over subscription `from` has started `sub_id` (ADR 0105): the old one
/// is marked `moved` and revoked at its provider once this has committed; the time it paid for
/// stays. `false`, with nothing changed, when it isn't live any more, or is paid for past
/// `free_until` by now (a change of plan there), so both would be paid for the same time.
async fn take_over(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    from: Uuid,
    sub_id: &str,
    free_until: Option<DateTime<Utc>>,
    after: &mut Vec<Revoke>,
) -> ApiResult<bool> {
    let Some(old) = db::lock(conn, from).await.map_err(db_error)? else {
        return Ok(false);
    };
    // A charge put off for free days while the checkout was open isn't paid time (ADR 0117): the
    // days are the account's, and the new subscription waits for them in turn.
    let put_off = old.put_off_from();
    let paid_until = put_off.or(old.current_period_end);
    let paid_longer = free_until
        .zip(paid_until)
        .is_some_and(|(free, paid)| paid > free + chrono::Duration::days(1));
    let Some(old_id) = old
        .polar_subscription_id
        .filter(|_| db::LIVE.contains(&old.status.as_str()) && !paid_longer)
    else {
        return Ok(false);
    };
    db::set_moved(conn, old.id).await.map_err(db_error)?;
    if let Some((from, to)) = put_off.zip(free_until) {
        charge_dates::carry_over(conn, row.id, from, to)
            .await
            .map_err(db_error)?;
    }
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.subscription_moved",
            "account",
            &ids::to_text(row.account_id),
        )
        .change(
            Some(json!({ "provider": old.provider, "polar_subscription_id": old_id })),
            Some(json!({
                "provider": row.provider,
                "polar_subscription_id": sub_id,
                "first_payment_at": free_until.map(time),
            })),
        ),
    )
    .await?;
    after.push(Revoke {
        provider: old.provider,
        account: old.account_id,
        subscription: old_id,
        polar_order_id: String::new(),
        reason: "moved",
    });
    Ok(true)
}

/// The first event of a subscription that takes over another: `trialing` until the time paid for
/// at the old provider ends. When there is nothing to take over any more, the new one is ended
/// before it ever charges.
async fn move_started(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    from: Uuid,
    sub_id: &str,
    data: &Value,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    if data["status"].as_str() != Some("trialing") {
        return Ok(());
    }
    let mut seen = seen(row, sub_id, data, data);
    let free_until = at(&data["trial_end"]);
    if take_over(conn, row, from, sub_id, free_until, after).await? {
        db::record(conn, row.id, &seen).await.map_err(db_error)?;
        // An account that was closed while the checkout was open doesn't renew at the new one
        // either.
        db::stop_if_closed(conn, row.account_id, sub_id)
            .await
            .map_err(db_error)?;
        // The days of the campaign it was moved with (ADR 0106): what is free past the time the
        // old one ran for.
        let ran_until = db::lock(conn, from)
            .await
            .map_err(db_error)?
            .and_then(|old| {
                let end = old.current_period_end?;
                let put_off = free_until.is_some_and(|free| end > free);
                Some(old.put_off_from().filter(|_| put_off).unwrap_or(end))
            });
        if let Some((campaign, (ran_until, free_until))) =
            row.campaign_id.zip(ran_until.zip(free_until))
        {
            let moved = crate::campaigns::Moved {
                subscription: sub_id,
                checkout: &row.checkout_id,
                ran_until,
                free_until,
            };
            crate::campaigns::moved(conn, row.account_id, campaign, moved).await?;
        }
        if let Some(free_until) = free_until.filter(|_| !seen.cancel_at_period_end) {
            subscriptions::cover_renewal(conn, row.account_id, free_until)
                .await
                .map_err(db_error)?;
        }
        // Days that came while the checkout was open.
        charge_dates::ask(conn, row.account_id)
            .await
            .map_err(db_error)?;
        return Ok(());
    }
    db::DUPLICATE.clone_into(&mut seen.status);
    seen.cancel_at_period_end = false;
    db::record(conn, row.id, &seen).await.map_err(db_error)?;
    after.push(Revoke {
        provider: row.provider.clone(),
        account: row.account_id,
        subscription: sub_id.to_owned(),
        polar_order_id: String::new(),
        reason: "nothing_to_move",
    });
    Ok(())
}

/// Keeps a paid subscription order, so staff see it and can refund it from the site (once per
/// Polar order). One without a readable amount or currency isn't kept (logged): it can still be
/// refunded in Polar's dashboard.
async fn remember_payment(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    sub_id: &str,
    order_id: &str,
    data: &Value,
    granted: bool,
) -> ApiResult<()> {
    let currency = data["currency"]
        .as_str()
        .map(str::to_ascii_uppercase)
        .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()));
    let (Some(amount), Some(currency)) =
        (data["total_amount"].as_i64().filter(|a| *a >= 0), currency)
    else {
        tracing::warn!(order = %order_id, "polar subscription payment without amount or currency; not listed for staff");
        return Ok(());
    };
    let reason = data["billing_reason"].as_str().and_then(status_word);
    db::record_payment(
        conn,
        db::NewPayment {
            provider: &row.provider,
            polar_order_id: order_id,
            polar_subscription_id: sub_id,
            account: row.account_id,
            amount_cents: amount,
            currency: &currency,
            billing_reason: reason,
            granted,
        },
    )
    .await
    .map_err(db_error)
}

/// Ends a row of ours at Polar's side too: marked revoked here, and queued for Polar once the
/// webhook has committed. Nothing when it was revoked here already.
async fn revoke_row(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    sub_id: &str,
    order_id: &str,
    reason: &'static str,
    after: &mut Vec<Revoke>,
) -> ApiResult<bool> {
    if row.status == "revoked" {
        return Ok(false);
    }
    let mut seen = seen(row, sub_id, &Value::Null, &Value::Null);
    "revoked".clone_into(&mut seen.status);
    seen.cancel_at_period_end = false;
    db::record(conn, row.id, &seen).await.map_err(db_error)?;
    after.push(Revoke {
        provider: row.provider.clone(),
        account: row.account_id,
        subscription: sub_id.to_owned(),
        polar_order_id: order_id.to_owned(),
        reason,
    });
    Ok(true)
}

/// A paid order of a subscription no row names. Another product's (the organisation sells
/// other things) is ignored. One whose product is ours or whose metadata says it is a cyex.tv
/// subscription (its account was erased, or its checkout never saved) is audited for staff
/// (`shop.subscription_order_unknown`): money was taken and nothing granted.
async fn unknown_subscription_paid(
    conn: &mut PgConnection,
    data: &Value,
    sub_id: &str,
    order_id: &str,
    products: Products<'_>,
) -> ApiResult<()> {
    let ordered = ordered_product(data);
    let tagged = data["metadata"]["cyex_tv_kind"].as_str() == Some("subscription")
        || data["subscription"]["metadata"]["cyex_tv_kind"].as_str() == Some("subscription");
    if !tagged && !products.contains(ordered) {
        tracing::debug!(subscription = %sub_id, "polar subscription isn't one of ours; ignored");
        return Ok(());
    }
    tracing::warn!(order = %order_id, subscription = %sub_id, "polar order of a subscription we don't know; nothing granted");
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.subscription_order_unknown",
            "polar_subscription",
            sub_id,
        )
        .change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "polar_subscription_id": sub_id,
                "reason": data["billing_reason"],
                "product_id": ordered,
                "total_amount": data["total_amount"],
                "currency": data["currency"],
                // Unsigned: a hint for staff, never what finds an account.
                "tagged_account": data["metadata"]["cyex_tv_account_id"],
            })),
        ),
    )
    .await
}

/// A paid order of an account's second subscription: nothing granted; audited with what was
/// paid, for staff to refund (`shop.subscription_duplicate`).
async fn duplicate_paid(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    sub_id: &str,
    order_id: &str,
    data: &Value,
    live: Option<&str>,
) -> ApiResult<()> {
    tracing::warn!(order = %order_id, subscription = %sub_id, "second polar subscription of an account paid; nothing granted");
    remember_payment(conn, row, sub_id, order_id, data, false).await?;
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.subscription_duplicate",
            "account",
            &ids::to_text(row.account_id),
        )
        .change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "polar_subscription_id": sub_id,
                "live_subscription_id": live,
                "total_amount": data["total_amount"],
                "currency": data["currency"],
                "refund": "by_staff",
            })),
        ),
    )
    .await
}

/// `order.paid` for an order Polar had refunded in full before: nothing is granted.
async fn paid_after_refund(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    sub_id: &str,
    order_id: &str,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    let revoking = revoke_row(conn, row, sub_id, order_id, "polar_refund", after).await?;
    tracing::warn!(order = %order_id, "polar subscription order paid after its refund; nothing granted");
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.subscription_paid_after_refund",
            "account",
            &ids::to_text(row.account_id),
        )
        .change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "polar_subscription_id": sub_id,
                "revoke": if revoking { "pending" } else { "not_needed" },
            })),
        ),
    )
    .await
}

/// A full refund of a subscription order whose payment wasn't handled here yet (events arrive in
/// any order, and a failed `order.paid` is retried later): the order is remembered so its
/// payment grants nothing, and a subscription of ours is revoked. Another product's is ignored.
async fn refunded_before_payment(
    conn: &mut PgConnection,
    data: &Value,
    order_id: &str,
    row: Option<PolarSubscriptionRow>,
    products: Products<'_>,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    let sub_id = subscription_id(data);
    let ordered = ordered_product(data);
    if row.is_none() && !products.contains(ordered) {
        tracing::debug!(order = %order_id, "polar refund names no subscription of ours; ignored");
        return Ok(());
    }
    if !db::remember_refund(conn, order_id, sub_id)
        .await
        .map_err(db_error)?
    {
        return Ok(());
    }
    let mut revoke = "not_needed";
    if let (Some(row), Some(sub_id)) = (row.as_ref(), sub_id)
        && revoke_row(conn, row, sub_id, order_id, "polar_refund", after).await?
    {
        revoke = "pending";
    }
    let (kind, target) = match &row {
        Some(row) => ("account", ids::to_text(row.account_id)),
        None => ("polar_order", order_id.to_owned()),
    };
    record_audit(
        conn,
        None,
        Audit::new("shop.subscription_refunded_unpaid", kind, &target).change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "polar_subscription_id": sub_id,
                "revoke": revoke,
            })),
        ),
    )
    .await
}

/// `subscription.updated`, `.canceled`, `.uncanceled` and `.revoked`: the row follows Polar. A
/// cancel never touches paid time (periods stay); an unknown subscription is ignored, and so is
/// an event older (Polar's `modified_at`) than the state already stored.
pub async fn subscription_event(
    state: &AppState,
    conn: &mut PgConnection,
    event_type: &str,
    data: &Value,
    products: Products<'_>,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    let Some(sub_id) = data["id"].as_str() else {
        return Ok(());
    };
    let Some(row) = db::lock_by_subscription(conn, sub_id)
        .await
        .map_err(db_error)?
    else {
        // A subscription we don't know by its ID yet is a code's free trial starting, when its
        // checkout is one we made for a code (found by the stored checkout ID only).
        if let Some(checkout) = data["checkout_id"].as_str()
            && let Some(row) = db::lock_by_checkout(conn, checkout)
                .await
                .map_err(db_error)?
                .filter(|r| {
                    r.polar_subscription_id.is_none()
                        && (r.trial_code_id.is_some()
                            || r.campaign_id.is_some()
                            || r.moves_from.is_some())
                })
        {
            // Told late, it may be something else by now: the start counts as it was, then the
            // row follows what it is.
            let mut start = data.clone();
            if data["started_trialing"].as_bool() == Some(true) {
                start["status"] = json!("trialing");
            }
            // With a code's free days it is a trial that takes the old one over (ADR 0112).
            if let Some(from) = row.moves_from.filter(|_| row.trial_code_id.is_none()) {
                move_started(conn, &row, from, sub_id, &start, after).await?;
            } else {
                trial_started(state, conn, &row, sub_id, &start, after).await?;
            }
            return since_start(conn, row.id, sub_id, data).await;
        }
        tracing::debug!(subscription = %sub_id, "polar subscription isn't one of ours; ignored");
        return Ok(());
    };
    // Taken over by another provider's: it stays as it was when it moved.
    if row.status == db::MOVED {
        return Ok(());
    }
    if is_stale(&row, data) {
        tracing::info!(subscription = %sub_id, event_type, "polar subscription event older than the stored state; ignored");
        return Ok(());
    }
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
    // A second subscription stays marked as one: never live again here.
    if row.status == db::DUPLICATE {
        db::DUPLICATE.clone_into(&mut seen.status);
    }
    // The scheduled plan change as Polar holds it (a cancel leaves it as reported).
    seen.pending = pending_of(data, products);
    db::record(conn, row.id, &seen).await.map_err(db_error)?;
    stop_failed(conn, &row, &seen).await?;
    // Resumed, on the site or in the provider's portal: it has to last until the next payment.
    if row.cancel_at_period_end
        && !seen.cancel_at_period_end
        && matches!(seen.status.as_str(), "active" | "trialing")
        && let Some(renews_at) = seen.current_period_end.or(row.current_period_end)
    {
        subscriptions::cover_renewal(conn, row.account_id, renews_at)
            .await
            .map_err(db_error)?;
        // The provider's portal lets it be resumed for an account that is closed here, too.
        db::stop_if_closed(conn, row.account_id, sub_id)
            .await
            .map_err(db_error)?;
        // Days that came while it was set to end.
        charge_dates::ask(conn, row.account_id)
            .await
            .map_err(db_error)?;
    }
    // A switch that applied: Polar's subscription now names the other plan's product. The row
    // follows it here, not only with the next paid order, so the page and the next renewal's
    // period agree on the plan.
    if let Some(product) = data["product_id"].as_str()
        && row.product_id.as_deref() != Some(product)
        && let Some(plan) = products.plan_of(product)
    {
        db::set_plan(conn, row.id, plan, product)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// Records what a subscription whose start was just handled is by now, when that is no longer a
/// trial (`data` is its present state). One that didn't become this account's live one stays as
/// it was marked.
async fn since_start(
    conn: &mut PgConnection,
    row: Uuid,
    sub_id: &str,
    data: &Value,
) -> ApiResult<()> {
    let Some(row) = db::lock(conn, row)
        .await
        .map_err(db_error)?
        .filter(|r| r.status == "trialing" && r.polar_subscription_id.as_deref() == Some(sub_id))
    else {
        return Ok(());
    };
    let seen = seen(&row, sub_id, data, data);
    if seen.status == row.status {
        return Ok(());
    }
    db::record(conn, row.id, &seen).await.map_err(db_error)?;
    stop_failed(conn, &row, &seen).await
}

/// A payment that has just failed is tried again for weeks: nobody can stop that for an account
/// that was closed, so its subscription is ended.
async fn stop_failed(
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    seen: &Seen,
) -> ApiResult<()> {
    if db::PAYMENT_FAILED.contains(&seen.status.as_str()) && seen.status != row.status {
        db::stop_if_closed(conn, row.account_id, &seen.polar_subscription_id)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// The days of a trial as Polar set it (`trial_end` after `trial_start`, or after now), rounded
/// to whole days and kept within Polar's longest trial. `None` when Polar names no end.
pub fn trial_length(sub: &Value, now: DateTime<Utc>) -> Option<i32> {
    let end = at(&sub["trial_end"])?;
    let start = at(&sub["trial_start"]).unwrap_or(now);
    let hours = (end - start).num_hours();
    let days = (hours + 12).div_euclid(24);
    let max = i64::from(crate::polar::TRIAL_DAYS_MAX);
    i32::try_from(days.clamp(1, max)).ok()
}

/// The first event of a subscription a code's trial checkout started. While it is `trialing`,
/// the row takes Polar's subscription ID and the code gives its rewards and the trial's days
/// (once: later events find the row by that ID). Any other status is left to the first paid
/// order. A second subscription of the account grants nothing and is revoked at Polar.
async fn trial_started(
    state: &AppState,
    conn: &mut PgConnection,
    row: &PolarSubscriptionRow,
    sub_id: &str,
    data: &Value,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    if data["status"].as_str() != Some("trialing") {
        tracing::debug!(subscription = %sub_id, "polar subscription of a trial checkout isn't trialing; left to its first order");
        return Ok(());
    }
    if row.trial_code_id.is_none() && row.campaign_id.is_none() {
        return Ok(());
    }
    let mut seen = seen(row, sub_id, data, data);
    if let Some(from) = row.moves_from {
        // Nothing to take over when that one ended meanwhile: the trial starts all the same. When it
        // can't be taken over it is still live, and this one is the second below.
        take_over(conn, row, from, sub_id, at(&data["trial_end"]), after).await?;
    }
    if let Some(live) = db::other_live(conn, row.account_id, row.id)
        .await
        .map_err(db_error)?
    {
        db::DUPLICATE.clone_into(&mut seen.status);
        seen.cancel_at_period_end = false;
        db::record(conn, row.id, &seen).await.map_err(db_error)?;
        if row.trial_code_id.is_some() {
            crate::codes::trial_expired(conn, &row.checkout_id).await?;
        }
        after.push(Revoke {
            provider: row.provider.clone(),
            account: row.account_id,
            subscription: sub_id.to_owned(),
            polar_order_id: String::new(),
            reason: "duplicate_subscription",
        });
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.subscription_duplicate",
                "account",
                &ids::to_text(row.account_id),
            )
            .change(
                None,
                Some(json!({
                    "polar_subscription_id": sub_id,
                    "live_subscription_id": live.polar_subscription_id,
                    "trial": true,
                })),
            ),
        )
        .await;
    }
    db::record(conn, row.id, &seen).await.map_err(db_error)?;
    let days = trial_length(data, Utc::now());
    if let Some(campaign) = row.campaign_id {
        return crate::campaigns::trial_started(
            state,
            conn,
            row.account_id,
            campaign,
            crate::campaigns::StartedTrial {
                subscription: sub_id,
                checkout: &row.checkout_id,
                days,
                ends_at: at(&data["trial_end"]),
                head_days: row.trial_head_days,
                auto_renew: row.auto_renew,
            },
        )
        .await;
    }
    let Some(code) = row.trial_code_id else {
        return Ok(());
    };
    // The provider's trial less the time the account had before it: the code's own days.
    let own = crate::campaigns::trial_days_given(days, row.trial_head_days, None);
    let given = crate::codes::trial_completed(state, conn, row.account_id, code, Some(own)).await?;
    if row.trial_head_days.is_some_and(|head| head > 0)
        && let Some(until) = at(&data["trial_end"])
    {
        subscriptions::round_up_to(conn, row.account_id, until)
            .await
            .map_err(db_error)?;
    }
    // A batch made with renewal off (ADR 0056): Polar is asked to end the subscription with the
    // trial, whether or not the code still gave anything. The renewal promised at checkout
    // decides (a later change to the batch doesn't); rows from before it was stored follow the
    // batch, and an unknown one doesn't renew. The person can turn renewal on again from their
    // subscription page.
    let renews = match row.auto_renew {
        Some(renews) => renews,
        None => cyex_tv_db::codes::auto_renew_of_code(conn, code)
            .await
            .map_err(db_error)?
            .unwrap_or(false),
    };
    if renews {
        db::stop_if_closed(conn, row.account_id, sub_id)
            .await
            .map_err(db_error)?;
        if let Some(charged_at) = at(&data["trial_end"]) {
            subscriptions::cover_renewal(conn, row.account_id, charged_at)
                .await
                .map_err(db_error)?;
        }
        charge_dates::ask(conn, row.account_id)
            .await
            .map_err(db_error)?;
    } else {
        db::queue_revoke(
            conn,
            row.account_id,
            sub_id,
            "trial_no_renew",
            "cancel",
            None,
        )
        .await
        .map_err(db_error)?;
    }
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.subscription_trial_started",
            "account",
            &ids::to_text(row.account_id),
        )
        .change(
            None,
            Some(json!({
                "polar_subscription_id": sub_id,
                "code_id": ids::to_text(code),
                "days": own,
                "trial_head_days": row.trial_head_days,
                "trial_end": data["trial_end"],
                "given": given,
                "auto_renew": renews,
            })),
        ),
    )
    .await
}

/// A subscription to revoke at Polar once the webhook's transaction is committed: no call to
/// Polar is made while it holds its rows.
#[derive(Clone, Debug)]
pub struct Revoke {
    pub provider: String,
    pub account: Uuid,
    pub subscription: String,
    pub polar_order_id: String,
    /// Why (`polar_refund`, ...), for the audit row.
    pub reason: &'static str,
}

/// How long the webhook waits for Polar to revoke a subscription before it answers anyway.
const REVOKE_WAIT: Duration = Duration::from_secs(5);

/// How long the worker leaves a revoke to the webhook that asked for it.
const REVOKE_HEAD_START: chrono::Duration = chrono::Duration::minutes(1);

/// Queues each revoke for the worker in the webhook's own transaction, so none is lost when the api
/// stops right after it: the event counts as handled then and isn't sent again. The webhook tries
/// first ([`revoke_after_commit`]) and takes back the job of what it got done.
pub async fn queue_revokes(
    conn: &mut PgConnection,
    list: Vec<Revoke>,
) -> ApiResult<Vec<(Revoke, i64)>> {
    let mut queued = Vec::with_capacity(list.len());
    for revoke in list {
        let job = db::queue_revoke_at(
            conn,
            &revoke.provider,
            revoke.account,
            &revoke.subscription,
            revoke.reason,
            "revoke",
            Some(revoke.polar_order_id.as_str()).filter(|id| !id.is_empty()),
            REVOKE_HEAD_START,
        )
        .await
        .map_err(db_error)?;
        queued.push((revoke, job));
    }
    Ok(queued)
}

/// Revokes at the provider what the committed webhook asked for, then records each outcome
/// (`shop.subscription_revoke`) in a short transaction of its own. No database connection is
/// held while Polar answers. Errors here are logged, not returned: the event is handled and
/// Polar shouldn't send it again.
pub async fn revoke_after_commit(state: &AppState, list: Vec<(Revoke, i64)>) {
    for (revoke, job) in list {
        let outcome = match Merchant::named(state, &revoke.provider) {
            None if revoke.provider == "stripe" => "stripe_not_set_up",
            None => "polar_not_set_up",
            Some(merchant) => {
                match tokio::time::timeout(REVOKE_WAIT, merchant.revoke(&revoke.subscription)).await
                {
                    Ok(Ok(())) => "revoked",
                    // Already ended there.
                    // Stripe keeps the ended ones, so there it means another account or mode.
                    Ok(Err(err))
                        if revoke.provider == "polar"
                            && err.answer().is_some_and(|(status, _)| status == 404) =>
                    {
                        "already_gone"
                    }
                    Ok(Err(err)) if err.already_canceled() => "already_canceled",
                    Ok(Err(err)) => {
                        tracing::error!(error = %err, subscription = %revoke.subscription, "revoking a subscription failed");
                        "failed"
                    }
                    Err(_) => {
                        tracing::error!(subscription = %revoke.subscription, "revoking a subscription timed out");
                        "timed_out"
                    }
                }
            }
        };
        if let Err(err) = record_revoke(state, &revoke, job, outcome).await {
            tracing::error!(error = ?err, subscription = %revoke.subscription, outcome, "recording a polar revoke failed");
        }
    }
}

async fn record_revoke(
    state: &AppState,
    revoke: &Revoke,
    job: i64,
    outcome: &str,
) -> ApiResult<()> {
    let mut tx = state.db.begin().await.map_err(sqlx_error)?;
    // Not done: the worker tries again until the provider answers.
    let retry = !matches!(outcome, "revoked" | "already_gone");
    if !retry {
        db::unqueue_revoke(&mut tx, job).await.map_err(db_error)?;
    }
    record_audit(
        &mut tx,
        None,
        Audit::new(
            "shop.subscription_revoke",
            "account",
            &ids::to_text(revoke.account),
        )
        .change(
            None,
            Some(json!({
                "polar_subscription_id": revoke.subscription,
                "polar_order_id": revoke.polar_order_id,
                "reason": revoke.reason,
                "outcome": outcome,
                "retry": retry,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)
}

/// `order.refunded` of a subscription order, refunded in full: its period ends now and the
/// subscription is to be revoked at Polar so it doesn't renew (after the commit; see
/// [`revoke_after_commit`]). Time the other orders paid for, and gifted time, stays and moves up
/// so no gap is left (`subscriptions::end_polar_order`, ADR 0053). A partial refund changes
/// nothing. When Polar can't be told, the period is still ended: a refunded buyer doesn't keep
/// the time.
///
/// A full refund that arrives before the order's payment was handled here is remembered, so the
/// payment grants nothing when it comes (`product`: the configured subscription product, which
/// also marks an order as ours before any row names it).
pub async fn order_refunded(
    conn: &mut PgConnection,
    data: &Value,
    products: Products<'_>,
    after: &mut Vec<Revoke>,
) -> ApiResult<()> {
    if data["status"].as_str() != Some("refunded") {
        return Ok(());
    }
    let Some(order_id) = data["id"].as_str() else {
        return Ok(());
    };
    // The subscription's row first, as `order_paid` takes it: a payment being handled at the same
    // time is done before its period is looked for.
    let checkout = data["checkout_id"].as_str();
    let row = match (subscription_id(data), checkout) {
        (Some(sub_id), _) => row_of(conn, sub_id, checkout).await?,
        (None, Some(checkout)) => db::lock_by_checkout(conn, checkout)
            .await
            .map_err(db_error)?,
        (None, None) => None,
    };
    // The payment staff see reads refunded from now on (whoever refunded it).
    db::mark_payment_refunded(conn, order_id)
        .await
        .map_err(db_error)?;
    let Some((account, subscription)) = subscriptions::end_polar_order(conn, order_id)
        .await
        .map_err(db_error)?
    else {
        return refunded_before_payment(conn, data, order_id, row, products, after).await;
    };
    let subscription = subscription.or_else(|| subscription_id(data).map(str::to_owned));
    let mut revoke = json!("not_needed");
    if let Some(sub_id) = subscription.as_deref() {
        let row = match row {
            Some(row) => Some(row),
            None => db::lock_by_subscription(conn, sub_id)
                .await
                .map_err(db_error)?,
        };
        let pending = match row {
            Some(row) => {
                // The one that took it over ends too, unless it has been paid for itself.
                if row.status == db::MOVED
                    && let Some(next) =
                        db::unpaid_successor(conn, row.id).await.map_err(db_error)?
                    && let Some(next_id) = next.polar_subscription_id.as_deref()
                {
                    revoke_row(conn, &next, next_id, order_id, "polar_refund", after).await?;
                    // And the free days of each move up to it (ADR 0106, 0112).
                    for campaign in db::campaigns_between(conn, row.id, next.id)
                        .await
                        .map_err(db_error)?
                    {
                        subscriptions::end_campaign(conn, account, campaign)
                            .await
                            .map_err(db_error)?;
                    }
                }
                revoke_row(conn, &row, sub_id, order_id, "polar_refund", after).await?
            }
            None => {
                after.push(Revoke {
                    provider: products.provider.to_owned(),
                    account,
                    subscription: sub_id.to_owned(),
                    polar_order_id: order_id.to_owned(),
                    reason: "polar_refund",
                });
                true
            }
        };
        if pending {
            revoke = json!("pending");
        }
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

/// A renewing subscription for tests.
#[cfg(test)]
pub(crate) fn test_subscription(currency: Option<&str>) -> PolarSubscriptionRow {
    let now = Utc::now();
    PolarSubscriptionRow {
        id: Uuid::nil(),
        account_id: Uuid::nil(),
        checkout_id: "checkout_1".into(),
        polar_subscription_id: Some("sub_1".into()),
        polar_customer_id: None,
        status: "active".into(),
        current_period_end: None,
        cancel_at_period_end: false,
        created_at: now,
        updated_at: now,
        currency: currency.map(str::to_owned),
        checkout_url: None,
        checkout_expires_at: None,
        polar_modified_at: None,
        plan: "monthly".into(),
        product_id: None,
        trial_code_id: None,
        pending_plan: None,
        pending_applies_at: None,
        campaign_id: None,
        auto_renew: None,
        trial_head_days: None,
        provider: "polar".into(),
        moves_from: None,
        charge_moved_from: None,
        charge_moved_to: None,
        charge_move_from: None,
        charge_move_to: None,
        charge_switch_to: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRODUCT: &str = "7c1d9a40-2b3e-4f56-8a07-1e9d3c5b6a21";

    use super::test_subscription as row;

    #[test]
    fn only_time_after_the_move_is_paid_twice() {
        let end = at(&json!("2027-01-20T10:00:00Z")).unwrap();
        let mut moved = row(None);
        moved.current_period_end = Some(end);
        let order = |end: &str| json!({ "subscription": { "current_period_end": end } });
        assert!(!paid_past_move(&moved, &order("2027-01-20T10:00:00Z")));
        assert!(paid_past_move(&moved, &order("2027-02-20T10:00:00Z")));
        assert!(!paid_past_move(&moved, &json!({})));
    }

    #[test]
    fn a_free_stretch_is_charged_at_its_end() {
        let sub = |status: &str| {
            json!({ "status": status, "current_period_end": "2027-02-01T10:00:00Z",
                "trial_end": "2027-03-03T10:00:00Z" })
        };
        let due = |status: &str| {
            let sub = sub(status);
            seen(&row(None), "sub_1", &sub, &sub).current_period_end
        };
        assert_eq!(due("trialing"), at(&json!("2027-03-03T10:00:00Z")));
        // A trial that is over stays named.
        assert_eq!(due("active"), at(&json!("2027-02-01T10:00:00Z")));
    }

    const YEARLY: &str = "0d4e2c8b-6f1a-4b3d-9e5c-2a7f8b1c3d90";

    #[test]
    fn a_pending_update_is_read_as_a_plan_and_a_date() {
        let both = Products {
            provider: "polar",
            monthly: Some(PRODUCT),
            yearly: Some(YEARLY),
        };
        // No key: the row keeps what it has.
        assert_eq!(pending_of(&json!({ "id": "s" }), both), None);
        // Null: cleared.
        assert_eq!(
            pending_of(&json!({ "pending_update": null }), both),
            Some(PendingSeen::default())
        );
        let sub = json!({ "pending_update": {
            "product_id": YEARLY, "applies_at": "2027-01-05T10:00:00Z" } });
        let seen = pending_of(&sub, both).unwrap();
        assert_eq!(seen.plan.as_deref(), Some("yearly"));
        assert_eq!(seen.applies_at, at(&json!("2027-01-05T10:00:00Z")));
        // A product that isn't a plan, or a seats-only update: nothing scheduled.
        let other = json!({ "pending_update": { "product_id": "elsewhere", "applies_at": "2027-01-05T10:00:00Z" } });
        assert_eq!(pending_of(&other, both), Some(PendingSeen::default()));
        let seats = json!({ "pending_update": { "product_id": null, "seats": 2 } });
        assert_eq!(pending_of(&seats, both), Some(PendingSeen::default()));
    }

    fn monthly() -> Products<'static> {
        Products {
            provider: "polar",
            monthly: Some(PRODUCT),
            yearly: None,
        }
    }

    #[test]
    fn a_subscription_order_has_to_be_ours_in_its_currency_and_paid() {
        let paid = |product: &str, currency: &str, total: i64| json!({ "product_id": product, "currency": currency, "total_amount": total });
        let eur = row(Some("EUR"));
        assert_eq!(
            matches_subscription(&eur, monthly(), &paid(PRODUCT, "eur", 300)),
            Ok(())
        );
        assert_eq!(
            matches_subscription(&eur, monthly(), &paid("cheaper", "eur", 100)),
            Err("another product")
        );
        assert_eq!(
            matches_subscription(&eur, monthly(), &paid(PRODUCT, "jpy", 300)),
            Err("another currency")
        );
        assert_eq!(
            matches_subscription(&eur, monthly(), &paid(PRODUCT, "eur", 0)),
            Err("nothing paid")
        );
        assert_eq!(
            matches_subscription(
                &eur,
                monthly(),
                &json!({ "product_id": PRODUCT, "currency": "eur" })
            ),
            Err("no amount")
        );
        assert_eq!(
            matches_subscription(
                &eur,
                Products {
                    provider: "polar",
                    monthly: None,
                    yearly: None,
                },
                &paid(PRODUCT, "eur", 300)
            ),
            Err("no subscription product set up")
        );
        // A row from before the currency was stored: not checked.
        assert_eq!(
            matches_subscription(&row(None), monthly(), &paid(PRODUCT, "usd", 300)),
            Ok(())
        );
    }

    #[test]
    fn either_plan_or_the_rows_own_product_is_accepted() {
        let paid = |product: &str| json!({ "product_id": product, "currency": "eur", "total_amount": 300 });
        let both = Products {
            provider: "polar",
            monthly: Some(PRODUCT),
            yearly: Some(YEARLY),
        };
        let eur = row(Some("EUR"));
        assert_eq!(matches_subscription(&eur, both, &paid(YEARLY)), Ok(()));
        assert_eq!(plan_of_order(&eur, both, &paid(YEARLY)), Plan::Yearly);
        assert_eq!(plan_of_order(&eur, both, &paid(PRODUCT)), Plan::Monthly);
        // A row made for a product no longer configured still takes its own product's orders,
        // with its stored plan.
        let mut old = row(Some("EUR"));
        old.product_id = Some("retired".into());
        "yearly".clone_into(&mut old.plan);
        assert_eq!(
            matches_subscription(
                &old,
                Products {
                    provider: "polar",
                    monthly: None,
                    yearly: None,
                },
                &paid("retired")
            ),
            Ok(())
        );
        assert_eq!(
            plan_of_order(
                &old,
                Products {
                    provider: "polar",
                    monthly: None,
                    yearly: None,
                },
                &paid("retired")
            ),
            Plan::Yearly
        );
        // Never another product, whatever the row says.
        assert_eq!(
            matches_subscription(&old, both, &paid("gift-product")),
            Err("another product")
        );
        assert!(!both.contains(None));
    }
    #[test]
    fn a_trials_length_is_what_polar_set_in_whole_days() {
        let now = DateTime::parse_from_rfc3339("2027-01-10T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let sub = |start: Option<&str>, end: Option<&str>| json!({ "trial_start": start, "trial_end": end });
        assert_eq!(
            trial_length(
                &sub(Some("2027-01-10T12:00:00Z"), Some("2027-01-24T12:00:05Z")),
                now
            ),
            Some(14)
        );
        // No start: from now. Under a day still counts as one.
        assert_eq!(
            trial_length(&sub(None, Some("2027-01-17T11:00:00Z")), now),
            Some(7)
        );
        assert_eq!(
            trial_length(&sub(None, Some("2027-01-10T13:00:00Z")), now),
            Some(1)
        );
        // Never more than Polar's longest trial, and none without an end.
        assert_eq!(
            trial_length(&sub(None, Some("2037-01-10T12:00:00Z")), now),
            Some(1000)
        );
        assert_eq!(trial_length(&sub(None, None), now), None);
    }

    #[test]
    fn older_subscription_events_are_stale() {
        let mut stored = row(None);
        let at = |t: &str| json!({ "modified_at": t });
        // Nothing stored yet, or nothing in the event: never stale.
        assert!(!is_stale(&stored, &at("2027-01-02T00:00:00Z")));
        stored.polar_modified_at = Some(
            DateTime::parse_from_rfc3339("2027-01-02T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
        );
        assert!(!is_stale(&stored, &json!({})));
        assert!(is_stale(&stored, &at("2027-01-01T23:59:59Z")));
        assert!(!is_stale(&stored, &at("2027-01-02T00:00:00Z")));
        assert!(!is_stale(&stored, &at("2027-01-03T00:00:00Z")));
        // Never modified: as old as the subscription itself.
        let new = json!({ "modified_at": null, "created_at": "2027-01-01T00:00:00Z" });
        assert!(is_stale(&stored, &new));
    }
}
