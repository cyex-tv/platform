//! cyex.tv's own Stripe account (ADR 0104): its settings, the API calls checkouts, subscriptions
//! and refunds make, and the webhook signature check. With Managed Payments on (the default)
//! Stripe's Link is the merchant of record and works out the tax, like Polar.
//!
//! No card data ever reaches cyex.tv; the buyer pays on Stripe's hosted page.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cyex_tv_shared::config::ConfigError;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::Value;
use sha2::Sha256;

/// How far a webhook's timestamp may be from now, either way.
pub const WEBHOOK_TOLERANCE_SECS: i64 = 300;
/// The API version every request pins. Webhook payloads only name objects, which are then read
/// with this version, so the endpoint's own version doesn't matter.
pub const API_VERSION: &str = "2026-12-16.endive";
pub const API_URL: &str = "https://api.stripe.com";
/// The product category of everything sold (software as a service, personal use), one Managed
/// Payments takes.
pub const TAX_CODE: &str = "txcd_10103000";
/// The longest free trial a checkout may ask for, in days.
pub const TRIAL_DAYS_MAX: u32 = 730;
/// How soon and how late a checkout may be set to run out, in seconds from now. Stripe takes 30
/// minutes to 24 hours; the margins cover the time on the way and clocks that differ.
const EXPIRES_MIN_SECS: i64 = 31 * 60;
const EXPIRES_MAX_SECS: i64 = 23 * 3600 + 50 * 60;
const TIMEOUT: Duration = Duration::from_secs(10);

/// `CYEX_TV_STRIPE_*`. Every value is optional: without the secret key checkouts are
/// unavailable, without the webhook secret the webhook answers 503.
#[derive(Clone)]
pub struct StripeConfig {
    /// A restricted key is enough (`docs/setup/owner-steps.md` lists its permissions).
    pub secret_key: Option<String>,
    pub webhook_secret: Option<String>,
    /// The prices (`price_…`) of the renewing plans and of the one-time gifts; an unset one isn't
    /// offered.
    pub monthly_price_id: Option<String>,
    pub yearly_price_id: Option<String>,
    pub gift_month_price_id: Option<String>,
    pub gift_year_price_id: Option<String>,
    /// Whether Stripe sells for us (merchant of record).
    pub managed_payments: bool,
    /// The API's origin; Stripe's unless a test points it at a fake server.
    pub api_url: String,
}

impl fmt::Debug for StripeConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let set = |v: &Option<String>| if v.is_some() { "<set>" } else { "<unset>" };
        f.debug_struct("StripeConfig")
            .field("secret_key", &set(&self.secret_key))
            .field("webhook_secret", &set(&self.webhook_secret))
            .field("monthly_price_id", &self.monthly_price_id)
            .field("yearly_price_id", &self.yearly_price_id)
            .field("gift_month_price_id", &self.gift_month_price_id)
            .field("gift_year_price_id", &self.gift_year_price_id)
            .field("managed_payments", &self.managed_payments)
            .field("api_url", &self.api_url)
            .finish()
    }
}

