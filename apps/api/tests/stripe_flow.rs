//! Stripe as the payment provider (ADR 0104) end to end through the real router against a real
//! Postgres, with a fake Stripe API on a local port that keeps its objects: shop items, carts and
//! refunds of a part, subscriptions with renewals, plan switches, cancelling and refunds, free
//! trials, gifts, and events that are forged, repeated, late or can't be looked up. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise. Made-up objects only; no
//! real money and no real Stripe.

mod common;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Duration, Utc};
use common::TestDb;
use cyex_tv_api::polar::{Polar, PolarConfig, PolarEnv};
use cyex_tv_api::state::AppState;
use cyex_tv_api::stripe::{Stripe, StripeConfig, sign};
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, NewImage};
use cyex_tv_db::ids;
use cyex_tv_db::polar_subscriptions::{self, NewCheckout};
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::model::{CosmeticKind, Platform};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const OWNER: &str = "900";
const HOOK_SECRET: &str = "stripe-hook-secret-of-a-test";
const MONTHLY: &str = "price_monthly";
const YEARLY: &str = "price_yearly";
const GIFT_MONTH: &str = "price_gift_month";
const GIFT_YEAR: &str = "price_gift_year";

const POLAR_MONTHLY: &str = "polar-monthly";
const POLAR_YEARLY: &str = "polar-yearly";
const END_POLAR: &str = "DELETE /polar/v1/subscriptions/sub_p";

fn polar_secret() -> String {
    format!("{}{}", "whsec", "_dGVzdC1rZXk=")
}

type Params = HashMap<String, String>;

/// Stripe as these tests need it: `GET` answers the object stored under its path.
#[derive(Default)]
struct FakeStripe {
    objects: Mutex<HashMap<String, Value>>,
    calls: Mutex<Vec<(String, Params)>>,
    down: AtomicBool,
    /// Polar refuses a change: the subscription is cancelled there already.
    already_canceled: AtomicBool,
    /// What happens to refunds: made (``), made without us hearing of it (`lost`), or not (`away`).
    refunds: Mutex<&'static str>,
    next: AtomicUsize,
}

impl FakeStripe {
    fn put(&self, path: &str, object: Value) {
        self.objects.lock().unwrap().insert(path.to_owned(), object);
    }

    fn calls(&self, call: &str) -> Vec<Params> {
        let calls = self.calls.lock().unwrap();
        calls
            .iter()
            .filter(|(c, _)| c == call)
            .map(|(_, p)| p.clone())
            .collect()
    }

    /// What was given back of a payment in parts.
    fn given(&self, payment: &str) -> i64 {
        let objects = self.objects.lock().unwrap();
        objects
            .get(&format!("/v1/charges?{payment}"))
            .and_then(|c| c["data"][0]["amount_refunded"].as_i64())
            .unwrap_or(0)
    }

    /// Makes a refund of a part, unless refunds are away. Whether its answer arrives.
    fn refund(&self, params: &Params) -> bool {
        let how = *self.refunds.lock().unwrap();
        if how != "away"
            && let Some(amount) = params.get("amount")
        {
            let payment = &params["payment_intent"];
            let given = self.given(payment) + amount.parse::<i64>().unwrap();
            let charge = json!({ "data": [{ "amount_refunded": given }] });
            self.put(&format!("/v1/charges?{payment}"), charge);
        }
        how.is_empty()
    }

    fn answer(&self, method: &str, path: &str, params: &Params) -> (StatusCode, Value) {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        let get = |key: &str| params.get(key).cloned();
        if method == "GET" {
            // Lists are kept under the one filter these calls use.
            let key = ["subscription", "payment_intent", "payment[payment_intent]"]
                .iter()
                .find_map(|k| get(k))
                .map_or(path.to_owned(), |v| format!("{path}?{v}"));
            let found = self.objects.lock().unwrap().get(&key).cloned();
            return match found {
                Some(object) => (StatusCode::OK, object),
                None if key != path => (StatusCode::OK, json!({ "data": [] })),
                None => (
                    StatusCode::NOT_FOUND,
                    json!({ "error": { "type": "invalid_request_error", "code": "resource_missing" } }),
                ),
            };
        }
        if method == "PATCH" && self.already_canceled.load(Ordering::SeqCst) {
            return (
                StatusCode::FORBIDDEN,
                json!({ "error": "AlreadyCanceledSubscription", "detail": "no" }),
            );
        }
        // Only an open checkout can be expired.
        if let Some(checkout) = path.strip_suffix("/expire") {
            let mut objects = self.objects.lock().unwrap();
            if objects
                .get(checkout)
                .is_some_and(|o| o["status"] == "complete")
            {
                return (
                    StatusCode::BAD_REQUEST,
                    json!({ "error": { "type": "invalid_request_error" } }),
                );
            }
            let closed = json!({ "id": checkout.rsplit('/').next(), "status": "expired" });
            objects.insert(checkout.to_owned(), closed.clone());
            return (StatusCode::OK, closed);
        }
        if path == "/v1/refunds" && !self.refund(params) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "error": { "type": "api_error" } }),
            );
        }
        let answer = match path {
            "/v1/checkout/sessions" => {
                let subtotal = get("line_items[0][price_data][unit_amount]")
                    .and_then(|a| a.parse::<i64>().ok())
                    .unwrap_or(399);
                let currency = get("line_items[0][price_data][currency]").unwrap_or("usd".into());
                // Stripe keeps the end it was asked for.
                let expires_at = get("expires_at")
                    .and_then(|a| a.parse::<i64>().ok())
                    .unwrap_or_else(|| (Utc::now() + Duration::days(1)).timestamp());
                json!({
                    "id": format!("cs_{n}"),
                    "url": format!("https://checkout.stripe.com/c/pay/cs_{n}"),
                    "currency": currency, "amount_subtotal": subtotal,
                    "expires_at": expires_at,
                })
            }
            "/v1/refunds" => json!({ "id": format!("re_{n}"), "status": "succeeded" }),
            "/v1/billing_portal/sessions" => {
                json!({ "url": "https://billing.stripe.com/p/session/test" })
            }
            "/v1/subscription_schedules" => json!({
                "id": format!("sub_sched_{n}"),
                "phases": [{ "start_date": 1, "end_date": 2 }],
            }),
            _ => json!({ "id": "ok" }),
        };
        (StatusCode::OK, answer)
    }
}

async fn fake_stripe() -> (String, Arc<FakeStripe>) {
    let fake = Arc::new(FakeStripe::default());
    let app = Router::new()
        .fallback(
            |axum::extract::State(f): axum::extract::State<Arc<FakeStripe>>,
             request: axum::extract::Request| async move {
                let method = request.method().to_string();
                let uri = request.uri().clone();
                let query = uri.query().unwrap_or_default().to_owned();
                let bytes = request.into_body().collect().await.unwrap().to_bytes();
                let form = if method == "GET" {
                    query
                } else {
                    String::from_utf8(bytes.to_vec()).unwrap()
                };
                let params: Params = reqwest::Url::parse(&format!("http://x/?{form}"))
                    .unwrap()
                    .query_pairs()
                    .into_owned()
                    .collect();
                if f.down.load(Ordering::SeqCst) {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        axum::Json(json!({ "error": { "type": "api_error" } })),
                    );
                }
                f.calls
                    .lock()
                    .unwrap()
                    .push((format!("{method} {}", uri.path()), params.clone()));
                let (status, body) = f.answer(&method, uri.path(), &params);
                (status, axum::Json(body))
            },
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), fake)
}

struct User {
    id: Uuid,
    token: String,
}

struct World {
    db: TestDb,
    app: Router,
    /// The same site after new checkouts were switched to another provider.
    switched: Router,
    state: AppState,
    stripe: Arc<FakeStripe>,
}

const CHECKOUT: &str = "mutation($id: String!) { startCheckout(itemId: $id) {
    transactionId checkoutUrl environment provider order { id status currency } } }";
const CART: &str = "mutation($ids: [String!]!) { startCartCheckout(itemIds: $ids) {
    transactionId provider order { id amountCents lines { id amountCents } } } }";
const REFUND_ORDER: &str =
    "mutation($id: String!) { refundOrder(id: $id, reason: \"asked by the buyer\") { status } }";
const REFUND_LINE: &str = "mutation($order: String!, $line: String!) {
    refundOrderLine(orderId: $order, lineId: $line, reason: \"asked by the buyer\") { status } }";
const START_YEARLY: &str =
    "mutation { startSubscriptionCheckout(plan: YEARLY) { transactionId checkoutUrl provider } }";
const REDEEM: &str = "mutation($code: String!) { redeemCode(code: $code) {
    checkout { transactionId provider environment } } }";
const MAKE_CODES: &str =
    "mutation($input: CodeBatchInput!) { createCodeBatch(input: $input) { batch { id } codes } }";
const START: &str = "mutation { startSubscriptionCheckout { transactionId checkoutUrl provider } }";
const MINE: &str = "{ mySubscription { available state plan nextPlan canManage } }";
const CANCEL: &str = "mutation { cancelSubscription { state } }";
const RESUME: &str = "mutation { resumeSubscription { state } }";
const CHANGE: &str =
    "mutation { changeSubscriptionPlan(plan: YEARLY) { plan nextPlan nextPlanAt } }";
const KEEP: &str = "mutation { keepSubscriptionPlan { plan nextPlan } }";
const PORTAL: &str = "mutation { subscriptionPortal }";
const MOVE: &str = "mutation { moveSubscription { transactionId checkoutUrl provider } }";
const OFFERS: &str = "{ myCampaignOffers {
    campaignId state trigger trialDays autoRenew moves trialStartsAt firstPaymentAt } }";
const CLAIM: &str = "mutation($id: String!) { claimCampaignOffer(campaignId: $id) {
    checkout { transactionId checkoutUrl provider } } }";
const MOVING: &str =
    "{ mySubscription { state plan nextPlan renewsAt canManage canMove moved trial } }";
const REFUND_PAYMENT: &str = "mutation($id: String!) {
    refundSubscriptionPayment(polarOrderId: $id, reason: \"asked by the buyer\") { provider status } }";
const GIFT: &str =
    "mutation($to: String!) { startGiftCheckout(recipientId: $to, kind: MONTH, anonymous: false) {
    transactionId provider giftId } }";
const REFUND_GIFT: &str = "mutation($id: String!) {
    refundSubscriptionGift(giftId: $id, reason: \"asked by the buyer\") { status provider } }";

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let (url, stripe) = fake_stripe().await;
        let state = |provider| {
            let cfg = AuthConfig::from_source(|name| {
                (name == "CYEX_TV_OWNER_IDS").then(|| format!("twitch:{OWNER}"))
            })
            .unwrap();
            AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
                .with_cdn_url("https://cdn.example.test")
                .with_payment_provider(provider)
                .with_polar(
                    Polar::new(PolarConfig {
                        env: PolarEnv::Production,
                        access_token: Some("a-polar-token-of-a-test".into()),
                        webhook_secret: Some(polar_secret()),
                        subscription_product_id: Some(POLAR_MONTHLY.into()),
                        subscription_yearly_product_id: Some(POLAR_YEARLY.into()),
                        gift_month_product_id: None,
                        gift_year_product_id: None,
                        api_url: format!("{url}/polar"),
                    })
                    .unwrap(),
                )
                .with_stripe(
                    Stripe::new(StripeConfig {
                        secret_key: Some("stripe_test_key".into()),
                        webhook_secret: Some(HOOK_SECRET.into()),
                        monthly_price_id: Some(MONTHLY.into()),
                        yearly_price_id: Some(YEARLY.into()),
                        gift_month_price_id: Some(GIFT_MONTH.into()),
                        gift_year_price_id: Some(GIFT_YEAR.into()),
                        managed_payments: true,
                        api_url: url.clone(),
                    })
                    .unwrap(),
                )
        };
        let selling = state(PaymentProvider::Stripe);
        Some(Self {
            app: cyex_tv_api::app(selling.clone()),
            switched: cyex_tv_api::app(state(PaymentProvider::Polar)),
            state: selling,
            db,
            stripe,
        })
    }

    async fn user(&self, twitch_id: &str) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: twitch_id,
                login: &login,
                display_name: &login,
                avatar: None,
            },
        )
        .await
        .unwrap();
        drop(conn);
        self.signed_in(signed.account.id).await
    }

    async fn signed_in(&self, id: Uuid) -> User {
        let mut conn = self.db.conn().await;
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        User { id, token }
    }

    async fn staff(&self, twitch_id: &str, permissions: &[&str]) -> User {
        let user = self.user(twitch_id).await;
        let mut conn = self.db.conn().await;
        let role = NewRole {
            name: &format!("role{twitch_id}"),
            description: None,
            position: 10,
            permissions,
            created_by: None,
        };
        let role = roles::create(&mut conn, &role).await.unwrap();
        roles::assign(&mut conn, user.id, role.id, None)
            .await
            .unwrap();
        user
    }

    async fn sql(&self, sql: &str) {
        let mut conn = self.db.conn().await;
        sqlx::raw_sql(sql).execute(&mut *conn).await.unwrap();
    }

    /// A paid cart of three items at 4,99, 17,81 with tax: its order, its lines, who bought it.
    async fn paid_cart(&self, owner: &User, twitch_id: &str) -> (Value, Vec<Value>, User) {
        let buyer = self.user(twitch_id).await;
        let mut items = Vec::new();
        for name in ["Gold", "Silver", "Bronze"] {
            items.push(self.item(owner, &format!("{name} {twitch_id}")).await);
        }
        let cart =
            self.ok(&buyer, CART, json!({ "ids": items })).await["startCartCheckout"].clone();
        let checkout = cart["transactionId"].as_str().unwrap();
        let asked = self.stripe.calls("POST /v1/checkout/sessions");
        let currency = &asked[0]["line_items[0][price_data][currency]"];
        self.paid(checkout, "pi_cart", None, currency, 1781);
        let done = self
            .hook(
                "evt_cart",
                "checkout.session.completed",
                json!({ "id": checkout }),
            )
            .await;
        assert_eq!(done, StatusCode::OK);
        assert_eq!(self.badges(buyer.id).await, 3);
        let lines = cart["order"]["lines"].as_array().unwrap().clone();
        (cart["order"]["id"].clone(), lines, buyer)
    }

    /// Staff refund a line; the error's code, if there is one.
    async fn refund_line(&self, staff: &User, order: &Value, line: &Value) -> Option<String> {
        let which = json!({ "order": order, "line": line["id"] });
        let r = self.gql_on(&self.app, staff, REFUND_LINE, which).await;
        let code = r["errors"][0]["extensions"]["code"].as_str();
        code.map(str::to_owned)
    }

    /// Refunds asked for were asked for an hour ago, so they can be tried again.
    async fn an_hour_later(&self) {
        self.sql(
            "UPDATE shop_order_lines SET refund_requested_at = now() - interval '1 hour'
              WHERE status = 'refund_requested';
             UPDATE shop_orders SET updated_at = now() - interval '1 hour'",
        )
        .await;
    }

    /// The jobs that end a subscription.
    async fn revoke_jobs(&self) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload FROM jobs WHERE kind = 'polar.subscription_revoke' ORDER BY id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    async fn gql_on(&self, app: &Router, user: &User, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
        let response = app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// A request that has to work; its data.
    async fn ok(&self, user: &User, query: &str, variables: Value) -> Value {
        let r = self.gql_on(&self.app, user, query, variables).await;
        assert!(r["errors"].is_null(), "{r}");
        r["data"].clone()
    }

    async fn post(&self, body: &str, signature: Option<String>) -> StatusCode {
        let mut request =
            Request::post("/v1/shop/stripe/webhook").header("content-type", "application/json");
        if let Some(signature) = signature {
            request = request.header("stripe-signature", signature);
        }
        let request = request.body(Body::from(body.to_owned())).unwrap();
        self.app.clone().oneshot(request).await.unwrap().status()
    }

    /// A correctly signed event.
    async fn hook(&self, id: &str, event_type: &str, object: Value) -> StatusCode {
        let body =
            json!({ "id": id, "type": event_type, "data": { "object": object } }).to_string();
        let signature = sign(HOOK_SECRET, Utc::now().timestamp(), body.as_bytes());
        self.post(&body, Some(signature)).await
    }

    /// An item on sale for 499 cents with one badge of its own.
    async fn item(&self, owner: &User, name: &str) -> String {
        let badge = {
            let mut conn = self.db.conn().await;
            let mut sha = [0u8; 32];
            sha[..name.len()].copy_from_slice(name.as_bytes());
            let (image, _) = cosmetics::insert_image(
                &mut conn,
                &NewImage {
                    kind: CosmeticKind::Badge,
                    sha256: &sha,
                    mime: "image/png",
                    width: 72,
                    height: 72,
                    frame_count: 1,
                    animated: false,
                    storage_key: "originals/cosmetics/x",
                    created_by: None,
                },
            )
            .await
            .unwrap();
            cosmetics::create_badge(&mut conn, name, "tip", image.id, None)
                .await
                .unwrap()
                .id
        };
        let made = self
            .ok(
                owner,
                "mutation($input: ShopItemInput!) { createShopItem(input: $input) { id } }",
                json!({ "input": { "name": name, "priceCents": 499,
                    "badgeIds": [ids::to_text(badge)], "paintIds": [], "visible": true } }),
            )
            .await;
        made["createShopItem"]["id"].as_str().unwrap().to_owned()
    }

    /// Stripe tells that a payment was given back, and its charge says so.
    async fn given_back(&self, event: &str, charge: &str, payment: &str) {
        let object = json!({ "id": charge, "payment_intent": payment, "refunded": true,
            "amount": 431, "amount_refunded": 431 });
        self.stripe
            .put(&format!("/v1/charges/{charge}"), object.clone());
        let done = self.hook(event, "charge.refunded", object).await;
        assert_eq!(done, StatusCode::OK);
    }

    /// How many refunds were flagged as failed after all.
    async fn rejected(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'shop.refund_rejected'")
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// The checkouts waiting to be closed at Stripe now.
    async fn closing(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT payload ->> 'checkout_id' FROM jobs
              WHERE kind = 'stripe.checkout_close' AND run_after <= now() ORDER BY 1",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    async fn count(&self, sql: &str, account: Uuid) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql)
            .bind(account)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn badges(&self, account: Uuid) -> i64 {
        self.count(
            "SELECT count(*) FROM badge_entitlements WHERE account_id = $1",
            account,
        )
        .await
    }

    async fn periods(&self, account: Uuid) -> i64 {
        self.count(
            "SELECT count(*) FROM account_subscriptions WHERE account_id = $1 AND revoked_at IS NULL",
            account,
        )
        .await
    }

    /// Puts a paid one-time checkout at Stripe.
    fn paid(&self, checkout: &str, payment: &str, price: Option<&str>, currency: &str, total: i64) {
        self.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({
                "id": checkout, "mode": "payment", "payment_status": "paid",
                "payment_intent": payment, "currency": currency, "amount_total": total,
                "line_items": { "data": [{ "price": { "id": price } }] }, "metadata": {},
            }),
        );
        self.stripe.put(
            &format!("/v1/checkout/sessions?{payment}"),
            json!({ "data": [{ "id": checkout }] }),
        );
    }

    /// Puts a subscription at Stripe as it stands now.
    fn subscription(&self, id: &str, end: DateTime<Utc>, change: Value) {
        let mut object = json!({
            "id": id, "customer": "cus_1", "status": "active",
            "cancel_at_period_end": false, "cancel_at": null, "schedule": null,
            "trial_start": null, "trial_end": null,
            "items": { "data": [{
                "id": "si_1", "price": { "id": MONTHLY },
                "current_period_start": Utc::now().timestamp(),
                "current_period_end": end.timestamp(),
            }] },
        });
        for (key, value) in change.as_object().unwrap() {
            object[key] = value.clone();
        }
        self.stripe.put(&format!("/v1/subscriptions/{id}"), object);
    }

    /// Puts a paid invoice of a subscription at Stripe.
    fn invoice(
        &self,
        id: &str,
        sub: &str,
        reason: &str,
        payment: &str,
        total: i64,
        end: DateTime<Utc>,
    ) {
        self.stripe.put(
            &format!("/v1/invoices/{id}"),
            json!({
                "id": id, "status": "paid", "billing_reason": reason, "currency": "usd",
                "amount_paid": total,
                "parent": { "subscription_details": { "subscription": sub } },
                "lines": { "data": [{
                    "pricing": { "price_details": { "price": MONTHLY } },
                    "period": { "start": (end - Duration::days(30)).timestamp(), "end": end.timestamp() },
                }] },
                "payments": { "data": [{ "status": "paid", "payment": { "type": "payment_intent", "payment_intent": payment } }] },
            }),
        );
        self.stripe.put(
            &format!("/v1/invoice_payments?{payment}"),
            json!({ "data": [{ "invoice": id }] }),
        );
    }

    /// A subscriber whose first month (`pi_1` of `sub_1`, 431 cents with tax) was paid.
    async fn subscriber(&self, twitch_id: &str) -> (User, String) {
        let buyer = self.user(twitch_id).await;
        let started = self.ok(&buyer, START, json!({})).await["startSubscriptionCheckout"].clone();
        assert_eq!(started["provider"], "stripe");
        let checkout = started["transactionId"].as_str().unwrap().to_owned();
        let end = Utc::now() + Duration::days(30);
        self.subscription("sub_1", end, json!({}));
        self.invoice("in_1", "sub_1", "subscription_create", "pi_1", 431, end);
        self.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({
                "id": checkout, "mode": "subscription", "payment_status": "paid",
                "subscription": "sub_1", "invoice": "in_1", "metadata": {},
            }),
        );
        self.stripe.put(
            "/v1/checkout/sessions?sub_1",
            json!({ "data": [{ "id": checkout }] }),
        );
        // The first invoice comes on its own too, and may come first: only the checkout counts.
        let invoice = json!({ "id": "in_1" });
        assert_eq!(
            self.hook("evt_i1", "invoice.paid", invoice).await,
            StatusCode::OK
        );
        assert_eq!(self.periods(buyer.id).await, 0);
        let done = self
            .hook(
                "evt_c1",
                "checkout.session.completed",
                json!({ "id": checkout }),
            )
            .await;
        assert_eq!(done, StatusCode::OK);
        assert_eq!(self.periods(buyer.id).await, 1);
        (buyer, checkout)
    }
}

