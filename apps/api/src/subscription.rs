//! The renewing subscription sold through Polar (ADR 0049), monthly or yearly (ADR 0053).
//! Subscribing, cancelling and resuming, and Polar's customer portal. The time it pays for is periods of the subscriber
//! plan (`cyex_tv_db::subscriptions`), added by Polar's signed webhook only (`shop::polar_sub`);
//! nothing here grants anything.
//!
//! Account editors (ADR 0014) act on the owner's subscription with the billing flags: reading
//! it needs either one; cancelling, resuming and switching the plan need `billing_subscription`;
//! starting one and Polar's customer portal need both, because Polar's checkout saves the card as
//! the account's payment method and its portal changes the card and cancels alike (Polar has no
//! portal limited to one or the other). What an editor does there is audited as
//! `subscription.editor_action`.
//!
//! Staff refund one payment (`refundSubscriptionPayment`, `subscriptions.refund`): this only asks
//! Polar for the refund and audits who asked; the subscription ends when Polar's
//! `order.refunded` arrives (`shop::polar_sub::order_refunded`), the one place that ends it.

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::polar_subscriptions::{self as db, PaymentRow, PolarSubscriptionRow};
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_db::{ids, shop as shop_db, subscriptions};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    BillingState, EditorPermission, GiftKind, GiftOffer, SubscriptionBilling, SubscriptionCheckout,
    SubscriptionOffer, SubscriptionPayment, SubscriptionPaymentStatus, SubscriptionPlan,
};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, require_any};
use crate::errors::{self, Audit, conflict, forbidden, parse_id, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::polar::Polar;
use crate::shop::{
    REFUND_RETRY_MINUTES, limited, polar_refund_error, polar_refused, provider_error,
    refund_reason, staff_rate_limited,
};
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

fn plan_unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "plan_unavailable",
        "That plan isn't available. Pick another one.",
    )
}

/// What a billing call needs from an account editor (ADR 0014).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BillingNeed {
    /// Reading where the subscription stands: either billing flag.
    Read,
    /// Cancelling, resuming and switching the plan: `billing_subscription`.
    Subscription,
    /// Starting one and Polar's customer portal: both flags (see the module notes).
    SubscriptionAndPayment,
}

impl BillingNeed {
    /// The flags a holder of `has` meets this need with.
    pub fn met_by(self, has: impl Fn(EditorPermission) -> bool) -> bool {
        let sub = has(EditorPermission::BillingSubscription);
        let pay = has(EditorPermission::BillingPayment);
        match self {
            Self::Read => sub || pay,
            Self::Subscription => sub,
            Self::SubscriptionAndPayment => sub && pay,
        }
    }

    fn refusal(self) -> &'static str {
        match self {
            Self::Read => {
                "Only the account owner and editors with a billing permission can see this."
            }
            Self::Subscription => {
                "Only the account owner and editors with Manage subscription can do this."
            }
            Self::SubscriptionAndPayment => {
                "Only the account owner and editors with Manage subscription and Manage payment methods can do this."
            }
        }
    }
}

/// Whose subscription the caller acts on: their own (no `owner`, or their own ID), or an
/// account they edit with the billing flags `need` asks for. `forbidden` otherwise, the same for
/// an account that doesn't exist.
pub async fn billing_subject(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Option<&str>,
    need: BillingNeed,
) -> ApiResult<Uuid> {
    let Some(raw) = owner.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(caller.account_id);
    };
    let owner = parse_id(raw)?;
    if owner == caller.account_id {
        return Ok(owner);
    }
    let mut held = Vec::new();
    for flag in [
        EditorPermission::BillingSubscription,
        EditorPermission::BillingPayment,
    ] {
        if crate::editors::has_flag(conn, owner, caller.account_id, flag).await? {
            held.push(flag);
        }
    }
    if need.met_by(|f| held.contains(&f)) {
        Ok(owner)
    } else {
        Err(forbidden(need.refusal()))
    }
}