impl StripeConfig {
    pub fn from_source(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let value = |name: &str| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let managed_payments = match value("CYEX_TV_STRIPE_MANAGED_PAYMENTS").as_deref() {
            None | Some("true") => true,
            Some("false") => false,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    name: "CYEX_TV_STRIPE_MANAGED_PAYMENTS",
                    reason: format!("{other:?} is not true or false"),
                });
            }
        };
        let cfg = Self {
            secret_key: value("CYEX_TV_STRIPE_SECRET_KEY"),
            webhook_secret: value("CYEX_TV_STRIPE_WEBHOOK_SECRET"),
            monthly_price_id: value("CYEX_TV_STRIPE_MONTHLY_PRICE_ID"),
            yearly_price_id: value("CYEX_TV_STRIPE_YEARLY_PRICE_ID"),
            gift_month_price_id: value("CYEX_TV_STRIPE_GIFT_MONTH_PRICE_ID"),
            gift_year_price_id: value("CYEX_TV_STRIPE_GIFT_YEAR_PRICE_ID"),
            managed_payments,
            api_url: API_URL.to_owned(),
        };
        cfg.check_prices()?;
        Ok(cfg)
    }

    /// How often a price has to renew for what it is set as; `None` for gifts, which are paid once.
    fn renews(&self, price: &str) -> Option<&'static str> {
        if self.monthly_price_id.as_deref() == Some(price) {
            Some("month")
        } else if self.yearly_price_id.as_deref() == Some(price) {
            Some("year")
        } else {
            None
        }
    }

    /// What Stripe needs once it is the provider that sells: its key, and the webhook's secret,
    /// without which nobody who paid would get anything. The message names the missing setting.
    pub fn check_selling(&self) -> Result<(), ConfigError> {
        for (name, value) in [
            ("CYEX_TV_STRIPE_SECRET_KEY", &self.secret_key),
            ("CYEX_TV_STRIPE_WEBHOOK_SECRET", &self.webhook_secret),
        ] {
            if value.is_none() {
                return Err(ConfigError::Invalid {
                    name: "CYEX_TV_PAYMENT_PROVIDER",
                    reason: format!("stripe can't sell without {name}, which isn't set"),
                });
            }
        }
        Ok(())
    }

    /// `test` with a test key, else `live`.
    pub fn mode(&self) -> &'static str {
        match self.secret_key.as_deref() {
            Some(key) if key.contains("_test_") => "test",
            _ => "live",
        }
    }

    /// Every price is a price (not a product ID, which looks alike in the dashboard) and sells
    /// one thing: the same one set twice would let a gift be read as a subscription.
    pub fn check_prices(&self) -> Result<(), ConfigError> {
        let set: Vec<(&'static str, &str)> = [
            ("CYEX_TV_STRIPE_MONTHLY_PRICE_ID", &self.monthly_price_id),
            ("CYEX_TV_STRIPE_YEARLY_PRICE_ID", &self.yearly_price_id),
            (
                "CYEX_TV_STRIPE_GIFT_MONTH_PRICE_ID",
                &self.gift_month_price_id,
            ),
            (
                "CYEX_TV_STRIPE_GIFT_YEAR_PRICE_ID",
                &self.gift_year_price_id,
            ),
        ]
        .into_iter()
        .filter_map(|(name, id)| id.as_deref().map(|id| (name, id)))
        .collect();
        for (i, (name, id)) in set.iter().enumerate() {
            if !id.starts_with("price_") {
                return Err(ConfigError::Invalid {
                    name,
                    reason: "isn't a price ID (price_...); open the product and copy its price"
                        .to_owned(),
                });
            }
            if let Some((other, _)) = set[..i].iter().find(|(_, o)| o == id) {
                return Err(ConfigError::Invalid {
                    name,
                    reason: format!("is the same price as {other}; each price sells one thing"),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StripeError {
    #[error("stripe isn't configured")]
    NotConfigured,
    #[error("stripe request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("stripe answered {status}: {code}")]
    Api { status: u16, code: String },
    #[error("stripe's answer couldn't be read")]
    Shape,
}

/// A hosted checkout page Stripe made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub id: String,
    /// `None` when it isn't on Stripe's host (never handed out).
    pub url: Option<String>,
    /// Upper case.
    pub currency: Option<String>,
    /// Before tax.
    pub subtotal: Option<i64>,
    /// Unix seconds.
    pub expires_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Price {
    pub amount_cents: i64,
    /// Upper case.
    pub currency: String,
}

/// The free time a subscription starts with.
#[derive(Clone, Copy, Debug)]
pub enum Trial {
    /// Whole days from when the checkout is finished.
    Days(u32),
    /// Up to this moment (Unix time), which has to be at least 48 hours away.
    Until(i64),
}

/// What a checkout sells.
#[derive(Clone, Copy, Debug)]
pub enum Sale<'a> {
    /// A renewing price, with free time first if it has any.
    Subscription {
        price: &'a str,
        trial: Option<Trial>,
    },
    /// A one-time price of the catalogue.
    Price(&'a str),
    /// One thing priced here, with nothing made in the catalogue.
    Inline {
        name: &'a str,
        amount_cents: i64,
        currency: &'a str,
    },
}

/// Where a subscription stands now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: String,
    pub customer: Option<String>,
    pub status: String,
    pub price: Option<String>,
    pub period_start: Option<i64>,
    pub period_end: Option<i64>,
    /// It ends instead of renewing, whichever way that was asked for.
    pub canceling: bool,
    /// Ends at a date of its own (`cancel_at`), not with the period.
    pub cancel_at_only: bool,
    pub trial_start: Option<i64>,
    pub trial_end: Option<i64>,
    /// The schedule that switches its price later.
    pub schedule: Option<String>,
}

/// A paid invoice of a subscription.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoice {
    pub id: String,
    pub subscription: Option<String>,
    pub billing_reason: Option<String>,
    pub amount_paid: i64,
    /// What it cost with tax once it is paid, also when the customer's balance paid it.
    pub settled: i64,
    pub currency: Option<String>,
    pub price: Option<String>,
    pub period_start: Option<i64>,
    pub period_end: Option<i64>,
    /// The payment that paid it; what a refund names.
    pub payment_intent: Option<String>,
}

/// A longer answer isn't read to its end.
const ANSWER_MAX: usize = 1024 * 1024;
pub const PRICE_TTL: Duration = Duration::from_secs(600);
const PRICE_TIMEOUT: Duration = Duration::from_secs(3);
const PRICE_FAILURE_TTL: Duration = Duration::from_secs(60);

/// The last price Stripe gave, and until when it isn't asked again.
#[derive(Default)]
struct PriceEntry {
    until: Option<Instant>,
    last: Option<Price>,
    /// It doesn't renew the way its setting says, so nothing is sold with it.
    misfit: bool,
}

pub struct Stripe {
    pub cfg: StripeConfig,
    http: reqwest::Client,
    /// Each entry's lock is held while Stripe is asked, so one price is looked up once at a time.
    prices: Mutex<HashMap<String, Arc<tokio::sync::Mutex<PriceEntry>>>>,
}

type Params = Vec<(String, String)>;

fn param(key: &str, value: impl ToString) -> (String, String) {
    (key.to_owned(), value.to_string())
}

impl Stripe {
    pub fn new(cfg: StripeConfig) -> Result<Self, reqwest::Error> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("cyex.tv (+https://cyex.tv)")
            .build()?;
        Ok(Self {
            cfg,
            http,
            prices: Mutex::new(HashMap::new()),
        })
    }

    pub fn checkout_ready(&self) -> bool {
        self.cfg.secret_key.is_some()
    }

    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        params: &[(String, String)],
        timeout: Duration,
    ) -> Result<Value, StripeError> {
        let key = self
            .cfg
            .secret_key
            .as_deref()
            .ok_or(StripeError::NotConfigured)?;
        let mut url = reqwest::Url::parse(&format!("{}{path}", self.cfg.api_url))
            .map_err(|_| StripeError::Shape)?;
        let mut form = String::new();
        if !params.is_empty() {
            let mut encoded = url.clone();
            encoded.query_pairs_mut().clear().extend_pairs(params);
            if method == reqwest::Method::GET {
                url = encoded;
            } else {
                form = encoded.query().unwrap_or_default().to_owned();
            }
        }
        let mut request = self
            .http
            .request(method, url)
            .bearer_auth(key)
            .timeout(timeout)
            .header("Stripe-Version", API_VERSION);
        if !form.is_empty() {
            request = request
                .header("content-type", "application/x-www-form-urlencoded")
                .body(form);
        }
        let mut response = request.send().await?;
        let status = response.status();
        let mut bytes = Vec::new();
        while let Some(part) = response.chunk().await? {
            if bytes.len() + part.len() > ANSWER_MAX {
                return Err(StripeError::Shape);
            }
            bytes.extend_from_slice(&part);
        }
        let value: Value = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) if !status.is_success() => Value::Null,
            Err(_) => return Err(StripeError::Shape),
        };
        if !status.is_success() {
            // `{"error": {"type": ..., "code": ..., "message": ...}}`; not every error has a code.
            let error = &value["error"];
            let code = error["code"]
                .as_str()
                .or_else(|| error["type"].as_str())
                .unwrap_or("unknown")
                .to_owned();
            let code = match error["param"].as_str() {
                Some(param) if param.starts_with("branding_settings") => {
                    BRANDING_REFUSED.to_owned()
                }
                _ => code,
            };
            tracing::warn!(status = status.as_u16(), %code, message = error["message"].as_str(), param = error["param"].as_str(), "stripe refused a request");
            return Err(StripeError::Api {
                status: status.as_u16(),
                code,
            });
        }
        Ok(value)
    }

    async fn get(&self, path: &str, params: &[(String, String)]) -> Result<Value, StripeError> {
        self.send(reqwest::Method::GET, path, params, TIMEOUT).await
    }

    async fn post(&self, path: &str, params: &[(String, String)]) -> Result<Value, StripeError> {
        self.send(reqwest::Method::POST, path, params, TIMEOUT)
            .await
    }

    /// `POST /v1/checkout/sessions`: a hosted page selling one thing. `reference` is the buyer's
    /// account ID and `metadata` a hint for staff; neither ever finds an account or an order (the
    /// session ID the caller stores does). `{CHECKOUT_ID}` in `success_url` becomes the session's
    /// ID.
    pub async fn create_checkout(
        &self,
        sale: Sale<'_>,
        reference: &str,
        metadata: &[(&str, &str)],
        success_url: &str,
        cancel_url: &str,
    ) -> Result<Checkout, StripeError> {
        self.create_checkout_until(sale, reference, metadata, success_url, cancel_url, None)
            .await
    }

    /// [`Self::create_checkout`] with a page that runs out at `until` (Unix time), as near to it as
    /// Stripe takes. `None` leaves Stripe's own time.
    pub async fn create_checkout_until(
        &self,
        sale: Sale<'_>,
        reference: &str,
        metadata: &[(&str, &str)],
        success_url: &str,
        cancel_url: &str,
        until: Option<i64>,
    ) -> Result<Checkout, StripeError> {
        if let Sale::Price(price) | Sale::Subscription { price, .. } = sale
            && self.misfit(price).await
        {
            return Err(StripeError::Shape);
        }
        let mut params = checkout_params(
            sale,
            self.cfg.managed_payments,
            reference,
            metadata,
            success_url,
            cancel_url,
        )?;
        if let Some(until) = until {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
            params.push(expires_param(until, now));
        }
        let mut styled = params.clone();
        styled.extend(branding(success_url));
        let value = match self.post("/v1/checkout/sessions", &styled).await {
            // How the page looks never stops a sale.
            Err(StripeError::Api { code, .. }) if code == BRANDING_REFUSED => {
                self.post("/v1/checkout/sessions", &params).await?
            }
            answer => answer?,
        };
        let id = text(&value["id"]).ok_or(StripeError::Shape)?;
        let url = value["url"].as_str().and_then(checkout_url);
        if url.is_none() {
            tracing::warn!(checkout = %id, "stripe gave no checkout link on its own host; not handed out");
        }
        Ok(Checkout {
            id,
            url,
            currency: value["currency"].as_str().map(str::to_uppercase),
            subtotal: value["amount_subtotal"].as_i64(),
            expires_at: value["expires_at"].as_i64(),
        })
    }

    /// `POST /v1/checkout/sessions/{id}/expire`: an open checkout can't be paid any more. Refused
    /// when it was paid or ran out meanwhile.
    pub async fn expire_checkout(&self, id: &str) -> Result<(), StripeError> {
        let path = format!("{}/expire", safe_path("/v1/checkout/sessions/", id)?);
        self.post(&path, &[]).await.map(|_| ())
    }

    /// Makes sure a checkout can't be paid any more. `false` when it can't be closed, because it was
    /// finished; one that ran out already is fine. An error leaves it open.
    pub async fn close_checkout(&self, id: &str) -> Result<bool, StripeError> {
        match self.expire_checkout(id).await {
            Ok(()) => Ok(true),
            Err(err @ StripeError::Api { .. }) => {
                match self.checkout(id).await?["status"].as_str() {
                    Some("expired") => Ok(true),
                    Some("complete") => Ok(false),
                    _ => Err(err),
                }
            }
            Err(err) => Err(err),
        }
    }

    /// How much of a charge was given back by now, how much it was, and whether that is all of it.
    pub async fn charge(&self, id: &str) -> Result<(i64, i64, bool), StripeError> {
        let value = self.get(&safe_path("/v1/charges/", id)?, &[]).await?;
        value["amount_refunded"]
            .as_i64()
            .zip(value["amount"].as_i64())
            .zip(value["refunded"].as_bool())
            .map(|((back, paid), all)| (back, paid, all))
            .ok_or(StripeError::Shape)
    }

    /// A checkout as it stands now, with what it sold.
    pub async fn checkout(&self, id: &str) -> Result<Value, StripeError> {
        self.get(
            &safe_path("/v1/checkout/sessions/", id)?,
            &[param("expand[]", "line_items")],
        )
        .await
    }

    /// The checkout a subscription (`by` = `subscription`) or a one-time payment
    /// (`payment_intent`) came from.
    pub async fn checkout_id_of(&self, by: &str, id: &str) -> Result<Option<String>, StripeError> {
        let found = self
            .get("/v1/checkout/sessions", &[param(by, id), param("limit", 1)])
            .await?;
        Ok(text(&found["data"][0]["id"]))
    }

    pub async fn subscription(&self, id: &str) -> Result<Subscription, StripeError> {
        let value = self.get(&safe_path("/v1/subscriptions/", id)?, &[]).await?;
        subscription_of(&value).ok_or(StripeError::Shape)
    }

    pub async fn invoice(&self, id: &str) -> Result<Invoice, StripeError> {
        let value = self
            .get(
                &safe_path("/v1/invoices/", id)?,
                &[param("expand[]", "payments")],
            )
            .await?;
        invoice_of(&value).ok_or(StripeError::Shape)
    }

    /// The invoice a payment paid, if it paid one (a one-time checkout's paid none).
    pub async fn invoice_of_payment(
        &self,
        payment_intent: &str,
    ) -> Result<Option<Invoice>, StripeError> {
        let found = self
            .get(
                "/v1/invoice_payments",
                &[
                    param("payment[type]", "payment_intent"),
                    param("payment[payment_intent]", payment_intent),
                    param("limit", 1),
                ],
            )
            .await?;
        match id_of(&found["data"][0]["invoice"]) {
            Some(invoice) => self.invoice(&invoice).await.map(Some),
            None => Ok(None),
        }
    }

    /// `GET /v1/prices/{id}`, kept for [`PRICE_TTL`]. When Stripe doesn't answer, the last price it
    /// gave is served and it isn't asked again for a minute.
    pub async fn price(&self, id: &str) -> Option<Price> {
        let entry = self
            .prices
            .lock()
            .ok()?
            .entry(id.to_owned())
            .or_default()
            .clone();
        let mut entry = entry.lock().await;
        if entry.until.is_some_and(|t| t > Instant::now()) {
            return entry.last.clone();
        }
        let path = safe_path("/v1/prices/", id).ok()?;
        let ttl = match self
            .send(reqwest::Method::GET, &path, &[], PRICE_TIMEOUT)
            .await
        {
            Ok(value) => {
                entry.misfit = !renews_as(&value, self.cfg.renews(id));
                if entry.misfit {
                    tracing::error!(price = %id, "this stripe price doesn't renew the way its setting says; it isn't sold");
                }
                entry.last = price_of(&value).filter(|_| !entry.misfit);
                PRICE_TTL
            }
            Err(err) => {
                tracing::warn!(error = %err, price = %id, "stripe price unavailable");
                PRICE_FAILURE_TTL
            }
        };
        entry.until = Some(Instant::now() + ttl);
        entry.last.clone()
    }

    /// Whether Stripe said that a price renews in another way than its setting says. Not knowing
    /// stops no sale.
    async fn misfit(&self, id: &str) -> bool {
        self.price(id).await;
        let entry = self
            .prices
            .lock()
            .ok()
            .and_then(|prices| prices.get(id).cloned());
        match entry {
            Some(entry) => entry.lock().await.misfit,
            None => false,
        }
    }

    /// Stops (or, with `false`, resumes) renewing at the end of the paid period. A subscription a
    /// schedule holds takes no such change, so the schedule lets go of it first.
    pub async fn set_cancel_at_period_end(
        &self,
        id: &str,
        cancel: bool,
    ) -> Result<(), StripeError> {
        let now = self.subscription(id).await?;
        self.set_cancel(&now, cancel).await
    }

    /// Makes sure nothing more is charged: stops renewing at the end of the paid period, or ends the
    /// subscription at once when its last payment failed. That one would be tried again for weeks;
    /// Stripe stops collecting the open invoices of a subscription that has ended, so they need no
    /// voiding. Returns whether it ended.
    pub async fn stop_charging(&self, id: &str) -> Result<bool, StripeError> {
        let now = self.subscription(id).await?;
        let failed = matches!(now.status.as_str(), "past_due" | "unpaid");
        if failed {
            self.cancel_now(id).await?;
        } else {
            self.set_cancel(&now, true).await?;
        }
        Ok(failed)
    }

    async fn set_cancel(&self, now: &Subscription, cancel: bool) -> Result<(), StripeError> {
        // Over already: there is nothing left to stop.
        if cancel && matches!(now.status.as_str(), "canceled" | "incomplete_expired") {
            return Ok(());
        }
        if let Some(schedule) = &now.schedule {
            self.release_schedule(schedule).await?;
        }
        let change = if !cancel && now.cancel_at_only {
            param("cancel_at", "")
        } else {
            param("cancel_at_period_end", cancel)
        };
        self.post(&safe_path("/v1/subscriptions/", &now.id)?, &[change])
            .await
            .map(|_| ())
    }

    /// `DELETE /v1/subscriptions/{id}`: ends it at once. One that has ended already is fine.
    pub async fn cancel_now(&self, id: &str) -> Result<(), StripeError> {
        let path = safe_path("/v1/subscriptions/", id)?;
        match self
            .send(reqwest::Method::DELETE, &path, &[], TIMEOUT)
            .await
        {
            Ok(_) => Ok(()),
            Err(err @ StripeError::Api { .. }) => match self.subscription(id).await {
                Ok(now) if matches!(now.status.as_str(), "canceled" | "incomplete_expired") => {
                    Ok(())
                }
                _ => Err(err),
            },
            Err(err) => Err(err),
        }
    }

    /// Charges a subscription next at `until` (Unix seconds), later or earlier than it would be, and
    /// every period from there on as usual. Stripe calls the time until then a trial; nothing is
    /// charged, credited or prorated now (ADR 0117). A schedule that holds the subscription lets go
    /// of it first, so a switch of price it had planned has to be planned again
    /// ([`Self::schedule_price_change`]).
    pub async fn charge_next_at(&self, now: &Subscription, until: i64) -> Result<(), StripeError> {
        if let Some(schedule) = &now.schedule {
            self.release_schedule(schedule).await?;
        }
        self.post(
            &safe_path("/v1/subscriptions/", &now.id)?,
            &[
                param("trial_end", until),
                param("proration_behavior", "none"),
            ],
        )
        .await
        .map(|_| ())
    }

    /// The price a subscription's schedule switches it to next, and when (Unix seconds).
    pub async fn scheduled_price(
        &self,
        subscription: &Subscription,
    ) -> Result<Option<(String, i64)>, StripeError> {
        let Some(schedule) = &subscription.schedule else {
            return Ok(None);
        };
        let value = self
            .get(&safe_path("/v1/subscription_schedules/", schedule)?, &[])
            .await?;
        Ok(next_price(&value, subscription))
    }

    /// Switches a subscription to another price when its paid period ends, through a schedule of
    /// two phases: what it has until then, then one period of `price`, after which the schedule
    /// lets go and it renews by itself. Nothing is charged or credited now. Free time keeps running:
    /// a phase without its `trial_end` would end it and charge at once.
    pub async fn schedule_price_change(
        &self,
        id: &str,
        price: &str,
        yearly: bool,
    ) -> Result<(), StripeError> {
        let now = self.subscription(id).await?;
        let current = now.price.clone().ok_or(StripeError::Shape)?;
        if let Some(schedule) = &now.schedule {
            self.release_schedule(schedule).await?;
        }
        let made = self
            .post(
                "/v1/subscription_schedules",
                &[param("from_subscription", id)],
            )
            .await?;
        let schedule = text(&made["id"]).ok_or(StripeError::Shape)?;
        let phase = &made["phases"][0];
        let changed = match (
            phase["start_date"].as_i64(),
            phase["end_date"].as_i64().or(now.period_end),
        ) {
            (Some(start), Some(end)) => {
                let free = (now.status == "trialing").then(|| param("phases[0][trial_end]", end));
                let mut params = vec![
                    param("end_behavior", "release"),
                    param("proration_behavior", "none"),
                    param("phases[0][items][0][price]", current),
                    param("phases[0][items][0][quantity]", 1),
                    param("phases[0][start_date]", start),
                    param("phases[0][end_date]", end),
                    param("phases[0][proration_behavior]", "none"),
                    param("phases[1][items][0][price]", price),
                    param("phases[1][items][0][quantity]", 1),
                    param(
                        "phases[1][duration][interval]",
                        if yearly { "year" } else { "month" },
                    ),
                    param("phases[1][duration][interval_count]", 1),
                    param("phases[1][proration_behavior]", "none"),
                ];
                params.extend(free);
                self.post(
                    &safe_path("/v1/subscription_schedules/", &schedule)?,
                    &params,
                )
                .await
            }
            _ => Err(StripeError::Shape),
        };
        if let Err(err) = changed {
            // A schedule without the switch would only block later changes.
            if let Err(left) = self.release_schedule(&schedule).await {
                tracing::error!(error = %left, %schedule, "releasing a half-made stripe schedule failed");
            }
            return Err(err);
        }
        Ok(())
    }

    /// Drops a scheduled price change; nothing when there is none.
    pub async fn clear_price_change(&self, id: &str) -> Result<(), StripeError> {
        match self.subscription(id).await?.schedule {
            Some(schedule) => self.release_schedule(&schedule).await,
            None => Ok(()),
        }
    }

    async fn release_schedule(&self, schedule: &str) -> Result<(), StripeError> {
        let path = format!(
            "{}/release",
            safe_path("/v1/subscription_schedules/", schedule)?
        );
        self.post(&path, &[]).await.map(|_| ())
    }

    /// `POST /v1/billing_portal/sessions`: Stripe's page for the customer's payment method and
    /// invoices. `None` when the link isn't on Stripe's host.
    pub async fn customer_portal(
        &self,
        customer: &str,
        return_url: &str,
    ) -> Result<Option<String>, StripeError> {
        let value = self
            .post(
                "/v1/billing_portal/sessions",
                &[param("customer", customer), param("return_url", return_url)],
            )
            .await?;
        let url = portal_url(value["url"].as_str().ok_or(StripeError::Shape)?);
        if url.is_none() {
            tracing::warn!("stripe gave a portal link outside its host; not handed out");
        }
        Ok(url)
    }

    /// What was given back of a payment so far, tax included.
    pub async fn refunded_so_far(&self, payment_intent: &str) -> Result<i64, StripeError> {
        let found = self
            .get(
                "/v1/charges",
                &[param("payment_intent", payment_intent), param("limit", 100)],
            )
            .await?;
        Ok(found["data"]
            .as_array()
            .ok_or(StripeError::Shape)?
            .iter()
            .filter_map(|c| c["amount_refunded"].as_i64())
            .sum())
    }

    /// `POST /v1/refunds`: gives a payment back, all that is left of it or `amount_cents` (tax
    /// included). Returns the refund's ID.
    pub async fn refund(
        &self,
        payment_intent: &str,
        amount_cents: Option<i64>,
    ) -> Result<String, StripeError> {
        let mut params = vec![
            param("payment_intent", payment_intent),
            param("reason", "requested_by_customer"),
        ];
        if let Some(amount) = amount_cents {
            params.push(param("amount", amount));
        }
        let value = self.post("/v1/refunds", &params).await?;
        if matches!(value["status"].as_str(), Some("failed" | "canceled")) {
            return Err(StripeError::Api {
                status: 200,
                code: "refund_failed".to_owned(),
            });
        }
        text(&value["id"]).ok_or(StripeError::Shape)
    }
}