#[tokio::test]
async fn an_item_is_sold_once_and_refunded_whole() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("901").await;
    let item = w.item(&owner, "Gold").await;
    let started = w.ok(&buyer, CHECKOUT, json!({ "id": item })).await["startCheckout"].clone();
    assert_eq!(started["provider"], "stripe");
    assert_eq!(started["environment"], "test");
    let checkout = started["transactionId"].as_str().unwrap().to_owned();
    let order = started["order"]["id"].as_str().unwrap().to_owned();
    let currency = started["order"]["currency"]
        .as_str()
        .unwrap()
        .to_lowercase();

    // Priced by us, with nothing made in Stripe's catalogue.
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["mode"], "payment");
    assert_eq!(asked[0]["managed_payments[enabled]"], "true");
    assert_eq!(asked[0]["line_items[0][price_data][unit_amount]"], "499");
    assert_eq!(
        asked[0]["line_items[0][price_data][product_data][name]"],
        "Gold"
    );
    assert_eq!(asked[0]["metadata[cyex_tv_order_id]"], order);
    assert!(asked[0]["success_url"].ends_with("/shop?checkout={CHECKOUT_SESSION_ID}"));
    // Asking again hands out the same page.
    let again = w.ok(&buyer, CHECKOUT, json!({ "id": item })).await;
    assert_eq!(again["startCheckout"]["transactionId"], checkout.as_str());

    // Forged, unsigned and old events do nothing.
    w.paid(&checkout, "pi_item", None, &currency, 539);
    let body = json!({ "id": "evt_1", "type": "checkout.session.completed", "data": { "object": { "id": checkout } } }).to_string();
    assert_eq!(w.post(&body, None).await, StatusCode::UNAUTHORIZED);
    let forged = sign("another secret", Utc::now().timestamp(), body.as_bytes());
    assert_eq!(w.post(&body, Some(forged)).await, StatusCode::UNAUTHORIZED);
    let old = sign(HOOK_SECRET, Utc::now().timestamp() - 3600, body.as_bytes());
    assert_eq!(w.post(&body, Some(old)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(w.badges(buyer.id).await, 0);

    // While Stripe can't be asked nothing is taken, so the same event works when sent again.
    let event = json!({ "id": checkout });
    w.stripe.down.store(true, Ordering::SeqCst);
    let failed = w
        .hook("evt_1", "checkout.session.completed", event.clone())
        .await;
    assert!(failed.is_server_error(), "{failed}");
    w.stripe.down.store(false, Ordering::SeqCst);
    for _ in 0..2 {
        let done = w
            .hook("evt_1", "checkout.session.completed", event.clone())
            .await;
        assert_eq!(done, StatusCode::OK);
        assert_eq!(w.badges(buyer.id).await, 1);
    }

    // Staff refund: the whole payment, whichever provider sells now.
    let r = w
        .gql_on(&w.switched, &owner, REFUND_ORDER, json!({ "id": order }))
        .await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    let refunds = w.stripe.calls("POST /v1/refunds");
    assert_eq!(refunds.len(), 1);
    assert_eq!(refunds[0]["payment_intent"], "pi_item");
    assert!(!refunds[0].contains_key("amount"));
    assert_eq!(w.badges(buyer.id).await, 0);
    w.db.close().await;
}

/// The last copy, paid after its hold ran out: refunded by itself, unless Stripe says the payment
/// was made in time.
#[tokio::test]
async fn a_late_payment_of_a_sold_out_item_is_refunded_by_itself() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    for (n, in_time) in [false, true].into_iter().enumerate() {
        let slow = w.user(&format!("94{n}")).await;
        let quick = w.user(&format!("95{n}")).await;
        let item = w.item(&owner, &format!("Last {n}")).await;
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE shop_items SET stock_limit = 1")
            .execute(&mut *conn)
            .await
            .unwrap();
        let started = w.ok(&slow, CHECKOUT, json!({ "id": item })).await["startCheckout"].clone();
        sqlx::query("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        w.ok(&quick, CHECKOUT, json!({ "id": item })).await;
        let checkout = started["transactionId"].as_str().unwrap();
        let currency = started["order"]["currency"]
            .as_str()
            .unwrap()
            .to_lowercase();
        let payment = format!("pi_late{n}");
        w.paid(checkout, &payment, None, &currency, 539);
        let mut paid_at = Utc::now();
        if in_time {
            paid_at -= Duration::hours(2);
        }
        let event = json!({
            "id": format!("evt_late{n}"), "type": "checkout.session.completed",
            "created": paid_at.timestamp(), "data": { "object": { "id": checkout } },
        });
        let body = event.to_string();
        for _ in 0..2 {
            let signature = sign(HOOK_SECRET, Utc::now().timestamp(), body.as_bytes());
            assert_eq!(w.post(&body, Some(signature)).await, StatusCode::OK);
        }
        let refunds = w.stripe.calls("POST /v1/refunds");
        assert_eq!(refunds.len(), 1, "only the late one");
        assert_eq!(refunds[0]["payment_intent"], "pi_late0");
        assert_eq!(w.badges(slow.id).await, i64::from(in_time));
    }
    w.db.close().await;
}

#[tokio::test]
async fn checkouts_that_werent_paid_as_sold_give_nothing() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("902").await;
    let item = w.item(&owner, "Gold").await;
    let started = w.ok(&buyer, CHECKOUT, json!({ "id": item })).await["startCheckout"].clone();
    let checkout = started["transactionId"].as_str().unwrap().to_owned();
    let currency = started["order"]["currency"]
        .as_str()
        .unwrap()
        .to_lowercase();
    let event = json!({ "id": checkout });

    // Finished, with the money still on its way.
    w.stripe.put(
        &format!("/v1/checkout/sessions/{checkout}"),
        json!({ "id": checkout, "mode": "payment", "payment_status": "unpaid" }),
    );
    let done = w.hook("evt_a", "checkout.session.completed", event.clone());
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.badges(buyer.id).await, 0);
    // Too little.
    w.paid(&checkout, "pi_less", None, &currency, 498);
    let done = w.hook(
        "evt_b",
        "checkout.session.async_payment_succeeded",
        event.clone(),
    );
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.badges(buyer.id).await, 0);
    // Something else sold on the same Stripe account.
    w.paid("cs_other", "pi_other", Some("price_other"), &currency, 999);
    let done = w.hook(
        "evt_c",
        "checkout.session.completed",
        json!({ "id": "cs_other" }),
    );
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.badges(buyer.id).await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn a_cart_line_is_refunded_with_its_share_of_the_tax() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("903").await;
    let mut items = Vec::new();
    for name in ["Gold", "Silver", "Bronze"] {
        items.push(w.item(&owner, name).await);
    }
    let first = w
        .ok(&buyer, CART, json!({ "ids": [items[0], items[1]] }))
        .await;
    let old = first["startCartCheckout"]["transactionId"]
        .as_str()
        .unwrap();
    // Another cart takes its place; the first page is closed at Stripe.
    let cart = w.ok(&buyer, CART, json!({ "ids": items })).await["startCartCheckout"].clone();
    let closed = format!("POST /v1/checkout/sessions/{old}/expire");
    assert_eq!(w.stripe.calls(&closed).len(), 1);
    assert_eq!(cart["order"]["amountCents"], 1497);
    let checkout = cart["transactionId"].as_str().unwrap();
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    let currency = asked[1]["line_items[0][price_data][currency]"].clone();
    assert_eq!(asked[1]["line_items[0][price_data][unit_amount]"], "1497");

    // Paid with tax: 1.621 for 1.497.
    w.paid(checkout, "pi_cart", None, &currency, 1621);
    let event = json!({ "id": checkout });
    let done = w.hook("evt_1", "checkout.session.completed", event).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.badges(buyer.id).await, 3);

    // Every line refunded one by one gives back exactly what was paid.
    let mut given = 0;
    for line in cart["order"]["lines"].as_array().unwrap() {
        w.stripe.put(
            "/v1/charges?pi_cart",
            json!({ "data": [{ "amount_refunded": given }] }),
        );
        let which = json!({ "order": cart["order"]["id"], "line": line["id"] });
        w.ok(&owner, REFUND_LINE, which).await;
        let refund = w.stripe.calls("POST /v1/refunds").pop().unwrap();
        let amount: i64 = refund["amount"].parse().unwrap();
        assert!((540..=541).contains(&amount), "{amount}");
        given += amount;
    }
    assert_eq!(given, 1621);
    assert_eq!(w.badges(buyer.id).await, 0);
    w.db.close().await;
}

/// The shares of a payment are rounded, so a later try could work out another amount: a line keeps
/// the one it was first asked for.
#[tokio::test]
async fn a_line_refund_whose_answer_was_lost_is_not_sent_again() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (order, lines, buyer) = w.paid_cart(&owner, "970").await;

    *w.stripe.refunds.lock().unwrap() = "lost";
    let lost = w.refund_line(&owner, &order, &lines[0]).await;
    assert_eq!(lost.as_deref(), Some("refund_failed"));
    assert_eq!(w.stripe.given("pi_cart"), 593);
    *w.stripe.refunds.lock().unwrap() = "";
    // Another line in between.
    assert_eq!(w.refund_line(&owner, &order, &lines[1]).await, None);
    assert_eq!(w.stripe.given("pi_cart"), 593 + 594);

    w.an_hour_later().await;
    assert_eq!(w.refund_line(&owner, &order, &lines[0]).await, None);
    assert_eq!(w.stripe.calls("POST /v1/refunds").len(), 2);
    assert_eq!(w.badges(buyer.id).await, 1);
    // The last one gets the rest: together it is what was paid.
    assert_eq!(w.refund_line(&owner, &order, &lines[2]).await, None);
    assert_eq!(w.stripe.given("pi_cart"), 1781);
    assert_eq!(w.badges(buyer.id).await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn a_line_isnt_refunded_again_while_another_ones_refund_is_open() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (order, lines, buyer) = w.paid_cart(&owner, "971").await;
    // The first never reached Stripe, the second did; we heard of neither.
    for (line, how) in [(0, "away"), (1, "lost")] {
        *w.stripe.refunds.lock().unwrap() = how;
        assert!(w.refund_line(&owner, &order, &lines[line]).await.is_some());
    }
    *w.stripe.refunds.lock().unwrap() = "";
    assert_eq!(w.stripe.given("pi_cart"), 594);

    w.an_hour_later().await;
    let unclear = w.refund_line(&owner, &order, &lines[0]).await;
    assert_eq!(unclear.as_deref(), Some("refund_unclear"));
    assert_eq!(w.stripe.given("pi_cart"), 594);
    // The second one's amount is what is missing; then the first is clear too.
    assert_eq!(w.refund_line(&owner, &order, &lines[1]).await, None);
    assert_eq!(w.stripe.given("pi_cart"), 594);
    w.an_hour_later().await;
    assert_eq!(w.refund_line(&owner, &order, &lines[0]).await, None);
    assert_eq!(w.stripe.given("pi_cart"), 594 + 593);
    assert_eq!(w.badges(buyer.id).await, 1);
    w.db.close().await;
}

/// Two lines that had sold out: whether Stripe made their refunds unheard or never got them, each is
/// refunded once.
#[tokio::test]
async fn sold_out_lines_are_refunded_once_each() {
    for (n, how) in ["lost", "away"].into_iter().enumerate() {
        let Some(w) = World::new().await else { return };
        let owner = w.user(OWNER).await;
        let buyer = w.user("972").await;
        let quick = w.user("973").await;
        let mut items = Vec::new();
        for name in ["Gold", "Silver", "Bronze"] {
            items.push(w.item(&owner, name).await);
        }
        w.sql("UPDATE shop_items SET stock_limit = 1").await;
        let cart = w.ok(&buyer, CART, json!({ "ids": items })).await["startCartCheckout"].clone();
        w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
            .await;
        w.ok(&quick, CART, json!({ "ids": [items[0], items[1]] }))
            .await;
        let checkout = cart["transactionId"].as_str().unwrap();
        let asked = w.stripe.calls("POST /v1/checkout/sessions");
        let currency = &asked[0]["line_items[0][price_data][currency]"];
        w.paid(checkout, "pi_cart", None, currency, 1781);
        *w.stripe.refunds.lock().unwrap() = how;
        let event = json!({
            "id": "evt_so", "type": "checkout.session.completed",
            "created": Utc::now().timestamp(), "data": { "object": { "id": checkout } },
        });
        let body = event.to_string();
        let signature = sign(HOOK_SECRET, Utc::now().timestamp(), body.as_bytes());
        assert_eq!(w.post(&body, Some(signature)).await, StatusCode::OK);
        assert_eq!(w.badges(buyer.id).await, 1);
        assert_eq!(w.stripe.given("pi_cart"), [1187, 0][n]);

        *w.stripe.refunds.lock().unwrap() = "";
        w.an_hour_later().await;
        cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
        assert_eq!(w.stripe.given("pi_cart"), 1187, "{how}");
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM shop_order_lines WHERE status = 'refund_requested'",
        )
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        assert_eq!(open, 0, "{how}");
        w.db.close().await;
    }
}

