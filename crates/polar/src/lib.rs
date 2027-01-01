//! cyex.tv's own Polar account (ADR 0049): its settings, the API calls the shop makes (create a
//! checkout for an order, refund one), and the webhook signature check. Polar is the merchant of
//! record; the api shares this crate with nothing else.
//!
//! No card data ever reaches cyex.tv; the buyer pays in Polar's checkout (an overlay on our page,
//! or Polar's hosted page).

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use cyex_tv_shared::config::ConfigError;
use hmac::digest::CtOutput;
use hmac::digest::generic_array::GenericArray;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;

/// How far a webhook's timestamp may be from now, either way.
pub const WEBHOOK_TOLERANCE_SECS: i64 = 300;
/// The API version every request pins (the `Polar-Version` header). The webhook endpoint in
/// Polar's dashboard is set to the same one, so payloads and calls agree.
pub const API_VERSION: &str = "2027-01";
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolarEnv {
    Sandbox,
    Production,
}

impl PolarEnv {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::Production => "production",
        }
    }

    pub fn api_url(self) -> &'static str {
        match self {
            Self::Sandbox => "https://sandbox-api.polar.sh",
            Self::Production => "https://api.polar.sh",
        }
    }
}

/// `CYEX_TV_POLAR_*`. Every value is optional: without the access token checkout answers
/// `checkout_unavailable`, without the webhook secret the webhook answers 503.
#[derive(Clone)]
pub struct PolarConfig {
    pub env: PolarEnv,
    pub access_token: Option<String>,
    pub webhook_secret: Option<String>,
    /// The Polar product of the renewing subscription (ADR 0049); unset, subscribing is
    /// unavailable and nothing else changes.
    pub subscription_product_id: Option<String>,
    /// The yearly renewing subscription (ADR 0053); unset, only monthly is offered.
    pub subscription_yearly_product_id: Option<String>,
    /// The one-time products of a gifted month and a gifted year (ADR 0053); unset, that gift
    /// isn't offered.
    pub gift_month_product_id: Option<String>,
    pub gift_year_product_id: Option<String>,
    /// The API's origin; `env`'s unless a test points it at a fake server.
    pub api_url: String,
}

impl fmt::Debug for PolarConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let set = |v: &Option<String>| if v.is_some() { "<set>" } else { "<unset>" };
        f.debug_struct("PolarConfig")
            .field("env", &self.env)
            .field("access_token", &set(&self.access_token))
            .field("webhook_secret", &set(&self.webhook_secret))
            .field("subscription_product_id", &self.subscription_product_id)
            .field(
                "subscription_yearly_product_id",
                &self.subscription_yearly_product_id,
            )
            .field("gift_month_product_id", &self.gift_month_product_id)
            .field("gift_year_product_id", &self.gift_year_product_id)
            .field("api_url", &self.api_url)
            .finish()
    }
}

