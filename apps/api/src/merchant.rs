//! Who takes a payment: Polar or Stripe (ADR 0104), behind one set of calls. New checkouts go to
//! the one `CYEX_TV_PAYMENT_PROVIDER` names ([`Merchant::selling`]); everything about an earlier
//! payment goes to the provider stored with it ([`Merchant::named`]), so subscriptions of both
//! keep working whichever sells now.

use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use cyex_tv_db::subscription_gifts::Kind;
use cyex_tv_db::subscriptions::Plan;

use crate::polar::{Polar, PolarError};
use crate::state::AppState;
use crate::stripe::{Sale, Stripe, StripeError, Trial};

#[derive(Clone)]
pub enum Merchant {
    Polar(Arc<Polar>),
    Stripe(Arc<Stripe>),
}

#[derive(Debug)]
pub enum MerchantError {
    Polar(PolarError),
    Stripe(StripeError),
}

impl From<PolarError> for MerchantError {
    fn from(err: PolarError) -> Self {
        Self::Polar(err)
    }
}

impl From<StripeError> for MerchantError {
    fn from(err: StripeError) -> Self {
        Self::Stripe(err)
    }
}

impl fmt::Display for MerchantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Polar(err) => err.fmt(f),
            Self::Stripe(err) => err.fmt(f),
        }
    }
}

impl MerchantError {
    /// The provider's name as people read it.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Polar(_) => "Polar",
            Self::Stripe(_) => "Stripe",
        }
    }

    /// The provider's answer, when it gave one: the status and its error code.
    pub fn answer(&self) -> Option<(u16, &str)> {
        match self {
            Self::Polar(PolarError::Api { status, code })
            | Self::Stripe(StripeError::Api { status, code }) => Some((*status, code)),
            _ => None,
        }
    }

    /// Whether the payment was given back already.
    pub fn refunded_already(&self) -> bool {
        self.answer()
            .is_some_and(|(_, code)| code.to_ascii_lowercase().contains("already"))
    }

    /// Whether the subscription is set to end, or has ended, already. Stripe's client takes both
    /// as done.
    pub fn already_canceled(&self) -> bool {
        matches!(self, Self::Polar(err) if err.already_canceled())
    }

    /// Whether nothing was sent, because the provider isn't set up.
    pub fn not_configured(&self) -> bool {
        matches!(
            self,
            Self::Polar(PolarError::NotConfigured) | Self::Stripe(StripeError::NotConfigured)
        )
    }
}

/// A checkout page the provider made, ready to store.
#[derive(Clone, Debug)]
pub struct Checkout {
    pub id: String,
    /// `None` when it isn't on one of the provider's hosts (never handed out).
    pub url: Option<String>,
    /// Upper case, three letters; anything else is left out.
    pub currency: Option<String>,
    pub total: Option<i64>,
    pub expires_at: Option<DateTime<Utc>>,
    /// Whether it starts with a free trial.
    pub trial: bool,
}

#[derive(Clone, Debug)]
pub struct Price {
    pub amount_cents: i64,
    pub currency: String,
}

fn currency(raw: Option<String>) -> Option<String> {
    raw.filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()))
}

fn from_polar(c: crate::polar::Checkout) -> Checkout {
    Checkout {
        id: c.id,
        url: c.url,
        currency: currency(c.currency),
        total: c.total_amount,
        expires_at: c
            .expires_at
            .as_deref()
            .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
            .map(|at| at.with_timezone(&Utc)),
        trial: c.trial,
    }
}

fn from_stripe(c: crate::stripe::Checkout, trial: bool) -> Checkout {
    Checkout {
        id: c.id,
        url: c.url,
        currency: currency(c.currency),
        total: c.subtotal,
        expires_at: c.expires_at.and_then(|at| DateTime::from_timestamp(at, 0)),
        trial,
    }
}

/// What a provider is told about a refund. Why staff made it stays in our audit log, where it goes
/// with the account.
const REFUND_NOTE: &str = "Refunded by cyex.tv";