/// Events come in any order: a renewal waits for the start of its subscription.
#[tokio::test]
async fn a_renewal_told_before_its_checkout_starts_the_subscription() {
    let Some(w) = World::new().await else { return };
    let buyer = w.user("974").await;
    let started = w.ok(&buyer, START, json!({})).await["startSubscriptionCheckout"].clone();
    let checkout = started["transactionId"].as_str().unwrap();
    let first = Utc::now() + Duration::days(1);
    let end = first + Duration::days(30);
    w.subscription("sub_1", end, json!({}));
    w.invoice("in_1", "sub_1", "subscription_create", "pi_1", 431, first);
    w.invoice("in_2", "sub_1", "subscription_cycle", "pi_2", 431, end);
    w.stripe.put(
        &format!("/v1/checkout/sessions/{checkout}"),
        json!({ "id": checkout, "mode": "subscription", "payment_status": "paid",
            "subscription": "sub_1", "invoice": "in_1", "metadata": {} }),
    );
    w.stripe.put(
        "/v1/checkout/sessions?sub_1",
        json!({ "data": [{ "id": checkout }] }),
    );
    let renewal = async || {
        w.hook("evt_2", "invoice.paid", json!({ "id": "in_2" }))
            .await
    };
    // The start's own event may be late, or never come: it is read with the renewal.
    for _ in 0..2 {
        assert_eq!(renewal().await, StatusCode::OK);
        assert_eq!(w.periods(buyer.id).await, 2);
        // The subscription is where the renewal left it, not where it started.
        let until: DateTime<Utc> =
            sqlx::query_scalar("SELECT current_period_end FROM polar_subscriptions")
                .fetch_one(&w.db.pool)
                .await
                .unwrap();
        assert_eq!(until.timestamp(), end.timestamp());
    }
    let event = json!({ "id": checkout });
    let done = w.hook("evt_1", "checkout.session.completed", event).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await, 2);

    // One we never made a checkout for is somebody else's: taken, with nothing given.
    w.subscription("sub_other", end, json!({}));
    w.invoice("in_o", "sub_other", "subscription_cycle", "pi_o", 999, end);
    w.stripe.put(
        "/v1/checkout/sessions?sub_other",
        json!({ "data": [{ "id": "cs_other" }] }),
    );
    let done = w.hook("evt_o", "invoice.paid", json!({ "id": "in_o" }));
    assert_eq!(done.await, StatusCode::OK);

    // One of ours that isn't what we sold never starts: its renewals are taken, not sent again.
    let other = w.user("975").await;
    let started = w.ok(&other, START, json!({})).await["startSubscriptionCheckout"].clone();
    let checkout = started["transactionId"].as_str().unwrap();
    sqlx::query("UPDATE polar_subscriptions SET currency = 'XXX' WHERE checkout_id = $1")
        .bind(checkout)
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.subscription("sub_wrong", end, json!({}));
    w.invoice("in_w", "sub_wrong", "subscription_cycle", "pi_w", 431, end);
    w.stripe.put(
        "/v1/checkout/sessions?sub_wrong",
        json!({ "data": [{ "id": checkout }] }),
    );
    let done = w.hook("evt_w", "invoice.paid", json!({ "id": "in_w" }));
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.periods(other.id).await, 0);
    // Staff see what was paid and can give it back.
    let payment = {
        let mut conn = w.db.conn().await;
        polar_subscriptions::payment(&mut conn, "pi_w")
            .await
            .unwrap()
    };
    assert!(payment.is_some_and(|p| !p.granted && p.amount_cents == 431));
    w.db.close().await;
}

/// What an old invoice pays for is given, but it doesn't turn the subscription back.
#[tokio::test]
async fn invoices_paid_out_of_order_or_from_a_balance_count() {
    let Some(w) = World::new().await else { return };
    let (buyer, _) = w.subscriber("976").await;
    let now = Utc::now();
    let (second, third) = (now + Duration::days(60), now + Duration::days(90));
    w.subscription("sub_1", third, json!({}));
    w.invoice("in_3", "sub_1", "subscription_cycle", "pi_3", 431, third);
    w.invoice("in_2", "sub_1", "subscription_cycle", "pi_2", 431, second);
    for (event, invoice) in [("evt_3", "in_3"), ("evt_2", "in_2")] {
        let done = w
            .hook(event, "invoice.paid", json!({ "id": invoice }))
            .await;
        assert_eq!(done, StatusCode::OK);
    }
    assert_eq!(w.periods(buyer.id).await, 3);
    let end: DateTime<Utc> =
        sqlx::query_scalar("SELECT current_period_end FROM polar_subscriptions")
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(end.timestamp(), third.timestamp());

    // Paid from the customer's balance: no payment, but paid.
    let fourth = now + Duration::days(120);
    w.subscription("sub_1", fourth, json!({}));
    w.invoice("in_4", "sub_1", "subscription_cycle", "pi_4", 0, fourth);
    let mut invoice = w.stripe.objects.lock().unwrap()["/v1/invoices/in_4"].clone();
    invoice["total"] = json!(431);
    invoice["payments"] = json!({ "data": [] });
    w.stripe.put("/v1/invoices/in_4", invoice);
    let done = w
        .hook("evt_4", "invoice.paid", json!({ "id": "in_4" }))
        .await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await, 4);
    w.db.close().await;
}

/// A refund the bank sends back later: staff are told and can try again. The time stays ended.
#[tokio::test]
async fn a_refund_that_fails_later_can_be_made_again() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (buyer, _) = w.subscriber("977").await;
    w.ok(&owner, REFUND_PAYMENT, json!({ "id": "pi_1" })).await;
    w.given_back("evt_f1", "ch_1", "pi_1").await;
    assert_eq!(w.periods(buyer.id).await, 0);
    let again = json!({ "id": "pi_1" });
    let r = w
        .gql_on(&w.app, &owner, REFUND_PAYMENT, again.clone())
        .await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "already_refunded",
        "{r}"
    );
    let refund: String =
        sqlx::query_scalar("SELECT polar_refund_id FROM polar_subscription_payments")
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    let failed =
        json!({ "id": refund, "payment_intent": "pi_1", "status": "failed", "amount": 431 });
    for event in ["evt_f2", "evt_f3"] {
        let done = w.hook(event, "refund.failed", failed.clone()).await;
        assert_eq!(done, StatusCode::OK);
    }
    assert_eq!(w.rejected().await, 1);
    assert_eq!(w.periods(buyer.id).await, 0);
    // The first event again, told late: Stripe says by now that nothing was given back.
    let charge = json!({ "id": "ch_1", "payment_intent": "pi_1", "refunded": false,
        "amount": 431, "amount_refunded": 0 });
    w.stripe.put("/v1/charges/ch_1", charge);
    let old = json!({ "id": "ch_1", "payment_intent": "pi_1", "refunded": true,
        "amount": 431, "amount_refunded": 431 });
    let done = w.hook("evt_f4", "charge.refunded", old).await;
    assert_eq!(done, StatusCode::OK);
    w.ok(&owner, REFUND_PAYMENT, again).await;
    assert_eq!(w.stripe.calls("POST /v1/refunds").len(), 2);
    w.db.close().await;
}

/// Nothing an account left open can be paid once it is closed. An order's checkout is closed when
/// its hold is over anyway.
#[tokio::test]
async fn a_closed_accounts_open_checkouts_are_closed_too() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let friend = w.user("979").await;
    let buyer = w.user("978").await;
    let item = w.item(&owner, "Gold").await;
    let order = w.ok(&buyer, CHECKOUT, json!({ "id": item })).await["startCheckout"].clone();
    let sub = w.ok(&buyer, START, json!({})).await["startSubscriptionCheckout"].clone();
    let to = json!({ "to": ids::to_text(friend.id) });
    let gift = w.ok(&buyer, GIFT, to).await["startGiftCheckout"].clone();
    assert!(w.closing().await.is_empty());
    let mut conn = w.db.conn().await;
    let due: DateTime<Utc> =
        sqlx::query_scalar("SELECT run_after FROM jobs WHERE kind = 'stripe.checkout_close'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert!(due > Utc::now() + Duration::minutes(60));
    let ended = polar_subscriptions::stop_renewing(&mut conn, buyer.id, "account_blocked").await;
    assert_eq!(ended.unwrap(), 0, "nothing renews yet");
    drop(conn);
    let mut open: Vec<String> = [order, sub, gift]
        .iter()
        .map(|c| c["transactionId"].as_str().unwrap().to_owned())
        .collect();
    open.sort();
    assert_eq!(w.closing().await, open);

    // One Stripe was still making when the account was closed is closed as soon as it's stored.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
        .bind(friend.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    let late = NewCheckout {
        provider: "stripe",
        checkout_id: "cs_late",
        currency: Some("USD"),
        url: None,
        expires_at: None,
        plan: Plan::Monthly,
        product_id: MONTHLY,
        trial_code_id: None,
        campaign_id: None,
        auto_renew: None,
        trial_head_days: None,
        moves_from: None,
    };
    polar_subscriptions::insert_only_pending(&mut conn, friend.id, late, None)
        .await
        .unwrap();
    drop(conn);
    assert!(w.closing().await.contains(&"cs_late".to_owned()));
    w.db.close().await;
}

/// A block for a time closes what the account left open too, and what is stored while it runs.
#[tokio::test]
async fn a_block_for_a_time_closes_the_open_checkouts_too() {
    let Some(w) = World::new().await else { return };
    let staff = w.staff("976", &["users.restrict"]).await;
    let owner = w.user(OWNER).await;
    let buyer = w.user("977").await;
    let key = w.trial_code(&owner, 2).await;
    let r = w.ok(&buyer, REDEEM, json!({ "code": key })).await;
    let trial = r["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(w.closing().await.is_empty());
    let place = "mutation($a: String!, $u: String) { placeRestriction(accountId: $a, input: { kind: ACCOUNT, until: $u, reason: \"spam\" }) { blocked } }";
    let soon = (Utc::now() + Duration::days(3)).to_rfc3339();
    let vars = json!({ "a": ids::to_text(buyer.id), "u": soon });
    let done = w.ok(&staff, place, vars).await;
    assert_eq!(done["placeRestriction"]["blocked"], true, "{done}");
    assert_eq!(w.closing().await, [trial]);

    let late = NewCheckout {
        provider: "stripe",
        checkout_id: "cs_late",
        currency: Some("USD"),
        url: None,
        expires_at: None,
        plan: Plan::Monthly,
        product_id: MONTHLY,
        trial_code_id: None,
        campaign_id: None,
        auto_renew: None,
        trial_head_days: None,
        moves_from: None,
    };
    // One Stripe was still making for another account blocked for a time.
    let other = w.user("975").await;
    w.sql(&format!(
        "UPDATE accounts SET blocked_at = now(), blocked_until = now() + interval '1 day'
          WHERE id = '{}'",
        other.id
    ))
    .await;
    let mut conn = w.db.conn().await;
    polar_subscriptions::insert_only_pending(&mut conn, other.id, late, None)
        .await
        .unwrap();
    drop(conn);
    assert!(w.closing().await.contains(&"cs_late".to_owned()));
    w.db.close().await;
}

/// A trial's start that is told late gives the trial, and the subscription is what it is by now.
#[tokio::test]
async fn a_trial_told_late_keeps_what_became_of_it() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let started = Utc::now() - Duration::days(3);
    for (n, (status, stored, state)) in [
        ("canceled", "revoked", "ENDED"),
        ("active", "active", "ACTIVE"),
    ]
    .into_iter()
    .enumerate()
    {
        let fan = w.user(&format!("98{n}")).await;
        let key = w.trial_code(&owner, 2).await;
        let r = w.ok(&fan, REDEEM, json!({ "code": key })).await;
        let checkout = r["redeemCode"]["checkout"]["transactionId"]
            .as_str()
            .unwrap();
        let sub = format!("sub_late{n}");
        let trial_end = started + Duration::days(2);
        let change = json!({ "status": status, "trial_start": started.timestamp(),
            "trial_end": trial_end.timestamp() });
        w.subscription(&sub, trial_end + Duration::days(30), change);
        w.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({ "id": checkout, "mode": "subscription",
                "payment_status": "no_payment_required", "subscription": sub,
                "invoice": null, "metadata": {} }),
        );
        // Told twice, as another event the second time: it doesn't bring the trial back.
        for event in ["a", "b"] {
            let object = json!({ "id": checkout });
            let done = w
                .hook(
                    &format!("evt_{event}{n}"),
                    "checkout.session.completed",
                    object,
                )
                .await;
            assert_eq!(done, StatusCode::OK);
            assert_eq!(w.periods(fan.id).await, 1, "the trial counts");
            let now: String = sqlx::query_scalar(
                "SELECT status FROM polar_subscriptions WHERE polar_subscription_id = $1",
            )
            .bind(&sub)
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
            assert_eq!(now, stored);
        }
        assert_eq!(w.moving(&fan).await["state"], state);
    }
    w.db.close().await;
}

/// A failed payment is tried again for weeks, so a closed account's subscription is ended for it,
/// also when it fails only after the account was closed.
#[tokio::test]
async fn a_payment_that_fails_after_its_account_was_closed_ends_the_subscription() {
    let Some(w) = World::new().await else { return };
    let (buyer, _) = w.subscriber("975").await;
    let failing = async |event: &str, status: &str| {
        let end = Utc::now() + Duration::days(30);
        w.subscription("sub_1", end, json!({ "status": status }));
        let object = json!({ "id": "sub_1" });
        let done = w.hook(event, "customer.subscription.updated", object).await;
        assert_eq!(done, StatusCode::OK);
        w.revoke_jobs().await
    };
    // Theirs to sort out while they can.
    assert!(failing("evt_f1", "past_due").await.is_empty());
    assert!(failing("evt_f2", "active").await.is_empty());
    w.sql(&format!(
        "UPDATE accounts SET blocked_at = now() WHERE id = '{}'",
        buyer.id
    ))
    .await;
    for event in ["evt_f3", "evt_f4"] {
        let jobs = failing(event, "past_due").await;
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0]["polar_subscription_id"], "sub_1");
        assert_eq!(jobs[0]["provider"], "stripe");
        assert_eq!(jobs[0]["reason"], "account_blocked");
    }
    w.db.close().await;
}

#[tokio::test]
async fn a_subscription_renews_switches_cancels_and_is_refunded() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (buyer, _) = w.subscriber("904").await;
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    assert_eq!(asked[0]["mode"], "subscription");
    assert_eq!(asked[0]["line_items[0][price]"], MONTHLY);
    let mine = w.ok(&buyer, MINE, json!({})).await["mySubscription"].clone();
    assert_eq!(mine["state"], "ACTIVE", "{mine}");
    assert_eq!(mine["canManage"], true);

    // A renewal adds a month, once.
    let end = Utc::now() + Duration::days(60);
    w.subscription("sub_1", end, json!({}));
    w.invoice("in_2", "sub_1", "subscription_cycle", "pi_2", 431, end);
    for event in ["evt_r1", "evt_r1", "evt_r2"] {
        let done = w.hook(event, "invoice.paid", json!({ "id": "in_2" })).await;
        assert_eq!(done, StatusCode::OK);
        assert_eq!(w.periods(buyer.id).await, 2);
    }

    // To the yearly plan at the period's end, through a schedule; and back.
    let r = w.ok(&buyer, CHANGE, json!({})).await["changeSubscriptionPlan"].clone();
    assert_eq!(r["plan"], "MONTHLY");
    assert_eq!(r["nextPlan"], "YEARLY");
    let calls = w.stripe.calls.lock().unwrap().clone();
    let (path, change) = calls
        .iter()
        .find(|(_, p)| p.contains_key("phases[1][items][0][price]"))
        .unwrap();
    assert_eq!(change["phases[1][items][0][price]"], YEARLY);
    assert_eq!(change["end_behavior"], "release");
    let schedule = path.rsplit('/').next().unwrap().to_owned();
    w.stripe.put(
        &format!("/v1/subscription_schedules/{schedule}"),
        json!({ "id": schedule, "phases": [
            { "start_date": 1, "end_date": end.timestamp(), "items": [{ "price": MONTHLY }] },
            { "start_date": end.timestamp(), "items": [{ "price": YEARLY }] },
        ] }),
    );
    w.subscription("sub_1", end, json!({ "schedule": schedule }));
    let event = json!({ "id": "sub_1" });
    let done = w.hook("evt_s1", "customer.subscription.updated", event.clone());
    assert_eq!(done.await, StatusCode::OK);
    let mine = w.ok(&buyer, MINE, json!({})).await["mySubscription"].clone();
    assert_eq!(mine["nextPlan"], "YEARLY", "{mine}");
    w.ok(&buyer, KEEP, json!({})).await;
    let release = format!("POST /v1/subscription_schedules/{schedule}/release");
    assert_eq!(w.stripe.calls(&release).len(), 1);
    w.subscription("sub_1", end, json!({}));

    // Cancelling, resuming and the portal go to Stripe even after Polar sells again.
    let change = "POST /v1/subscriptions/sub_1";
    let r = w.gql_on(&w.switched, &buyer, CANCEL, json!({})).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        w.stripe.calls(change).last().unwrap()["cancel_at_period_end"],
        "true"
    );
    w.ok(&buyer, RESUME, json!({})).await;
    assert_eq!(
        w.stripe.calls(change).last().unwrap()["cancel_at_period_end"],
        "false"
    );
    let r = w.gql_on(&w.switched, &buyer, PORTAL, json!({})).await;
    let url = r["data"]["subscriptionPortal"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    assert!(url.starts_with("https://billing.stripe.com/"));
    let portal = w.stripe.calls("POST /v1/billing_portal/sessions");
    assert_eq!(portal[0]["customer"], "cus_1");

    // Staff refund the last payment; Stripe's event ends the subscription and what it gave.
    let r = w.ok(&owner, REFUND_PAYMENT, json!({ "id": "pi_2" })).await;
    assert_eq!(r["refundSubscriptionPayment"]["provider"], "stripe");
    let refund = w.stripe.calls("POST /v1/refunds").pop().unwrap();
    assert_eq!(refund["payment_intent"], "pi_2");
    // Why staff did it stays here.
    assert!(
        !refund.values().any(|v| v.contains("asked by")),
        "{refund:?}"
    );
    w.given_back("evt_f1", "ch_2", "pi_2").await;
    assert_eq!(w.periods(buyer.id).await, 1);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_1").len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_lost_dispute_takes_a_month_back() {
    let Some(w) = World::new().await else { return };
    let (buyer, _) = w.subscriber("905").await;
    let dispute = |status: &str| {
        json!({ "id": "dp_1", "payment_intent": "pi_1", "status": status, "amount": 431,
            "currency": "usd", "reason": "fraudulent",
            "evidence_details": { "due_by": Utc::now().timestamp() } })
    };
    let open = w.hook(
        "evt_d1",
        "charge.dispute.created",
        dispute("needs_response"),
    );
    assert_eq!(open.await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await, 1);
    let lost = w.hook("evt_d2", "charge.dispute.closed", dispute("lost"));
    assert_eq!(lost.await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn a_code_with_days_starts_a_trial() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("906").await;
    let made = w
        .ok(
            &owner,
            "mutation($input: CodeBatchInput!) { createCodeBatch(input: $input) { codes } }",
            json!({ "input": { "name": "Two weeks", "prefix": "", "count": 1, "subscriptionDays": 14 } }),
        )
        .await;
    let key = made["createCodeBatch"]["codes"][0].clone();
    let redeem = "mutation($code: String!) { redeemCode(code: $code) {
        checkout { transactionId provider environment } } }";
    let r = w.ok(&fan, redeem, json!({ "code": key })).await;
    let checkout = &r["redeemCode"]["checkout"];
    assert_eq!(checkout["provider"], "stripe", "{r}");
    let id = checkout["transactionId"].as_str().unwrap();
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    assert_eq!(asked[0]["subscription_data[trial_period_days]"], "14");
    assert_eq!(asked[0]["payment_method_collection"], "always");
    assert_eq!(w.periods(fan.id).await, 0);

    let end = Utc::now() + Duration::days(14);
    let trial = json!({ "status": "trialing", "trial_start": Utc::now().timestamp(),
        "trial_end": end.timestamp() });
    w.subscription("sub_t", end, trial);
    w.invoice("in_t", "sub_t", "subscription_create", "", 0, end);
    w.stripe.put(
        &format!("/v1/checkout/sessions/{id}"),
        json!({ "id": id, "mode": "subscription", "payment_status": "no_payment_required",
            "subscription": "sub_t", "invoice": "in_t", "metadata": {} }),
    );
    let done = w.hook("evt_t1", "checkout.session.completed", json!({ "id": id }));
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 1);

    // The first real payment after the trial adds its month.
    let end = end + Duration::days(30);
    w.subscription("sub_t", end, json!({}));
    w.invoice("in_t2", "sub_t", "subscription_cycle", "pi_t2", 431, end);
    let done = w.hook("evt_t2", "invoice.paid", json!({ "id": "in_t2" }));
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 2);
    w.db.close().await;
}