impl PolarConfig {
    pub fn from_source(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let value = |name: &str| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let env = match value("CYEX_TV_POLAR_ENV").as_deref() {
            None | Some("production") => PolarEnv::Production,
            Some("sandbox") => PolarEnv::Sandbox,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    name: "CYEX_TV_POLAR_ENV",
                    reason: format!("{other:?} is not production or sandbox"),
                });
            }
        };
        let cfg = Self {
            env,
            access_token: value("CYEX_TV_POLAR_ACCESS_TOKEN"),
            webhook_secret: value("CYEX_TV_POLAR_WEBHOOK_SECRET"),
            subscription_product_id: value("CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID"),
            subscription_yearly_product_id: value("CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID"),
            gift_month_product_id: value("CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID"),
            gift_year_product_id: value("CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID"),
            api_url: env.api_url().to_owned(),
        };
        cfg.check_products()?;
        Ok(cfg)
    }

    /// The configured products by what they sell, set ones only.
    pub fn products(&self) -> Vec<(&'static str, &str)> {
        [
            (
                "CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID",
                &self.subscription_product_id,
            ),
            (
                "CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID",
                &self.subscription_yearly_product_id,
            ),
            (
                "CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID",
                &self.gift_month_product_id,
            ),
            (
                "CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID",
                &self.gift_year_product_id,
            ),
        ]
        .into_iter()
        .filter_map(|(name, id)| id.as_deref().map(|id| (name, id)))
        .collect()
    }

    /// Each product sells one thing: the same ID set for two of them would let an order of one
    /// be read as the other (a gift as a subscription, a month as a year), so it refuses to start.
    pub fn check_products(&self) -> Result<(), ConfigError> {
        let set = self.products();
        for (i, (name, id)) in set.iter().enumerate() {
            if let Some((other, _)) = set[..i].iter().find(|(_, o)| o == id) {
                return Err(ConfigError::Invalid {
                    name,
                    reason: format!("is the same product as {other}; each product sells one thing"),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PolarError {
    #[error("polar isn't configured")]
    NotConfigured,
    #[error("polar request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("polar answered {status}: {code}")]
    Api { status: u16, code: String },
    #[error("polar's answer couldn't be read")]
    Shape,
}

impl PolarError {
    /// Polar's answer (403) to ending a subscription that has ended, or is set to end, already.
    pub fn already_canceled(&self) -> bool {
        matches!(self, Self::Api { code, .. } if code == "AlreadyCanceledSubscription")
    }
}

/// The longest free trial Polar takes, in days (`trial_interval_count` is 1 to 1000).
pub const TRIAL_DAYS_MAX: u32 = 1000;

/// The highest `trial_interval_count` Polar takes, whatever the unit (`day`, `week`, `month`,
/// `year`; Polar's checkout API, `maximum: 1000`).
const TRIAL_COUNT_MAX: u32 = 1000;

/// The trial Polar is asked for so that it lasts at least `days` (ADR 0085): whole days up to
/// [`TRIAL_DAYS_MAX`], else whole weeks, else whole months of 28 days or more, each rounded up
/// so the first charge never comes before the time promised. Answers Polar's
/// `(trial_interval, trial_interval_count)`; the count stays within Polar's 1 to 1000.
pub fn trial_interval(days: u32) -> (&'static str, u32) {
    let days = days.max(1);
    if days <= TRIAL_DAYS_MAX {
        ("day", days)
    } else if days.div_ceil(7) <= TRIAL_COUNT_MAX {
        ("week", days.div_ceil(7))
    } else {
        ("month", days.div_ceil(28).min(TRIAL_COUNT_MAX))
    }
}

/// A checkout made for an order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub id: String,
    /// Polar's checkout page; `None` when it isn't on an allowed host (never handed out).
    pub url: Option<String>,
    /// Polar's currency for it (upper case), checked again when the order is paid.
    pub currency: Option<String>,
    pub total_amount: Option<i64>,
    pub expires_at: Option<String>,
    /// Whether Polar says this checkout starts with a free trial (ADR 0055).
    pub trial: bool,
}

/// A product's price as Polar lists it: the smallest unit of `currency` (upper case).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Price {
    pub amount_cents: i64,
    pub currency: String,
}

/// Where a subscription stands now, as Polar says it (times in RFC 3339).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub status: String,
    pub period_end: Option<String>,
    /// It ends instead of renewing.
    pub canceling: bool,
    pub modified_at: Option<String>,
    /// The product it switches to at the renewal, when a change waits for it.
    pub next_product: Option<String>,
}

/// When a subscription object of Polar's is charged next (RFC 3339): while it is a trial at the
/// trial's end, whatever period it names.
pub fn charged_at(sub: &Value) -> Option<&str> {
    sub["trial_end"]
        .as_str()
        .filter(|_| sub["status"].as_str() == Some("trialing"))
        .or_else(|| sub["current_period_end"].as_str())
}

fn subscription_of(value: &Value) -> Option<Subscription> {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    Some(Subscription {
        status: text(&value["status"])?,
        period_end: charged_at(value).map(str::to_owned),
        canceling: value["cancel_at_period_end"].as_bool().unwrap_or(false),
        modified_at: text(&value["modified_at"]),
        next_product: text(&value["pending_update"]["product_id"]),
    })
}

/// How long a product's price is kept before Polar is asked again.
/// A longer answer isn't read to its end.
const ANSWER_MAX: usize = 1024 * 1024;
pub const PRICE_TTL: Duration = Duration::from_secs(600);
/// A price lookup waits this long at most: pages that show prices don't hang on Polar.
const PRICE_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a failed price lookup is remembered (no price shown meanwhile).
const PRICE_FAILURE_TTL: Duration = Duration::from_secs(60);

/// Per product: when it was last asked, what Polar answered then (`None`: it failed), and the
/// last price it did give (served while a later lookup fails).
#[derive(Clone, Default)]
struct PriceEntry {
    at: Option<Instant>,
    answered: bool,
    last: Option<Price>,
}

type PriceCache = Mutex<HashMap<String, PriceEntry>>;

pub struct Polar {
    pub cfg: PolarConfig,
    http: reqwest::Client,
    prices: PriceCache,
    /// One lookup per product at a time; others wait for its answer (single flight).
    price_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Polar {
    pub fn new(cfg: PolarConfig) -> Result<Self, reqwest::Error> {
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
            price_locks: Mutex::new(HashMap::new()),
        })
    }

    pub fn checkout_ready(&self) -> bool {
        self.cfg.access_token.is_some()
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value, PolarError> {
        self.send(reqwest::Method::POST, path, Some(body)).await
    }

    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, PolarError> {
        self.send_timed(method, path, body, TIMEOUT).await
    }

    async fn send_timed(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        timeout: Duration,
    ) -> Result<Value, PolarError> {
        let token = self
            .cfg
            .access_token
            .as_deref()
            .ok_or(PolarError::NotConfigured)?;
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.cfg.api_url))
            .bearer_auth(token)
            .timeout(timeout)
            .header("Polar-Version", API_VERSION);
        if let Some(body) = &body {
            request = request.json(body);
        }
        let mut response = request.send().await?;
        let status = response.status();
        // An empty body (a delete may answer one) is `null`.
        let mut bytes = Vec::new();
        while let Some(part) = response.chunk().await? {
            if bytes.len() + part.len() > ANSWER_MAX {
                return Err(PolarError::Shape);
            }
            bytes.extend_from_slice(&part);
        }
        let value: Value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).map_err(|_| PolarError::Shape)?
        };
        if !status.is_success() {
            // Polar's errors are `{"error": "<type>", "detail": ...}`.
            let code = value["error"].as_str().unwrap_or("unknown").to_owned();
            return Err(PolarError::Api {
                status: status.as_u16(),
                code,
            });
        }
        Ok(value)
    }

    /// `POST /v1/checkouts/` for one Polar product, tagged with our order ID and the buyer's
    /// account ID. The overlay opens on `embed_origin`; Polar sends the buyer to `success_url`.
    pub async fn create_checkout(
        &self,
        product_id: &str,
        order_id: &str,
        account_id: &str,
        embed_origin: &str,
        success_url: &str,
    ) -> Result<Checkout, PolarError> {
        let value = self
            .post(
                "/v1/checkouts/",
                json!({
                    "products": [product_id],
                    "metadata": { "cyex_tv_order_id": order_id },
                    "external_customer_id": account_id,
                    "embed_origin": embed_origin,
                    "success_url": success_url,
                    "allow_discount_codes": false,
                }),
            )
            .await?;
        checkout_of(&value)
    }

    /// `POST /v1/products/`: a one-off, private, one-time product with one fixed price, for a
    /// cart's total (ADR 0073). `name` is cut to Polar's 64 characters (at least 3);
    /// `amount_cents` is in the smallest unit of `currency`. Needs `products:write`. Returns the
    /// product's ID.
    pub async fn create_cart_product(
        &self,
        name: &str,
        description: &str,
        amount_cents: i64,
        currency: &str,
        order_id: &str,
    ) -> Result<String, PolarError> {
        let value = self
            .post(
                "/v1/products/",
                cart_product_body(name, description, amount_cents, currency, order_id),
            )
            .await?;
        value["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or(PolarError::Shape)
    }

    /// `PATCH /v1/products/{id}` with `is_archived: true`: the product can't be bought any more.
    /// Needs `products:write`.
    pub async fn archive_product(&self, product_id: &str) -> Result<(), PolarError> {
        self.send(
            reqwest::Method::PATCH,
            &safe_path("/v1/products/", product_id)?,
            Some(json!({ "is_archived": true })),
        )
        .await
        .map(|_| ())
    }

    /// `POST /v1/checkouts/` for the renewing subscription's product, tagged with the buyer's
    /// account ID (metadata is never what finds the account; the checkout ID stored by the
    /// caller is).
    pub async fn create_subscription_checkout(
        &self,
        product_id: &str,
        account_id: &str,
        embed_origin: &str,
        success_url: &str,
    ) -> Result<Checkout, PolarError> {
        let value = self
            .post(
                "/v1/checkouts/",
                json!({
                    "products": [product_id],
                    "metadata": { "cyex_tv_account_id": account_id, "cyex_tv_kind": "subscription" },
                    "external_customer_id": account_id,
                    "embed_origin": embed_origin,
                    "success_url": success_url,
                    "allow_discount_codes": false,
                }),
            )
            .await?;
        checkout_of(&value)
    }

    /// `POST /v1/checkouts/` for the renewing subscription's product with a free trial of
    /// `days` first (ADR 0055): Polar takes a payment method, charges nothing, and charges the
    /// product's price when the trial ends unless it was cancelled. Tagged like
    /// [`Self::create_subscription_checkout`]; the caller stores the checkout ID. `tag` says
    /// what the trial is for (`code` or `campaign`, ADR 0056); an audit hint only. A trial
    /// longer than Polar's longest in days is asked for in weeks or months ([`trial_interval`]).
    pub async fn create_trial_checkout(
        &self,
        product_id: &str,
        account_id: &str,
        embed_origin: &str,
        success_url: &str,
        days: u32,
        tag: &str,
    ) -> Result<Checkout, PolarError> {
        let (interval, count) = trial_interval(days);
        let value = self
            .post(
                "/v1/checkouts/",
                json!({
                    "products": [product_id],
                    "metadata": {
                        "cyex_tv_account_id": account_id,
                        "cyex_tv_kind": "subscription",
                        "cyex_tv_trial": tag,
                    },
                    "external_customer_id": account_id,
                    "embed_origin": embed_origin,
                    "success_url": success_url,
                    "allow_discount_codes": false,
                    "allow_trial": true,
                    "trial_interval": interval,
                    "trial_interval_count": count,
                }),
            )
            .await?;
        checkout_of(&value)
    }

    /// `POST /v1/checkouts/` for a gift's one-time product, tagged with our gift ID and the
    /// buyer's account ID. The tags are an audit hint only: who gets the gift, whether it is
    /// anonymous and which product it is are read from our own row, found by the checkout ID
    /// the caller stores (ADR 0053).
    pub async fn create_gift_checkout(
        &self,
        product_id: &str,
        gift_id: &str,
        buyer_id: &str,
        embed_origin: &str,
        success_url: &str,
    ) -> Result<Checkout, PolarError> {
        let value = self
            .post(
                "/v1/checkouts/",
                json!({
                    "products": [product_id],
                    "metadata": { "cyex_tv_kind": "gift", "cyex_tv_gift_id": gift_id },
                    "external_customer_id": buyer_id,
                    "embed_origin": embed_origin,
                    "success_url": success_url,
                    "allow_discount_codes": false,
                }),
            )
            .await?;
        checkout_of(&value)
    }

    /// `GET /v1/products/{id}`: the product's fixed price, kept for [`PRICE_TTL`]. Only one
    /// lookup per product runs at a time; callers that miss meanwhile wait for it. When Polar
    /// doesn't answer, the last price it gave is served (`None` if it never gave one: the site
    /// says "price at checkout"), and Polar isn't asked again for a minute.
    pub async fn product_price(&self, product_id: &str) -> Option<Price> {
        if let Some(fresh) = self.cached_price(product_id) {
            return fresh;
        }
        let lock = self
            .price_locks
            .lock()
            .ok()
            .map(|mut locks| locks.entry(product_id.to_owned()).or_default().clone());
        let _turn = match &lock {
            Some(lock) => Some(lock.lock().await),
            None => None,
        };
        // Another caller may have looked it up while this one waited.
        if let Some(fresh) = self.cached_price(product_id) {
            return fresh;
        }
        let answer = match safe_path("/v1/products/", product_id) {
            Ok(path) => match self
                .send_timed(reqwest::Method::GET, &path, None, PRICE_TIMEOUT)
                .await
            {
                Ok(value) => Some(price_of(&value)),
                Err(err) => {
                    tracing::warn!(error = %err, product = %product_id, "polar product price unavailable");
                    None
                }
            },
            Err(_) => Some(None),
        };
        let Ok(mut cache) = self.prices.lock() else {
            return answer.flatten();
        };
        let entry = cache.entry(product_id.to_owned()).or_default();
        entry.at = Some(Instant::now());
        entry.answered = answer.is_some();
        if let Some(price) = answer {
            entry.last = price;
        }
        entry.last.clone()
    }

    /// The cached price while it is fresh: `Some(price)`; `None` when Polar has to be asked.
    fn cached_price(&self, product_id: &str) -> Option<Option<Price>> {
        let cache = self.prices.lock().ok()?;
        let entry = cache.get(product_id)?;
        let ttl = if entry.answered {
            PRICE_TTL
        } else {
            PRICE_FAILURE_TTL
        };
        entry
            .at
            .filter(|at| at.elapsed() < ttl)
            .map(|_| entry.last.clone())
    }

    /// `PATCH /v1/subscriptions/{id}`: stop (or, with `false`, resume) renewing at the end of
    /// the paid period. Nothing already paid for is cut short.
    pub async fn set_cancel_at_period_end(
        &self,
        subscription_id: &str,
        cancel: bool,
    ) -> Result<(), PolarError> {
        let path = subscription_path(subscription_id)?;
        self.send(
            reqwest::Method::PATCH,
            &path,
            Some(json!({ "cancel_at_period_end": cancel })),
        )
        .await
        .map(|_| ())
    }

    /// `PATCH /v1/subscriptions/{id}`: switch to another product (monthly or yearly) at the
    /// start of the next billing period. Nothing is charged or credited now and the paid time
    /// stays whole; Polar keeps the change as the subscription's `pending_update`.
    pub async fn schedule_product_change(
        &self,
        subscription_id: &str,
        product_id: &str,
    ) -> Result<(), PolarError> {
        let path = subscription_path(subscription_id)?;
        self.send(
            reqwest::Method::PATCH,
            &path,
            Some(product_change_body(product_id)),
        )
        .await
        .map(|_| ())
    }

    /// `GET /v1/subscriptions/{id}`: where a subscription stands now.
    pub async fn subscription(&self, subscription_id: &str) -> Result<Subscription, PolarError> {
        let path = subscription_path(subscription_id)?;
        let value = self.send(reqwest::Method::GET, &path, None).await?;
        subscription_of(&value).ok_or(PolarError::Shape)
    }

    /// `PATCH /v1/subscriptions/{id}`: charge it next at `until` (RFC 3339), and every period from
    /// there on as usual. Polar calls the time until then a trial; nothing is charged or credited
    /// now (ADR 0117). It refuses this while a change of plan waits for the renewal
    /// ([`Self::clear_pending_update`] first).
    pub async fn charge_next_at(
        &self,
        subscription_id: &str,
        until: &str,
    ) -> Result<Subscription, PolarError> {
        let path = subscription_path(subscription_id)?;
        let value = self
            .send(
                reqwest::Method::PATCH,
                &path,
                Some(json!({ "trial_end": until })),
            )
            .await?;
        subscription_of(&value).ok_or(PolarError::Shape)
    }

    /// `PATCH /v1/subscriptions/{id}`: drop a scheduled change (`pending_update`), so the
    /// subscription stays as it is.
    pub async fn clear_pending_update(&self, subscription_id: &str) -> Result<(), PolarError> {
        let path = subscription_path(subscription_id)?;
        self.send(
            reqwest::Method::PATCH,
            &path,
            Some(json!({ "pending_update": null })),
        )
        .await
        .map(|_| ())
    }

    /// Makes sure nothing more is charged: stops renewing at the end of the paid period, or ends the
    /// subscription at once when its last payment failed, which would be tried again. `failed` is
    /// what we know of that; Polar's answer to the change says it too. Returns whether it ended.
    pub async fn stop_charging(
        &self,
        subscription_id: &str,
        failed: bool,
    ) -> Result<bool, PolarError> {
        if !failed {
            let path = subscription_path(subscription_id)?;
            let change = json!({ "cancel_at_period_end": true });
            let now = self
                .send(reqwest::Method::PATCH, &path, Some(change))
                .await?;
            if !matches!(now["status"].as_str(), Some("past_due" | "unpaid")) {
                return Ok(false);
            }
        }
        self.revoke_subscription(subscription_id).await?;
        Ok(true)
    }

    /// `DELETE /v1/subscriptions/{id}`: end it at once (after a refund), so it doesn't renew.
    pub async fn revoke_subscription(&self, subscription_id: &str) -> Result<(), PolarError> {
        let path = subscription_path(subscription_id)?;
        self.send(reqwest::Method::DELETE, &path, None)
            .await
            .map(|_| ())
    }

    /// `POST /v1/customer-sessions/`: a link to Polar's customer portal for the buyer (payment
    /// method, invoices), found by our account ID. `None` when Polar's link isn't on an allowed
    /// host.
    pub async fn customer_portal(
        &self,
        account_id: &str,
        return_url: &str,
    ) -> Result<Option<String>, PolarError> {
        let value = self
            .post(
                "/v1/customer-sessions/",
                json!({ "external_customer_id": account_id, "return_url": return_url }),
            )
            .await?;
        let raw = value["customer_portal_url"]
            .as_str()
            .ok_or(PolarError::Shape)?;
        let url = portal_url(raw);
        if url.is_none() {
            tracing::warn!("polar gave a portal link outside the allowed hosts; not handed out");
        }
        Ok(url)
    }

    /// What Polar gave back of an order so far, before tax (`refunded_amount`); 0 when the order
    /// doesn't say.
    pub async fn refunded_so_far(&self, polar_order_id: &str) -> Result<i64, PolarError> {
        let order = self
            .send(
                reqwest::Method::GET,
                &safe_path("/v1/orders/", polar_order_id)?,
                None,
            )
            .await?;
        Ok(order["refunded_amount"].as_i64().unwrap_or(0))
    }

    /// `POST /v1/refunds/`: a full refund of a paid order, at most `amount_cents` (what the
    /// order cost with tax). Polar takes the amount before tax and refunds the tax with it, so
    /// the order's `refundable_amount` is asked first (`GET /v1/orders/{id}`); an order with
    /// nothing left to refund answers `RefundedAlready`. Polar answers `pending` or
    /// `succeeded`; the result also comes as `refund.*` webhooks. Returns the refund ID.
    pub async fn refund(
        &self,
        polar_order_id: &str,
        amount_cents: i64,
        reason: &str,
        comment: &str,
    ) -> Result<String, PolarError> {
        let order = self
            .send(
                reqwest::Method::GET,
                &safe_path("/v1/orders/", polar_order_id)?,
                None,
            )
            .await?;
        let amount = refund_amount(&order, amount_cents);
        if amount < 1 {
            return Err(PolarError::Api {
                status: 403,
                code: "RefundedAlready".to_owned(),
            });
        }
        let value = self
            .post(
                "/v1/refunds/",
                json!({
                    "order_id": polar_order_id,
                    "reason": reason,
                    "amount": amount,
                    "comment": comment,
                    "revoke_benefits": false,
                }),
            )
            .await?;
        if matches!(value["status"].as_str(), Some("failed" | "canceled")) {
            return Err(PolarError::Api {
                status: 200,
                code: "refund_failed".to_owned(),
            });
        }
        value["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or(PolarError::Shape)
    }
}

/// What a full refund of `order` asks for: its `refundable_amount` (before tax, less earlier
/// refunds), else its `net_amount`, never more than `paid` (the total we recorded). An order
/// that names neither is refunded `paid`.
fn refund_amount(order: &Value, paid: i64) -> i64 {
    order["refundable_amount"]
        .as_i64()
        .or_else(|| order["net_amount"].as_i64())
        .map_or(paid, |left| left.min(paid))
}

fn checkout_of(value: &Value) -> Result<Checkout, PolarError> {
    let id = value["id"].as_str().ok_or(PolarError::Shape)?.to_owned();
    let url = value["url"].as_str().and_then(|raw| {
        let ok = checkout_url(raw);
        if ok.is_none() {
            tracing::warn!(checkout = %id, "polar gave a checkout link outside the allowed hosts; not handed out");
        }
        ok
    });
    Ok(Checkout {
        id,
        url,
        currency: value["currency"].as_str().map(str::to_uppercase),
        total_amount: value["total_amount"].as_i64(),
        expires_at: value["expires_at"].as_str().map(str::to_owned),
        trial: value["trial_end"].is_string()
            || value["active_trial_interval_count"].as_i64().is_some()
            || value["trial_interval_count"].as_i64().is_some(),
    })
}

/// The body of a cart's one-off product: one-time (no `recurring_interval`), `private` (not
/// listed in Polar's storefront), one fixed price, tagged with our order.
fn cart_product_body(
    name: &str,
    description: &str,
    amount_cents: i64,
    currency: &str,
    order_id: &str,
) -> Value {
    let mut name: String = name.trim().chars().take(64).collect();
    while name.chars().count() < 3 {
        name.push('.');
    }
    let description: String = description.chars().take(2000).collect();
    json!({
        "name": name,
        "description": description,
        "recurring_interval": null,
        "visibility": "private",
        "prices": [{
            "amount_type": "fixed",
            "price_amount": amount_cents,
            "price_currency": currency.to_ascii_lowercase(),
        }],
        "metadata": { "cyex_tv_order_id": order_id, "cyex_tv_kind": "cart" },
    })
}

/// The request that schedules a change of product for the next period (no proration now).
fn product_change_body(product_id: &str) -> Value {
    json!({ "product_id": product_id, "proration_behavior": "next_period" })
}

/// A subscription's path, only for an ID that is safe in one (what Polar's IDs are made of).
fn subscription_path(id: &str) -> Result<String, PolarError> {
    safe_path("/v1/subscriptions/", id)
}

/// `prefix` and `id`, only for an ID that is safe in a path.
fn safe_path(prefix: &str, id: &str) -> Result<String, PolarError> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(format!("{prefix}{id}"))
    } else {
        Err(PolarError::Shape)
    }
}