/// Audits what an editor did to the owner's subscription; nothing for the owner's own calls.
async fn audit_editor(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    what: &str,
) -> ApiResult<()> {
    if owner == caller.account_id {
        return Ok(());
    }
    record_audit(
        conn,
        Some(caller.account_id),
        Audit::new(
            "subscription.editor_action",
            "account",
            &ids::to_text(owner),
        )
        .change(None, Some(json!({ "what": what, "via": "editor" }))),
    )
    .await
}

/// Polar's client, when Polar is the payment provider and has its token.
pub(crate) fn polar_ready(state: &AppState) -> Option<std::sync::Arc<Polar>> {
    if state.payment_provider != PaymentProvider::Polar {
        return None;
    }
    state.polar.clone().filter(|p| p.checkout_ready())
}

pub fn plan_of(plan: SubscriptionPlan) -> Plan {
    match plan {
        SubscriptionPlan::Monthly => Plan::Monthly,
        SubscriptionPlan::Yearly => Plan::Yearly,
    }
}

pub fn plan_view(plan: Plan) -> SubscriptionPlan {
    match plan {
        Plan::Monthly => SubscriptionPlan::Monthly,
        Plan::Yearly => SubscriptionPlan::Yearly,
    }
}

/// The Polar product a plan is sold as, when it is configured.
pub fn product_of(cfg: &crate::polar::PolarConfig, plan: Plan) -> Option<&str> {
    match plan {
        Plan::Monthly => cfg.subscription_product_id.as_deref(),
        Plan::Yearly => cfg.subscription_yearly_product_id.as_deref(),
    }
}

/// The plans set up, in order.
fn plans(polar: &Polar) -> Vec<Plan> {
    [Plan::Monthly, Plan::Yearly]
        .into_iter()
        .filter(|p| product_of(&polar.cfg, *p).is_some())
        .collect()
}

/// Polar's client and the product of `plan`, when that plan is set up. Without Polar or any
/// plan: `subscription_unavailable`; with another plan only: `plan_unavailable`.
fn setup(state: &AppState, plan: Plan) -> ApiResult<(std::sync::Arc<Polar>, String)> {
    let polar = polar_ready(state).ok_or_else(unavailable)?;
    if let Some(product) = product_of(&polar.cfg, plan) {
        let product = product.to_owned();
        return Ok((polar, product));
    }
    if plans(&polar).is_empty() {
        Err(unavailable())
    } else {
        Err(plan_unavailable())
    }
}

/// The plans and gifts on offer with Polar's prices (cached; the last known price when Polar
/// doesn't answer, else null: "price at checkout"). Fetched before any connection is taken,
/// every product at once.
#[derive(Clone, Debug, Default)]
pub struct Prices {
    offers: Vec<SubscriptionOffer>,
    gift_offers: Vec<GiftOffer>,
    /// Whether any plan is set up (subscribing is offered).
    available: bool,
}