/// A code's trial checkout holds the code's one use until the trial starts or the hold runs
/// out: nothing is given while it is open, and only the trial of that checkout gives the code.
#[tokio::test]
async fn a_trial_code_holds_its_use_until_the_trial_starts_or_the_checkout_expires() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("960").await;
    let other = w.user("961").await;
    let badge = {
        let mut conn = w.db.conn().await;
        let (image, _) = cosmetics::insert_image(
            &mut conn,
            &NewImage {
                kind: CosmeticKind::Badge,
                sha256: &[7u8; 32],
                mime: "image/png",
                width: 72,
                height: 72,
                frame_count: 1,
                animated: false,
                storage_key: "originals/cosmetics/x",
                created_by: None,
            },
        )
        .await
        .unwrap();
        cosmetics::create_badge(&mut conn, "Held", "tip", image.id, None)
            .await
            .unwrap()
            .id
    };
    let input = json!({ "name": "Held", "prefix": "", "count": 1, "subscriptionDays": 7,
        "badgeIds": [ids::to_text(badge)] });
    let made = w.ok(&owner, MAKE_CODES, json!({ "input": input })).await;
    let batch = made["createCodeBatch"]["batch"]["id"].clone();
    let key = made["createCodeBatch"]["codes"][0].clone();
    let counts = "query($id: String!) { codeBatch(id: $id) { redemptions pending } }";
    let list = "query($id: String!) { codeRedemptions(batchId: $id) { total items { status } } }";
    let of_batch = json!({ "id": batch });
    let of_code = json!({ "code": key });

    let r = w.ok(&fan, REDEEM, of_code.clone()).await;
    let checkout = r["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    assert_eq!(w.badges(fan.id).await, 0, "nothing given yet");
    assert_eq!(w.periods(fan.id).await, 0);

    // Held: the code's one use is taken for someone else, and the list shows it pending.
    let refused = w.gql_on(&w.app, &other, REDEEM, of_code.clone()).await;
    assert_eq!(
        refused["errors"][0]["extensions"]["code"], "code_held",
        "{refused}"
    );
    let b = w.ok(&owner, counts, of_batch.clone()).await;
    assert_eq!(b["codeBatch"]["pending"], 1, "{b}");
    assert_eq!(b["codeBatch"]["redemptions"], 0);
    let l = w.ok(&owner, list, of_batch.clone()).await;
    assert_eq!(l["codeRedemptions"]["items"][0]["status"], "PENDING", "{l}");

    // Asking again hands out the same checkout.
    let again = w.ok(&fan, REDEEM, of_code.clone()).await;
    assert_eq!(
        again["redeemCode"]["checkout"]["transactionId"],
        checkout.as_str()
    );
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), 1);

    // Another checkout's trial, not one made for the code, gives nothing.
    let end = Utc::now() + Duration::days(7);
    let trial = json!({ "status": "trialing", "trial_start": Utc::now().timestamp(),
        "trial_end": end.timestamp() });
    let started = |checkout: &str, subscription: &str, invoice: &str| {
        w.subscription(subscription, end, trial.clone());
        w.invoice(invoice, subscription, "subscription_create", "", 0, end);
        w.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({ "id": checkout, "mode": "subscription",
                "payment_status": "no_payment_required", "subscription": subscription,
                "invoice": invoice, "metadata": {} }),
        );
    };
    started("cs_other", "sub_x", "in_x");
    let object = json!({ "id": "cs_other" });
    let done = w.hook("evt_h1", "checkout.session.completed", object).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.badges(fan.id).await, 0);
    assert_eq!(w.periods(fan.id).await, 0);
    let b = w.ok(&owner, counts, of_batch.clone()).await;
    assert_eq!(b["codeBatch"]["pending"], 1, "{b}");

    // The checkout runs out: its use is free again.
    let object = json!({ "id": checkout, "metadata": {} });
    let done = w.hook("evt_h2", "checkout.session.expired", object).await;
    assert_eq!(done, StatusCode::OK);
    let b = w.ok(&owner, counts, of_batch.clone()).await;
    assert_eq!(b["codeBatch"]["pending"], 0, "{b}");
    let r = w.ok(&other, REDEEM, of_code.clone()).await;
    let next = r["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    assert_ne!(next, checkout);

    // The trial starts: the badge and the days are given and the use is counted, once.
    started(&next, "sub_h", "in_h");
    for event in ["evt_h3", "evt_h3", "evt_h4"] {
        let object = json!({ "id": next });
        let done = w.hook(event, "checkout.session.completed", object).await;
        assert_eq!(done, StatusCode::OK);
        assert_eq!(w.badges(other.id).await, 1);
        assert_eq!(w.periods(other.id).await, 1);
        let b = w.ok(&owner, counts, of_batch.clone()).await;
        assert_eq!(b["codeBatch"]["redemptions"], 1, "{b}");
        assert_eq!(b["codeBatch"]["pending"], 0);
    }
    let refused = w.gql_on(&w.app, &other, REDEEM, of_code.clone()).await;
    assert_eq!(
        refused["errors"][0]["extensions"]["code"], "already_redeemed",
        "{refused}"
    );
    let refused = w.gql_on(&w.app, &fan, REDEEM, of_code).await;
    assert_eq!(
        refused["errors"][0]["extensions"]["code"], "code_used_up",
        "{refused}"
    );
    w.db.close().await;
}

const HELD: &str = "mutation($code: String!) { redeemCode(code: $code) {
    checkout { transactionId checkoutUrl heldUntil } } }";

/// When the answer of [`HELD`] says the hold ends.
fn held_until(data: &Value) -> DateTime<Utc> {
    let at = data["redeemCode"]["checkout"]["heldUntil"]
        .as_str()
        .unwrap_or_else(|| panic!("{data}"));
    DateTime::parse_from_rfc3339(at)
        .unwrap()
        .with_timezone(&Utc)
}

/// The checkout in the answer of [`HELD`].
fn checkout_of(data: &Value) -> String {
    data["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{data}"))
        .to_owned()
}

impl World {
    /// A new batch: its ID and its codes.
    async fn batch_of(&self, owner: &User, input: Value) -> (Value, Vec<String>) {
        let made = self.ok(owner, MAKE_CODES, json!({ "input": input })).await;
        let codes = made["createCodeBatch"]["codes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_owned())
            .collect();
        (made["createCodeBatch"]["batch"]["id"].clone(), codes)
    }

    /// The finished and the held uses of a batch.
    async fn uses(&self, owner: &User, batch: &Value) -> (i64, i64) {
        let counts = "query($id: String!) { codeBatch(id: $id) { redemptions pending } }";
        let b = self.ok(owner, counts, json!({ "id": batch })).await;
        (
            b["codeBatch"]["redemptions"].as_i64().unwrap(),
            b["codeBatch"]["pending"].as_i64().unwrap(),
        )
    }

    /// Why redeeming is refused.
    async fn refused(&self, who: &User, code: &str) -> String {
        let r = self
            .gql_on(&self.app, who, HELD, json!({ "code": code }))
            .await;
        r["errors"][0]["extensions"]["code"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    /// The account's hold and its checkout ended `minutes` ago.
    async fn lapse(&self, account: Uuid, minutes: i32) {
        self.sql(&format!(
            "UPDATE code_redemptions SET held_until = now() - interval '{minutes} minutes'
              WHERE account_id = '{account}' AND status = 'pending';
             UPDATE polar_subscriptions
                SET checkout_expires_at = now() - interval '{minutes} minutes'
              WHERE account_id = '{account}' AND status = 'pending'"
        ))
        .await;
    }

    /// Stripe says a trial's checkout was finished.
    async fn finish(&self, checkout: &str) {
        let end = Utc::now() + Duration::days(7);
        let subscription = format!("sub_{checkout}");
        let invoice = format!("in_{checkout}");
        let change = json!({ "customer": format!("cus_{checkout}"), "status": "trialing",
            "trial_start": Utc::now().timestamp(), "trial_end": end.timestamp() });
        self.subscription(&subscription, end, change);
        self.invoice(&invoice, &subscription, "subscription_create", "", 0, end);
        self.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({ "id": checkout, "mode": "subscription",
                "payment_status": "no_payment_required", "subscription": subscription,
                "invoice": invoice, "metadata": {} }),
        );
        let event = format!("evt_{checkout}");
        let object = json!({ "id": checkout });
        let done = self
            .hook(&event, "checkout.session.completed", object)
            .await;
        assert_eq!(done, StatusCode::OK);
    }
}

#[tokio::test]
async fn a_codes_checkout_is_held_two_hours() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("962").await;
    let key = w.trial_code(&owner, 7).await;
    let first = w.ok(&fan, HELD, json!({ "code": key })).await;
    let until = held_until(&first);
    let minutes = (until - Utc::now()).num_minutes();
    assert!((118..=120).contains(&minutes), "{first}");
    // Stripe is asked to end the checkout with the hold.
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    let expires_at: i64 = asked[0]["expires_at"].parse().unwrap();
    assert!((expires_at - until.timestamp()).abs() <= 5, "{expires_at}");

    // Entered again: the same checkout until the same time.
    let again = w.ok(&fan, HELD, json!({ "code": key })).await;
    assert_eq!(checkout_of(&again), checkout_of(&first));
    assert_eq!(
        again["redeemCode"]["checkout"]["checkoutUrl"],
        first["redeemCode"]["checkout"]["checkoutUrl"]
    );
    assert!((held_until(&again) - until).num_seconds().abs() <= 1);

    // Near the end it is still handed out, and the time isn't extended.
    w.sql(
        "UPDATE code_redemptions SET held_until = now() + interval '5 minutes'
          WHERE status = 'pending';
         UPDATE polar_subscriptions SET checkout_expires_at = now() + interval '5 minutes'
          WHERE status = 'pending'",
    )
    .await;
    let late = w.ok(&fan, HELD, json!({ "code": key })).await;
    assert_eq!(checkout_of(&late), checkout_of(&first));
    assert!(
        (held_until(&late) - Utc::now()).num_minutes() <= 5,
        "{late}"
    );
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_codes_hold_never_outlasts_the_code() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("963").await;
    let deadline = Utc::now() + Duration::minutes(20);
    let input = json!({ "name": "Soon over", "prefix": "", "count": 1, "subscriptionDays": 7,
        "expiresAt": deadline.to_rfc3339() });
    let (_, codes) = w.batch_of(&owner, input).await;
    let r = w.ok(&fan, HELD, json!({ "code": codes[0] })).await;
    assert!((held_until(&r) - deadline).num_seconds().abs() <= 1, "{r}");
    // Stripe takes no end under half an hour away.
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    let expires_at: i64 = asked[0]["expires_at"].parse().unwrap();
    let ahead = expires_at - Utc::now().timestamp();
    assert!((30 * 60..=32 * 60).contains(&ahead), "{ahead}");
    w.db.close().await;
}

#[tokio::test]
async fn an_unfinished_checkout_frees_its_code_after_the_hold() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("964").await;
    let other = w.user("965").await;
    let input = json!({ "name": "One", "prefix": "", "count": 1, "subscriptionDays": 7 });
    let (batch, codes) = w.batch_of(&owner, input).await;
    let key = codes[0].as_str();
    let done = "SELECT count(*) FROM code_redemptions WHERE account_id = $1 AND status = 'done'";

    let first = checkout_of(&w.ok(&fan, HELD, json!({ "code": key })).await);
    assert_eq!(w.refused(&other, key).await, "code_held");

    // The hold is over: nothing counts as used, and the same account can start again.
    w.lapse(fan.id, 60).await;
    assert_eq!(w.uses(&owner, &batch).await, (0, 0));
    assert_eq!(w.count(done, fan.id).await, 0);
    let second = checkout_of(&w.ok(&fan, HELD, json!({ "code": key })).await);
    assert_ne!(second, first);

    // Over again: the code is anyone's.
    w.lapse(fan.id, 60).await;
    let theirs = checkout_of(&w.ok(&other, HELD, json!({ "code": key })).await);
    assert_eq!(w.refused(&fan, key).await, "code_held");
    w.finish(&theirs).await;
    assert_eq!(w.periods(other.id).await, 1);
    assert_eq!(w.periods(fan.id).await, 0);
    assert_eq!(w.count(done, fan.id).await, 0);
    assert_eq!(w.uses(&owner, &batch).await, (1, 0));
    assert_eq!(w.refused(&fan, key).await, "code_used_up");
    w.db.close().await;
}

#[tokio::test]
async fn a_code_with_several_uses_is_open_to_several_at_once() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let a = w.user("966").await;
    let b = w.user("967").await;
    let c = w.user("968").await;
    let d = w.user("969").await;
    let input = json!({ "name": "Three", "prefix": "", "count": 1, "usesPerCode": 3,
        "subscriptionDays": 7 });
    let (batch, codes) = w.batch_of(&owner, input).await;
    let key = codes[0].as_str();

    let of_a = checkout_of(&w.ok(&a, HELD, json!({ "code": key })).await);
    let of_b = checkout_of(&w.ok(&b, HELD, json!({ "code": key })).await);
    w.ok(&c, HELD, json!({ "code": key })).await;
    assert_ne!(of_a, of_b);
    assert_eq!(w.uses(&owner, &batch).await, (0, 3));
    assert_eq!(w.refused(&d, key).await, "code_held");

    // Only a finished checkout is a use.
    w.finish(&of_b).await;
    assert_eq!(w.uses(&owner, &batch).await, (1, 2));
    assert_eq!(w.refused(&d, key).await, "code_held");

    // A checkout Stripe says has expired is free at once.
    let object = json!({ "id": of_a, "metadata": {} });
    let gone = w.hook("evt_gone", "checkout.session.expired", object).await;
    assert_eq!(gone, StatusCode::OK);
    assert_eq!(w.uses(&owner, &batch).await, (1, 1));
    w.ok(&d, HELD, json!({ "code": key })).await;
    assert_eq!(w.uses(&owner, &batch).await, (1, 2));
    w.db.close().await;
}

#[tokio::test]
async fn a_checkout_finished_just_after_its_hold_is_honoured() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("970").await;
    let other = w.user("971").await;
    let input = json!({ "name": "Grace", "prefix": "", "count": 1, "subscriptionDays": 7 });
    let (batch, codes) = w.batch_of(&owner, input).await;
    let key = codes[0].as_str();
    let checkout = checkout_of(&w.ok(&fan, HELD, json!({ "code": key })).await);

    // The news of a last-second finish may still be on its way.
    w.lapse(fan.id, 5).await;
    assert_eq!(w.refused(&other, key).await, "code_held");
    w.finish(&checkout).await;
    assert_eq!(w.periods(fan.id).await, 1);
    assert_eq!(w.uses(&owner, &batch).await, (1, 0));
    assert_eq!(w.refused(&other, key).await, "code_used_up");
    w.db.close().await;
}