/// What an error about the look of the page is called here.
const BRANDING_REFUSED: &str = "branding_refused";

/// The checkout page in the site's dark theme (`tokens.css`: `--bg` and `--accent`). Set with each
/// checkout and not in the dashboard, where cyex deck shares the account. The icon only comes from
/// an https site: Stripe has to be able to fetch it.
fn branding(success_url: &str) -> Params {
    let mut params = vec![
        param("branding_settings[display_name]", "cyex.tv"),
        param("branding_settings[background_color]", "#08090c"),
        param("branding_settings[button_color]", "#145aff"),
        param("branding_settings[border_style]", "rectangular"),
        param("branding_settings[font_family]", "inter"),
    ];
    if let Ok(site) = reqwest::Url::parse(success_url)
        && site.scheme() == "https"
    {
        let icon = format!(
            "{}/apple-touch-icon.png",
            site.origin().ascii_serialization()
        );
        params.push(param("branding_settings[icon][type]", "url"));
        params.push(param("branding_settings[icon][url]", icon));
    }
    params
}

/// When a checkout page runs out: `until`, kept within what Stripe takes from `now`.
fn expires_param(until: i64, now: i64) -> (String, String) {
    let at = until.clamp(now + EXPIRES_MIN_SECS, now + EXPIRES_MAX_SECS);
    param("expires_at", at)
}