/// The first fixed price of a product that isn't archived, if any.
fn price_of(product: &Value) -> Option<Price> {
    product["prices"].as_array()?.iter().find_map(|p| {
        if p["is_archived"].as_bool() == Some(true) {
            return None;
        }
        if p["amount_type"].as_str().is_some_and(|t| t != "fixed") {
            return None;
        }
        let amount = p["price_amount"].as_i64().filter(|a| *a >= 0)?;
        let currency = p["price_currency"]
            .as_str()
            .map(str::to_ascii_uppercase)
            .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()))?;
        Some(Price {
            amount_cents: amount,
            currency,
        })
    })
}

/// A customer-portal link from Polar, when it is `https` on `polar.sh` or one of its
/// subdomains (default port, no credentials). Its host isn't documented, so this is wider than
/// [`checkout_url`] but still only Polar's.
pub fn portal_url(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    let host = url.host_str()?;
    let ok = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (host == "polar.sh" || host.ends_with(".polar.sh"));
    ok.then(|| url.to_string())
}

/// Hosts a checkout link may point at: Polar's hosted checkout, live and sandbox.
pub const CHECKOUT_HOSTS: [&str; 3] = ["polar.sh", "buy.polar.sh", "sandbox.polar.sh"];

/// A checkout link from Polar, when it is `https` on one of [`CHECKOUT_HOSTS`] (default port, no
/// credentials). Anything else is never handed to the website.
pub fn checkout_url(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw).ok()?;
    let ok = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| CHECKOUT_HOSTS.contains(&h));
    ok.then(|| url.to_string())
}