#[tokio::test]
async fn deleting_codes_closes_their_checkouts_and_keeps_a_finished_trial() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let open = w.user("980").await;
    let fast = w.user("981").await;
    let input = json!({ "name": "Gone", "prefix": "", "count": 1, "usesPerCode": 5,
        "subscriptionDays": 7, "autoRenew": false });
    let (batch, codes) = w.batch_of(&owner, input).await;
    let key = codes[0].as_str();
    let left_open = checkout_of(&w.ok(&open, HELD, json!({ "code": key })).await);
    let finished = checkout_of(&w.ok(&fast, HELD, json!({ "code": key })).await);

    let id = json!({ "id": batch });
    let disable = "mutation($id: String!) { disableCodeBatch(id: $id) { status } }";
    w.ok(&owner, disable, id.clone()).await;
    // As if turned off before open checkouts were closed with it.
    w.sql("DELETE FROM jobs WHERE kind = 'stripe.checkout_close'")
        .await;
    let delete = "mutation($id: String!) { deleteCodeBatch(id: $id) }";
    let r = w.ok(&owner, delete, id).await;
    assert_eq!(r["deleteCodeBatch"], true, "{r}");
    let mut both = vec![left_open, finished.clone()];
    both.sort();
    assert_eq!(w.closing().await, both);
    assert_eq!(w.refused(&open, key).await, "bad_code");

    // Finished before Stripe closed it: the free days are given once, and nothing renews.
    w.finish(&finished).await;
    w.finish(&finished).await;
    assert_eq!(w.periods(fast.id).await, 1);
    let days = (w.access_until(fast.id).await - Utc::now()).num_hours();
    assert!((6 * 24..=7 * 24).contains(&days), "{days}");
    let ends = w.revoke_jobs().await;
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert_eq!(ends[0]["reason"], "trial_no_renew");
    assert_eq!(w.periods(open.id).await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn an_unfinished_code_doesnt_count_toward_the_account_limit() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("972").await;
    let input = json!({ "name": "One each", "prefix": "", "count": 2, "perAccountLimit": 1,
        "subscriptionDays": 7 });
    let (batch, codes) = w.batch_of(&owner, input).await;

    let first = checkout_of(&w.ok(&fan, HELD, json!({ "code": codes[0] })).await);
    let second = checkout_of(&w.ok(&fan, HELD, json!({ "code": codes[1] })).await);
    assert_ne!(second, first);
    assert_eq!(w.closed(&first), 1);
    assert_eq!(w.uses(&owner, &batch).await, (0, 1));
    w.finish(&second).await;
    assert_eq!(w.uses(&owner, &batch).await, (1, 0));
    assert_eq!(w.refused(&fan, &codes[0]).await, "code_limit_reached");
    w.db.close().await;
}

#[tokio::test]
async fn a_trial_lasts_until_its_first_payment_is_in() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("950").await;
    let key = w.trial_code(&owner, 14).await;
    let r = w.ok(&fan, REDEEM, json!({ "code": key })).await;
    let checkout = r["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let end = Utc::now() + Duration::days(14);
    w.finish_move(&checkout, "evt_l1", end).await;
    let until = w.access_until(fan.id).await;
    assert!(((until - end).num_hours() - 24).abs() <= 1, "{until}");

    // The invoice stays a draft for an hour; its month still starts where the trial ended.
    let next = end + Duration::days(30);
    w.subscription("sub_s", next, json!({}));
    w.invoice("in_l2", "sub_s", "subscription_cycle", "pi_l2", 431, next);
    let done = w.hook("evt_l2", "invoice.paid", json!({ "id": "in_l2" }));
    assert_eq!(done.await, StatusCode::OK);
    let mut conn = w.db.conn().await;
    let billed: DateTime<Utc> = sqlx::query_scalar(
        "SELECT max(coalesce(billing_ends_at, ends_at)) FROM account_subscriptions
          WHERE account_id = $1",
    )
    .bind(fan.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert!((billed - next).num_minutes().abs() <= 5, "{billed} {next}");
    w.db.close().await;
}

#[tokio::test]
async fn a_new_checkout_closes_the_one_left_open() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("951").await;
    let start = async |query: &str| {
        let r = w.ok(&fan, query, json!({})).await["startSubscriptionCheckout"].clone();
        r["transactionId"].as_str().unwrap().to_owned()
    };
    // Back from the monthly checkout: the same one again, or the yearly one instead.
    let monthly = start(START).await;
    assert_eq!(start(START).await, monthly);
    let yearly = start(START_YEARLY).await;
    assert_ne!(yearly, monthly);
    assert_eq!((w.closed(&monthly), w.closed(&yearly)), (1, 0));
    assert_eq!(w.payable(fan.id).await, 1);

    // A trial code closes that one; a plan closes the code's and gives the use back.
    let key = w.trial_code(&owner, 14).await;
    let holds =
        "SELECT count(*) FROM code_redemptions WHERE account_id = $1 AND status = 'pending'";
    let r = w.ok(&fan, REDEEM, json!({ "code": key })).await;
    let trial = r["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(w.closed(&yearly), 1);
    assert_eq!(w.count(holds, fan.id).await, 1);
    let monthly = start(START).await;
    assert_eq!(w.closed(&trial), 1);
    assert_eq!(w.count(holds, fan.id).await, 0);
    assert_eq!(w.payable(fan.id).await, 1);
    // The code still works for someone else.
    let other = w.user("952").await;
    w.ok(&other, REDEEM, json!({ "code": key })).await;

    // Finished a moment ago: nothing else is started beside it.
    w.finished(&monthly);
    let made = w.stripe.calls("POST /v1/checkout/sessions").len();
    assert_eq!(w.error(&fan, START_YEARLY).await, "checkout_open");
    let again = w.trial_code(&owner, 7).await;
    let r = w
        .gql_on(&w.app, &fan, REDEEM, json!({ "code": again }))
        .await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "checkout_open", "{r}");
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), made);
    assert_eq!(w.payable(fan.id).await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn two_starts_at_once_leave_one_checkout_to_pay() {
    let Some(w) = World::new().await else { return };
    let fan = w.user("953").await;
    let (a, b) = tokio::join!(
        w.gql_on(&w.app, &fan, START, json!({})),
        w.gql_on(&w.app, &fan, START_YEARLY, json!({})),
    );
    let started = [&a, &b].iter().filter(|r| r["errors"].is_null()).count();
    assert!(started >= 1, "{a} {b}");
    assert_eq!(w.payable(fan.id).await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_checkout_that_ran_out_at_stripe_makes_room() {
    let Some(w) = World::new().await else { return };
    let fan = w.user("954").await;
    let r = w.ok(&fan, START, json!({})).await;
    let checkout = r["startSubscriptionCheckout"]["transactionId"].clone();
    assert_eq!(w.payable(fan.id).await, 1);
    let event = json!({ "id": checkout, "metadata": {} });
    let done = w.hook("evt_x1", "checkout.session.expired", event).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.payable(fan.id).await, 0);
    // The same plan again is a new checkout, not the dead link.
    let r = w.ok(&fan, START, json!({})).await;
    assert_ne!(r["startSubscriptionCheckout"]["transactionId"], checkout);
    w.db.close().await;
}

#[tokio::test]
async fn a_trial_longer_than_stripe_takes_is_refused_with_a_reason() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let input = json!({ "name": "Long", "prefix": "", "count": 1, "subscriptionDays": 731 });
    let r = w
        .gql_on(&w.app, &owner, MAKE_CODES, json!({ "input": input }))
        .await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "bad_days", "{r}");

    // A batch from before the limit still loads, and says why it can't start.
    let fan = w.user("955").await;
    let key = w.trial_code(&owner, 730).await;
    sqlx::query("UPDATE code_batches SET subscription_days = 900")
        .execute(&w.db.pool)
        .await
        .unwrap();
    let r = w.gql_on(&w.app, &fan, REDEEM, json!({ "code": key })).await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "trial_too_long",
        "{r}"
    );

    // 720 days and the 20 still running are more than 730.
    sqlx::query("UPDATE campaigns SET trial_days = 720 WHERE trigger = 'provider_move'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    let mover = w
        .polar_subscriber("956", Utc::now() + Duration::days(20))
        .await;
    let id = w.offer(&mover).await["campaignId"].clone();
    let r = w.gql_on(&w.app, &mover, CLAIM, json!({ "id": id })).await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "trial_too_long",
        "{r}"
    );
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), 0);
    w.db.close().await;
}

#[tokio::test]
async fn the_data_export_has_the_subscription_and_its_payments() {
    let Some(w) = World::new().await else { return };
    let (buyer, _) = w.subscriber("957").await;
    let r = w.ok(&buyer, "mutation { exportMyData }", json!({})).await;
    let doc: Value = serde_json::from_str(r["exportMyData"].as_str().unwrap()).unwrap();
    let sub = &doc["renewing_subscriptions"][0];
    assert_eq!(sub["provider"], "stripe", "{sub}");
    assert_eq!(sub["status"], "active");
    assert_eq!(sub["plan"], "monthly");
    let payment = &doc["subscription_payments"][0];
    assert_eq!(payment["provider"], "stripe", "{payment}");
    assert_eq!(payment["amount_cents"], 431);
    assert_eq!(payment["currency"], "USD");
    assert_eq!(payment["status"], "paid");
    assert!(payment["paid_at"].is_string());
    w.db.close().await;
}

#[tokio::test]
async fn a_gift_reaches_its_recipient_and_is_refunded() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("907").await;
    let friend = w.user("908").await;
    let to = w.db.public(friend.id).await;
    let r = w.ok(&buyer, GIFT, json!({ "to": to })).await["startGiftCheckout"].clone();
    assert_eq!(r["provider"], "stripe");
    let checkout = r["transactionId"].as_str().unwrap();
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    assert_eq!(asked[0]["line_items[0][price]"], GIFT_MONTH);
    assert_eq!(
        asked[0]["metadata[cyex_tv_gift_id]"],
        r["giftId"].as_str().unwrap()
    );

    w.paid(checkout, "pi_gift", Some(GIFT_MONTH), "usd", 431);
    let done = w.hook(
        "evt_g1",
        "checkout.session.completed",
        json!({ "id": checkout }),
    );
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.periods(friend.id).await, 1);
    assert_eq!(w.periods(buyer.id).await, 0);

    let refunded = w
        .ok(&owner, REFUND_GIFT, json!({ "id": r["giftId"] }))
        .await;
    assert_eq!(refunded["refundSubscriptionGift"]["provider"], "stripe");
    let refund = w.stripe.calls("POST /v1/refunds").pop().unwrap();
    assert_eq!(refund["payment_intent"], "pi_gift");
    w.given_back("evt_g2", "ch_g", "pi_gift").await;
    assert_eq!(w.periods(friend.id).await, 0);

    // The bank sends the money back to us later: staff are told once and can try again, and the
    // days don't come back by themselves.
    let failed =
        json!({ "id": null, "payment_intent": "pi_gift", "status": "failed", "amount": 431 });
    for event in ["evt_g3", "evt_g4"] {
        let done = w.hook(event, "refund.failed", failed.clone()).await;
        assert_eq!(done, StatusCode::OK);
    }
    assert_eq!(
        w.rejected().await,
        0,
        "another refund than the one staff made"
    );
    sqlx::query("UPDATE subscription_gifts SET polar_refund_id = 're_gift'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    let mut failed = failed;
    failed["id"] = json!("re_gift");
    for event in ["evt_g5", "evt_g6"] {
        let done = w.hook(event, "refund.failed", failed.clone()).await;
        assert_eq!(done, StatusCode::OK);
    }
    assert_eq!(w.rejected().await, 1);
    assert_eq!(w.periods(friend.id).await, 0);
    w.ok(&owner, REFUND_GIFT, json!({ "id": r["giftId"] }))
        .await;
    assert_eq!(w.stripe.calls("POST /v1/refunds").len(), 2);
    w.db.close().await;
}

impl World {
    /// A correctly signed event of Polar's.
    async fn polar_hook(&self, id: &str, event_type: &str, data: Value) -> StatusCode {
        let body = json!({ "type": event_type, "timestamp": "2027-01-01T00:00:00Z", "data": data })
            .to_string();
        let at = Utc::now().timestamp();
        let signature = cyex_tv_api::polar::sign(&polar_secret(), id, at, body.as_bytes());
        let request = Request::post("/v1/shop/polar/webhook")
            .header("content-type", "application/json")
            .header("webhook-id", id)
            .header("webhook-timestamp", at.to_string())
            .header("webhook-signature", signature)
            .body(Body::from(body))
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap().status()
    }

    /// A paid month of `sub_p` at Polar.
    async fn polar_pays(&self, order: &str, reason: &str, end: DateTime<Utc>) {
        let data = json!({
            "id": order, "status": "paid", "billing_reason": reason, "checkout_id": "polar_c",
            "product_id": POLAR_MONTHLY, "currency": "usd", "total_amount": 399,
            "customer_id": "cus_p", "subscription_id": "sub_p", "metadata": {},
            "subscription": {
                "id": "sub_p", "status": "active", "customer_id": "cus_p",
                "current_period_start": Utc::now().to_rfc3339(),
                "current_period_end": end.to_rfc3339(), "cancel_at_period_end": false,
            },
        });
        let done = self
            .polar_hook(&format!("evt_{order}"), "order.paid", data)
            .await;
        assert_eq!(done, StatusCode::OK);
    }

    /// Someone who subscribed at Polar and is paid up to `end`.
    async fn polar_subscriber(&self, twitch_id: &str, end: DateTime<Utc>) -> User {
        let fan = self.user(twitch_id).await;
        let mut conn = self.db.conn().await;
        let checkout = NewCheckout {
            provider: "polar",
            checkout_id: "polar_c",
            currency: Some("USD"),
            url: None,
            expires_at: None,
            plan: Plan::Monthly,
            product_id: POLAR_MONTHLY,
            trial_code_id: None,
            campaign_id: None,
            auto_renew: None,
            trial_head_days: None,
            moves_from: None,
        };
        polar_subscriptions::insert_pending(&mut conn, fan.id, checkout)
            .await
            .unwrap();
        drop(conn);
        self.polar_pays("order_p1", "subscription_create", end)
            .await;
        assert_eq!(self.periods(fan.id).await, 1);
        fan
    }

    /// Starts a move; the ID of its checkout.
    async fn move_checkout(&self, fan: &User) -> String {
        let started = self.ok(fan, MOVE, json!({})).await["moveSubscription"].clone();
        assert_eq!(started["provider"], "stripe");
        started["transactionId"].as_str().unwrap().to_owned()
    }

    /// The move's checkout is finished: `sub_s` runs free until `end`.
    async fn finish_move(&self, checkout: &str, event: &str, end: DateTime<Utc>) {
        self.finish_free(checkout, "sub_s", event, end).await;
    }

    /// A checkout is finished: subscription `sub` runs free until `end`.
    async fn finish_free(&self, checkout: &str, sub: &str, event: &str, end: DateTime<Utc>) {
        let trial = json!({ "status": "trialing", "trial_start": Utc::now().timestamp(),
            "trial_end": end.timestamp() });
        self.subscription(sub, end, trial);
        self.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({ "id": checkout, "mode": "subscription",
                "payment_status": "no_payment_required", "subscription": sub,
                "invoice": null, "metadata": {} }),
        );
        let object = json!({ "id": checkout });
        let done = self.hook(event, "checkout.session.completed", object).await;
        assert_eq!(done, StatusCode::OK);
    }

    /// Staff turned the campaign for moving off.
    async fn without_campaign(&self) {
        let off = "UPDATE campaigns SET enabled = false WHERE trigger = 'provider_move'";
        sqlx::query(off).execute(&self.db.pool).await.unwrap();
    }

    /// The offer to move, if the account has one.
    async fn offer(&self, fan: &User) -> Value {
        self.ok(fan, OFFERS, json!({})).await["myCampaignOffers"][0].clone()
    }

    /// Takes the offer; the ID of its checkout.
    async fn claim(&self, fan: &User) -> String {
        let id = self.offer(fan).await["campaignId"].clone();
        let r = self.ok(fan, CLAIM, json!({ "id": id })).await;
        let checkout = &r["claimCampaignOffer"]["checkout"];
        assert_eq!(checkout["provider"], "stripe", "{r}");
        checkout["transactionId"].as_str().unwrap().to_owned()
    }

    /// `days` of subscription time given by staff.
    async fn give_days(&self, account: Uuid, days: i32) {
        let sql = "INSERT INTO account_subscriptions (id, account_id, source, starts_at, ends_at)
                   VALUES ($1, $2, 'staff', now(), now() + make_interval(days => $3))";
        sqlx::query(sql)
            .bind(ids::new_id())
            .bind(account)
            .bind(days)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    /// The buyer finished a checkout; its event hasn't come yet.
    fn finished(&self, checkout: &str) {
        self.stripe.put(
            &format!("/v1/checkout/sessions/{checkout}"),
            json!({ "id": checkout, "status": "complete" }),
        );
    }

    /// How many subscription checkouts the account could pay now.
    async fn payable(&self, account: Uuid) -> i64 {
        self.count(
            "SELECT count(*) FROM polar_subscriptions
              WHERE account_id = $1 AND polar_subscription_id IS NULL AND status = 'pending'
                AND checkout_expires_at > now()",
            account,
        )
        .await
    }

    /// How often a checkout was closed at Stripe.
    fn closed(&self, checkout: &str) -> usize {
        self.stripe
            .calls(&format!("POST /v1/checkout/sessions/{checkout}/expire"))
            .len()
    }

    /// A code of a new batch that starts a free trial of `days`.
    async fn trial_code(&self, owner: &User, days: i32) -> String {
        let input = json!({ "name": "Trial", "prefix": "", "count": 1, "subscriptionDays": days });
        let made = self.ok(owner, MAKE_CODES, json!({ "input": input })).await;
        made["createCodeBatch"]["codes"][0]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn access_until(&self, account: Uuid) -> DateTime<Utc> {
        let mut conn = self.db.conn().await;
        cyex_tv_db::subscriptions::ends_at(&mut conn, account)
            .await
            .unwrap()
            .unwrap()
    }

    async fn moving(&self, fan: &User) -> Value {
        self.ok(fan, MOVING, json!({})).await["mySubscription"].clone()
    }

    async fn error(&self, fan: &User, query: &str) -> String {
        self.error_with(fan, query, json!({})).await
    }

    async fn error_with(&self, fan: &User, query: &str, variables: Value) -> String {
        let r = self.gql_on(&self.app, fan, query, variables).await;
        r["errors"][0]["extensions"]["code"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }
}

#[tokio::test]
async fn a_subscription_at_polar_is_cancelled_there_while_stripe_sells() {
    const AT_POLAR: &str = "PATCH /polar/v1/subscriptions/sub_p";
    let Some(w) = World::new().await else { return };
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("961", end).await;
    let state = |r: Value, field: &str| r[field]["state"].clone();

    let r = w.ok(&fan, CANCEL, json!({})).await;
    assert_eq!(state(r, "cancelSubscription"), "CANCELING");
    let r = w.ok(&fan, RESUME, json!({})).await;
    assert_eq!(state(r, "resumeSubscription"), "ACTIVE");
    assert_eq!(w.stripe.calls(AT_POLAR).len(), 2);

    // Any other failure is still one, and changes nothing.
    w.stripe.down.store(true, Ordering::SeqCst);
    assert_eq!(w.error(&fan, CANCEL).await, "payment_provider_error");
    w.stripe.down.store(false, Ordering::SeqCst);
    assert_eq!(w.moving(&fan).await["state"], "ACTIVE");

    // Cancelled at Polar without us hearing of it: it shows as cancelled, and the paid time stays.
    w.stripe.already_canceled.store(true, Ordering::SeqCst);
    let r = w.ok(&fan, CANCEL, json!({})).await;
    assert_eq!(state(r, "cancelSubscription"), "CANCELING");
    assert_eq!(w.periods(fan.id).await, 1);
    // It can't be resumed then.
    assert_eq!(w.error(&fan, RESUME).await, "payment_provider_error");
    assert_eq!(w.moving(&fan).await["state"], "CANCELING");
    w.db.close().await;
}

#[tokio::test]
async fn a_subscription_moves_from_polar_without_being_paid_twice() {
    let Some(w) = World::new().await else { return };
    w.without_campaign().await;
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("910", end).await;
    // While Polar sells there is nowhere to move to.
    let r = w.gql_on(&w.switched, &fan, MOVING, json!({})).await;
    assert_eq!(r["data"]["mySubscription"]["canMove"], false, "{r}");
    let r = w.gql_on(&w.switched, &fan, MOVE, json!({})).await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "move_unavailable");
    assert_eq!(w.moving(&fan).await["canMove"], true);

    // The checkout is free until the paid time ends, and handed out again.
    let checkout = w.move_checkout(&fan).await;
    assert_eq!(w.move_checkout(&fan).await, checkout);
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["line_items[0][price]"], MONTHLY);
    assert_eq!(
        asked[0]["subscription_data[trial_end]"],
        end.timestamp().to_string()
    );
    assert_eq!(asked[0]["payment_method_collection"], "always");
    // Until it is finished nothing changes.
    assert_eq!(w.stripe.calls(END_POLAR).len(), 0);
    assert_eq!(w.error(&fan, START).await, "already_subscribed");

    // Finished: Polar's is ended, the paid time stays, and a replay does nothing more.
    for event in ["evt_m1", "evt_m1", "evt_m2"] {
        w.finish_move(&checkout, event, end).await;
        assert_eq!(w.stripe.calls(END_POLAR).len(), 1);
        assert_eq!(w.periods(fan.id).await, 1);
    }
    let mine = w.moving(&fan).await;
    assert_eq!(mine["state"], "ACTIVE", "{mine}");
    assert_eq!(mine["moved"], true);
    assert_eq!(mine["trial"], false);
    assert_eq!(mine["canMove"], false);
    assert_eq!(w.error(&fan, MOVE).await, "move_unavailable");
    // A switch now would end the free time.
    assert_eq!(w.error(&fan, CHANGE).await, "subscription_trial");

    // Polar's own last word about it changes nothing here.
    let gone = json!({ "id": "sub_p", "status": "canceled", "cancel_at_period_end": false });
    let done = w.polar_hook("evt_gone", "subscription.revoked", gone).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.moving(&fan).await["state"], "ACTIVE");
    // Should Polar renew it all the same, that gives nothing and it is ended again.
    w.polar_pays("order_p2", "subscription_cycle", end + Duration::days(30))
        .await;
    assert_eq!(w.periods(fan.id).await, 1);
    assert_eq!(w.stripe.calls(END_POLAR).len(), 2);

    // The first payment at Stripe adds the next month.
    let next = end + Duration::days(30);
    w.subscription("sub_s", next, json!({}));
    w.invoice("in_s2", "sub_s", "subscription_cycle", "pi_s2", 431, next);
    let done = w.hook("evt_m3", "invoice.paid", json!({ "id": "in_s2" }));
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 2);
    let mine = w.moving(&fan).await;
    assert_eq!(mine["moved"], false, "{mine}");
    assert_eq!(mine["state"], "ACTIVE");
    w.db.close().await;
}