/// Whether a subscription at `provider` can move to `selling` (ADR 0105): from Polar to Stripe.
pub fn takes_over(selling: &str, provider: &str) -> bool {
    selling == "stripe" && provider == "polar"
}

type Result<T> = std::result::Result<T, MerchantError>;

impl Merchant {
    /// The one new checkouts go to, when it is set up.
    pub fn selling(state: &AppState) -> Option<Self> {
        Self::named(state, state.payment_provider.as_str())
    }

    /// The provider stored with a payment, when it is set up.
    pub fn named(state: &AppState, provider: &str) -> Option<Self> {
        match provider {
            "polar" => state
                .polar
                .clone()
                .filter(|p| p.checkout_ready())
                .map(Self::Polar),
            "stripe" => state
                .stripe
                .clone()
                .filter(|s| s.checkout_ready())
                .map(Self::Stripe),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Polar(_) => "polar",
            Self::Stripe(_) => "stripe",
        }
    }

    pub fn environment(&self) -> &'static str {
        match self {
            Self::Polar(p) => p.cfg.env.as_str(),
            Self::Stripe(s) => s.cfg.mode(),
        }
    }

    /// What a plan is sold as (Polar's product, Stripe's price), when it is configured.
    pub fn plan_product(&self, plan: Plan) -> Option<&str> {
        match (self, plan) {
            (Self::Polar(p), Plan::Monthly) => p.cfg.subscription_product_id.as_deref(),
            (Self::Polar(p), Plan::Yearly) => p.cfg.subscription_yearly_product_id.as_deref(),
            (Self::Stripe(s), Plan::Monthly) => s.cfg.monthly_price_id.as_deref(),
            (Self::Stripe(s), Plan::Yearly) => s.cfg.yearly_price_id.as_deref(),
        }
    }

    /// What a gift is sold as, when it is configured.
    pub fn gift_product(&self, kind: Kind) -> Option<&str> {
        match (self, kind) {
            (Self::Polar(p), Kind::Month) => p.cfg.gift_month_product_id.as_deref(),
            (Self::Polar(p), Kind::Year) => p.cfg.gift_year_product_id.as_deref(),
            (Self::Stripe(s), Kind::Month) => s.cfg.gift_month_price_id.as_deref(),
            (Self::Stripe(s), Kind::Year) => s.cfg.gift_year_price_id.as_deref(),
        }
    }

    pub async fn price(&self, product: &str) -> Option<Price> {
        match self {
            Self::Polar(p) => p.product_price(product).await.map(|p| Price {
                amount_cents: p.amount_cents,
                currency: p.currency,
            }),
            Self::Stripe(s) => s.price(product).await.map(|p| Price {
                amount_cents: p.amount_cents,
                currency: p.currency,
            }),
        }
    }

    /// A checkout of a renewing plan. A buyer who turns around lands on `success` without its query.
    pub async fn subscription_checkout(
        &self,
        product: &str,
        account: &str,
        origin: &str,
        success: &str,
    ) -> Result<Checkout> {
        match self {
            Self::Polar(p) => Ok(from_polar(
                p.create_subscription_checkout(product, account, origin, success)
                    .await?,
            )),
            Self::Stripe(s) => {
                let sale = Sale::Subscription {
                    price: product,
                    trial: None,
                };
                let tags = [
                    ("cyex_tv_kind", "subscription"),
                    ("cyex_tv_account_id", account),
                ];
                let made = s
                    .create_checkout(sale, account, &tags, success, page_of(success))
                    .await?;
                Ok(from_stripe(made, false))
            }
        }
    }

    /// A checkout of a renewing plan that starts with `days` free. `tag` says what it is from
    /// (`code` or `campaign`), for staff. `until` is when the page should stop taking payment;
    /// only Stripe takes it, within its own limits.
    #[allow(clippy::too_many_arguments)]
    pub async fn trial_checkout(
        &self,
        product: &str,
        account: &str,
        origin: &str,
        success: &str,
        days: u32,
        tag: &str,
        until: Option<DateTime<Utc>>,
    ) -> Result<Checkout> {
        match self {
            Self::Polar(p) => Ok(from_polar(
                p.create_trial_checkout(product, account, origin, success, days, tag)
                    .await?,
            )),
            Self::Stripe(s) => {
                let sale = Sale::Subscription {
                    price: product,
                    trial: Some(Trial::Days(days)),
                };
                let tags = [
                    ("cyex_tv_kind", "subscription"),
                    ("cyex_tv_account_id", account),
                    ("cyex_tv_trial", tag),
                ];
                let made = s
                    .create_checkout_until(
                        sale,
                        account,
                        &tags,
                        success,
                        page_of(success),
                        until.map(|at| at.timestamp()),
                    )
                    .await?;
                Ok(from_stripe(made, true))
            }
        }
    }

    /// A checkout that takes over a subscription: free until `until`, the end of the time paid for
    /// at the old provider. Stripe only ([`takes_over`]).
    pub async fn move_checkout(
        &self,
        product: &str,
        account: &str,
        success: &str,
        until: DateTime<Utc>,
    ) -> Result<Checkout> {
        let Self::Stripe(s) = self else {
            return Err(MerchantError::Polar(PolarError::NotConfigured));
        };
        let sale = Sale::Subscription {
            price: product,
            trial: Some(Trial::Until(until.timestamp())),
        };
        let tags = [
            ("cyex_tv_kind", "subscription"),
            ("cyex_tv_account_id", account),
            ("cyex_tv_trial", "move"),
        ];
        let made = s
            .create_checkout(sale, account, &tags, success, page_of(success))
            .await?;
        Ok(from_stripe(made, true))
    }

    /// Closes a checkout nobody finished, so another can take its place. `false` when it can't be:
    /// it was finished, or the provider has no such call (Polar).
    pub async fn close_checkout(&self, checkout: &str) -> Result<bool> {
        Ok(match self {
            Self::Polar(_) => false,
            Self::Stripe(s) => s.close_checkout(checkout).await?,
        })
    }

    /// Whether a checkout can start with this many free days. Polar takes what is over its limit
    /// in weeks.
    pub fn takes_free_days(&self, days: u32) -> bool {
        match self {
            Self::Polar(_) => true,
            Self::Stripe(_) => days <= crate::stripe::TRIAL_DAYS_MAX,
        }
    }

    pub async fn gift_checkout(
        &self,
        product: &str,
        gift: &str,
        buyer: &str,
        origin: &str,
        success: &str,
    ) -> Result<Checkout> {
        match self {
            Self::Polar(p) => Ok(from_polar(
                p.create_gift_checkout(product, gift, buyer, origin, success)
                    .await?,
            )),
            Self::Stripe(s) => {
                let tags = [("cyex_tv_kind", "gift"), ("cyex_tv_gift_id", gift)];
                let made = s
                    .create_checkout(
                        Sale::Price(product),
                        buyer,
                        &tags,
                        success,
                        page_of(success),
                    )
                    .await?;
                Ok(from_stripe(made, false))
            }
        }
    }

    /// Stops renewing at the end of the paid time, or starts again before it.
    pub async fn set_cancel(&self, subscription: &str, cancel: bool) -> Result<()> {
        match self {
            Self::Polar(p) => p.set_cancel_at_period_end(subscription, cancel).await?,
            Self::Stripe(s) => s.set_cancel_at_period_end(subscription, cancel).await?,
        }
        Ok(())
    }

    /// Switches the plan when the paid time ends; `product` is what the new plan is sold as.
    pub async fn schedule_plan(&self, subscription: &str, product: &str, plan: Plan) -> Result<()> {
        match self {
            Self::Polar(p) => {
                p.schedule_product_change(subscription, product).await?;
            }
            Self::Stripe(s) => {
                s.schedule_price_change(subscription, product, plan == Plan::Yearly)
                    .await?;
            }
        }
        Ok(())
    }

    pub async fn clear_scheduled_plan(&self, subscription: &str) -> Result<()> {
        match self {
            Self::Polar(p) => {
                p.clear_pending_update(subscription).await?;
            }
            Self::Stripe(s) => s.clear_price_change(subscription).await?,
        }
        Ok(())
    }

    /// Ends a subscription at once.
    pub async fn revoke(&self, subscription: &str) -> Result<()> {
        match self {
            Self::Polar(p) => p.revoke_subscription(subscription).await?,
            Self::Stripe(s) => s.cancel_now(subscription).await?,
        }
        Ok(())
    }

    /// A link to the provider's page for the payment method and invoices. Polar finds the buyer
    /// by our account, Stripe by its own customer.
    pub async fn portal(
        &self,
        account: &str,
        customer: &str,
        back: &str,
    ) -> Result<Option<String>> {
        Ok(match self {
            Self::Polar(p) => p.customer_portal(account, back).await?,
            Self::Stripe(s) => s.customer_portal(customer, back).await?,
        })
    }

    /// Gives a whole payment back; `paid` is what it cost with tax. Returns the refund's ID.
    pub async fn refund(&self, order: &str, paid: i64) -> Result<String> {
        Ok(match self {
            Self::Polar(p) => {
                p.refund(order, paid, "customer_request", REFUND_NOTE)
                    .await?
            }
            Self::Stripe(s) => s.refund(order, None).await?,
        })
    }

    /// Gives a part of a payment back; see [`part`] for `amount`.
    pub async fn refund_part(&self, order: &str, amount: i64) -> Result<String> {
        Ok(match self {
            Self::Polar(p) => {
                p.refund(order, amount, "customer_request", REFUND_NOTE)
                    .await?
            }
            Self::Stripe(s) => s.refund(order, Some(amount)).await?,
        })
    }

    /// What was given back of a payment so far, in the amounts of [`part`].
    pub async fn refunded_so_far(&self, order: &str) -> Result<i64> {
        Ok(match self {
            Self::Polar(p) => p.refunded_so_far(order).await?,
            Self::Stripe(s) => s.refunded_so_far(order).await?,
        })
    }
}

