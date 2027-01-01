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
//! All of it is done on the website only ([`website_only`]): a token that leaks must not reach the
//! payment details, start a checkout or change the plan.
//!
//! Staff refund one payment (`refundSubscriptionPayment`, `subscriptions.refund`): this only asks
//! Polar for the refund and audits who asked; the subscription ends when Polar's
//! `order.refunded` arrives (`shop::polar_sub::order_refunded`), the one place that ends it.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::{Caller, Via};
use cyex_tv_db::polar_subscriptions::{self as db, PaymentRow, PolarSubscriptionRow};
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_db::{charge_dates, ids, shop as shop_db, subscriptions};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    BillingState, EditorPermission, GiftKind, GiftOffer, SubscriptionBilling, SubscriptionCheckout,
    SubscriptionOffer, SubscriptionPayment, SubscriptionPaymentStatus, SubscriptionPlan,
};
use cyex_tv_shared::permissions;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, not_found, require_any};
use crate::errors::{self, Audit, conflict, forbidden, parse_id, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::merchant::{Merchant, takes_over};
use crate::shop::{
    REFUND_RETRY_MINUTES, limited, provider_error, refund_error_of, refund_reason,
    refund_unavailable, refused, staff_rate_limited,
};
use crate::state::AppState;
use crate::views::time;

type Conn = sqlx::pool::PoolConnection<sqlx::Postgres>;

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

pub(crate) fn past_due(message: &str) -> ApiError {
    conflict("subscription_past_due", message)
}

fn plan_unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "plan_unavailable",
        "That plan isn't available. Pick another one.",
    )
}

/// `403 website_only` for a caller with a token (a console token, a staff-made one) instead of
/// the website's session.
pub(crate) fn website_only(caller: &Caller) -> ApiResult<()> {
    if caller.via == Via::Cookie {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::FORBIDDEN,
        "website_only",
        "Subscriptions and billing are managed on the website.",
    ))
}

/// Makes room for a new checkout while `open` can still be paid, so an account never has two it can
/// pay. One at Stripe is closed there, and a code it was for gets its use back; one that was
/// finished meanwhile, or is at Polar, which can't close any, stays: `checkout_open`. Call it with no
/// connection held.
pub(crate) async fn make_room(state: &AppState, open: &PolarSubscriptionRow) -> ApiResult<()> {
    let merchant = Merchant::named(state, &open.provider).ok_or_else(checkout_open)?;
    match merchant.close_checkout(&open.checkout_id).await {
        Ok(true) => {}
        Err(err) if err.answer().is_none() => return Err(provider_error(&err)),
        Ok(false) | Err(_) => return Err(checkout_open()),
    }
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::close_checkout(&mut tx, &open.provider, &open.checkout_id)
        .await
        .map_err(db_error)?;
    crate::codes::trial_expired(&mut tx, &open.checkout_id).await?;
    tx.commit().await.map_err(sqlx_error)
}

/// A stored checkout, handed out again.
fn again(open: PolarSubscriptionRow) -> Option<SubscriptionCheckout> {
    Some(SubscriptionCheckout {
        transaction_id: open.checkout_id,
        checkout_url: open.checkout_url?,
        provider: open.provider,
        gift_id: None,
    })
}