#[tokio::test]
async fn a_move_is_refused_close_to_a_renewal() {
    let Some(w) = World::new().await else { return };
    w.without_campaign().await;
    let fan = w
        .polar_subscriber("911", Utc::now() + Duration::hours(71))
        .await;
    assert_eq!(w.moving(&fan).await["canMove"], false);
    assert_eq!(w.error(&fan, MOVE).await, "move_too_late");
    let nobody = w.user("912").await;
    assert_eq!(w.error(&nobody, MOVE).await, "no_subscription");
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), 0);
    w.db.close().await;
}

#[tokio::test]
async fn a_move_with_nothing_left_to_move_never_charges() {
    let Some(w) = World::new().await else { return };
    w.without_campaign().await;
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("913", end).await;
    let checkout = w.move_checkout(&fan).await;
    // Refunded at Polar while the checkout was open.
    let refund = json!({ "id": "order_p1", "status": "refunded", "subscription_id": "sub_p" });
    let done = w.polar_hook("evt_back", "order.refunded", refund).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 0);
    // It was finished just now, so it can't make room for an ordinary one.
    w.finished(&checkout);
    assert_eq!(w.error(&fan, START).await, "checkout_open");
    w.finish_move(&checkout, "evt_m1", end).await;
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_s").len(), 1);
    assert_eq!(w.moving(&fan).await["moved"], false);
    w.db.close().await;
}

#[tokio::test]
async fn refunding_what_was_moved_ends_the_new_one_too() {
    let Some(w) = World::new().await else { return };
    w.without_campaign().await;
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("914", end).await;
    let checkout = w.move_checkout(&fan).await;
    w.finish_move(&checkout, "evt_m1", end).await;
    let refund = json!({ "id": "order_p1", "status": "refunded", "subscription_id": "sub_p" });
    let done = w.polar_hook("evt_back", "order.refunded", refund).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 0);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_s").len(), 1);
    assert_eq!(w.moving(&fan).await["state"], "ENDED");
    w.db.close().await;
}

#[tokio::test]
async fn moving_with_the_campaign_adds_its_days() {
    let Some(w) = World::new().await else { return };
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("920", end).await;
    // Paid ten days ago, so the time given ends with Polar's period (and its day on top).
    sqlx::query(
        "UPDATE account_subscriptions SET billing_ends_at = $2, ends_at = $2 + interval '24 hours'
          WHERE account_id = $1",
    )
    .bind(fan.id)
    .bind(end)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let offer = w.offer(&fan).await;
    assert_eq!(offer["trigger"], "PROVIDER_MOVE", "{offer}");
    assert_eq!(offer["state"], "ELIGIBLE");
    assert_eq!(offer["trialDays"], 30);
    assert_eq!(offer["moves"], true);
    // Not while Polar sells: there is nowhere to move to.
    let r = w.gql_on(&w.switched, &fan, OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"], json!([]), "{r}");

    // The offer and the plain button hand out the same checkout, free for the days on top.
    let checkout = w.claim(&fan).await;
    assert_eq!(w.move_checkout(&fan).await, checkout);
    let asked = w.stripe.calls("POST /v1/checkout/sessions");
    assert_eq!(asked.len(), 1);
    let free_until = end + Duration::days(30);
    assert_eq!(
        asked[0]["subscription_data[trial_end]"],
        free_until.timestamp().to_string()
    );
    assert_eq!(w.offer(&fan).await["state"], "PENDING");
    assert_eq!(w.periods(fan.id).await, 1);

    // Finished: the days are there once, access lasts to the first charge, Polar's is ended.
    for event in ["evt_c1", "evt_c1", "evt_c2"] {
        w.finish_move(&checkout, event, free_until).await;
        assert_eq!(w.periods(fan.id).await, 2);
        assert_eq!(w.stripe.calls(END_POLAR).len(), 1);
    }
    let until = w.access_until(fan.id).await;
    // And a day longer, until that charge has come in.
    let covered = until - free_until;
    assert!((covered.num_hours() - 24).abs() <= 1, "{until}");
    let mine = w.moving(&fan).await;
    assert_eq!(mine["moved"], true, "{mine}");
    assert_eq!(mine["state"], "ACTIVE");
    assert_eq!(w.offer(&fan).await["state"], "CLAIMED");
    let id = w.offer(&fan).await["campaignId"].clone();
    let again = w.gql_on(&w.app, &fan, CLAIM, json!({ "id": id })).await;
    assert_eq!(again["errors"][0]["extensions"]["code"], "campaign_claimed");
    w.db.close().await;
}

#[tokio::test]
async fn refunding_what_was_moved_takes_the_campaigns_days_back() {
    let Some(w) = World::new().await else { return };
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("921", end).await;
    let checkout = w.claim(&fan).await;
    w.finish_move(&checkout, "evt_c1", end + Duration::days(30))
        .await;
    assert_eq!(w.periods(fan.id).await, 2);
    let refund = json!({ "id": "order_p1", "status": "refunded", "subscription_id": "sub_p" });
    let done = w.polar_hook("evt_back", "order.refunded", refund).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 0);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_s").len(), 1);
    w.db.close().await;
}

/// Once per login, as every campaign: a login that was on an account that had the days doesn't open
/// them on another one.
#[tokio::test]
async fn the_move_offer_counts_a_login_once() {
    let Some(w) = World::new().await else { return };
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("960", end).await;
    let kick = Profile {
        platform: Platform::Kick,
        platform_user_id: "9600",
        login: "fan960",
        display_name: "fan960",
        avatar: None,
    };
    let mut conn = w.db.conn().await;
    accounts::link(&mut conn, fan.id, kick).await.unwrap();
    drop(conn);
    let checkout = w.claim(&fan).await;
    w.finish_move(&checkout, "evt_o1", end + Duration::days(30))
        .await;
    assert_eq!(w.offer(&fan).await["state"], "CLAIMED");

    let mut conn = w.db.conn().await;
    accounts::unlink(&mut conn, fan.id, Platform::Kick)
        .await
        .unwrap();
    let second = accounts::sign_in(&mut conn, kick).await.unwrap().account.id;
    drop(conn);
    let second = w.signed_in(second).await;
    let other = w.user("961").await;
    // Both paid for a gift at Polar and have time running.
    for (n, user) in [&second, &other].into_iter().enumerate() {
        let gifted = "INSERT INTO subscription_gifts
                 (id, buyer_id, kind, months, days, anonymous, product_id, checkout_id, status,
                  polar_order_id, amount_cents, currency, paid_at, provider)
             VALUES ($1, $2, 'month', 1, 30, false, 'polar-gift', $3, 'paid',
                  $4, 399, 'USD', now(), 'polar')";
        sqlx::query(gifted)
            .bind(ids::new_id())
            .bind(user.id)
            .bind(format!("polar_g{n}"))
            .bind(format!("order_g{n}"))
            .execute(&w.db.pool)
            .await
            .unwrap();
        w.give_days(user.id, 10).await;
    }
    let offer = w.offer(&other).await;
    assert_eq!(offer["state"], "ELIGIBLE", "{offer}");
    assert!(w.offer(&second).await.is_null());
    let claim = json!({ "id": offer["campaignId"] });
    let r = w.gql_on(&w.app, &second, CLAIM, claim).await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "campaign_not_eligible",
        "{r}"
    );
    w.db.close().await;
}

/// Its days are free, so turning it on or changing it takes the permission to give them.
#[tokio::test]
async fn the_move_campaign_needs_the_permission_to_give_days() {
    let Some(w) = World::new().await else { return };
    let editor = w.staff("962", &["campaigns.edit"]).await;
    let giver = w
        .staff("963", &["campaigns.edit", "subscriptions.grant"])
        .await;
    let id: Uuid = sqlx::query_scalar("SELECT id FROM campaigns WHERE trigger = 'provider_move'")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    let change = async |by: &User, days: i32, on: bool| {
        let input = json!({ "name": "Move", "title": "30 days on us", "trigger": "PROVIDER_MOVE",
            "trialDays": days, "enabled": on });
        let update = "mutation($id: String!, $input: CampaignInput!) {
            updateCampaign(id: $id, input: $input) { id } }";
        let vars = json!({ "id": ids::to_text(id), "input": input });
        let r = w.gql_on(&w.app, by, update, vars).await;
        let error = &r["errors"][0];
        let code = error["extensions"]["code"].as_str().unwrap_or("ok");
        format!("{code} {}", error["message"].as_str().unwrap_or(""))
    };
    let refused = "forbidden Requires subscriptions.grant.";
    assert_eq!(change(&editor, 300, true).await, refused);
    assert_eq!(change(&editor, 30, false).await, "ok ");
    assert_eq!(change(&editor, 30, true).await, refused);
    assert_eq!(change(&giver, 300, true).await, "ok ");
    let create = json!({ "input": { "name": "Move 2", "title": "More", "trigger": "PROVIDER_MOVE",
        "trialDays": 30, "enabled": true } });
    let made = "mutation($input: CampaignInput!) { createCampaign(input: $input) { id } }";
    let r = w.gql_on(&w.app, &editor, made, create).await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn the_move_offer_is_only_for_subscribers_who_were_at_polar() {
    let Some(w) = World::new().await else { return };
    // Given time and never at Polar: no offer, and no way to claim it.
    let given = w.user("930").await;
    w.give_days(given.id, 10).await;
    assert!(w.offer(&given).await.is_null());
    let id: Uuid = sqlx::query_scalar("SELECT id FROM campaigns WHERE trigger = 'provider_move'")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    let r = w
        .gql_on(&w.app, &given, CLAIM, json!({ "id": ids::to_text(id) }))
        .await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "campaign_not_eligible",
        "{r}"
    );

    // A Polar checkout that was opened and never finished doesn't count.
    let mut conn = w.db.conn().await;
    let open = NewCheckout {
        provider: "polar",
        checkout_id: "polar_open",
        currency: Some("USD"),
        url: None,
        expires_at: None,
        plan: Plan::Monthly,
        product_id: POLAR_MONTHLY,
        trial_code_id: None,
        campaign_id: None,
        auto_renew: None,
        trial_head_days: None,
        moves_from: None,
    };
    polar_subscriptions::insert_pending(&mut conn, given.id, open)
        .await
        .unwrap();
    drop(conn);
    assert!(w.offer(&given).await.is_null());

    // Too close to the renewal: nothing to take now, so nothing is offered.
    let late = w
        .polar_subscriber("931", Utc::now() + Duration::hours(71))
        .await;
    assert!(w.offer(&late).await.is_null());

    // Was at Polar, but nothing runs any more.
    sqlx::query("UPDATE account_subscriptions SET revoked_at = now() WHERE account_id = $1")
        .bind(late.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert!(w.offer(&late).await.is_null());
    w.db.close().await;
}

#[tokio::test]
async fn a_shop_purchase_at_polar_and_running_time_open_the_move_offer() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("940").await;
    let gifter = w.user("941").await;
    let item = ids::from_text(&w.item(&owner, "Gold").await).unwrap();
    let ordered = "INSERT INTO shop_orders
             (id, account_id, recipient_id, item_id, item_name, status, amount_cents, currency,
              provider, provider_transaction_id, paid_at)
         VALUES ($1, $2, $2, $3, 'Gold', 'paid', 499, 'USD', 'polar', 'polar_s', now())";
    sqlx::query(ordered)
        .bind(ids::new_id())
        .bind(buyer.id)
        .bind(item)
        .execute(&w.db.pool)
        .await
        .unwrap();
    // A gift paid at Polar counts for who paid it.
    let gifted = "INSERT INTO subscription_gifts
             (id, buyer_id, kind, months, days, anonymous, product_id, checkout_id, status,
              polar_order_id, amount_cents, currency, paid_at, provider)
         VALUES ($1, $2, 'month', 1, 30, false, 'polar-gift', 'polar_g', 'paid',
              'order_g', 399, 'USD', now(), 'polar')";
    sqlx::query(gifted)
        .bind(ids::new_id())
        .bind(gifter.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    // Paid at Polar once, but not a subscriber now.
    assert!(w.offer(&buyer).await.is_null());
    assert!(w.offer(&gifter).await.is_null());

    w.give_days(gifter.id, 10).await;
    assert_eq!(w.offer(&gifter).await["state"], "ELIGIBLE");
    w.give_days(buyer.id, 10).await;
    let offer = w.offer(&buyer).await;
    assert_eq!(offer["state"], "ELIGIBLE", "{offer}");
    assert_eq!(offer["moves"], false);
    assert!(offer["trialStartsAt"].is_string());
    // There is no renewal to move: a new subscription, free for the running time and 30 days.
    let checkout = w.claim(&buyer).await;
    let asked = w.stripe.calls("POST /v1/checkout/sessions").pop().unwrap();
    assert_eq!(asked["subscription_data[trial_period_days]"], "40");

    let end = Utc::now() + Duration::days(40);
    let trial = json!({ "status": "trialing", "trial_start": Utc::now().timestamp(),
        "trial_end": end.timestamp() });
    w.subscription("sub_n", end, trial);
    w.invoice("in_n", "sub_n", "subscription_create", "", 0, end);
    w.stripe.put(
        &format!("/v1/checkout/sessions/{checkout}"),
        json!({ "id": checkout, "mode": "subscription", "payment_status": "no_payment_required",
            "subscription": "sub_n", "invoice": "in_n", "metadata": {} }),
    );
    let done = w.hook(
        "evt_n1",
        "checkout.session.completed",
        json!({ "id": checkout }),
    );
    assert_eq!(done.await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await, 2);
    assert_eq!(w.offer(&buyer).await["state"], "CLAIMED");
    assert_eq!(w.moving(&buyer).await["state"], "ACTIVE");
    w.db.close().await;
}