pub async fn prices(state: &AppState) -> Prices {
    let Some(polar) = polar_ready(state) else {
        return Prices::default();
    };
    let plans = plans(&polar);
    let gifts: Vec<(GiftKind, &str)> = [
        (GiftKind::Month, polar.cfg.gift_month_product_id.as_deref()),
        (GiftKind::Year, polar.cfg.gift_year_product_id.as_deref()),
    ]
    .into_iter()
    .filter_map(|(kind, product)| product.map(|p| (kind, p)))
    .collect();
    let plan_prices = futures_util::future::join_all(
        plans
            .iter()
            .filter_map(|p| product_of(&polar.cfg, *p))
            .map(|product| polar.product_price(product)),
    );
    let gift_prices = futures_util::future::join_all(
        gifts
            .iter()
            .map(|(_, product)| polar.product_price(product)),
    );
    let (plan_prices, gift_prices) = tokio::join!(plan_prices, gift_prices);
    let offers = plans
        .iter()
        .zip(plan_prices)
        .map(|(plan, price)| SubscriptionOffer {
            plan: plan_view(*plan),
            price_cents: price.as_ref().map(|p| p.amount_cents),
            currency: price.map(|p| p.currency),
        })
        .collect();
    let gift_offers = gifts
        .iter()
        .zip(gift_prices)
        .map(|((kind, _), price)| {
            let k = crate::subscription_gifts::kind_of(*kind);
            GiftOffer {
                kind: *kind,
                months: u32::try_from(k.months()).unwrap_or(0),
                days: u32::try_from(k.days()).unwrap_or(0),
                price_cents: price.as_ref().map(|p| p.amount_cents),
                currency: price.map(|p| p.currency),
            }
        })
        .collect();
    Prices {
        offers,
        gift_offers,
        available: !plans.is_empty(),
    }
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

/// What the account page shows; prices from [prices], fetched before conn was taken.
pub async fn billing_of(
    conn: &mut PgConnection,
    account: Uuid,
    prices: Prices,
) -> ApiResult<SubscriptionBilling> {
    let row = db::latest_of_account(conn, account)
        .await
        .map_err(db_error)?;
    let paid_until = subscriptions::ends_at(conn, account)
        .await
        .map_err(db_error)?;
    let billing_state = state_of(row.as_ref());
    let live = !matches!(billing_state, BillingState::None | BillingState::Ended);
    // A scheduled switch shows only while the subscription renews, and only to the other plan.
    let pending = row
        .as_ref()
        .filter(|_| billing_state == BillingState::Active)
        .and_then(|r| {
            let next = Plan::from_db(r.pending_plan.as_deref()?);
            (next != Plan::from_db(&r.plan)).then_some((next, r.pending_applies_at))
        });
    Ok(SubscriptionBilling {
        available: prices.available,
        state: billing_state,
        paid_until: paid_until.map(time),
        renews_at: row
            .as_ref()
            .filter(|_| billing_state == BillingState::Active)
            .and_then(|r| r.current_period_end)
            .map(time),
        can_manage: row.as_ref().is_some_and(|r| r.polar_customer_id.is_some()),
        trial: live && row.as_ref().is_some_and(|r| r.status == "trialing"),
        plan: row
            .as_ref()
            .filter(|_| live)
            .map(|r| plan_view(Plan::from_db(&r.plan))),
        next_plan: pending.map(|(plan, _)| plan_view(plan)),
        next_plan_at: pending.and_then(|(_, at)| at).map(time),
        offers: prices.offers,
        gift_offers: prices.gift_offers,
    })
}

/// The most days staff give at once (`grantSubscription`).
pub const GRANT_DAYS_MAX: i32 = 3650;

/// `grantSubscription` (ADR 0055): staff with `subscriptions.grant` give an account days of the
/// subscriber plan, with no payment and no checkout. The days start after any time the account
/// has (like a code's or a gift's), the launched subscriber rewards it then qualifies for are
/// given at once, and who gave how much and why is audited. `subscription_limit_reached` when
/// the account would have more than ten years queued.
pub async fn grant_days(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    days: i32,
    reason: &str,
) -> ApiResult<cyex_tv_shared::model::AccountSubscription> {
    let account = crate::catalog::parse_id(account_id)?;
    if !(1..=GRANT_DAYS_MAX).contains(&days) {
        return Err(crate::errors::bad("bad_days", "Give 1 to 3.650 days."));
    }
    let reason = crate::cosmetics::reason(reason)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::SUBSCRIPTIONS_GRANT]).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if cyex_tv_db::accounts::get(&mut tx, account)
        .await
        .map_err(db_error)?
        .is_none_or(|a| a.deleted_at.is_some())
    {
        return Err(not_found());
    }
    let period = subscriptions::grant(
        &mut tx,
        account,
        days,
        subscriptions::Source {
            kind: "staff",
            code_id: None,
            batch_id: None,
        },
    )
    .await
    .map_err(db_error)?;
    // Checked after the grant, which holds the account's lock: two grants can't both fit.
    let now = Utc::now();
    if period.ends_at > now + chrono::Duration::days(crate::subscription_gifts::MAX_QUEUED_DAYS) {
        return Err(conflict(
            "subscription_limit_reached",
            "They would have more than ten years of subscription queued. Give fewer days.",
        ));
    }
    let rewards = crate::subscriber_rewards::give_now(&mut tx, account).await?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("subscription.granted", "account", &ids::to_text(account)).change(
            None,
            Some(json!({
                "id": ids::to_text(period.id),
                "days": days,
                "reason": reason,
                "starts_at": time(period.starts_at),
                "ends_at": time(period.ends_at),
                "subscriber_rewards": rewards,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    // A running period counts as the Subscriber role for every role limit: read them again.
    state.limits.forget(account);
    Ok(cyex_tv_shared::model::AccountSubscription {
        id: ids::to_text(period.id),
        plan: period.plan,
        state: if period.starts_at > now {
            cyex_tv_shared::model::SubscriptionState::Future
        } else {
            cyex_tv_shared::model::SubscriptionState::Current
        },
        starts_at: time(period.starts_at),
        ends_at: Some(time(period.ends_at)),
        source: period.source,
    })
}

/// `mySubscription`: yours, or with `account` that of an account you edit with a billing flag.
pub async fn billing(
    state: &AppState,
    caller: &Caller,
    account: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    let prices = prices(state).await;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(&mut conn, caller, account, BillingNeed::Read).await?;
    billing_of(&mut conn, account, prices).await
}

/// `startSubscriptionCheckout`: a Polar checkout for the product of `plan`. Nothing is granted
/// until Polar says the first payment went through. While the account's last checkout for the
/// same plan can still be paid (Polar's `expires_at`, with a margin), that one is handed out
/// again.
pub async fn start(
    state: &AppState,
    caller: &Caller,
    plan: SubscriptionPlan,
    owner: Option<&str>,
) -> ApiResult<SubscriptionCheckout> {
    let plan = plan_of(plan);
    let (polar, product) = setup(state, plan)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(
        &mut conn,
        caller,
        owner,
        BillingNeed::SubscriptionAndPayment,
    )
    .await?;
    if db::live_of_account(&mut conn, account)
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
    if let Some(open) = db::open_checkout_of_plan(&mut conn, account, plan, &product)
        .await
        .map_err(db_error)?
        && let Some(url) = open.checkout_url
    {
        return Ok(SubscriptionCheckout {
            transaction_id: open.checkout_id,
            checkout_url: url,
            provider: "polar".to_owned(),
            gift_id: None,
        });
    }
    // One payable checkout per account: a checkout of the other plan that Polar may still take
    // a payment for would let one account start two subscriptions. Polar has no call to close a
    // checkout, so the buyer finishes that one or lets it run out.
    if let Some(open) = db::payable_checkout_of_account(&mut conn, account)
        .await
        .map_err(db_error)?
        && (open.plan != plan.as_str()
            || open.product_id.as_deref() != Some(product.as_str())
            || open.trial_code_id.is_some()
            || open.campaign_id.is_some())
    {
        // A redeem code's free-trial checkout counts too (ADR 0055): it would start a
        // subscription of its own.
        return Err(conflict(
            "checkout_open",
            "You have another subscription checkout open. Finish it, or wait until it runs out (at most a day).",
        ));
    }
    // No connection is held while Polar answers.
    drop(conn);
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/me/subscription?checkout={{CHECKOUT_ID}}");
    let tagged = ids::to_text(account);
    let checkout = polar
        .create_subscription_checkout(&product, &tagged, &origin, &success)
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
        plan,
        product_id: &product,
        trial_code_id: None,
        campaign_id: None,
        auto_renew: None,
        trial_head_days: None,
    };
    let mut conn = errors::conn(state).await?;
    db::insert_pending(&mut conn, account, new)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, checkout = %checkout.id, "subscription checkout not saved");
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "checkout_failed",
                "Couldn't start checkout. You weren't charged. Try again in a moment.",
            )
        })?;
    audit_editor(&mut conn, caller, account, "checkout").await?;
    Ok(SubscriptionCheckout {
        transaction_id: checkout.id,
        checkout_url: url,
        provider: "polar".to_owned(),
        gift_id: None,
    })
}