pub(crate) fn checkout_open() -> ApiError {
    conflict(
        "checkout_open",
        "You have another subscription checkout open. Finish it, or wait until it runs out (at most a day).",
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

/// Whose subscription the caller acts on, from the website only: their own (no `owner`, or their
/// own ID), or an account they edit with the billing flags `need` asks for. `forbidden`
/// otherwise, the same for an account that doesn't exist.
pub async fn billing_subject(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Option<&str>,
    need: BillingNeed,
) -> ApiResult<Uuid> {
    website_only(caller)?;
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

/// The plans set up, in order.
fn plans(merchant: &Merchant) -> Vec<Plan> {
    [Plan::Monthly, Plan::Yearly]
        .into_iter()
        .filter(|p| merchant.plan_product(*p).is_some())
        .collect()
}

/// What `plan` is sold as at `merchant`, when that plan is set up. Without a provider or any
/// plan: `subscription_unavailable`; with another plan only: `plan_unavailable`.
fn setup(merchant: Option<Merchant>, plan: Plan) -> ApiResult<(Merchant, String)> {
    let merchant = merchant.ok_or_else(unavailable)?;
    if let Some(product) = merchant.plan_product(plan) {
        let product = product.to_owned();
        return Ok((merchant, product));
    }
    if plans(&merchant).is_empty() {
        Err(unavailable())
    } else {
        Err(plan_unavailable())
    }
}

/// The plans and gifts on offer with the provider's prices (cached; the last known price when it
/// doesn't answer, else null: "price at checkout"). Fetched before any connection is taken,
/// every product at once.
#[derive(Clone, Debug, Default)]
pub struct Prices {
    offers: Vec<SubscriptionOffer>,
    gift_offers: Vec<GiftOffer>,
    /// Whether any plan is set up (subscribing is offered).
    available: bool,
    /// The provider new checkouts go to.
    selling: Option<&'static str>,
    /// What each plan is sold as there.
    products: Vec<(Plan, String)>,
}

pub async fn prices(state: &AppState) -> Prices {
    let Some(merchant) = Merchant::selling(state) else {
        return Prices::default();
    };
    let plans = plans(&merchant);
    let gifts: Vec<(GiftKind, &str)> = [GiftKind::Month, GiftKind::Year]
        .into_iter()
        .filter_map(|kind| {
            merchant
                .gift_product(crate::subscription_gifts::kind_of(kind))
                .map(|p| (kind, p))
        })
        .collect();
    let plan_prices = futures_util::future::join_all(
        plans
            .iter()
            .filter_map(|p| merchant.plan_product(*p))
            .map(|product| merchant.price(product)),
    );
    let gift_prices =
        futures_util::future::join_all(gifts.iter().map(|(_, product)| merchant.price(product)));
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
        selling: Some(merchant.as_str()),
        products: plans
            .iter()
            .filter_map(|p| Some((*p, merchant.plan_product(*p)?.to_owned())))
            .collect(),
    }
}

/// What the next charge of a renewing `row` takes, in cents and currency, when that is known: the
/// price of what is sold now. Nothing is known of one that is paid elsewhere, for a product or a
/// price we no longer sell, or in another currency than the price is in. A switch of plan
/// (`next_plan`) is to what is sold now, so only its currency is checked.
fn next_charge(
    row: &PolarSubscriptionRow,
    next_plan: Option<Plan>,
    prices: &Prices,
) -> Option<(i64, String)> {
    // A switch the worker is about to plan again isn't in `next_plan` for that long.
    let unsure = next_plan.is_none() && row.charge_switch_to.is_some();
    if unsure || prices.selling != Some(row.provider.as_str()) {
        return None;
    }
    let plan = next_plan.unwrap_or_else(|| Plan::from_db(&row.plan));
    let sold = prices.products.iter().find(|(p, _)| *p == plan)?;
    if next_plan.is_none() && row.product_id.as_deref() != Some(sold.1.as_str()) {
        return None;
    }
    let offer = prices.offers.iter().find(|o| o.plan == plan_view(plan))?;
    let currency = offer.currency.clone()?;
    if !row.currency.as_ref()?.eq_ignore_ascii_case(&currency) {
        return None;
    }
    Some((offer.price_cents?, currency))
}

/// Where a subscription stands, for the account page.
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

/// Whether it took over another one without a code's free days (ADR 0105, 0112).
fn only_moved(row: &PolarSubscriptionRow) -> bool {
    row.moves_from.is_some() && row.trial_code_id.is_none()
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
    // To the provider every free stretch is a trial: a charge put off for free days too (ADR 0117).
    // A trial here is one before the first payment.
    let before_first_payment = match row.as_ref().filter(|r| live && r.status == "trialing") {
        Some(r) => !db::ever_paid(conn, r.polar_subscription_id.as_deref().unwrap_or_default())
            .await
            .map_err(db_error)?,
        None => false,
    };
    let renewing = row
        .as_ref()
        .filter(|_| billing_state == BillingState::Active);
    let moving_to = match renewing {
        Some(r) => charge_dates::on_its_way(conn, r).await.map_err(db_error)?,
        None => None,
    };
    let next_plan = pending.map(|(plan, _)| plan);
    let next_charge = renewing.and_then(|r| next_charge(r, next_plan, &prices));
    Ok(SubscriptionBilling {
        available: prices.available,
        state: billing_state,
        paid_until: paid_until.map(time),
        renews_at: renewing.and_then(|r| r.current_period_end).map(time),
        charge_moved_from: renewing.and_then(|r| r.put_off_from()).map(time),
        charge_moving_to: moving_to.map(time),
        next_charge_cents: next_charge.as_ref().map(|(cents, _)| *cents),
        next_charge_currency: next_charge.map(|(_, currency)| currency),
        can_manage: row.as_ref().is_some_and(|r| r.polar_customer_id.is_some()),
        trial: before_first_payment && row.as_ref().is_some_and(|r| !only_moved(r)),
        moved: before_first_payment && row.as_ref().is_some_and(only_moved),
        can_move: row.as_ref().is_some_and(|r| {
            prices
                .selling
                .and_then(|selling| movable(r, selling))
                .is_some_and(soon_enough)
        }),
        plan: row
            .as_ref()
            .filter(|_| live)
            .map(|r| plan_view(Plan::from_db(&r.plan))),
        next_plan: next_plan.map(plan_view),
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
    crate::cosmetics::not_to_oneself(caller, account)?;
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

/// `startSubscriptionCheckout`: a checkout for the product of `plan`. Nothing is granted
/// until the provider says the first payment went through. While the account's last checkout for the
/// same plan can still be paid (its `expires_at`, with a margin), that one is handed out
/// again; another one is closed first ([`make_room`]).
pub async fn start(
    state: &AppState,
    caller: &Caller,
    plan: SubscriptionPlan,
    owner: Option<&str>,
) -> ApiResult<SubscriptionCheckout> {
    let plan = plan_of(plan);
    let (merchant, product) = setup(Merchant::selling(state), plan)?;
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
        .and_then(again)
    {
        return Ok(open);
    }
    let same = |open: &PolarSubscriptionRow| {
        open.plan == plan.as_str()
            && open.product_id.as_deref() == Some(product.as_str())
            && open.trial_code_id.is_none()
            && open.campaign_id.is_none()
            && open.moves_from.is_none()
    };
    // One payable checkout per account: a checkout of the other plan that may still take a
    // payment would let one account start two subscriptions, and so would a redeem code's
    // free-trial checkout (ADR 0055).
    let open = db::payable_checkout_of_account(&mut conn, account)
        .await
        .map_err(db_error)?;
    // No connection is held while a provider answers.
    drop(conn);
    let mut known = None;
    if let Some(open) = open {
        if open.provider == "polar" && same(&open) {
            // The same one, about to run out.
            known = Some(open.checkout_id);
        } else {
            make_room(state, &open).await?;
        }
    }
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/me/subscription?checkout={{CHECKOUT_ID}}");
    let tagged = ids::to_text(account);
    let checkout = merchant
        .subscription_checkout(&product, &tagged, &origin, &success)
        .await
        .map_err(|e| provider_error(&e))?;
    let Some(url) = checkout.url else {
        return Err(provider_error(&"no usable checkout link"));
    };
    // The account is found by this ID when the payment arrives. Saved after Polar made the
    // checkout; when saving fails the checkout is never used (a payment would be audited and
    // refunded by hand).
    let new = db::NewCheckout {
        provider: merchant.as_str(),
        checkout_id: &checkout.id,
        currency: checkout.currency.as_deref(),
        url: Some(&url),
        expires_at: checkout.expires_at,
        plan,
        product_id: &product,
        trial_code_id: None,
        campaign_id: None,
        auto_renew: None,
        trial_head_days: None,
        moves_from: None,
    };
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if let Some(other) = save_checkout(&mut tx, account, new, known.as_deref()).await? {
        // Asked twice at once: this one is never handed out.
        return Some(other)
            .filter(same)
            .and_then(again)
            .ok_or_else(checkout_open);
    }
    tx.commit().await.map_err(sqlx_error)?;
    audit_editor(&mut conn, caller, account, "checkout").await?;
    Ok(SubscriptionCheckout {
        transaction_id: checkout.id,
        checkout_url: url,
        provider: merchant.as_str().to_owned(),
        gift_id: None,
    })
}

/// Stores a checkout just made, or answers the one that was stored meanwhile
/// ([`db::insert_only_pending`]).
async fn save_checkout(
    conn: &mut PgConnection,
    account: Uuid,
    new: db::NewCheckout<'_>,
    known: Option<&str>,
) -> ApiResult<Option<PolarSubscriptionRow>> {
    db::insert_only_pending(conn, account, new, known)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, checkout = %new.checkout_id, "subscription checkout not saved");
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "checkout_failed",
                "Couldn't start checkout. You weren't charged. Try again in a moment.",
            )
        })
}

/// Whether `row` can move to the provider `selling` (ADR 0105), and until when it runs: to the end
/// of what is paid for, or of its free trial (ADR 0106).
pub(crate) fn movable(row: &PolarSubscriptionRow, selling: &str) -> Option<DateTime<Utc>> {
    row.current_period_end.filter(|_| {
        takes_over(selling, &row.provider) && matches!(row.status.as_str(), "active" | "trialing")
    })
}

fn soon_enough(end: DateTime<Utc>) -> bool {
    end - Utc::now() >= chrono::Duration::hours(db::MOVE_MIN_HOURS.into())
}

/// `moveSubscription` (ADR 0105): a checkout at the provider that sells now, free until the time
/// paid for at the old one ends, and for the days of a running move campaign after it (ADR 0106).
/// The old subscription is only touched when the provider says this
/// one started (`shop::polar_sub`), so a checkout nobody finishes changes nothing.
pub async fn move_over(
    state: &AppState,
    caller: &Caller,
    owner: Option<&str>,
) -> ApiResult<SubscriptionCheckout> {
    let merchant = Merchant::selling(state).ok_or_else(unavailable)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(
        &mut conn,
        caller,
        owner,
        BillingNeed::SubscriptionAndPayment,
    )
    .await?;
    let row = db::live_of_account(&mut conn, account)
        .await
        .map_err(db_error)?
        .ok_or_else(none)?;
    if state_of(Some(&row)) == BillingState::PastDue {
        return Err(past_due(
            "Your last payment didn't go through. Fix it first, then move the subscription.",
        ));
    }
    let Some(until) = movable(&row, merchant.as_str()) else {
        return Err(conflict(
            "move_unavailable",
            "This subscription can't be moved.",
        ));
    };
    if !soon_enough(until) {
        return Err(conflict(
            "move_too_late",
            "Your paid time ends in less than three days. Move it after it renews.",
        ));
    }
    // A switch scheduled at the old provider is for the renewal this one stands in for.
    let plan = Plan::from_db(row.pending_plan.as_deref().unwrap_or(&row.plan));
    let (merchant, product) = setup(Some(merchant), plan)?;
    let bonus = crate::campaigns::move_bonus(&mut conn, account).await?;
    let campaign = bonus.as_ref().map(|c| c.id);
    let free_until = until
        + bonus
            .as_ref()
            .map_or_else(chrono::Duration::zero, crate::campaigns::length);
    crate::campaigns::check_free_time(
        &merchant,
        crate::campaigns::head_days(free_until, Utc::now()),
    )?;
    let same = |open: &PolarSubscriptionRow| {
        let margin = chrono::Duration::minutes(db::REUSE_MARGIN_MINUTES);
        open.moves_from == Some(row.id)
            && open.trial_code_id.is_none()
            && open.campaign_id == campaign
            && open.product_id.as_deref() == Some(product.as_str())
            && open
                .checkout_expires_at
                .is_some_and(|at| at > Utc::now() + margin)
    };
    let open = db::payable_checkout_of_account(&mut conn, account)
        .await
        .map_err(db_error)?;
    // No connection is held while the provider answers.
    drop(conn);
    if let Some(open) = open {
        if same(&open)
            && let Some(open) = again(open.clone())
        {
            return Ok(open);
        }
        make_room(state, &open).await?;
    }
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/me/subscription?moved={{CHECKOUT_ID}}");
    let checkout = merchant
        .move_checkout(&product, &ids::to_text(account), &success, free_until)
        .await
        .map_err(|e| provider_error(&e))?;
    let Some(url) = checkout.url else {
        return Err(provider_error(&"no usable checkout link"));
    };
    let new = db::NewCheckout {
        provider: merchant.as_str(),
        checkout_id: &checkout.id,
        currency: checkout.currency.as_deref(),
        url: Some(&url),
        expires_at: checkout.expires_at,
        plan,
        product_id: &product,
        trial_code_id: None,
        campaign_id: campaign,
        auto_renew: None,
        trial_head_days: None,
        moves_from: Some(row.id),
    };
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // The claim before the account, as the webhook locks them.
    if let Some(campaign) = campaign {
        crate::campaigns::move_checkout_made(&mut tx, account, campaign, &checkout.id).await?;
    }
    if let Some(other) = save_checkout(&mut tx, account, new, None).await? {
        return Some(other)
            .filter(same)
            .and_then(again)
            .ok_or_else(checkout_open);
    }
    tx.commit().await.map_err(sqlx_error)?;
    audit_editor(&mut conn, caller, account, "move").await?;
    Ok(SubscriptionCheckout {
        transaction_id: checkout.id,
        checkout_url: url,
        provider: merchant.as_str().to_owned(),
        gift_id: None,
    })
}

/// `subscription_unavailable` unless some provider of subscriptions is set up.
fn any_ready(state: &AppState) -> ApiResult<()> {
    ["polar", "stripe"]
        .iter()
        .any(|p| Merchant::named(state, p).is_some())
        .then_some(())
        .ok_or_else(unavailable)
}

/// The provider a subscription is paid through, whichever sells now.
fn merchant_of(state: &AppState, row: &PolarSubscriptionRow) -> ApiResult<Merchant> {
    Merchant::named(state, &row.provider).ok_or_else(unavailable)
}

/// Runs `change`, which changes a subscription at its provider, while the worker doesn't move its
/// charge (ADR 0117): that is waited for, for a few seconds at most. No connection is held
/// meanwhile; the one `change` ends with is handed on.
async fn alone(
    state: &AppState,
    id: Uuid,
    change: impl Future<Output = ApiResult<Conn>>,
) -> ApiResult<Conn> {
    let mut lease = None;
    for _ in 0..20 {
        let mut conn = errors::conn(state).await?;
        lease = charge_dates::take(&mut conn, id).await.map_err(db_error)?;
        drop(conn);
        if lease.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    let mut done = change.await;
    let Some(lease) = lease else {
        return done;
    };
    // On the same connection, if there is one: a request never has two.
    let given_back = match &mut done {
        Ok(conn) => charge_dates::let_go(conn, id, lease).await,
        Err(_) => match errors::conn(state).await {
            Ok(mut conn) => charge_dates::let_go(&mut conn, id, lease).await,
            Err(_) => Ok(()),
        },
    };
    // It runs out by itself when this failed.
    if let Err(err) = given_back {
        tracing::warn!(error = ?err, "giving back the lease of a subscription failed");
    }
    done
}

/// `cancelSubscription` and `resumeSubscription`: stop renewing at the end of the paid time, or
/// start again before it ends. The paid time is never cut short.
pub async fn set_cancel(
    state: &AppState,
    caller: &Caller,
    cancel: bool,
    owner: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    any_ready(state)?;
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
        let merchant = merchant_of(state, &row)?;
        // No connection is held while the provider answers.
        drop(conn);
        conn = alone(state, row.id, async {
            match merchant.set_cancel(id, cancel).await {
                // Cancelled there before, without us hearing of it: what was asked for holds.
                Err(e) if cancel && e.already_canceled() => {}
                done => done.map_err(|e| provider_error(&e))?,
            }
            let mut conn = errors::conn(state).await?;
            // The provider's event says the same; this makes the page right at once.
            db::set_cancel_flag(&mut conn, row.id, cancel)
                .await
                .map_err(db_error)?;
            Ok(conn)
        })
        .await?;
        if !cancel {
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            // Closed while the provider answered.
            db::stop_if_closed(&mut tx, account, id)
                .await
                .map_err(db_error)?;
            if let Some(renews_at) = row.current_period_end {
                subscriptions::cover_renewal(&mut tx, account, renews_at)
                    .await
                    .map_err(db_error)?;
            }
            // Days that came while it was set to end go before the next charge (ADR 0117).
            charge_dates::ask(&mut tx, account)
                .await
                .map_err(db_error)?;
            tx.commit().await.map_err(sqlx_error)?;
        }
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

/// The live subscription a plan change works on, with its provider's ID. A cancelling one is
/// refused (no change is taken then: resume first), and so is one past due.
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
        BillingState::PastDue => Err(past_due(
            "Your last payment didn't go through. Fix it first, then change the plan.",
        )),
        // Not a charge that was only put off for free days (ADR 0117).
        _ if row.provider == "stripe"
            && row.status == "trialing"
            && !db::ever_paid(conn, &id).await.map_err(db_error)? =>
        {
            Err(conflict(
                "subscription_trial",
                "You can change the plan after your first payment.",
            ))
        }
        _ => Ok((row, id)),
    }
}

/// `changeSubscriptionPlan`: switch between monthly and yearly at the next renewal. Nothing is
/// charged or credited now and the paid time stays whole; the provider applies it when the period
/// ends. The plan the subscription already has clears a scheduled switch (or changes nothing),
/// and a scheduled switch to the other plan is cleared before the new one is
/// scheduled, as the provider may refuse a second pending update.
pub async fn change_plan(
    state: &AppState,
    caller: &Caller,
    plan: SubscriptionPlan,
    owner: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    let target = plan_of(plan);
    any_ready(state)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let prices = prices(state).await;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(&mut conn, caller, owner, BillingNeed::Subscription).await?;
    let (row, id) = changeable(&mut conn, account).await?;
    let (merchant, product) = setup(Some(merchant_of(state, &row)?), target)?;
    let current = Plan::from_db(&row.plan);
    let pending = row.pending_plan.as_deref().map(Plan::from_db);
    if target == current {
        if row.pending_plan.is_some() || row.charge_switch_to.is_some() {
            // No connection is held while the provider answers, here and below.
            drop(conn);
            conn = take_back(state, &row, &merchant, &id).await?;
            audit_editor(&mut conn, caller, account, "plan_kept").await?;
        }
        return billing_of(&mut conn, account, prices).await;
    }
    if pending == Some(target) {
        return billing_of(&mut conn, account, prices).await;
    }
    drop(conn);
    let mut conn = alone(state, row.id, async {
        // Also one the worker may have planned again meanwhile.
        if pending.is_some() || row.charge_switch_to.is_some() {
            merchant
                .clear_scheduled_plan(&id)
                .await
                .map_err(|e| provider_error(&e))?;
        }
        merchant
            .schedule_plan(&id, &product, target)
            .await
            .map_err(|e| provider_error(&e))?;
        let mut conn = errors::conn(state).await?;
        // It applies when the period ends; the provider's event says the same, this
        // makes the page right at once.
        db::set_pending(&mut conn, row.id, Some((target, row.current_period_end)))
            .await
            .map_err(db_error)?;
        Ok(conn)
    })
    .await?;
    audit_editor(&mut conn, caller, account, "plan_change").await?;
    billing_of(&mut conn, account, prices).await
}

/// Takes a scheduled switch of plan back, at the provider and here, also one the worker took away
/// there to move the charge and would plan again.
async fn take_back(
    state: &AppState,
    row: &PolarSubscriptionRow,
    merchant: &Merchant,
    subscription: &str,
) -> ApiResult<Conn> {
    alone(state, row.id, async {
        merchant
            .clear_scheduled_plan(subscription)
            .await
            .map_err(|e| provider_error(&e))?;
        let mut conn = errors::conn(state).await?;
        db::set_pending(&mut conn, row.id, None)
            .await
            .map_err(db_error)?;
        Ok(conn)
    })
    .await
}

/// `keepSubscriptionPlan`: take a scheduled switch back, so the plan stays as it is.
pub async fn keep_plan(
    state: &AppState,
    caller: &Caller,
    owner: Option<&str>,
) -> ApiResult<SubscriptionBilling> {
    any_ready(state)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let prices = prices(state).await;
    let mut conn = errors::conn(state).await?;
    let account = billing_subject(&mut conn, caller, owner, BillingNeed::Subscription).await?;
    let (row, id) = changeable(&mut conn, account).await?;
    if row.pending_plan.is_some() || row.charge_switch_to.is_some() {
        let merchant = merchant_of(state, &row)?;
        // No connection is held while the provider answers.
        drop(conn);
        conn = take_back(state, &row, &merchant, &id).await?;
        audit_editor(&mut conn, caller, account, "plan_kept").await?;
    }
    billing_of(&mut conn, account, prices).await
}

/// `subscriptionPortal`: a link to the provider's customer portal (payment method, invoices, and the
/// subscription itself). An editor needs both billing flags: the portal changes either.
pub async fn portal(state: &AppState, caller: &Caller, owner: Option<&str>) -> ApiResult<String> {
    any_ready(state)?;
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
        .ok_or_else(none)?;
    let customer = row.polar_customer_id.as_deref().ok_or_else(none)?;
    let merchant = merchant_of(state, &row)?;
    audit_editor(&mut conn, caller, account, "portal").await?;
    drop(conn);
    let back = format!("{}/me/settings/billing", state.auth.config().site_origin());
    merchant
        .portal(&ids::to_text(row.account_id), customer, &back)
        .await
        .map_err(|e| provider_error(&e))?
        .ok_or_else(|| provider_error(&"no usable portal link"))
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
        provider: row.provider.clone(),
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

/// The account's renewing subscriptions that started and their payments, for its data export.
pub async fn export(conn: &mut PgConnection, account: Uuid) -> ApiResult<Value> {
    let subscriptions: Vec<Value> = db::started_of_account(conn, account)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|s| {
            json!({
                "provider": s.provider,
                "polar_subscription_id": s.polar_subscription_id,
                "plan": s.plan,
                "status": s.status,
                "current_period_end": s.current_period_end.map(time),
                "cancel_at_period_end": s.cancel_at_period_end,
                "created_at": time(s.created_at),
            })
        })
        .collect();
    let payments: Vec<Value> = db::payments_of_account(conn, account, i64::MAX)
        .await
        .map_err(db_error)?
        .iter()
        .map(|p| {
            let view = payment_view(p);
            json!({
                "provider": view.provider,
                "polar_order_id": view.polar_order_id,
                "polar_subscription_id": view.polar_subscription_id,
                "amount_cents": view.amount_cents,
                "currency": view.currency,
                "status": view.status,
                "paid_at": view.paid_at,
                "refunded_at": view.refunded_at,
            })
        })
        .collect();
    Ok(json!({ "subscriptions": subscriptions, "payments": payments }))
}

/// Where a refund's audit rows go: the account, or the Polar order when the account is gone.
fn audit_target(row: &PaymentRow) -> (&'static str, String) {
    match row.account_id {
        Some(account) => ("account", ids::to_text(account)),
        None => ("polar_order", row.polar_order_id.clone()),
    }
}

/// `refundSubscriptionPayment` (needs `subscriptions.refund`): asks the provider that took it to refund one payment
/// of the subscription in full (the staff reason stays here). Nothing else changes here:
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
    crate::shop::not_ones_own(caller, payment.account_id)?;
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
    let Some(merchant) = Merchant::named(state, &payment.provider) else {
        return Err(refund_unavailable(&payment.provider));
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
    // No connection is held while the provider answers.
    drop(conn);

    let asked = merchant.refund(id, payment.amount_cents).await;

    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let refund_id = match asked {
        Ok(refund_id) => refund_id,
        Err(err) => {
            let shown = refund_error_of(&err);
            // Only a refusal makes the payment refundable again. A timeout, a dropped
            // connection or a 5xx may hide a refund that went through: the mark stays, so it
            // isn't sent again before REFUND_RETRY_MINUTES, and the webhook settles it.
            let refused = refused(&err);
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
        .map_err(db_error)?;
    let row = match row {
        Some(row) => row,
        // It failed in the meantime: shown as it is, to be tried again.
        None => db::payment(&mut tx, id)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?,
    };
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

    #[test]
    fn the_next_amount_is_told_only_when_it_is_sure() {
        let prices = Prices {
            offers: [
                (SubscriptionPlan::Monthly, 399),
                (SubscriptionPlan::Yearly, 3990),
            ]
            .map(|(plan, cents)| SubscriptionOffer {
                plan,
                price_cents: Some(cents),
                currency: Some("USD".into()),
            })
            .into(),
            selling: Some("stripe"),
            products: vec![
                (Plan::Monthly, "price_m".into()),
                (Plan::Yearly, "price_y".into()),
            ],
            ..Prices::default()
        };
        let row = |change: fn(&mut PolarSubscriptionRow)| {
            let mut row = crate::shop::test_subscription(Some("usd"));
            row.provider = "stripe".into();
            row.plan = "monthly".into();
            row.product_id = Some("price_m".into());
            change(&mut row);
            row
        };
        let cents = |row: &PolarSubscriptionRow, next| next_charge(row, next, &prices);
        assert_eq!(cents(&row(|_| ()), None), Some((399, "USD".into())));
        let switched = cents(&row(|_| ()), Some(Plan::Yearly));
        assert_eq!(switched, Some((3990, "USD".into())));

        // A price that isn't sold any more, or that we don't know.
        assert_eq!(
            cents(&row(|r| r.product_id = Some("old".into())), None),
            None
        );
        assert_eq!(cents(&row(|r| r.product_id = None), None), None);
        // Another currency, also for a switch of plan, or none told.
        for currency in [Some("EUR".to_owned()), None] {
            let mut row = row(|_| ());
            row.currency = currency;
            assert_eq!(cents(&row, None), None);
            assert_eq!(cents(&row, Some(Plan::Yearly)), None);
        }
        // Another provider's, and a switch that is being planned again.
        assert_eq!(cents(&row(|r| r.provider = "polar".into()), None), None);
        let waiting = row(|r| r.charge_switch_to = Some("price_y".into()));
        assert_eq!(cents(&waiting, None), None);
    }
}