/// Staff who may refund can't give themselves money back, whatever they bought; others can.
#[tokio::test]
async fn staff_dont_refund_what_they_bought() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let may = ["shop.refund", "subscriptions.refund"];
    let buyer = w.staff("981", &may).await;
    let other = w.staff("982", &may).await;
    let (order, lines, _) = w.paid_cart(&owner, "981").await;
    let to = json!({ "to": ids::to_text(other.id) });
    let gift = w.ok(&buyer, GIFT, to).await["startGiftCheckout"].clone();
    let checkout = gift["transactionId"].as_str().unwrap();
    w.paid(checkout, "pi_gift", Some(GIFT_MONTH), "usd", 431);
    let event = json!({ "id": checkout });
    let done = w.hook("evt_g", "checkout.session.completed", event).await;
    assert_eq!(done, StatusCode::OK);
    w.subscriber("981").await;

    let line = json!({ "order": order, "line": lines[0]["id"] });
    let refunds = [
        (REFUND_LINE, line),
        (REFUND_ORDER, json!({ "id": order })),
        (REFUND_PAYMENT, json!({ "id": "pi_1" })),
        (REFUND_GIFT, json!({ "id": gift["giftId"] })),
    ];
    for (query, which) in &refunds {
        let r = w.gql_on(&w.app, &buyer, query, which.clone()).await;
        assert_eq!(r["errors"][0]["extensions"]["code"], "own_account", "{r}");
    }
    assert!(w.stripe.calls("POST /v1/refunds").is_empty());
    // The one who got the gift didn't pay for it, so they may.
    for (query, which) in refunds.into_iter().skip(1) {
        w.ok(&other, query, which).await;
    }
    assert_eq!(w.stripe.calls("POST /v1/refunds").len(), 3);
    w.db.close().await;
}

const STACK: &str = "mutation($code: String!) { redeemCode(code: $code) { subscriptionDays
    checkout { transactionId renews plan freeUntil replaces } } }";

impl World {
    /// Redeems a new code of `days`; its checkout, and how many days Stripe was asked to keep free.
    async fn stack(&self, owner: &User, fan: &User, days: i32) -> (Value, i64) {
        let key = self.trial_code(owner, days).await;
        let r = self.ok(fan, STACK, json!({ "code": key })).await;
        let asked = self.stripe.calls("POST /v1/checkout/sessions");
        let free = asked.last().unwrap()["subscription_data[trial_period_days]"]
            .parse()
            .unwrap();
        (r["redeemCode"]["checkout"].clone(), free)
    }

    /// Whole days until the time the account has runs out, rounded up.
    async fn days_left(&self, account: Uuid) -> i64 {
        let mut conn = self.db.conn().await;
        let start = cyex_tv_db::subscriptions::next_start(&mut conn, account)
            .await
            .unwrap();
        ((start - Utc::now()).num_seconds() + 86_399) / 86_400
    }

    async fn stored(&self, sub: &str) -> String {
        sqlx::query_scalar(
            "SELECT status FROM polar_subscriptions WHERE polar_subscription_id = $1",
        )
        .bind(sub)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }
}

/// Codes stack on a running subscription, each through its own 0$ checkout (ADR 0112): the new
/// subscription is free for the time still there and the code's days, and takes the old one over.
#[tokio::test]
async fn codes_stack_on_a_running_subscription() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w
        .polar_subscriber("991", Utc::now() + Duration::days(20))
        .await;
    let left = w.days_left(fan.id).await;
    let (checkout, free) = w.stack(&owner, &fan, 14).await;
    assert_eq!(free, left + 14);
    assert_eq!(checkout["replaces"], true, "{checkout}");
    assert_eq!(checkout["plan"], "MONTHLY");
    assert_eq!(checkout["renews"], true);
    assert!(checkout["freeUntil"].is_string());
    // Nothing is given and nothing changes before the checkout is finished.
    assert_eq!(w.periods(fan.id).await, 1);
    assert_eq!(w.stored("sub_p").await, "active");

    let end = Utc::now() + Duration::days(free);
    let id = checkout["transactionId"].as_str().unwrap();
    w.finish_free(id, "sub_one", "evt_one", end).await;
    assert_eq!(w.periods(fan.id).await, 2);
    assert_eq!(w.stored("sub_p").await, "moved");
    assert_eq!(w.stored("sub_one").await, "trialing");
    assert!(w.access_until(fan.id).await >= end - Duration::minutes(1));
    let mine = w.moving(&fan).await;
    assert_eq!(
        (&mine["trial"], &mine["moved"]),
        (&json!(true), &json!(false))
    );

    // The next one, during that trial: the checkout again, and the days add up.
    let left = w.days_left(fan.id).await;
    let (checkout, more) = w.stack(&owner, &fan, 30).await;
    assert_eq!(more, left + 30);
    assert!(more >= free + 30);
    let id = checkout["transactionId"].as_str().unwrap();
    let end = Utc::now() + Duration::days(more);
    w.finish_free(id, "sub_two", "evt_two", end).await;
    assert_eq!(w.periods(fan.id).await, 3);
    assert_eq!(w.stored("sub_one").await, "moved");
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_one").len(), 1);
    // The same event again changes nothing.
    w.finish_free(id, "sub_two", "evt_two_again", end).await;
    assert_eq!(w.periods(fan.id).await, 3);

    // What was paid at first is refunded: the one its time went into ends as well.
    let refund = json!({ "id": "order_p1", "status": "refunded", "subscription_id": "sub_p" });
    let done = w.polar_hook("evt_back", "order.refunded", refund).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_two").len(), 1);
    w.db.close().await;
}

/// Time without payment details (a gift, a code that skips the checkout): the checkout is still
/// needed, and the first payment comes after that time and the code's days.
#[tokio::test]
async fn a_code_after_given_time_is_charged_after_both() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("992").await;
    w.give_days(fan.id, 10).await;
    let (checkout, free) = w.stack(&owner, &fan, 14).await;
    assert_eq!(free, 24);
    assert_eq!(checkout["replaces"], false, "{checkout}");
    assert!(checkout["freeUntil"].is_string());
    assert_eq!(w.periods(fan.id).await, 1);
    let end = Utc::now() + Duration::days(24);
    let id = checkout["transactionId"].as_str().unwrap();
    w.finish_free(id, "sub_one", "evt_one", end).await;
    assert_eq!(w.periods(fan.id).await, 2);
    let access = w.access_until(fan.id).await;
    assert!(access >= end - Duration::minutes(1));
    assert!(
        access <= end + Duration::hours(25),
        "only the code's own days"
    );
    w.db.close().await;
}

/// Moved with the campaign, then a code on top: refunding what was paid takes the campaign's days
/// back as well, and leaves the code's own.
#[tokio::test]
async fn a_refund_takes_the_campaigns_days_back_when_a_code_came_on_top() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("995", end).await;
    let checkout = w.claim(&fan).await;
    w.finish_move(&checkout, "evt_c1", end + Duration::days(30))
        .await;
    assert_eq!(w.periods(fan.id).await, 2);
    let (checkout, free) = w.stack(&owner, &fan, 14).await;
    let id = checkout["transactionId"].as_str().unwrap();
    let end = Utc::now() + Duration::days(free);
    w.finish_free(id, "sub_two", "evt_two", end).await;
    assert_eq!(w.periods(fan.id).await, 3);

    let refund = json!({ "id": "order_p1", "status": "refunded", "subscription_id": "sub_p" });
    let done = w.polar_hook("evt_back", "order.refunded", refund).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_two").len(), 1);
    assert_eq!(w.periods(fan.id).await, 1, "only the code's own days");
    w.db.close().await;
}

/// The old subscription ended while the checkout was open: the trial starts all the same.
#[tokio::test]
async fn a_code_whose_old_subscription_ended_meanwhile_still_counts() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w
        .polar_subscriber("993", Utc::now() + Duration::days(20))
        .await;
    let (checkout, free) = w.stack(&owner, &fan, 14).await;
    w.sql(
        "UPDATE polar_subscriptions SET status = 'canceled' WHERE polar_subscription_id = 'sub_p'",
    )
    .await;
    let id = checkout["transactionId"].as_str().unwrap();
    let end = Utc::now() + Duration::days(free);
    w.finish_free(id, "sub_one", "evt_one", end).await;
    assert_eq!(w.stored("sub_one").await, "trialing");
    assert_eq!(w.stored("sub_p").await, "canceled");
    assert_eq!(w.periods(fan.id).await, 2);
    w.db.close().await;
}

#[tokio::test]
async fn a_code_waits_for_a_failed_payment_and_a_renewal_about_to_come() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w
        .polar_subscriber("994", Utc::now() + Duration::days(20))
        .await;
    let key = w.trial_code(&owner, 14).await;
    let long = w.trial_code(&owner, 730).await;
    for (change, code, error) in [
        ("status = 'past_due'", &key, "subscription_past_due"),
        ("status = 'incomplete'", &key, "subscription_past_due"),
        (
            "status = 'active', current_period_end = now() + interval '1 hour'",
            &key,
            "renews_soon",
        ),
        (
            "current_period_end = now() + interval '20 days'",
            &long,
            "trial_too_long",
        ),
    ] {
        w.sql(&format!("UPDATE polar_subscriptions SET {change}"))
            .await;
        let got = w.error_with(&fan, STACK, json!({ "code": code })).await;
        assert_eq!(got, error);
    }
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), 0);
    assert_eq!(w.periods(fan.id).await, 1);
    // One set to end isn't charged, so it needn't wait; a planned switch is kept.
    w.sql(
        "UPDATE polar_subscriptions SET cancel_at_period_end = true, pending_plan = 'yearly',
                current_period_end = now() + interval '1 hour'",
    )
    .await;
    let r = w.ok(&fan, STACK, json!({ "code": key })).await;
    assert_eq!(r["redeemCode"]["checkout"]["plan"], "YEARLY", "{r}");
    w.db.close().await;
}

/// Refunding what was paid while a code's checkout is open, then finishing it: the refunded time
/// isn't kept through the code, only its own days are given.
#[tokio::test]
async fn a_refund_during_the_checkout_leaves_only_the_codes_days() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w
        .polar_subscriber("996", Utc::now() + Duration::days(20))
        .await;
    let (checkout, free) = w.stack(&owner, &fan, 14).await;
    let refund = json!({ "id": "order_p1", "status": "refunded", "subscription_id": "sub_p" });
    let done = w.polar_hook("evt_back", "order.refunded", refund).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 0);

    let id = checkout["transactionId"].as_str().unwrap();
    let end = Utc::now() + Duration::days(free);
    w.finish_free(id, "sub_one", "evt_one", end).await;
    assert_eq!(w.periods(fan.id).await, 1);
    let most = Utc::now() + Duration::days(14) + Duration::hours(25);
    assert!(w.access_until(fan.id).await <= most);
    w.db.close().await;
}

/// Two codes' checkouts kept open and both finished: one counts, the other is ended and adds nothing.
#[tokio::test]
async fn two_checkouts_finished_count_once() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w
        .polar_subscriber("997", Utc::now() + Duration::days(20))
        .await;
    let (old, old_free) = w.stack(&owner, &fan, 14).await;
    let (new, new_free) = w.stack(&owner, &fan, 30).await;
    let (old, new) = (
        old["transactionId"].as_str().unwrap(),
        new["transactionId"].as_str().unwrap(),
    );
    assert_ne!(old, new);
    let end = Utc::now() + Duration::days(new_free);
    w.finish_free(new, "sub_new", "evt_new", end).await;
    assert_eq!(w.periods(fan.id).await, 2);
    let until = w.access_until(fan.id).await;

    let end = Utc::now() + Duration::days(old_free);
    w.finish_free(old, "sub_old", "evt_old", end).await;
    assert_eq!(w.periods(fan.id).await, 2);
    assert_eq!(w.access_until(fan.id).await, until);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_old").len(), 1);
    assert_eq!(w.stripe.calls("DELETE /v1/subscriptions/sub_new").len(), 0);
    w.db.close().await;
}

/// One code sent twice at once, and again once it counted: one checkout, and its days once.
#[tokio::test]
async fn one_code_cant_be_stacked_on_itself() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w
        .polar_subscriber("998", Utc::now() + Duration::days(20))
        .await;
    let key = w.trial_code(&owner, 14).await;
    let of_code = json!({ "code": key });
    let (a, b) = tokio::join!(
        w.gql_on(&w.app, &fan, STACK, of_code.clone()),
        w.gql_on(&w.app, &fan, STACK, of_code.clone()),
    );
    // Whatever each of the two was told, there is one checkout to go on with.
    let r = w.ok(&fan, STACK, of_code.clone()).await;
    let checkout = r["redeemCode"]["checkout"]["transactionId"].clone();
    for told in [&a, &b] {
        let id = &told["data"]["redeemCode"]["checkout"]["transactionId"];
        assert!(id.is_null() || *id == checkout, "{told}");
    }
    let end = Utc::now() + Duration::days(34);
    w.finish_free(checkout.as_str().unwrap(), "sub_one", "evt_one", end)
        .await;
    assert_eq!(w.periods(fan.id).await, 2);
    let asked = w.stripe.calls("POST /v1/checkout/sessions").len();
    let again = w.gql_on(&w.app, &fan, STACK, of_code).await;
    assert!(
        again["errors"][0]["extensions"]["code"].is_string(),
        "{again}"
    );
    assert_eq!(w.stripe.calls("POST /v1/checkout/sessions").len(), asked);
    assert_eq!(w.periods(fan.id).await, 2);
    w.db.close().await;
}

// Shop items with days of subscription, and the next charge that waits for free days (ADR 0117).

const GIFT_ITEM: &str = "mutation($id: String!, $login: String!) {
    startCheckout(itemId: $id, recipient: { platform: TWITCH, login: $login }) {
        transactionId order { id } } }";
const CART_LINES: &str = "mutation($lines: [CartLineInput!]!) { startCartCheckout(lines: $lines) {
    transactionId order { id lines { id recipient { id } } } } }";
const CHARGE: &str = "{ mySubscription {
    state plan nextPlan paidUntil renewsAt chargeMovedFrom chargeMovingTo trial moved } }";

fn instant(value: &Value) -> DateTime<Utc> {
    let raw = value.as_str().unwrap_or_else(|| panic!("{value}"));
    DateTime::parse_from_rfc3339(raw)
        .unwrap()
        .with_timezone(&Utc)
}

fn close(a: DateTime<Utc>, b: DateTime<Utc>) -> bool {
    (a - b).abs() < Duration::minutes(5)
}

impl World {
    /// An item with a badge of its own and `days` of subscription.
    async fn days_item(&self, owner: &User, name: &str, days: i32) -> String {
        let item = self.item(owner, name).await;
        self.set_days(&item, days).await;
        item
    }

    async fn set_days(&self, item: &str, days: i32) {
        sqlx::query("UPDATE shop_items SET subscription_days = $2 WHERE id = $1")
            .bind(ids::from_text(item).unwrap())
            .bind(days)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    /// Starts buying an item; its checkout and its order.
    async fn start(&self, buyer: &User, item: &str) -> (String, String) {
        let r = self.ok(buyer, CHECKOUT, json!({ "id": item })).await["startCheckout"].clone();
        (
            r["transactionId"].as_str().unwrap().to_owned(),
            r["order"]["id"].as_str().unwrap().to_owned(),
        )
    }

    /// Puts the payment of `checkout` at Stripe; `total` in the order's currency.
    async fn pays(&self, checkout: &str, total: i64) {
        let currency: String = sqlx::query_scalar(
            "SELECT lower(coalesce(provider_currency, currency)) FROM shop_orders
              WHERE provider_transaction_id = $1",
        )
        .bind(checkout)
        .fetch_one(&self.db.pool)
        .await
        .unwrap();
        self.paid(checkout, &format!("pi_{checkout}"), None, &currency, total);
    }

    async fn told(&self, event: &str, checkout: &str) {
        let object = json!({ "id": checkout });
        let done = self.hook(event, "checkout.session.completed", object).await;
        assert_eq!(done, StatusCode::OK);
    }

    /// Buys and pays an item; its checkout and its order.
    async fn buys(&self, buyer: &User, item: &str) -> (String, String) {
        let (checkout, order) = self.start(buyer, item).await;
        self.pays(&checkout, 499).await;
        self.told(&format!("evt_{checkout}"), &checkout).await;
        (checkout, order)
    }

    async fn sync_jobs(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'subscription.charge_sync'")
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// What the worker does with those jobs, with a provider that takes the date; the new one.
    async fn synced(&self, account: Uuid) -> DateTime<Utc> {
        use cyex_tv_db::charge_dates::{self, Charge, Work};
        let mut conn = self.db.conn().await;
        let work = charge_dates::begin(&mut conn, account).await.unwrap();
        let Work::Ready {
            row,
            free_until,
            lease,
        } = work
        else {
            panic!("{work:?}");
        };
        let made = Charge {
            due: row.current_period_end.unwrap(),
            moved: row.charge_moved(),
            free_until,
            now: Utc::now(),
        }
        .next()
        .expect("another date");
        charge_dates::finish(&mut conn, row.id, made, Some(Utc::now()))
            .await
            .unwrap();
        charge_dates::let_go(&mut conn, row.id, lease)
            .await
            .unwrap();
        sqlx::query("DELETE FROM jobs WHERE kind = 'subscription.charge_sync'")
            .execute(&mut *conn)
            .await
            .unwrap();
        made.to
    }

    async fn charge(&self, fan: &User) -> Value {
        self.ok(fan, CHARGE, json!({})).await["mySubscription"].clone()
    }
}

/// Days bought by a paying subscriber: given once however often the payment is told, put before the
/// next charge, and not taken for a first trial or a paid period when Stripe tells of the change.
#[tokio::test]
async fn bought_days_put_the_next_charge_off_and_are_given_once() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (fan, _) = w.subscriber("1101").await;
    let first = instant(&w.charge(&fan).await["renewsAt"]);
    let item = w.days_item(&owner, "Bundle", 30).await;
    let (checkout, _) = w.start(&fan, &item).await;
    assert_eq!(w.periods(fan.id).await, 1, "nothing before the payment");
    w.pays(&checkout, 539).await;
    for event in ["evt_a", "evt_a", "evt_b"] {
        w.told(event, &checkout).await;
        assert_eq!(w.periods(fan.id).await, 2);
    }
    assert_eq!(w.badges(fan.id).await, 1);
    assert_eq!(w.sync_jobs().await, 1);

    // Until Stripe has the new date, the one that holds is shown, and that it will move.
    let mine = w.charge(&fan).await;
    assert!(close(instant(&mine["renewsAt"]), first), "{mine}");
    let to = first + Duration::days(30);
    assert!(close(instant(&mine["chargeMovingTo"]), to), "{mine}");
    assert!(mine["chargeMovedFrom"].is_null());
    assert!(close(w.synced(fan.id).await, to));

    // Stripe says it is trialing now, and that an invoice of nothing was paid.
    let trial = json!({ "status": "trialing", "trial_start": Utc::now().timestamp(),
        "trial_end": to.timestamp() });
    w.subscription("sub_1", to, trial);
    w.invoice("in_0", "sub_1", "subscription_update", "pi_0", 0, to);
    let sub = json!({ "id": "sub_1" });
    for event in ["evt_u1", "evt_u1", "evt_u2"] {
        let done = w.hook(event, "customer.subscription.updated", sub.clone());
        assert_eq!(done.await, StatusCode::OK);
    }
    let nothing = w.hook("evt_0", "invoice.paid", json!({ "id": "in_0" }));
    assert_eq!(nothing.await, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 2, "no days for a free stretch");
    let mine = w.charge(&fan).await;
    assert_eq!(mine["state"], "ACTIVE", "{mine}");
    assert!(close(instant(&mine["renewsAt"]), to), "{mine}");
    assert!(close(instant(&mine["chargeMovedFrom"]), first), "{mine}");
    assert!(mine["chargeMovingTo"].is_null(), "{mine}");
    // Someone who has paid isn't on a first trial.
    assert_eq!(
        (&mine["trial"], &mine["moved"]),
        (&json!(false), &json!(false))
    );
    // And can switch the plan: the free time stays in the plan's schedule.
    let r = w.ok(&fan, CHANGE, json!({})).await["changeSubscriptionPlan"].clone();
    assert_eq!(r["nextPlan"], "YEARLY");
    let calls = w.stripe.calls.lock().unwrap().clone();
    let switch = calls
        .iter()
        .find(|(_, p)| p.contains_key("phases[1][items][0][price]"));
    assert!(switch.unwrap().1.contains_key("phases[0][trial_end]"));
    w.ok(&fan, KEEP, json!({})).await;

    // The charge comes when the days are over, and is a month like any other.
    let end = to + Duration::days(30);
    w.subscription("sub_1", end, json!({}));
    w.invoice("in_2", "sub_1", "subscription_cycle", "pi_2", 431, end);
    for event in ["evt_r1", "evt_r1", "evt_r2"] {
        let done = w.hook(event, "invoice.paid", json!({ "id": "in_2" }));
        assert_eq!(done.await, StatusCode::OK);
    }
    assert_eq!(w.periods(fan.id).await, 3);
    let mine = w.charge(&fan).await;
    assert!(close(instant(&mine["renewsAt"]), end), "{mine}");
    assert!(mine["chargeMovedFrom"].is_null(), "{mine}");
    w.db.close().await;
}

/// Two orders with days: a refund takes back its own days only, once, and the charge comes back by
/// them; a payment told again after its refund gives nothing.
#[tokio::test]
async fn a_refunded_order_takes_back_its_days_only() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (fan, _) = w.subscriber("1102").await;
    let first = instant(&w.charge(&fan).await["renewsAt"]);
    let month = w.days_item(&owner, "Month", 30).await;
    let week = w.days_item(&owner, "Week", 7).await;
    let (checkout, order) = w.buys(&fan, &month).await;
    w.buys(&fan, &week).await;
    assert!(close(w.synced(fan.id).await, first + Duration::days(37)));