/// What `cents` of an order priced at `price` are in the amounts its `provider` refunds in: Polar
/// takes prices before tax and adds the tax itself, Stripe takes what was `paid`, tax included. All
/// of the price is exactly what was paid.
pub fn part(provider: &str, cents: i64, price: i64, paid: i64) -> i64 {
    if provider == "stripe" {
        share(cents, price, paid)
    } else {
        cents
    }
}

/// `cents` of `price`, as a share of `paid`, rounded down.
fn share(cents: i64, price: i64, paid: i64) -> i64 {
    if price <= 0 {
        return cents;
    }
    let part = i128::from(cents) * i128::from(paid) / i128::from(price);
    i64::try_from(part).unwrap_or(cents)
}

/// The page a success address is on: where a buyer who turns around goes.
pub fn page_of(success: &str) -> &str {
    success.split('?').next().unwrap_or(success)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_payment_with_tax_add_up() {
        // Three lines of 333 cents, paid 1.082 with tax: no cent is lost or given twice.
        let at = |cents| share(cents, 999, 1082);
        let lines = [at(333), at(666) - at(333), at(999) - at(666)];
        assert_eq!(lines.iter().sum::<i64>(), 1082);
        assert!(lines.iter().all(|l| (360..=361).contains(l)));
        assert_eq!(share(333, 999, 999), 333);
        assert_eq!(share(5, 0, 10), 5);
    }

    #[test]
    fn turning_around_goes_back_to_the_page() {
        assert_eq!(
            page_of("https://cyex.tv/shop?checkout={CHECKOUT_ID}"),
            "https://cyex.tv/shop"
        );
    }

    #[test]
    fn checkouts_are_read_alike() {
        let stripe = from_stripe(
            crate::stripe::Checkout {
                id: "cs_1".into(),
                url: None,
                currency: Some("USD".into()),
                subtotal: Some(399),
                expires_at: Some(1_798_000_000),
            },
            true,
        );
        assert_eq!(stripe.expires_at.unwrap().timestamp(), 1_798_000_000);
        assert!(stripe.trial);
        assert_eq!(currency(Some("us".into())), None);
    }
}