/// `cancelSubscription` and `resumeSubscription`: stop renewing at the end of the paid time, or
/// start again before it ends. The paid time is never cut short.
pub async fn set_cancel(
    state: &AppState,
    caller: &Caller,
    cancel: bool,
    owner: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    let polar = state
        .polar
        .clone()
        .filter(|p| p.checkout_ready())
        .ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let prices = prices(state).await;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(&mut conn, caller, owner, BillingNeed::Subscription).await?;
    let row = db::live_of_account(&mut conn, account)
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
        audit_editor(
            &mut conn,
            caller,
            account,
            if cancel { "cancel" } else { "resume" },
        )
        .await?;
    }
    billing_of(&mut conn, account, prices).await
}

/// The live subscription a plan change works on, with its Polar ID. A cancelling one is
/// refused (Polar takes no change then: resume first), and so is one past due.
async fn changeable(
    conn: &mut PgConnection,
    account: Uuid,
) -> ApiResult<(PolarSubscriptionRow, String)> {
    let row = db::live_of_account(conn, account)
        .await
        .map_err(db_error)?
        .ok_or_else(none)?;
    let id = row.polar_subscription_id.clone().ok_or_else(none)?;
    match state_of(Some(&row)) {
        BillingState::Canceling => Err(conflict(
            "subscription_canceling",
            "Resume your subscription first, then change the plan.",
        )),
        BillingState::PastDue => Err(conflict(
            "subscription_past_due",
            "Your last payment didn't go through. Fix it first, then change the plan.",
        )),
        _ => Ok((row, id)),
    }
}