    w.ok(&owner, REFUND_ORDER, json!({ "id": order })).await;
    // Stripe tells of the refund we made, and of the payment again.
    let payment = format!("pi_{checkout}");
    w.given_back("evt_back", "ch_month", &payment).await;
    w.given_back("evt_back_2", "ch_month", &payment).await;
    w.told("evt_late", &checkout).await;
    assert_eq!(w.periods(fan.id).await, 2, "the paid month and the week");
    assert_eq!(w.badges(fan.id).await, 1);
    assert!(close(w.synced(fan.id).await, first + Duration::days(7)));
    let mine = w.charge(&fan).await;
    assert!(close(instant(&mine["renewsAt"]), first + Duration::days(7)));
    assert!(close(instant(&mine["chargeMovedFrom"]), first), "{mine}");
    w.db.close().await;
}

/// Two purchases paid at the same moment both count, one after the other.
#[tokio::test]
async fn two_purchases_at_once_both_give_their_days() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("1103").await;
    let mut checkouts = Vec::new();
    for (name, days) in [("Ten", 10), ("Twenty", 20)] {
        let item = w.days_item(&owner, name, days).await;
        let (checkout, _) = w.start(&fan, &item).await;
        w.pays(&checkout, 499).await;
        checkouts.push(checkout);
    }
    // Each told twice, all four at the same time.
    tokio::join!(
        w.told("evt_1", &checkouts[0]),
        w.told("evt_2", &checkouts[1]),
        w.told("evt_3", &checkouts[0]),
        w.told("evt_4", &checkouts[1]),
    );
    assert_eq!(w.periods(fan.id).await, 2);
    assert_eq!(w.days_left(fan.id).await, 30);
    // Nobody is charged, so nothing is moved: it runs out.
    assert_eq!(w.sync_jobs().await, 0);
    let mine = w.charge(&fan).await;
    assert!(mine["renewsAt"].is_null(), "{mine}");
    let until = Utc::now() + Duration::days(30);
    assert!(close(instant(&mine["paidUntil"]), until), "{mine}");
    w.db.close().await;
}

/// The order gives what was sold, whatever staff made of the item meanwhile; a checkout asked for
/// after the change is another sale.
#[tokio::test]
async fn days_are_given_as_they_were_sold() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let fan = w.user("1104").await;
    let item = w.days_item(&owner, "Sold", 30).await;
    let (checkout, _) = w.start(&fan, &item).await;
    let slow = w.user("1120").await;
    let (old, _) = w.start(&slow, &item).await;
    w.set_days(&item, 90).await;
    w.pays(&checkout, 499).await;
    w.told("evt_1", &checkout).await;
    assert_eq!(w.days_left(fan.id).await, 30);
    let (new, _) = w.start(&slow, &item).await;
    assert_ne!(old, new, "not the checkout of the old offer");
    w.pays(&new, 499).await;
    w.told("evt_new", &new).await;
    assert_eq!(w.days_left(slow.id).await, 90);

    // Its cosmetics deleted meanwhile: the days that were paid for still come.
    let item = w.days_item(&owner, "Gone", 5).await;
    let late = w.user("1105").await;
    let (checkout, _) = w.start(&late, &item).await;
    w.sql("DELETE FROM badges").await;
    w.pays(&checkout, 499).await;
    w.told("evt_2", &checkout).await;
    assert_eq!(w.badges(late.id).await, 0);
    assert_eq!(w.days_left(late.id).await, 5);
    w.db.close().await;
}

/// Gifts go to live accounts that may get them, and days can't pile up past ten years.
#[tokio::test]
async fn days_as_a_gift_and_the_ten_year_limit() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1106").await;
    let friend = w.user("1107").await;
    let gone = w.user("1108").await;
    let blocked = w.user("1109").await;
    let item = w.days_item(&owner, "Gift", 30).await;
    let to = |n: &str| json!({ "id": item, "login": format!("user{n}") });

    w.sql(
        "UPDATE accounts SET blocked_at = now() WHERE id IN
           (SELECT account_id FROM identities WHERE platform_user_id = '1109')",
    )
    .await;
    let refused = w.error_with(&buyer, GIFT_ITEM, to("1109")).await;
    assert_eq!(refused, "recipient_not_found");
    assert_eq!(w.periods(blocked.id).await, 0);

    let r = w.ok(&buyer, GIFT_ITEM, to("1107")).await["startCheckout"].clone();
    let checkout = r["transactionId"].as_str().unwrap();
    w.pays(checkout, 499).await;
    w.told("evt_1", checkout).await;
    assert_eq!(w.days_left(friend.id).await, 30);
    assert_eq!(w.periods(buyer.id).await, 0, "the buyer gets none");

    // Deleted between the checkout and the payment.
    let r = w.ok(&buyer, GIFT_ITEM, to("1108")).await["startCheckout"].clone();
    let checkout = r["transactionId"].as_str().unwrap();
    sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
        .bind(gone.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.pays(checkout, 499).await;
    w.told("evt_2", checkout).await;
    assert_eq!(w.periods(gone.id).await, 0);

    // Ten years: with what they have, and with what the buyer has open for them.
    let long = w.days_item(&owner, "Long", 3640).await;
    let more = w.days_item(&owner, "More", 60).await;
    let err = w.error_with(&friend, CHECKOUT, json!({ "id": long })).await;
    assert_eq!(err, "subscription_limit_reached");
    w.start(&buyer, &long).await;
    let err = w.error_with(&buyer, CHECKOUT, json!({ "id": more })).await;
    assert_eq!(err, "subscription_limit_reached");
    let lines = json!({ "lines": [{ "itemId": more }] });
    let err = w.error_with(&buyer, CART_LINES, lines).await;
    assert_eq!(err, "subscription_limit_reached");
    w.db.close().await;
}

/// Each line of a cart gives its own recipient its own days, and its refund takes back only those.
#[tokio::test]
async fn a_cart_line_with_days_is_refunded_alone() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1110").await;
    let friend = w.user("1111").await;
    let month = w.days_item(&owner, "Month", 30).await;
    let week = w.days_item(&owner, "Week", 7).await;
    let lines = json!({ "lines": [
        { "itemId": month }, { "itemId": week },
        { "itemId": month, "recipientId": ids::to_text(friend.id) },
    ] });
    let cart = w.ok(&buyer, CART_LINES, lines).await["startCartCheckout"].clone();
    let checkout = cart["transactionId"].as_str().unwrap();
    w.pays(checkout, 1497).await;
    for event in ["evt_1", "evt_1", "evt_2"] {
        w.told(event, checkout).await;
    }
    assert_eq!(w.days_left(buyer.id).await, 37);
    assert_eq!(w.days_left(friend.id).await, 30);

    let all = cart["order"]["lines"].as_array().unwrap();
    for _ in 0..2 {
        // The second time it is refunded already.
        w.refund_line(&owner, &cart["order"]["id"], &all[0]).await;
        assert_eq!(w.days_left(buyer.id).await, 7);
        assert_eq!(w.days_left(friend.id).await, 30);
    }
    // The rest of the order: everyone's days.
    let order = json!({ "id": cart["order"]["id"] });
    w.ok(&owner, REFUND_ORDER, order).await;
    assert_eq!(w.periods(buyer.id).await, 0);
    assert_eq!(w.periods(friend.id).await, 0);
    w.db.close().await;
}

/// Someone whose subscription won't renew has no charge to put off: the days come after the paid
/// time, and go before the next charge once it renews again.
#[tokio::test]
async fn days_of_a_cancelled_subscription_wait_for_it_to_be_resumed() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let (fan, _) = w.subscriber("1112").await;
    w.ok(&fan, CANCEL, json!({})).await;
    let item = w.days_item(&owner, "Bundle", 30).await;
    w.buys(&fan, &item).await;
    assert_eq!(w.sync_jobs().await, 0);
    let mine = w.charge(&fan).await;
    assert_eq!(mine["state"], "CANCELING", "{mine}");
    assert!(mine["renewsAt"].is_null() && mine["chargeMovingTo"].is_null());
    let end = instant(&mine["paidUntil"]);
    assert!(close(end, Utc::now() + Duration::days(60)), "{mine}");
    w.ok(&fan, RESUME, json!({})).await;
    assert_eq!(w.sync_jobs().await, 1);
    assert!(close(
        w.synced(fan.id).await,
        Utc::now() + Duration::days(60)
    ));
    w.db.close().await;
}

/// Moving to another provider keeps a charge that was put off: when the days are refunded after
/// that, it still goes back to the date it had before them (ADR 0117).
#[tokio::test]
async fn a_charge_put_off_before_a_move_still_comes_back() {
    let Some(w) = World::new().await else { return };
    w.without_campaign().await;
    let owner = w.user(OWNER).await;
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("1121", end).await;
    let item = w.days_item(&owner, "Bundle", 10).await;
    let (_, order) = w.buys(&fan, &item).await;
    let to = w.synced(fan.id).await;
    assert!(close(to, end + Duration::days(10)));

    let checkout = w.move_checkout(&fan).await;
    for event in ["evt_m1", "evt_m1", "evt_m2"] {
        w.finish_move(&checkout, event, to).await;
    }
    assert_eq!(w.stored("sub_p").await, "moved");
    let mine = w.charge(&fan).await;
    assert!(close(instant(&mine["renewsAt"]), to), "{mine}");
    assert!(close(instant(&mine["chargeMovedFrom"]), end), "{mine}");

    w.ok(&owner, REFUND_ORDER, json!({ "id": order })).await;
    assert!(close(w.synced(fan.id).await, end));
    let mine = w.charge(&fan).await;
    assert!(close(instant(&mine["renewsAt"]), end), "{mine}");
    assert!(mine["chargeMovedFrom"].is_null(), "{mine}");
    w.db.close().await;
}

/// A switch of plan the worker took away to move the charge, and is about to plan again: whoever
/// keeps their plan, picks one or cancels meanwhile has the last word (ADR 0117).
#[tokio::test]
async fn a_switch_taken_back_while_the_charge_moves_stays_away() {
    let Some(w) = World::new().await else { return };
    let (fan, _) = w.subscriber("1122").await;
    let waits = "UPDATE polar_subscriptions SET charge_switch_to = 'price_yearly',
                        pending_plan = NULL, charge_sync_until = NULL";
    for (change, next) in [(KEEP, None), (CHANGE, Some("yearly")), (CANCEL, None)] {
        w.sql(waits).await;
        w.ok(&fan, change, json!({})).await;
        let left: (Option<String>, Option<String>, bool) = sqlx::query_as(
            "SELECT charge_switch_to, pending_plan, charge_sync_until IS NULL
               FROM polar_subscriptions WHERE account_id = $1",
        )
        .bind(fan.id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        assert_eq!(left, (None, next.map(str::to_owned), true), "{change}");
    }
    w.db.close().await;
}

/// Whoever may give days away decides what they cost, so they don't buy them for themselves,
/// alone or in a cart. Gifts, and items without days, are theirs to buy.
#[tokio::test]
async fn staff_who_give_days_dont_sell_them_to_themselves() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let giver = w.user("1123").await;
    let friend = w.user("1124").await;
    let mut conn = w.db.conn().await;
    let role = NewRole {
        name: "Giver",
        description: None,
        position: 10,
        permissions: &["shop.items_edit", "subscriptions.grant"],
        created_by: None,
    };
    let role = roles::create(&mut conn, &role).await.unwrap();
    roles::assign(&mut conn, giver.id, role.id, None)
        .await
        .unwrap();
    drop(conn);
    let days = w.days_item(&owner, "Days", 30).await;
    let plain = w.item(&owner, "Plain").await;

    let alone = w.error_with(&giver, CHECKOUT, json!({ "id": days })).await;
    assert_eq!(alone, "own_account");
    let lines = json!({ "lines": [{ "itemId": plain }, { "itemId": days }] });
    let cart = w.error_with(&giver, CART_LINES, lines).await;
    assert_eq!(cart, "own_account");
    let gift = json!({ "lines": [{ "itemId": plain },
        { "itemId": days, "recipientId": ids::to_text(friend.id) }] });
    w.ok(&giver, CART_LINES, gift).await;
    w.ok(
        &giver,
        GIFT_ITEM,
        json!({ "id": days, "login": "user1124" }),
    )
    .await;
    w.start(&giver, &plain).await;
    // The owner may, as everywhere.
    w.start(&owner, &days).await;
    w.db.close().await;
}

/// The same for someone who still pays at Polar: what Polar sends about the free stretch gives
/// nothing, and the other ways to get free days put the charge off as well.
#[tokio::test]
async fn free_days_put_off_a_charge_at_polar_too() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER).await;
    let end = Utc::now() + Duration::days(20);
    let fan = w.polar_subscriber("1113", end).await;
    let item = w.days_item(&owner, "Bundle", 10).await;
    w.buys(&fan, &item).await;
    let give = "mutation($to: String!) {
        grantSubscription(accountId: $to, days: 5, reason: \"a test\") { id } }";
    w.ok(&owner, give, json!({ "to": ids::to_text(fan.id) }))
        .await;
    let to = w.synced(fan.id).await;
    assert!(close(to, end + Duration::days(15)));

    let sub = json!({
        "id": "sub_p", "status": "trialing", "customer_id": "cus_p", "checkout_id": "polar_c",
        "product_id": POLAR_MONTHLY, "current_period_end": to.to_rfc3339(),
        "trial_end": to.to_rfc3339(), "cancel_at_period_end": false, "metadata": {},
        "modified_at": (Utc::now() + Duration::seconds(5)).to_rfc3339(),
    });
    for event in ["evt_p1", "evt_p1", "evt_p2"] {
        let done = w
            .polar_hook(event, "subscription.updated", sub.clone())
            .await;
        assert_eq!(done, StatusCode::OK);
    }
    let order = json!({
        "id": "order_p0", "status": "paid", "billing_reason": "subscription_update",
        "checkout_id": "polar_c", "product_id": POLAR_MONTHLY, "currency": "usd",
        "total_amount": 0, "customer_id": "cus_p", "subscription_id": "sub_p", "metadata": {},
        "subscription": sub,
    });
    let done = w.polar_hook("evt_p3", "order.paid", order).await;
    assert_eq!(done, StatusCode::OK);
    assert_eq!(w.periods(fan.id).await, 3);
    let mine = w.charge(&fan).await;
    assert!(close(instant(&mine["renewsAt"]), to), "{mine}");
    assert!(close(instant(&mine["chargeMovedFrom"]), end), "{mine}");
    assert_eq!(mine["trial"], false, "{mine}");
    w.db.close().await;
}