fn checkout_params(
    sale: Sale<'_>,
    managed: bool,
    reference: &str,
    metadata: &[(&str, &str)],
    success_url: &str,
    cancel_url: &str,
) -> Result<Params, StripeError> {
    let mut params = vec![
        param("client_reference_id", reference),
        param(
            "success_url",
            success_url.replace("{CHECKOUT_ID}", "{CHECKOUT_SESSION_ID}"),
        ),
        param("cancel_url", cancel_url),
        param("line_items[0][quantity]", 1),
        param("managed_payments[enabled]", managed),
    ];
    for (key, value) in metadata {
        params.push(param(&format!("metadata[{key}]"), value));
    }
    match sale {
        Sale::Subscription { price, trial } => {
            params.push(param("mode", "subscription"));
            params.push(param("line_items[0][price]", price));
            for (key, value) in metadata {
                params.push(param(&format!("subscription_data[metadata][{key}]"), value));
            }
            match trial {
                // Shorter than promised is never asked for.
                Some(Trial::Days(days)) if days > TRIAL_DAYS_MAX => {
                    return Err(StripeError::Api {
                        status: 400,
                        code: "trial_too_long".to_owned(),
                    });
                }
                Some(Trial::Days(days)) => {
                    params.push(param("subscription_data[trial_period_days]", days.max(1)));
                }
                Some(Trial::Until(end)) => {
                    params.push(param("subscription_data[trial_end]", end));
                }
                None => {}
            }
            if trial.is_some() {
                params.push(param("payment_method_collection", "always"));
            }
        }
        Sale::Price(price) => {
            params.push(param("mode", "payment"));
            params.push(param("line_items[0][price]", price));
        }
        Sale::Inline {
            name,
            amount_cents,
            currency,
        } => {
            let name: String = name.chars().take(250).collect();
            params.push(param("mode", "payment"));
            params.push(param(
                "line_items[0][price_data][currency]",
                currency.to_ascii_lowercase(),
            ));
            params.push(param(
                "line_items[0][price_data][unit_amount]",
                amount_cents,
            ));
            // Tax comes on top, as the site says.
            params.push(param(
                "line_items[0][price_data][tax_behavior]",
                "exclusive",
            ));
            params.push(param("line_items[0][price_data][product_data][name]", name));
            params.push(param(
                "line_items[0][price_data][product_data][tax_code]",
                TAX_CODE,
            ));
        }
    }
    Ok(params)
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// The ID in a field that holds either an ID or the expanded object.
pub fn id_of(value: &Value) -> Option<String> {
    text(value).or_else(|| text(&value["id"]))
}

/// Whether a price renews `every` month or year (`None`: is paid once).
fn renews_as(price: &Value, every: Option<&str>) -> bool {
    match price["type"].as_str() {
        Some("recurring") => {
            every.is_some()
                && price["recurring"]["interval"].as_str() == every
                && price["recurring"]["interval_count"].as_i64().unwrap_or(1) == 1
        }
        Some(_) => every.is_none(),
        None => true,
    }
}

fn price_of(value: &Value) -> Option<Price> {
    let currency = value["currency"].as_str()?.to_ascii_uppercase();
    (currency.len() == 3 && value["active"].as_bool() != Some(false)).then_some(())?;
    Some(Price {
        amount_cents: value["unit_amount"].as_i64().filter(|a| *a >= 0)?,
        currency,
    })
}

fn subscription_of(value: &Value) -> Option<Subscription> {
    let item = &value["items"]["data"][0];
    let at_end = value["cancel_at_period_end"].as_bool().unwrap_or(false);
    let at_date = value["cancel_at"].as_i64().is_some();
    Some(Subscription {
        id: text(&value["id"])?,
        customer: id_of(&value["customer"]),
        status: text(&value["status"])?,
        price: id_of(&item["price"]),
        period_start: item["current_period_start"].as_i64(),
        period_end: item["current_period_end"].as_i64(),
        canceling: at_end || at_date,
        cancel_at_only: at_date && !at_end,
        trial_start: value["trial_start"].as_i64(),
        trial_end: value["trial_end"].as_i64(),
        schedule: id_of(&value["schedule"]),
    })
}

/// The first phase of a schedule that starts when the subscription's paid period ends, or later,
/// at another price.
fn next_price(schedule: &Value, subscription: &Subscription) -> Option<(String, i64)> {
    let from = subscription.period_end?;
    schedule["phases"].as_array()?.iter().find_map(|phase| {
        let start = phase["start_date"].as_i64().filter(|s| *s >= from)?;
        let price = id_of(&phase["items"][0]["price"])?;
        (Some(&price) != subscription.price.as_ref()).then_some((price, start))
    })
}

fn invoice_of(value: &Value) -> Option<Invoice> {
    // The line that buys the newest time: a paid change of plan also lists what was left of the
    // old one.
    let line = value["lines"]["data"]
        .as_array()
        .and_then(|lines| lines.iter().max_by_key(|l| l["period"]["end"].as_i64()));
    let line = line.unwrap_or(&Value::Null);
    let payment_intent = value["payments"]["data"].as_array().and_then(|payments| {
        payments
            .iter()
            .filter(|p| p["status"].as_str() == Some("paid"))
            .find_map(|p| id_of(&p["payment"]["payment_intent"]))
    });
    let amount_paid = value["amount_paid"].as_i64()?;
    let settled = match value["total"].as_i64() {
        Some(total) if amount_paid == 0 && value["status"].as_str() == Some("paid") => total.max(0),
        _ => amount_paid,
    };
    Some(Invoice {
        id: text(&value["id"])?,
        subscription: id_of(&value["parent"]["subscription_details"]["subscription"]),
        billing_reason: text(&value["billing_reason"]),
        amount_paid,
        settled,
        currency: text(&value["currency"]),
        price: id_of(&line["pricing"]["price_details"]["price"]),
        period_start: line["period"]["start"].as_i64(),
        period_end: line["period"]["end"].as_i64(),
        payment_intent,
    })
}

/// `prefix` and `id`, only for an ID that is safe in a path.
fn safe_path(prefix: &str, id: &str) -> Result<String, StripeError> {
    let ok = !id.is_empty()
        && id.len() <= 100
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(format!("{prefix}{id}"))
    } else {
        Err(StripeError::Shape)
    }
}