/// `changeSubscriptionPlan`: switch between monthly and yearly at the next renewal. Nothing is
/// charged or credited now and the paid time stays whole; Polar applies it when the period
/// ends. The plan the subscription already has clears a scheduled switch (or changes nothing),
/// and a scheduled switch to the other plan is cleared at Polar before the new one is
/// scheduled, as Polar may refuse a second pending update.
pub async fn change_plan(
    state: &AppState,
    caller: &Caller,
    plan: SubscriptionPlan,
    owner: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    let target = plan_of(plan);
    let (polar, product) = setup(state, target)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let prices = prices(state).await;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(&mut conn, caller, owner, BillingNeed::Subscription).await?;
    let (row, id) = changeable(&mut conn, account).await?;
    let current = Plan::from_db(&row.plan);
    let pending = row.pending_plan.as_deref().map(Plan::from_db);
    if target == current {
        if pending.is_some() {
            polar
                .clear_pending_update(&id)
                .await
                .map_err(|e| provider_error(&e))?;
            db::set_pending(&mut conn, row.id, None)
                .await
                .map_err(db_error)?;
            audit_editor(&mut conn, caller, account, "plan_kept").await?;
        }
        return billing_of(&mut conn, account, prices).await;
    }
    if pending == Some(target) {
        return billing_of(&mut conn, account, prices).await;
    }
    if pending.is_some() {
        polar
            .clear_pending_update(&id)
            .await
            .map_err(|e| provider_error(&e))?;
    }
    polar
        .schedule_product_change(&id, &product)
        .await
        .map_err(|e| provider_error(&e))?;
    // Polar applies it when the period ends; its `subscription.updated` says the same, this
    // makes the page right at once.
    db::set_pending(&mut conn, row.id, Some((target, row.current_period_end)))
        .await
        .map_err(db_error)?;
    audit_editor(&mut conn, caller, account, "plan_change").await?;
    billing_of(&mut conn, account, prices).await
}

/// `keepSubscriptionPlan`: take a scheduled switch back, so the plan stays as it is.
pub async fn keep_plan(
    state: &AppState,
    caller: &Caller,
    owner: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    let polar = state
        .polar
        .clone()
        .filter(|p| p.checkout_ready())
        .ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let prices = prices(state).await;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(&mut conn, caller, owner, BillingNeed::Subscription).await?;
    let (row, id) = changeable(&mut conn, account).await?;
    if row.pending_plan.is_some() {
        polar
            .clear_pending_update(&id)
            .await
            .map_err(|e| provider_error(&e))?;
        db::set_pending(&mut conn, row.id, None)
            .await
            .map_err(db_error)?;
        audit_editor(&mut conn, caller, account, "plan_kept").await?;
    }
    billing_of(&mut conn, account, prices).await
}