// Webhooks (Standard Webhooks)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureError {
    /// A header is missing or unreadable.
    Malformed,
    /// The timestamp is too far from now.
    Stale,
    /// No signature matches.
    Mismatch,
}

/// The headers a webhook carries.
#[derive(Clone, Copy, Debug)]
pub struct WebhookHeaders<'a> {
    pub id: Option<&'a str>,
    pub timestamp: Option<&'a str>,
    pub signature: Option<&'a str>,
}

/// The keys a `whsec_…` secret may mean. Standard Webhooks base64-decodes the part after the
/// prefix; Polar's own SDKs have used the raw secret string as the key since 2026. Both are
/// tried, so a change on their side doesn't stop fulfilment.
fn keys(secret: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if let Some(decoded) = secret
        .strip_prefix("whsec_")
        .and_then(|rest| BASE64.decode(rest).ok())
        .filter(|k| !k.is_empty())
    {
        out.push(decoded);
    }
    out.push(secret.as_bytes().to_vec());
    out
}

fn mac(key: &[u8], id: &str, timestamp: &str, body: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any key length");
    mac.update(id.as_bytes());
    mac.update(b".");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    mac
}

/// At most this many `v1,` entries are read from `webhook-signature` (Polar sends one, two
/// while a secret is rotated); more refuse the request before any MAC is computed.
pub const MAX_SIGNATURES: usize = 5;
/// A longer `webhook-signature` header is refused unread (five entries take about 250 bytes).
pub const MAX_SIGNATURE_HEADER: usize = 512;
/// HMAC-SHA256 output: an entry that doesn't decode to this many bytes can't match.
const MAC_LEN: usize = 32;