/// A link when it is `https` on exactly `host` (default port, no credentials).
fn on_host(raw: &str, host: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    let ok = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str() == Some(host);
    // As Stripe wrote it: the part after `#` belongs to the link.
    ok.then(|| raw.to_owned())
}

/// A hosted checkout link; anything else is never handed to the website.
pub fn checkout_url(raw: &str) -> Option<String> {
    on_host(raw, "checkout.stripe.com")
}

pub fn portal_url(raw: &str) -> Option<String> {
    on_host(raw, "billing.stripe.com")
}

// Webhooks

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureError {
    /// The header is missing or unreadable.
    Malformed,
    /// The timestamp is too far from now.
    Stale,
    /// No signature matches.
    Mismatch,
}

/// A longer `Stripe-Signature` header is refused unread.
pub const MAX_SIGNATURE_HEADER: usize = 1024;
/// At most this many `v1` entries (Stripe sends one per secret while one is rolled).
pub const MAX_SIGNATURES: usize = 5;

fn mac(secret: &str, timestamp: &str, body: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    mac
}

fn unhex(raw: &str) -> Option<Vec<u8>> {
    if raw.len() != 64 || !raw.is_ascii() {
        return None;
    }
    (0..32)
        .map(|i| u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// Checks `Stripe-Signature` (`t=<unix>,v1=<hex>,…`) against the raw body: HMAC-SHA256 of
/// `"<t>.<body>"` with the endpoint's secret, compared in constant time; one matching `v1` is
/// enough. The body's MAC is computed once, whatever the header holds.
pub fn verify_signature(
    secret: &str,
    header: Option<&str>,
    body: &[u8],
    now_unix: i64,
) -> Result<(), SignatureError> {
    let header = header
        .filter(|h| h.len() <= MAX_SIGNATURE_HEADER)
        .ok_or(SignatureError::Malformed)?;
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", t)) => timestamp = Some(t),
            Some(("v1", v)) => signatures.push(v),
            _ => {}
        }
    }
    if signatures.len() > MAX_SIGNATURES {
        return Err(SignatureError::Malformed);
    }
    let signatures: Vec<Vec<u8>> = signatures.into_iter().filter_map(unhex).collect();
    let timestamp = timestamp.ok_or(SignatureError::Malformed)?;
    let at: i64 = timestamp.parse().map_err(|_| SignatureError::Malformed)?;
    if signatures.is_empty() {
        return Err(SignatureError::Malformed);
    }
    if now_unix
        .checked_sub(at)
        .and_then(i64::checked_abs)
        .is_none_or(|d| d > WEBHOOK_TOLERANCE_SECS)
    {
        return Err(SignatureError::Stale);
    }
    let expected = mac(secret, timestamp, body);
    if signatures
        .iter()
        .any(|s| expected.clone().verify_slice(s).is_ok())
    {
        Ok(())
    } else {
        Err(SignatureError::Mismatch)
    }
}

/// The `Stripe-Signature` value for `body` (for tests).
pub fn sign(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let digest = mac(secret, &timestamp.to_string(), body)
        .finalize()
        .into_bytes();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("t={timestamp},v1={hex}")
}

/// The parts of an event the shop reads.
#[derive(Clone, Debug, Deserialize)]
pub struct Event {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    /// When it happened (Unix seconds), however late it is told.
    #[serde(default)]
    pub created: Option<i64>,
    pub data: EventData,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EventData {
    pub object: Value,
}

#[cfg(test)]
mod tests;