/// `subscriptionPortal`: a link to Polar's customer portal (payment method, invoices, and the
/// subscription itself). An editor needs both billing flags: the portal changes either.
pub async fn portal(state: &AppState, caller: &Caller, owner: Option<&str>) -> ApiResult<String> {
    let polar = state
        .polar
        .clone()
        .filter(|p| p.checkout_ready())
        .ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(
        &mut conn,
        caller,
        owner,
        BillingNeed::SubscriptionAndPayment,
    )
    .await?;
    let row = db::latest_of_account(&mut conn, account)
        .await
        .map_err(db_error)?
        .filter(|r| r.polar_customer_id.is_some())
        .ok_or_else(none)?;
    audit_editor(&mut conn, caller, account, "portal").await?;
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

// Staff refunds of a payment

/// A payment as staff see it.
pub fn payment_view(row: &PaymentRow) -> SubscriptionPayment {
    let status = if row.refunded_at.is_some() {
        SubscriptionPaymentStatus::Refunded
    } else if row.refund_requested_at.is_some() {
        SubscriptionPaymentStatus::RefundRequested
    } else {
        SubscriptionPaymentStatus::Paid
    };
    SubscriptionPayment {
        polar_order_id: row.polar_order_id.clone(),
        polar_subscription_id: row.polar_subscription_id.clone(),
        amount_cents: row.amount_cents,
        currency: row.currency.clone(),
        billing_reason: row.billing_reason.clone(),
        granted: row.granted,
        status,
        paid_at: time(row.paid_at),
        refund_requested_at: row.refund_requested_at.map(time),
        refunded_at: row.refunded_at.map(time),
    }
}

/// Where a refund's audit rows go: the account, or the Polar order when the account is gone.
fn audit_target(row: &PaymentRow) -> (&'static str, String) {
    match row.account_id {
        Some(account) => ("account", ids::to_text(account)),
        None => ("polar_order", row.polar_order_id.clone()),
    }
}

/// `refundSubscriptionPayment` (needs `subscriptions.refund`): asks Polar to refund one payment
/// of the subscription in full, with the staff reason as its comment. Nothing else changes here:
/// Polar's `order.refunded` ends the subscription at once and marks the payment refunded.
///
/// One refund per payment: the payment's row is locked while it is checked and marked as
/// requested, and that is committed before Polar is called (no database connection is held
/// while Polar answers). A second call meanwhile answers `refund_in_progress`; one after Polar
/// took the refund too, until the webhook marks it refunded (`already_refunded` from then on).
/// When Polar refuses (a 4xx other than 408 and 429), the mark is taken back and nothing else
/// changed; when it doesn't answer (a timeout, 408, 429, a 5xx) the refund may have gone
/// through, so the mark stays (`refund_failed` saying so). A request left without
/// Polar's answer (the api stopped) may be tried again after [`REFUND_RETRY_MINUTES`]; Polar
/// refuses a second refund of a refunded order.
pub async fn refund_payment(
    state: &AppState,
    caller: &Caller,
    polar_order_id: &str,
    reason: &str,
) -> ApiResult<SubscriptionPayment> {
    let id = polar_order_id.trim();
    let why = refund_reason(reason)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::SUBSCRIPTIONS_REFUND]).await?;
    staff_rate_limited(state, caller)?;
    if id.is_empty() || id.len() > 100 {
        return Err(not_found());
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let Some(payment) = db::lock_payment(&mut tx, id).await.map_err(db_error)? else {
        drop(tx);
        // A one-time order's Polar order: refunded with `refundOrder`, not here.
        if shop_db::lock_order_by_provider_order(&mut conn, id)
            .await
            .map_err(db_error)?
            .is_some()
        {
            return Err(conflict(
                "not_refundable",
                "That isn't a subscription payment. Refund the order from the orders page.",
            ));
        }
        return Err(not_found());
    };
    if payment.refunded_at.is_some() {
        return Err(conflict(
            "already_refunded",
            "This payment has already been refunded.",
        ));
    }
    let stuck = payment.polar_refund_id.is_none()
        && payment
            .refund_requested_at
            .is_some_and(|t| Utc::now() - t >= chrono::Duration::minutes(REFUND_RETRY_MINUTES));
    if payment.refund_requested_at.is_some() && !stuck {
        return Err(conflict(
            "refund_in_progress",
            "A refund of this payment is under way already.",
        ));
    }
    let Some(polar) = state.polar.clone().filter(|p| p.checkout_ready()) else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "refund_unavailable",
            "Polar refunds aren't available right now. Nothing was changed.",
        ));
    };
    db::mark_refund_requested(&mut tx, id)
        .await
        .map_err(db_error)?;
    let (kind, target) = audit_target(&payment);
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop.subscription_refund_requested", kind, &target).change(
            None,
            Some(json!({
                "polar_order_id": payment.polar_order_id,
                "polar_subscription_id": payment.polar_subscription_id,
                "amount_cents": payment.amount_cents,
                "currency": payment.currency,
                "reason": why,
                "retry": stuck,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    // No connection is held while Polar answers.
    drop(conn);

    let asked = polar
        .refund(id, payment.amount_cents, "customer_request", &why)
        .await;

    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let refund_id = match asked {
        Ok(refund_id) => refund_id,
        Err(err) => {
            let shown = polar_refund_error(&err);
            // Only Polar's refusal makes the payment refundable again. A timeout, a dropped
            // connection or a 5xx may hide a refund that went through: the mark stays, so it
            // isn't sent again before REFUND_RETRY_MINUTES, and the webhook settles it.
            let refused = polar_refused(&err);
            if refused {
                db::clear_refund_request(&mut tx, id)
                    .await
                    .map_err(db_error)?;
            }
            record_audit(
                &mut tx,
                Some(caller.account_id),
                Audit::new("shop.subscription_refund_failed", kind, &target).change(
                    None,
                    Some(json!({
                        "polar_order_id": payment.polar_order_id,
                        "error": err.to_string(),
                        "outcome": if refused { "refused" } else { "unknown" },
                    })),
                ),
            )
            .await?;
            tx.commit().await.map_err(sqlx_error)?;
            return Err(shown);
        }
    };
    let row = db::set_refund_id(&mut tx, id, &refund_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop.subscription_refund", kind, &target).change(
            None,
            Some(json!({
                "polar_order_id": payment.polar_order_id,
                "polar_refund_id": refund_id,
                "outcome": "requested",
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(payment_view(&row))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn met(need: BillingNeed, held: &[EditorPermission]) -> bool {
        need.met_by(|f| held.contains(&f))
    }

    #[test]
    fn billing_flags_gate_what_an_editor_does_with_the_subscription() {
        use EditorPermission::{BillingPayment as Pay, BillingSubscription as Sub, Editors};
        // Reading: either flag.
        assert!(met(BillingNeed::Read, &[Sub]));
        assert!(met(BillingNeed::Read, &[Pay]));
        assert!(!met(BillingNeed::Read, &[Editors]));
        // Cancel, resume, plan: Manage subscription.
        assert!(met(BillingNeed::Subscription, &[Sub]));
        assert!(!met(BillingNeed::Subscription, &[Pay]));
        // Checkout and Polar's portal: both.
        assert!(met(BillingNeed::SubscriptionAndPayment, &[Sub, Pay]));
        assert!(!met(BillingNeed::SubscriptionAndPayment, &[Sub]));
        assert!(!met(BillingNeed::SubscriptionAndPayment, &[Pay]));
        assert!(!met(BillingNeed::SubscriptionAndPayment, &[]));
    }
}