/// Checks `webhook-signature` (`v1,<base64>` entries separated by spaces) against the raw body:
/// HMAC-SHA256 of `"<id>.<timestamp>.<body>"`, compared in constant time. One matching entry
/// is enough (several appear while a secret is rotated).
///
/// The work before the request is authenticated is bounded: the header is capped at
/// [`MAX_SIGNATURE_HEADER`] bytes and [`MAX_SIGNATURES`] entries, entries that aren't 32 bytes
/// are skipped, and the body's MAC is computed once per key (two keys at most), whatever the
/// number of entries.
pub fn verify_signature(
    secret: &str,
    headers: WebhookHeaders<'_>,
    body: &[u8],
    now_unix: i64,
) -> Result<(), SignatureError> {
    let (Some(id), Some(timestamp), Some(signature)) =
        (headers.id, headers.timestamp, headers.signature)
    else {
        return Err(SignatureError::Malformed);
    };
    if signature.len() > MAX_SIGNATURE_HEADER {
        return Err(SignatureError::Malformed);
    }
    let at: i64 = timestamp.parse().map_err(|_| SignatureError::Malformed)?;
    // `checked_*`: a timestamp near i64's ends would overflow the subtraction.
    if now_unix
        .checked_sub(at)
        .and_then(i64::checked_abs)
        .is_none_or(|d| d > WEBHOOK_TOLERANCE_SECS)
    {
        return Err(SignatureError::Stale);
    }
    let entries: Vec<&str> = signature
        .split(' ')
        .filter_map(|part| part.strip_prefix("v1,"))
        .collect();
    if entries.len() > MAX_SIGNATURES {
        return Err(SignatureError::Malformed);
    }
    let candidates: Vec<CtOutput<Hmac<Sha256>>> = entries
        .into_iter()
        .filter_map(|b64| BASE64.decode(b64).ok())
        .filter(|bytes| bytes.len() == MAC_LEN)
        .map(|bytes| CtOutput::new(GenericArray::clone_from_slice(&bytes)))
        .collect();
    if candidates.is_empty() {
        return Err(SignatureError::Malformed);
    }
    for key in keys(secret) {
        let expected = mac(&key, id, timestamp, body).finalize();
        // `CtOutput`'s equality is constant time.
        if candidates.contains(&expected) {
            return Ok(());
        }
    }
    Err(SignatureError::Mismatch)
}

/// The `webhook-signature` value for `body` (tests and the fake server use it), with the
/// Standard Webhooks key: the base64-decoded part of the secret after `whsec_`, or the raw secret
/// when that doesn't decode.
pub fn sign(secret: &str, id: &str, timestamp: i64, body: &[u8]) -> String {
    let key = keys(secret).remove(0);
    let digest = mac(&key, id, &timestamp.to_string(), body)
        .finalize()
        .into_bytes();
    format!("v1,{}", BASE64.encode(digest))
}

/// The parts of a webhook the shop reads (Polar's event envelope).
#[derive(Clone, Debug, Deserialize)]
pub struct Event {
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(default)]
    pub data: Value,
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_trial_is_asked_for_in_weeks_or_months_and_never_shorter() {
        use super::trial_interval;
        assert_eq!(trial_interval(0), ("day", 1));
        assert_eq!(trial_interval(30), ("day", 30));
        assert_eq!(trial_interval(1000), ("day", 1000));
        // Past 1000 days: whole weeks, rounded up.
        assert_eq!(trial_interval(1001), ("week", 143));
        assert_eq!(trial_interval(7000), ("week", 1000));
        // Past 1000 weeks: months of 28 days or more, rounded up, at most 1000.
        assert_eq!(trial_interval(7001), ("month", 251));
        assert_eq!(trial_interval(u32::MAX), ("month", 1000));
        for days in [1, 999, 1000, 1001, 1006, 6999, 7000, 7001] {
            let (unit, n) = trial_interval(days);
            let least = match unit {
                "day" => n,
                "week" => n * 7,
                _ => n * 28,
            };
            assert!(least >= days, "{days} days as {n} {unit}");
        }
    }

    #[test]
    fn a_refund_asks_for_the_amount_before_tax() {
        use super::refund_amount;
        use serde_json::json;
        // 3,99 with 19 % tax: 3,35 before tax.
        let order = json!({ "total_amount": 399, "net_amount": 335, "tax_amount": 64, "refundable_amount": 335 });
        assert_eq!(refund_amount(&order, 399), 335);
        // Partly refunded already: what is left.
        let partly = json!({ "net_amount": 335, "refundable_amount": 100 });
        assert_eq!(refund_amount(&partly, 399), 100);
        // Older answers without `refundable_amount`: the net amount.
        assert_eq!(refund_amount(&json!({ "net_amount": 335 }), 399), 335);
        // Nothing left.
        assert_eq!(refund_amount(&json!({ "refundable_amount": 0 }), 399), 0);
        // Never more than was paid; an answer without amounts refunds what was paid.
        assert_eq!(
            refund_amount(&json!({ "refundable_amount": 999 }), 399),
            399
        );
        assert_eq!(refund_amount(&json!({ "id": "x" }), 399), 399);
    }

    use std::collections::HashMap;

    use super::*;

    #[test]
    fn a_cart_product_is_private_one_time_and_priced_once() {
        let body = cart_product_body("cyex.tv order ab12", "Gold, Silver", 1497, "EUR", "o1");
        assert_eq!(body["name"], "cyex.tv order ab12");
        assert_eq!(body["visibility"], "private");
        assert!(body["recurring_interval"].is_null());
        assert_eq!(
            body["prices"],
            json!([{ "amount_type": "fixed", "price_amount": 1497, "price_currency": "eur" }])
        );
        assert_eq!(body["metadata"]["cyex_tv_order_id"], "o1");
        // Polar's name is 3 to 64 characters.
        let long = "x".repeat(80);
        let body = cart_product_body(&long, "", 1, "eur", "o1");
        assert_eq!(body["name"].as_str().unwrap().len(), 64);
        assert_eq!(cart_product_body("a", "", 1, "eur", "o1")["name"], "a..");
    }

    fn load(pairs: &[(&str, &str)]) -> Result<PolarConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        PolarConfig::from_source(|n| map.get(n).cloned())
    }

    /// Test secrets are built from parts so no scanner takes them for a real one.
    fn secret() -> String {
        format!("{}{}", "whsec", "_dGVzdC1rZXk=")
    }

    #[test]
    fn config_defaults_to_production_with_nothing_set() {
        let cfg = load(&[]).unwrap();
        assert_eq!(cfg.env, PolarEnv::Production);
        assert_eq!(cfg.api_url, "https://api.polar.sh");
        assert!(cfg.access_token.is_none() && cfg.webhook_secret.is_none());
        let cfg = load(&[("CYEX_TV_POLAR_ACCESS_TOKEN", "  ")]).unwrap();
        assert!(cfg.access_token.is_none());
        let cfg = load(&[("CYEX_TV_POLAR_ENV", "sandbox")]).unwrap();
        assert_eq!(cfg.api_url, "https://sandbox-api.polar.sh");
        assert!(load(&[("CYEX_TV_POLAR_ENV", "live")]).is_err());
    }

    #[test]
    fn plan_and_gift_products_are_optional_and_never_the_same() {
        let cfg = load(&[]).unwrap();
        assert!(cfg.subscription_yearly_product_id.is_none());
        assert!(cfg.gift_month_product_id.is_none() && cfg.gift_year_product_id.is_none());
        let cfg = load(&[
            ("CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID", "prod-month"),
            ("CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID", "prod-year"),
            ("CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID", "prod-gift-month"),
            ("CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID", " prod-gift-year "),
        ])
        .unwrap();
        assert_eq!(cfg.gift_year_product_id.as_deref(), Some("prod-gift-year"));
        assert_eq!(cfg.products().len(), 4);
        // Any two equal: refused, whichever pair it is.
        let names = [
            "CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID",
            "CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID",
            "CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID",
            "CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID",
        ];
        for a in 0..names.len() {
            for b in (a + 1)..names.len() {
                let err = load(&[(names[a], "same"), (names[b], " same")]).unwrap_err();
                assert!(err.to_string().contains(names[a]), "{err}");
            }
        }
        // Unset ones don't count as equal.
        assert!(load(&[("CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID", "x")]).is_ok());
    }

    #[test]
    fn prices_are_the_first_fixed_live_one() {
        let product = json!({ "prices": [
            { "amount_type": "fixed", "price_amount": 100, "price_currency": "usd", "is_archived": true },
            { "amount_type": "custom", "price_currency": "usd" },
            { "amount_type": "fixed", "price_amount": 399, "price_currency": "usd", "is_archived": false },
        ]});
        assert_eq!(
            price_of(&product),
            Some(Price {
                amount_cents: 399,
                currency: "USD".into()
            })
        );
        assert_eq!(price_of(&json!({ "prices": [] })), None);
        assert_eq!(price_of(&json!({})), None);
        assert_eq!(
            price_of(&json!({ "prices": [{ "price_amount": -1, "price_currency": "usd" }] })),
            None
        );
        assert_eq!(
            price_of(&json!({ "prices": [{ "price_amount": 5, "price_currency": "dollars" }] })),
            None
        );
    }

    #[test]
    fn debug_hides_secrets() {
        let cfg = load(&[
            ("CYEX_TV_POLAR_ACCESS_TOKEN", "token-value-1"),
            ("CYEX_TV_POLAR_WEBHOOK_SECRET", "secret-value-1"),
        ])
        .unwrap();
        let shown = format!("{cfg:?}");
        assert!(!shown.contains("token-value-1") && !shown.contains("secret-value-1"));
    }

    fn headers<'a>(id: &'a str, ts: &'a str, sig: &'a str) -> WebhookHeaders<'a> {
        WebhookHeaders {
            id: Some(id),
            timestamp: Some(ts),
            signature: Some(sig),
        }
    }

    #[test]
    fn signatures() {
        let body = br#"{"type":"order.paid"}"#;
        let now = 1_800_000_000;
        let secret = secret();
        let sig = sign(&secret, "msg_1", now, body);
        let ts = now.to_string();
        let check = |secret: &str, id, ts: &str, sig: &str, body: &[u8], at| {
            verify_signature(secret, headers(id, ts, sig), body, at)
        };
        assert_eq!(check(&secret, "msg_1", &ts, &sig, body, now), Ok(()));
        assert_eq!(check(&secret, "msg_1", &ts, &sig, body, now + 299), Ok(()));
        assert_eq!(
            check(&secret, "msg_1", &ts, &sig, body, now + 301),
            Err(SignatureError::Stale)
        );
        assert_eq!(
            check(&secret, "msg_1", &ts, &sig, body, now - 301),
            Err(SignatureError::Stale)
        );
        assert_eq!(
            check("another", "msg_1", &ts, &sig, body, now),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(
            check(&secret, "msg_2", &ts, &sig, body, now),
            Err(SignatureError::Mismatch)
        );
        assert_eq!(
            check(&secret, "msg_1", &ts, &sig, b"{}", now),
            Err(SignatureError::Mismatch)
        );
        // Rotation: one of several entries matching is enough.
        let rotated = format!("v1,AAAA {sig}");
        assert_eq!(check(&secret, "msg_1", &ts, &rotated, body, now), Ok(()));
        for bad in ["", "nonsense", "v2,AAAA", "v1,!!!"] {
            assert_eq!(
                check(&secret, "msg_1", &ts, bad, body, now),
                Err(SignatureError::Malformed),
                "{bad}"
            );
        }
        assert_eq!(
            check(&secret, "msg_1", "x", &sig, body, now),
            Err(SignatureError::Malformed)
        );
        let missing = WebhookHeaders {
            id: None,
            timestamp: Some(&ts),
            signature: Some(&sig),
        };
        assert_eq!(
            verify_signature(&secret, missing, body, now),
            Err(SignatureError::Malformed)
        );
    }

    #[test]
    fn signature_work_is_bounded_before_authentication() {
        let body = br#"{"type":"order.paid"}"#;
        let now = 1_800_000_000;
        let secret = secret();
        let sig = sign(&secret, "msg_1", now, body);
        let ts = now.to_string();
        let check = |sig: &str| verify_signature(&secret, headers("msg_1", &ts, sig), body, now);
        // A wrong-length entry beside the right one is skipped.
        assert_eq!(check(&format!("v1,AAAA {sig}")), Ok(()));
        // Up to the cap, the valid entry may come last.
        let other = BASE64.encode([7u8; 32]);
        let four = vec![format!("v1,{other}"); MAX_SIGNATURES - 1].join(" ");
        assert_eq!(check(&format!("{four} {sig}")), Ok(()));
        // One entry more is refused, even with the valid one first.
        let five = vec![format!("v1,{other}"); MAX_SIGNATURES].join(" ");
        assert_eq!(
            check(&format!("{sig} {five}")),
            Err(SignatureError::Malformed)
        );
        // Thousands of tiny entries: refused by length before anything is decoded.
        let flood = vec!["v1,AAAA"; 4000].join(" ");
        assert_eq!(check(&flood), Err(SignatureError::Malformed));
        let long = format!("{sig} {}", " ".repeat(MAX_SIGNATURE_HEADER));
        assert_eq!(check(&long), Err(SignatureError::Malformed));
        // Only short entries: nothing that could match, so malformed.
        assert_eq!(check("v1,AAAA v1,AAAA"), Err(SignatureError::Malformed));
    }

    #[test]
    fn both_key_derivations_verify() {
        let body = b"{}";
        let now = 1_800_000_000;
        let secret = secret();
        let ts = now.to_string();
        // Signed with the base64-decoded key (Standard Webhooks).
        let decoded = sign(&secret, "m", now, body);
        // Signed with the raw secret string as the key.
        let raw = format!(
            "v1,{}",
            BASE64.encode(
                mac(secret.as_bytes(), "m", &ts, body)
                    .finalize()
                    .into_bytes()
            )
        );
        assert_ne!(decoded, raw);
        for sig in [&decoded, &raw] {
            assert_eq!(
                verify_signature(&secret, headers("m", &ts, sig), body, now),
                Ok(())
            );
        }
    }

    #[test]
    fn extreme_timestamps_are_stale_not_a_panic() {
        for ts in [i64::MIN, i64::MIN + 1, i64::MAX] {
            let text = ts.to_string();
            assert_eq!(
                verify_signature("s", headers("m", &text, "v1,AAAA"), b"{}", 1_800_000_000),
                Err(SignatureError::Stale),
                "{ts}"
            );
        }
    }

    #[test]
    fn checkout_links_only_go_to_allowed_hosts() {
        for ok in [
            "https://buy.polar.sh/polar_c_abc",
            "https://polar.sh/checkout/abc",
            "https://sandbox.polar.sh/checkout/abc",
        ] {
            assert!(checkout_url(ok).is_some(), "{ok}");
        }
        for bad in [
            "http://buy.polar.sh/x",
            "javascript:alert(1)",
            "https://evil.example/x",
            "https://buy.polar.sh.evil.example/",
            "https://evil.polar.sh/",
            "https://buy.polar.sh:8443/",
            "https://user:pw@buy.polar.sh/",
            "data:text/html,x",
            "",
            "not a url",
        ] {
            assert_eq!(checkout_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn portal_links_only_go_to_polar() {
        for ok in [
            "https://polar.sh/cyex/portal?x=1",
            "https://cyex.polar.sh/portal",
        ] {
            assert!(portal_url(ok).is_some(), "{ok}");
        }
        for bad in [
            "http://polar.sh/x",
            "https://evil.example/polar.sh",
            "https://polar.sh.evil.example/",
            "https://notpolar.sh/",
            "https://polar.sh:8443/",
            "https://u:p@polar.sh/",
            "",
        ] {
            assert_eq!(portal_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_plan_switch_waits_for_the_next_period() {
        assert_eq!(
            product_change_body("prod-year"),
            json!({ "product_id": "prod-year", "proration_behavior": "next_period" })
        );
    }

    #[tokio::test]
    async fn a_plan_switch_needs_a_safe_subscription_id() {
        let polar = Polar::new(load(&[]).unwrap()).unwrap();
        // Refused before any request: the ID would not be safe in a path.
        assert!(matches!(
            polar.schedule_product_change("../x", "prod-year").await,
            Err(PolarError::Shape)
        ));
        assert!(matches!(
            polar.clear_pending_update("../x").await,
            Err(PolarError::Shape)
        ));
        // A safe ID gets as far as the missing token.
        assert!(matches!(
            polar.clear_pending_update("sub-1").await,
            Err(PolarError::NotConfigured)
        ));
    }

    /// A local server that keeps the requests it got (first line and body) and answers each with what
    /// `answer` says for its first line.
    async fn server(
        answer: fn(&str) -> serde_json::Value,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = String::new();
                let mut buffer = [0u8; 4096];
                let body = loop {
                    let read = socket.read(&mut buffer).await.unwrap();
                    request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                    let Some((head, body)) = request.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length: ")?
                                .parse()
                                .ok()
                        })
                        .unwrap_or(0);
                    if read == 0 || body.len() >= length {
                        break body.to_owned();
                    }
                };
                let first = request.lines().next().unwrap().replace(" HTTP/1.1", "");
                let text = answer(&first).to_string();
                seen.lock()
                    .unwrap()
                    .push(format!("{first} {body}").trim().to_owned());
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{text}",
                    text.len()
                );
                socket.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        (url, asked)
    }

    /// A charge that is put off or comes back (ADR 0117): only the end of the free time is sent.
    #[tokio::test]
    async fn a_charge_moves_to_the_end_of_free_time() {
        let (url, asked) = server(|_| {
            json!({
                "id": "sub-1", "status": "trialing", "cancel_at_period_end": false,
                "current_period_end": "2027-02-01T00:00:00Z", "trial_end": "2027-03-03T10:00:00Z",
                "modified_at": "2027-01-10T08:00:00Z",
                "pending_update": { "product_id": "prod-year" },
            })
        })
        .await;
        let mut cfg = load(&[]).unwrap();
        cfg.access_token = Some("token".into());
        cfg.api_url = url;
        let polar = Polar::new(cfg).unwrap();
        let until = "2027-03-03T10:00:00Z";
        let now = polar.charge_next_at("sub-1", until).await.unwrap();
        assert_eq!(polar.subscription("sub-1").await.unwrap(), now);
        assert_eq!(now.period_end.as_deref(), Some(until));
        assert_eq!(now.modified_at.as_deref(), Some("2027-01-10T08:00:00Z"));
        assert_eq!(now.next_product.as_deref(), Some("prod-year"));
        assert!(!now.canceling);
        assert!(polar.charge_next_at("../x", until).await.is_err());
        assert_eq!(
            *asked.lock().unwrap(),
            [
                "PATCH /v1/subscriptions/sub-1 {\"trial_end\":\"2027-03-03T10:00:00Z\"}",
                "GET /v1/subscriptions/sub-1",
            ]
        );
        // Without free time, the paid period's end counts.
        let paid = subscription_of(&json!({
            "status": "active", "current_period_end": "2027-02-01T00:00:00Z",
            "trial_end": "2026-12-01T00:00:00Z",
        }))
        .unwrap();
        assert_eq!(paid.period_end.as_deref(), Some("2027-02-01T00:00:00Z"));
    }

    #[test]
    fn subscription_ids_are_safe_in_a_path() {
        assert!(subscription_path("3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b90").is_ok());
        for bad in ["", "../x", "a/b", "a?b", "a b"] {
            assert!(subscription_path(bad).is_err(), "{bad}");
        }
    }
}
