//! The cosmetics shop and redeem codes (ADR 0016) end to end through the real router against a
//! real Postgres, with a fake Stripe and a fake Polar API on local ports: item CRUD and
//! permissions, checkout unavailable without a provider, the webhooks' signatures (valid,
//! invalid, replayed, stale), idempotent fulfilment, gifts, owning already, stock, refunds that
//! revoke and clear the selection, and redeem codes (happy path, wrong, expired, used up,
//! disabled, lockouts, hashing). Rules every provider shares are checked through Stripe, the
//! default seller; what is Stripe's own is in `stripe_flow`. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise. Made-up objects only; no
//! real money and no real provider.

mod common;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use axum::middleware::Next;
use chrono::{Duration, Utc};
use common::TestDb;
use cyex_tv_api::polar::{Polar, PolarConfig, PolarEnv};
use cyex_tv_api::state::AppState;
use cyex_tv_api::stripe::{Stripe, StripeConfig, sign};
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, NewImage, PaintFields};
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ids, outbox, shop};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::model::{CosmeticKind, Platform};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

/// The owner's Twitch ID in this test (`CYEX_TV_OWNER_IDS`); a made-up number.
const OWNER: &str = "900";
const SECRET: &str = "stripe-hook-secret-of-a-test";
const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40000,
);

/// With an app that has one connection (`World::on_pool`): what a fake provider was asked while
/// that connection was held.
#[derive(Default)]
struct Held {
    pool: Mutex<Option<sqlx::PgPool>>,
    calls: Mutex<Vec<String>>,
}

impl Held {
    async fn look(&self, call: String) {
        let pool = self.pool.lock().unwrap().clone();
        let Some(pool) = pool else { return };
        if pool.acquire().await.is_err() {
            self.calls.lock().unwrap().push(call);
        }
    }
}

// A fake Stripe API: keeps the checkouts it made, and what it was asked to do.

type Params = HashMap<String, String>;

#[derive(Default)]
struct FakeStripe {
    held: Held,
    /// Every `POST`, in order: its path and its form.
    calls: Mutex<Vec<(String, Params)>>,
    /// The checkouts by ID, as they stand now.
    sessions: Mutex<HashMap<String, Value>>,
    /// The charge of the last payment given back.
    charge: Mutex<Value>,
    /// Every `POST` is refused with this error code.
    fail: Mutex<Option<String>>,
    /// How long each answer waits, in milliseconds.
    delay_ms: AtomicU64,
    /// Checkouts come with a link on a host we don't hand out.
    bad_url: AtomicBool,
    next: AtomicUsize,
}

/// The payment of a checkout at Stripe.
fn payment_of(checkout: &str) -> String {
    format!("pi_{checkout}")
}

impl FakeStripe {
    /// Changes one field of a checkout (made elsewhere when we never made it).
    fn set(&self, checkout: &str, field: &str, value: Value) {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .entry(checkout.to_owned())
            .or_insert_with(|| json!({ "id": checkout, "currency": "eur", "metadata": {} }));
        session[field] = value;
    }

    /// `checkout` was paid: `total` cents, tax included. Nobody told us yet.
    fn finish(&self, checkout: &str, total: i64) {
        for (field, value) in [
            ("mode", json!("payment")),
            ("status", json!("complete")),
            ("payment_status", json!("paid")),
            ("payment_intent", json!(payment_of(checkout))),
            ("amount_total", json!(total)),
        ] {
            self.set(checkout, field, value);
        }
    }

    fn asked(&self, path: &str) -> Vec<Params> {
        let calls = self.calls.lock().unwrap();
        let of = calls.iter().filter(|(p, _)| p == path);
        of.map(|(_, form)| form.clone()).collect()
    }

    /// The checkouts it was asked to close, in order.
    fn closed(&self) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        calls
            .iter()
            .filter_map(|(p, _)| p.strip_prefix(SESSIONS)?.strip_suffix("/expire"))
            .map(|id| id.trim_start_matches('/').to_owned())
            .collect()
    }

    fn answer(&self, method: &str, path: &str, params: &Params) -> (StatusCode, Value) {
        let one = path.strip_prefix(SESSIONS).map(|p| p.trim_matches('/'));
        if method == "GET" {
            if path.starts_with("/v1/charges/") {
                return (StatusCode::OK, self.charge.lock().unwrap().clone());
            }
            let sessions = self.sessions.lock().unwrap();
            if let Some(id) = one.filter(|id| !id.is_empty()) {
                return match sessions.get(id) {
                    Some(session) => (StatusCode::OK, session.clone()),
                    None => (
                        StatusCode::NOT_FOUND,
                        json!({ "error": { "code": "resource_missing" } }),
                    ),
                };
            }
            // Lists: the checkout of a payment; nothing else is kept.
            let payment = params.get("payment_intent").filter(|_| one.is_some());
            let found: Vec<&Value> = sessions
                .values()
                .filter(|s| payment.is_some_and(|p| s["payment_intent"] == p.as_str()))
                .collect();
            return (StatusCode::OK, json!({ "data": found }));
        }
        self.calls
            .lock()
            .unwrap()
            .push((path.to_owned(), params.clone()));
        if let Some(code) = self.fail.lock().unwrap().clone() {
            return (
                StatusCode::BAD_REQUEST,
                json!({ "error": { "type": "invalid_request_error", "code": code } }),
            );
        }
        if let Some(id) = one.and_then(|p| p.strip_suffix("/expire")) {
            // Only an open checkout can be closed.
            let paid = |s: &Value| s["status"] == "complete";
            if self.sessions.lock().unwrap().get(id).is_some_and(paid) {
                return (
                    StatusCode::BAD_REQUEST,
                    json!({ "error": { "type": "invalid_request_error" } }),
                );
            }
            self.set(id, "status", json!("expired"));
            return (StatusCode::OK, json!({ "id": id, "status": "expired" }));
        }
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        if path == REFUNDS {
            return (
                StatusCode::OK,
                json!({ "id": format!("re_test{n}"), "status": "succeeded" }),
            );
        }
        assert_eq!(path, SESSIONS, "not something these tests ask");
        let id = format!("cs_test{n}");
        let host = if self.bad_url.load(Ordering::SeqCst) {
            "pay.example.test"
        } else {
            "checkout.stripe.com"
        };
        let price = &params["line_items[0][price_data][unit_amount]"];
        let session = json!({
            "id": id, "status": "open", "payment_status": "unpaid",
            "url": format!("https://{host}/c/pay/{id}"),
            "currency": params["line_items[0][price_data][currency]"],
            "amount_subtotal": price.parse::<i64>().unwrap(),
            "expires_at": (Utc::now() + Duration::days(1)).timestamp(),
            "metadata": { "cyex_tv_order_id": params["metadata[cyex_tv_order_id]"] },
        });
        self.sessions.lock().unwrap().insert(id, session.clone());
        (StatusCode::OK, session)
    }
}

const SESSIONS: &str = "/v1/checkout/sessions";
const REFUNDS: &str = "/v1/refunds";

async fn fake_stripe() -> (String, Arc<FakeStripe>) {
    let fake = Arc::new(FakeStripe::default());
    let app = Router::new()
        .fallback(
            |axum::extract::State(f): axum::extract::State<Arc<FakeStripe>>,
             request: axum::extract::Request| async move {
                let method = request.method().to_string();
                let uri = request.uri().clone();
                f.held.look(format!("{method} {}", uri.path())).await;
                let bytes = request.into_body().collect().await.unwrap().to_bytes();
                let form = if method == "GET" {
                    uri.query().unwrap_or_default().to_owned()
                } else {
                    String::from_utf8(bytes.to_vec()).unwrap()
                };
                let params: Params = reqwest::Url::parse(&format!("http://x/?{form}"))
                    .unwrap()
                    .query_pairs()
                    .into_owned()
                    .collect();
                let delay = f.delay_ms.load(Ordering::SeqCst);
                if delay > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                }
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

impl User {
    fn tid(&self) -> String {
        ids::to_text(self.id)
    }
}

struct World {
    db: TestDb,
    app: Router,
    state: AppState,
    stripe: Arc<FakeStripe>,
    polar: Arc<FakePolar>,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const CREATE_ITEM: &str = "mutation($input: ShopItemInput!) {
    createShopItem(input: $input) { id name priceCents currency visible available owned stockLimit stockLeft badges { id } paints { id } }
}";
const UPDATE_ITEM: &str = "mutation($id: String!, $input: ShopItemInput!) {
    updateShopItem(id: $id, input: $input) { id name priceCents visible }
}";
const DELETE_ITEM: &str = "mutation($id: String!) { deleteShopItem(id: $id) }";
const ITEMS: &str =
    "query($all: Boolean) { shopItems(all: $all) { id name available owned visible stockLeft } }";
const CHECKOUT: &str = "mutation($itemId: String!, $recipient: RecipientInput) {
    startCheckout(itemId: $itemId, recipient: $recipient) {
        transactionId checkoutUrl environment provider
        order { id status gift amountCents currency providerTransactionId buyer { id } recipient { id } }
    }
}";
const ORDER: &str =
    "query($id: String!) { order(id: $id) { id status paidTotalCents paidCurrency refundReason } }";
const MY_ORDERS: &str = "{ myOrders { total items { id status gift } } }";
const ORDERS: &str =
    "query($status: OrderStatus) { orders(status: $status) { total items { id status } } }";
const REFUND: &str = "mutation($id: String!) { refundOrder(id: $id, reason: \"asked by the buyer\") { id status refundReason } }";
const MINE: &str = "{ myCosmetics { badgeId paintId badges { id } paints { id } } }";
const SELECT_PAINT: &str = "mutation($p: String) { selectCosmetics(paintId: $p) { paintId } }";
const CREATE_BATCH: &str = "mutation($input: CodeBatchInput!) {
    createCodeBatch(input: $input) { codes batch { id name prefix codeCount usesPerCode redemptions itemId badgeIds paintIds disabledAt } }
}";
const DISABLE_BATCH: &str =
    "mutation($id: String!) { disableCodeBatch(id: $id) { id disabledAt } }";
const BATCHES: &str = "{ codeBatches { total items { id redemptions } } }";
const REDEEM: &str =
    "mutation($code: String!) { redeemCode(code: $code) { name badges { id } paints { id } } }";

impl World {
    /// Stripe sells, with its keys set or not.
    async fn new(with_stripe: bool) -> Option<Self> {
        Self::with(with_stripe, false, PaymentProvider::Stripe).await
    }

    /// Which providers have keys, and which one new checkouts go to.
    async fn with(with_stripe: bool, with_polar: bool, provider: PaymentProvider) -> Option<Self> {
        Self::on_pool(with_stripe, with_polar, provider, false).await
    }

    /// With `single`, the app has one database connection: taking a second while it is held
    /// fails, and the fake providers note what they were asked meanwhile ([`Held`]).
    async fn on_pool(
        with_stripe: bool,
        with_polar: bool,
        provider: PaymentProvider,
        single: bool,
    ) -> Option<Self> {
        let db = TestDb::new().await?;
        // The seeded campaign for linking another platform (ADR 0082) stays out of these
        // tests, which count campaigns and rules; auth_flow covers it.
        for statement in [
            "DELETE FROM campaign_rules WHERE id = 'platform-link'",
            "DELETE FROM campaigns WHERE id = '0193f6a4-5c2e-7d10-9a41-2f0b6c8e1d01'",
            // The one for moving to Stripe (ADR 0106); stripe_flow covers it.
            "DELETE FROM campaigns WHERE trigger = 'provider_move'",
        ] {
            sqlx::query(statement).execute(&db.pool).await.unwrap();
        }
        let cfg = AuthConfig::from_source(|name| {
            (name == "CYEX_TV_OWNER_IDS").then(|| format!("twitch:{OWNER}"))
        })
        .unwrap();
        let (stripe_url, stripe) = fake_stripe().await;
        let (polar_url, polar) = fake_polar().await;
        *polar.db.lock().unwrap() = Some(db.pool.clone());
        let mut pool = db.pool.clone();
        if single {
            pool = sqlx::postgres::PgPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(std::time::Duration::from_secs(2))
                .connect_with((*db.pool.connect_options()).clone())
                .await
                .unwrap();
            for held in [&stripe.held, &polar.held] {
                *held.pool.lock().unwrap() = Some(pool.clone());
            }
        }
        let mut state = AppState::new(pool, Arc::new(Auth::new(cfg).unwrap()))
            .with_cdn_url("https://cdn.example.test")
            .with_payment_provider(provider);
        if with_polar {
            state = state.with_polar(
                Polar::new(PolarConfig {
                    env: PolarEnv::Production,
                    access_token: Some(POLAR_TOKEN.into()),
                    webhook_secret: Some(polar_secret()),
                    subscription_product_id: Some(SUB_PRODUCT.into()),
                    subscription_yearly_product_id: Some(SUB_YEARLY_PRODUCT.into()),
                    gift_month_product_id: None,
                    gift_year_product_id: None,
                    api_url: polar_url,
                })
                .unwrap(),
            );
        }
        if with_stripe {
            // No plans and no gifts: Stripe sells the shop's items alone here.
            state = state.with_stripe(
                Stripe::new(StripeConfig {
                    secret_key: Some("stripe_test_key".into()),
                    webhook_secret: Some(SECRET.into()),
                    monthly_price_id: None,
                    yearly_price_id: None,
                    gift_month_price_id: None,
                    gift_year_price_id: None,
                    managed_payments: true,
                    api_url: stripe_url,
                })
                .unwrap(),
            );
        }
        Some(Self {
            app: cyex_tv_api::app(state.clone()),
            state,
            db,
            stripe,
            polar,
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
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            signed.account.id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        User {
            id: signed.account.id,
            token,
        }
    }

    async fn staff(&self, twitch_id: &str, perms: &[&str]) -> User {
        let user = self.user(twitch_id).await;
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &NewRole {
                name: &format!("role{twitch_id}"),
                description: None,
                position: 10,
                permissions: perms,
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, user.id, role.id, None)
            .await
            .unwrap();
        user
    }

    /// A GraphQL request on a website session of `user` (the cookie and the site's Origin), for
    /// what only the website may do.
    async fn site_gql(&self, user: &User, query: &str) -> Value {
        let mut conn = self.db.conn().await;
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            user.id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        drop(conn);
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("cookie", format!("cyex_tv_session={token}"))
            .header("origin", "https://cyex.tv")
            .body(Body::from(json!({ "query": query }).to_string()))
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// A GraphQL request from 127.0.0.1 (every request of a test comes from the same peer).
    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        self.gql_from(Some(PEER), user, query, variables).await
    }

    /// A GraphQL request from `peer`, or with no peer address at all.
    async fn gql_from(
        &self,
        peer: Option<SocketAddr>,
        user: Option<&User>,
        query: &str,
        variables: Value,
    ) -> Value {
        let mut request = Request::post("/v1/gql").header("content-type", "application/json");
        if let Some(user) = user {
            request = request
                .header(
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
                )
                .header("origin", "https://cyex.tv");
        }
        let mut request = request
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        if let Some(peer) = peer {
            request.extensions_mut().insert(ConnectInfo(peer));
        }
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// Posts a body to Stripe's webhook with the given signature header.
    async fn hook_raw(&self, body: &str, signature: Option<String>) -> (StatusCode, Value) {
        let mut request =
            Request::post("/v1/shop/stripe/webhook").header("content-type", "application/json");
        if let Some(sig) = signature {
            request = request.header("stripe-signature", sig);
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// A correctly signed event, as Stripe sends it now.
    async fn hook(&self, id: &str, event_type: &str, object: Value) -> StatusCode {
        let body = stripe_event(id, event_type, object);
        let sig = sign(SECRET, Utc::now().timestamp(), body.as_bytes());
        self.hook_raw(&body, Some(sig)).await.0
    }

    /// `checkout` is paid at Stripe (594 cents: 499 and the tax), and its event says so.
    async fn pay(&self, event: &str, checkout: &str) -> StatusCode {
        self.stripe.finish(checkout, 594);
        self.told_paid(event, checkout).await
    }

    /// The event of a finished checkout, as it stands at Stripe.
    async fn told_paid(&self, event: &str, checkout: &str) -> StatusCode {
        let object = json!({ "id": checkout });
        self.hook(event, "checkout.session.completed", object).await
    }

    /// Stripe says `cents` of the 594 paid through `checkout` went back.
    async fn given_back(&self, event: &str, checkout: &str, cents: i64) -> StatusCode {
        let charge = json!({ "id": "ch_test", "payment_intent": payment_of(checkout),
            "refunded": cents == 594, "amount": 594, "amount_refunded": cents });
        *self.stripe.charge.lock().unwrap() = charge.clone();
        self.hook(event, "charge.refunded", charge).await
    }

    /// Where a refund of the whole payment of `checkout` stands: `pending` or `failed`.
    async fn refund_is(&self, event: &str, checkout: &str, status: &str) -> StatusCode {
        let kind = match status {
            "failed" => "refund.failed",
            _ => "refund.updated",
        };
        let refund = json!({ "id": format!("re_{event}"), "status": status, "amount": 594,
            "payment_intent": payment_of(checkout) });
        self.hook(event, kind, refund).await
    }

    async fn badge(&self, name: &str) -> String {
        let mut conn = self.db.conn().await;
        let mut sha = [0u8; 32];
        sha[..name.len().min(32)].copy_from_slice(&name.as_bytes()[..name.len().min(32)]);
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
        let badge = cosmetics::create_badge(&mut conn, name, "tip", image.id, None)
            .await
            .unwrap();
        ids::to_text(badge.id)
    }

    async fn paint(&self, name: &str) -> String {
        let mut conn = self.db.conn().await;
        let stops = json!([{ "at": 0.0, "color": "#FF0000" }, { "at": 1.0, "color": "#0000FF" }]);
        let paint = cosmetics::create_paint(
            &mut conn,
            &PaintFields {
                name,
                kind: "linear_gradient",
                angle: 90,
                repeat: false,
                shape: "circle",
                color: None,
                stops: &stops,
                shadows: &json!([]),
                image_id: None,
            },
            None,
        )
        .await
        .unwrap();
        ids::to_text(paint.id)
    }

    async fn item(&self, by: &User, input: Value) -> Value {
        let r = self
            .gql(Some(by), CREATE_ITEM, json!({ "input": input }))
            .await;
        assert!(r["errors"].is_null(), "{r}");
        r["data"]["createShopItem"].clone()
    }

    async fn audit_count(&self, action: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = $1")
            .bind(action)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn sources(&self, account: Uuid) -> Vec<(String, Option<Uuid>)> {
        let mut conn = self.db.conn().await;
        sqlx::query_as(
            "SELECT source, order_id FROM badge_entitlements WHERE account_id = $1
             UNION ALL SELECT source, order_id FROM paint_entitlements WHERE account_id = $1",
        )
        .bind(account)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }
}

fn bundle_input(name: &str, badges: &[&str], paints: &[&str]) -> Value {
    json!({
        "name": name,
        "description": "Sample bundle",
        "priceCents": 499,
        "polarProductId": PRODUCT,
        "badgeIds": badges,
        "paintIds": paints,
        "visible": true,
    })
}

/// The body of a Stripe event.
fn stripe_event(id: &str, event_type: &str, object: Value) -> String {
    json!({ "id": id, "type": event_type, "created": Utc::now().timestamp(),
        "data": { "object": object } })
    .to_string()
}

#[tokio::test]
async fn items_are_made_by_staff_and_listed_when_on_sale() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let manager = w.staff("11", &["shop.manage"]).await;
    let viewer = w.user("12").await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;

    // Not staff, or signed out: no.
    let r = w
        .gql(
            Some(&viewer),
            CREATE_ITEM,
            json!({ "input": bundle_input("x", &[&badge], &[]) }),
        )
        .await;
    assert_eq!(code(&r), "forbidden");
    let r = w
        .gql(
            None,
            CREATE_ITEM,
            json!({ "input": bundle_input("x", &[&badge], &[]) }),
        )
        .await;
    assert_eq!(code(&r), "signed_out");

    let item = w
        .item(&manager, bundle_input("Starter", &[&badge], &[&paint]))
        .await;
    assert_eq!(item["currency"], "EUR");
    assert_eq!(item["available"], true);
    assert_eq!(item["badges"][0]["id"], badge.as_str());
    let id = item["id"].as_str().unwrap().to_owned();

    let mut hidden = bundle_input("Hidden", &[&badge], &[]);
    hidden["visible"] = json!(false);
    w.item(&manager, hidden).await;
    let mut later = bundle_input("Later", &[&badge], &[]);
    later["activeFrom"] = json!((Utc::now() + Duration::days(1)).to_rfc3339());
    w.item(&manager, later).await;

    // The public list has only what is on sale now.
    let public = w.gql(None, ITEMS, json!({})).await;
    let names: Vec<&str> = public["data"]["shopItems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Starter"]);
    assert_eq!(
        code(&w.gql(Some(&viewer), ITEMS, json!({ "all": true })).await),
        "forbidden"
    );
    let all = w.gql(Some(&manager), ITEMS, json!({ "all": true })).await;
    assert_eq!(all["data"]["shopItems"].as_array().unwrap().len(), 3);

    // Badges and paints come back in the order staff picked them, not sorted by ID: the shop
    // pairs the first badge with the first paint. (Later cosmetics have larger IDs.)
    let (b2, b3, p2) = (
        w.badge("Second").await,
        w.badge("Third").await,
        w.paint("Dusk").await,
    );
    let mut ordered = bundle_input("Ordered", &[&b3, &badge, &b2], &[&p2, &paint]);
    ordered["visible"] = json!(false);
    let ordered = w.item(&manager, ordered).await;
    let got = |kind: &str| -> Vec<String> {
        ordered[kind]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(got("badges"), [b3.clone(), badge.clone(), b2.clone()]);
    assert_eq!(got("paints"), [p2.clone(), paint.clone()]);

    // Checks.
    let r = w
        .gql(
            Some(&manager),
            CREATE_ITEM,
            json!({ "input": bundle_input("Bad", &[&ids::to_text(ids::new_id())], &[]) }),
        )
        .await;
    assert_eq!(code(&r), "bad_cosmetics");
    let r = w
        .gql(
            Some(&manager),
            CREATE_ITEM,
            json!({ "input": bundle_input("Bad", &[], &[]) }),
        )
        .await;
    assert_eq!(code(&r), "bad_cosmetics");
    let mut changed = bundle_input("Starter pack", &[&badge], &[&paint]);
    changed["priceCents"] = json!(599);
    let r = w
        .gql(
            Some(&manager),
            UPDATE_ITEM,
            json!({ "id": id, "input": changed }),
        )
        .await;
    assert_eq!(r["data"]["updateShopItem"]["priceCents"], 599);

    let r = w
        .gql(Some(&manager), DELETE_ITEM, json!({ "id": id }))
        .await;
    assert_eq!(r["data"]["deleteShopItem"], true);
    let r = w
        .gql(Some(&manager), DELETE_ITEM, json!({ "id": id }))
        .await;
    assert_eq!(r["data"]["deleteShopItem"], false);
    assert!(
        w.gql(None, ITEMS, json!({})).await["data"]["shopItems"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    assert_eq!(w.audit_count("shop_item.created").await, 4);
    assert_eq!(w.audit_count("shop_item.updated").await, 1);
    assert_eq!(w.audit_count("shop_item.deleted").await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn checkout_is_unavailable_without_the_providers_keys() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("21").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    // Still listed.
    assert_eq!(
        w.gql(None, ITEMS, json!({})).await["data"]["shopItems"][0]["available"],
        true
    );
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "checkout_unavailable");
    // And the webhook isn't open.
    let (status, body) = w.hook_raw("{}", Some("t=1,v1=00".into())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"], "unavailable");
    assert_eq!(
        w.gql(None, CHECKOUT, json!({ "itemId": item["id"] })).await["errors"][0]["extensions"]["code"],
        "signed_out"
    );
    w.db.close().await;
}

#[tokio::test]
async fn the_webhook_fulfils_once_and_only_when_signed() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("31").await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[&paint]))
        .await;
    let item_id = item["id"].as_str().unwrap().to_owned();

    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item_id }))
        .await;
    let checkout = &r["data"]["startCheckout"];
    assert_eq!(checkout["provider"], "stripe", "{r}");
    assert_eq!(checkout["environment"], "test");
    let txn = checkout["transactionId"].as_str().unwrap().to_owned();
    assert!(checkout["checkoutUrl"].as_str().unwrap().contains(&txn));
    assert_eq!(checkout["order"]["status"], "PENDING");
    assert_eq!(checkout["order"]["gift"], false);
    assert_eq!(checkout["order"]["providerTransactionId"], txn.as_str());
    let order = checkout["order"]["id"].as_str().unwrap().to_owned();
    // Stripe got our price, once, tagged with the order.
    let asked = w.stripe.asked(SESSIONS);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["line_items[0][price_data][unit_amount]"], "499");
    assert_eq!(asked[0]["line_items[0][price_data][currency]"], "eur");
    assert_eq!(asked[0]["line_items[0][quantity]"], "1");
    assert_eq!(asked[0]["metadata[cyex_tv_order_id]"], order);

    w.stripe.finish(&txn, 594);
    let event = stripe_event("evt_1", "checkout.session.completed", json!({ "id": txn }));
    let now = Utc::now().timestamp();
    // Unsigned, wrongly signed, signed for another body, and stale: refused, nothing changes.
    assert_eq!(w.hook_raw(&event, None).await.0, StatusCode::UNAUTHORIZED);
    let (status, body) = w
        .hook_raw(&event, Some(sign("another secret", now, event.as_bytes())))
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("bad_signature"))
    );
    assert_eq!(
        w.hook_raw(&event, Some(sign(SECRET, now, b"{}"))).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = w
        .hook_raw(&event, Some(sign(SECRET, now - 600, event.as_bytes())))
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("stale_signature"))
    );
    let r = w.gql(Some(&buyer), ORDER, json!({ "id": order })).await;
    assert_eq!(r["data"]["order"]["status"], "PENDING");
    assert!(w.sources(buyer.id).await.is_empty());

    // Signed: paid, and the buyer owns both with source purchase and the order.
    let signature = sign(SECRET, now, event.as_bytes());
    assert_eq!(
        w.hook_raw(&event, Some(signature.clone())).await.0,
        StatusCode::OK
    );
    let r = w.gql(Some(&buyer), ORDER, json!({ "id": order })).await;
    assert_eq!(r["data"]["order"]["status"], "PAID");
    assert_eq!(r["data"]["order"]["paidTotalCents"], 594);
    assert_eq!(r["data"]["order"]["paidCurrency"], "EUR");
    let sources = w.sources(buyer.id).await;
    assert_eq!(sources.len(), 2);
    let order_uuid = ids::from_text(&order).unwrap();
    assert!(
        sources
            .iter()
            .all(|(s, o)| s == "purchase" && *o == Some(order_uuid))
    );

    // Replayed exactly, and the same completion under a new event: nothing more happens.
    assert_eq!(w.hook_raw(&event, Some(signature)).await.0, StatusCode::OK);
    assert_eq!(w.pay("evt_2", &txn).await, StatusCode::OK);
    assert_eq!(w.audit_count("shop.order_paid").await, 1);
    assert_eq!(w.sources(buyer.id).await.len(), 2);
    // Events we don't use, and transactions that aren't ours, are acknowledged.
    assert_eq!(
        w.hook("evt_3", "customer.created", json!({})).await,
        StatusCode::OK
    );
    let tag = json!({ "cyex_tv_order_id": ids::to_text(ids::new_id()) });
    w.stripe.set("cs_unknown", "metadata", tag);
    assert_eq!(w.pay("evt_4", "cs_unknown").await, StatusCode::OK);
    // Not a notification.
    let junk = "not json";
    assert_eq!(
        w.hook_raw(junk, Some(sign(SECRET, now, junk.as_bytes())))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );

    // Owning everything: can't buy again, only gift.
    let item_view = w.gql(Some(&buyer), ITEMS, json!({})).await;
    assert_eq!(item_view["data"]["shopItems"][0]["owned"], true);
    // "All cosmetics" owns the whole catalogue without a single row: the item shows as owned.
    let fan = w.user("34").await;
    assert_eq!(
        w.gql(Some(&fan), ITEMS, json!({})).await["data"]["shopItems"][0]["owned"],
        false
    );
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE accounts SET all_cosmetics_at = now() WHERE id = $1")
            .bind(fan.id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    assert_eq!(
        w.gql(Some(&fan), ITEMS, json!({})).await["data"]["shopItems"][0]["owned"],
        true
    );
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item_id }))
        .await;
    assert_eq!(code(&r), "already_owned");
    let friend = w.user("32").await;
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT,
            json!({ "itemId": item_id, "recipient": { "platform": "TWITCH", "login": "USER32" } }),
        )
        .await;
    let gift = &r["data"]["startCheckout"]["order"];
    assert_eq!(gift["gift"], true, "{r}");
    assert_eq!(
        gift["recipient"]["id"],
        w.db.public(friend.id).await.as_str()
    );
    assert_eq!(gift["buyer"]["id"], w.db.public(buyer.id).await.as_str());
    let gift_txn = r["data"]["startCheckout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let gift_order = gift["id"].as_str().unwrap().to_owned();
    assert_eq!(w.pay("evt_5", &gift_txn).await, StatusCode::OK);
    assert_eq!(w.status(&gift_order).await, "paid");
    assert_eq!(w.sources(friend.id).await.len(), 2);
    // The friend sees the gift in their orders; the buyer sees both.
    let mine = w.gql(Some(&friend), MY_ORDERS, json!({})).await;
    assert_eq!(mine["data"]["myOrders"]["total"], 1);
    assert_eq!(mine["data"]["myOrders"]["items"][0]["gift"], true);
    assert_eq!(
        w.gql(Some(&buyer), MY_ORDERS, json!({})).await["data"]["myOrders"]["total"],
        2
    );
    // Others can't read an order.
    let stranger = w.user("33").await;
    assert!(w.gql(Some(&stranger), ORDER, json!({ "id": order })).await["data"]["order"].is_null());
    // No such recipient.
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT,
            json!({ "itemId": item_id, "recipient": { "platform": "KICK", "login": "user32" } }),
        )
        .await;
    assert_eq!(code(&r), "recipient_not_found");
    // Stripe failing: the order is failed and the error named.
    *w.stripe.fail.lock().unwrap() = Some("api_down".into());
    let r = w
        .gql(Some(&stranger), CHECKOUT, json!({ "itemId": item_id }))
        .await;
    assert_eq!(code(&r), "payment_provider_error");
    *w.stripe.fail.lock().unwrap() = None;
    let staff = w.staff("34", &["shop.orders"]).await;
    let failed = w
        .gql(Some(&staff), ORDERS, json!({ "status": "FAILED" }))
        .await;
    assert_eq!(failed["data"]["orders"]["total"], 1);
    assert_eq!(
        code(&w.gql(Some(&buyer), ORDERS, json!({})).await),
        "forbidden"
    );
    w.db.close().await;
}

#[tokio::test]
async fn one_buyer_cant_hold_the_whole_stock_unpaid() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Rare").await;
    let mut input = bundle_input("Limited", &[&badge], &[]);
    input["stockLimit"] = json!(20);
    let item = w.item(&owner, input).await;
    let buyer = w.user("600").await;
    for n in 601..=606 {
        w.user(&n.to_string()).await;
    }
    for n in 601..=605 {
        w.checkout(&buyer, &item, Some(&format!("user{n}"))).await;
    }
    let sixth =
        json!({ "itemId": item["id"], "recipient": { "platform": "TWITCH", "login": "user606" } });
    let r = w.gql(Some(&buyer), CHECKOUT, sixth.clone()).await;
    assert_eq!(code(&r), "too_many_unpaid", "{r}");
    // Someone else still can, and so can the buyer once the holds ran out.
    let other = w.user("607").await;
    w.checkout(&other, &item, None).await;
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    let r = w.gql(Some(&buyer), CHECKOUT, sixth).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn stock_runs_out() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Rare").await;
    let mut input = bundle_input("Limited", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let item = w.item(&owner, input).await;
    assert_eq!(item["stockLeft"], 1);
    let first = w.user("41").await;
    let second = w.user("42").await;
    let r = w
        .gql(Some(&first), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    // The pending checkout holds the copy.
    let r = w
        .gql(Some(&second), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "sold_out");
    let list = w.gql(None, ITEMS, json!({})).await;
    assert_eq!(list["data"]["shopItems"][0]["stockLeft"], 0);
    assert_eq!(list["data"]["shopItems"][0]["available"], false);
    w.db.close().await;
}

#[tokio::test]
async fn refunds_take_back_what_the_order_gave() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("51").await;
    let refunder = w.staff("52", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[&paint]))
        .await;
    let buy = |n: &'static str| {
        let w = &w;
        let buyer = &buyer;
        let item = item["id"].clone();
        async move {
            let r = w
                .gql(Some(buyer), CHECKOUT, json!({ "itemId": item }))
                .await;
            let c = &r["data"]["startCheckout"];
            let txn = c["transactionId"].as_str().unwrap().to_owned();
            let order = c["order"]["id"].as_str().unwrap().to_owned();
            assert_eq!(w.pay(n, &txn).await, StatusCode::OK);
            (txn, order)
        }
    };
    let (txn, order) = buy("evt_a").await;
    // The buyer shows the paint they bought.
    let r = w
        .gql(Some(&buyer), SELECT_PAINT, json!({ "p": paint }))
        .await;
    assert_eq!(r["data"]["selectCosmetics"]["paintId"], paint.as_str());

    // Not staff: no. Staff: Stripe is asked, the cosmetics are gone, the selection cleared.
    assert_eq!(
        code(&w.gql(Some(&buyer), REFUND, json!({ "id": order })).await),
        "forbidden"
    );
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert_eq!(
        r["data"]["refundOrder"]["refundReason"],
        "asked by the buyer"
    );
    // The reason is a staff note: the buyer doesn't see it.
    let seen = w.gql(Some(&buyer), ORDER, json!({ "id": order })).await;
    assert_eq!(seen["data"]["order"]["status"], "REFUNDED");
    assert!(seen["data"]["order"]["refundReason"].is_null());
    // The whole payment: no amount is named.
    let asked = w.stripe.asked(REFUNDS);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["payment_intent"], payment_of(&txn));
    assert!(!asked[0].contains_key("amount"));
    let rows = w.audits("shop.order_refunded").await;
    assert_eq!(rows[0]["via"], "staff_stripe");
    let mine = w.gql(Some(&buyer), MINE, json!({})).await;
    assert!(mine["data"]["myCosmetics"]["paintId"].is_null());
    assert!(
        mine["data"]["myCosmetics"]["paints"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let mut conn = w.db.conn().await;
    let events = outbox::after(&mut conn, 0, 100).await.unwrap();
    drop(conn);
    let last = events.last().unwrap();
    assert_eq!(last.event_type, "user.cosmetics_updated");
    assert!(last.payload["paint_id"].is_null());
    // Again: not refundable. Stripe's own event about it changes nothing.
    assert_eq!(
        code(&w.gql(Some(&refunder), REFUND, json!({ "id": order })).await),
        "not_refundable"
    );
    assert_eq!(w.given_back("evt_b", &txn, 594).await, StatusCode::OK);
    assert_eq!(w.audit_count("shop.order_refunded").await, 1);

    // A lost dispute refunds the second purchase; a pending or partial refund doesn't.
    let (txn2, order2) = buy("evt_c").await;
    assert_eq!(w.given_back("evt_p", &txn2, 100).await, StatusCode::OK);
    assert_eq!(
        w.gql(Some(&buyer), ORDER, json!({ "id": order2 })).await["data"]["order"]["status"],
        "PAID"
    );
    assert_eq!(w.audit_count("shop.order_partial_refund").await, 1);
    assert_eq!(w.sources(buyer.id).await.len(), 2);
    assert_eq!(w.refund_is("evt_d", &txn2, "pending").await, StatusCode::OK);
    let r = w.gql(Some(&buyer), ORDER, json!({ "id": order2 })).await;
    assert_eq!(r["data"]["order"]["status"], "PAID");
    let dispute = json!({ "id": "dp_test", "payment_intent": payment_of(&txn2),
        "status": "lost", "amount": 594, "currency": "eur" });
    assert_eq!(
        w.hook("evt_e", "charge.dispute.closed", dispute).await,
        StatusCode::OK
    );
    let r = w.gql(Some(&buyer), ORDER, json!({ "id": order2 })).await;
    assert_eq!(r["data"]["order"]["status"], "REFUNDED");
    assert!(w.sources(buyer.id).await.is_empty());

    // A cosmetic granted by staff isn't touched by a refund of an order that found it owned.
    let r = w
        .gql(
            Some(&owner),
            "mutation($a: String!, $c: String!) { grantCosmetic(input: { accountId: $a, kind: BADGE, cosmeticId: $c, reason: \"gift\" }) { source } }",
            json!({ "a": buyer.tid(), "c": badge }),
        )
        .await;
    assert_eq!(r["data"]["grantCosmetic"]["source"], "GRANT");
    let (_, order3) = buy("evt_f").await;
    let r = w
        .gql(Some(&refunder), REFUND, json!({ "id": order3 }))
        .await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED");
    let left = w.sources(buyer.id).await;
    assert_eq!(left, vec![("grant".to_owned(), None)]);
    w.db.close().await;
}

#[tokio::test]
async fn billing_staff_see_an_accounts_orders_without_the_staff_notes() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("55").await;
    let orders = w.staff("56", &["shop.orders", "billing.view"]).await;
    let billing = w.staff("57", &["billing.view"]).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.pay("evt_n1", &txn).await, StatusCode::OK);
    let r = w.gql(Some(&owner), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert_eq!(w.refund_is("evt_n2", &txn, "failed").await, StatusCode::OK);
    const OF: &str = "query($a: String) { orders(accountId: $a) { items {
        id status paidTotalCents refundReason refundRejectedAt } } }";
    let of_buyer = json!({ "a": buyer.tid() });
    let r = w.gql(Some(&orders), OF, of_buyer.clone()).await;
    let seen = &r["data"]["orders"]["items"][0];
    assert_eq!(seen["refundReason"], "asked by the buyer", "{r}");
    assert!(seen["refundRejectedAt"].is_string());
    let r = w.gql(Some(&billing), OF, of_buyer).await;
    let seen = &r["data"]["orders"]["items"][0];
    assert_eq!(seen["status"], "REFUNDED", "{r}");
    assert_eq!(seen["paidTotalCents"], 594);
    assert!(seen["refundReason"].is_null(), "{r}");
    assert!(seen["refundRejectedAt"].is_null(), "{r}");
    // Every order still needs its own permission.
    let r = w.gql(Some(&billing), OF, json!({})).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    w.db.close().await;
}

/// The entry is there either way, with the note for staff who may see orders.
#[tokio::test]
async fn the_audit_log_shows_refund_notes_as_the_orders_do() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("58").await;
    let orders = w.staff("59", &["audit.view", "shop.orders"]).await;
    let billing = w.staff("60", &["audit.view", "billing.view"]).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.pay("evt_l1", &txn).await, StatusCode::OK);
    let r = w.gql(Some(&owner), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    const LOG: &str =
        "{ auditLog(actions: [\"shop.refund_requested\", \"shop.order_refunded\"]) { after } }";
    for (who, note) in [(&orders, "asked by the buyer"), (&billing, "")] {
        let r = w.gql(Some(who), LOG, json!({})).await;
        let entries = r["data"]["auditLog"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{r}");
        for entry in entries {
            let after: Value = serde_json::from_str(entry["after"].as_str().unwrap()).unwrap();
            assert!(after["status"].is_string(), "{after}");
            assert_eq!(after["reason"].as_str().unwrap_or_default(), note);
        }
    }
    w.db.close().await;
}

#[tokio::test]
async fn codes_are_redeemed_once_and_stored_hashed() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let manager = w.staff("61", &["codes.manage"]).await;
    let alice = w.user("62").await;
    let bob = w.user("63").await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let input = json!({ "name": "Launch", "prefix": "launch", "count": 3, "badgeIds": [badge], "paintIds": [paint] });

    assert_eq!(
        code(
            &w.gql(Some(&alice), CREATE_BATCH, json!({ "input": input }))
                .await
        ),
        "forbidden"
    );
    let r = w
        .gql(Some(&manager), CREATE_BATCH, json!({ "input": input }))
        .await;
    let made = &r["data"]["createCodeBatch"];
    let codes: Vec<String> = serde_json::from_value(made["codes"].clone()).unwrap();
    assert_eq!(codes.len(), 3, "{r}");
    // One string (ADR 0059): the prefix and 6 random characters, 12 in all.
    assert!(
        codes
            .iter()
            .all(|c| c.starts_with("LAUNCH") && c.len() == 12 && !c.contains('-')),
        "{codes:?}"
    );
    assert_eq!(made["batch"]["prefix"], "LAUNCH");
    let batch = made["batch"]["id"].as_str().unwrap().to_owned();

    // No plain code anywhere in the database.
    let mut conn = w.db.conn().await;
    let dump: String = sqlx::query_scalar(
        "SELECT coalesce(string_agg(t::text, ' '), '') FROM (
             SELECT row_to_json(r)::text AS t FROM redeem_codes r
             UNION ALL SELECT row_to_json(b)::text FROM code_batches b
             UNION ALL SELECT row_to_json(a)::text FROM audit_log a) x",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    for c in &codes {
        let body = c.trim_start_matches("LAUNCH");
        assert!(
            !dump.contains(body) && !dump.contains(c.as_str()),
            "{c} stored in plain text"
        );
    }

    // Happy path, typed sloppily.
    let sloppy = {
        let c = codes[0].to_lowercase();
        format!("{} {}-{}", &c[..4], &c[4..8], &c[8..])
    };
    let r = w.gql(Some(&alice), REDEEM, json!({ "code": sloppy })).await;
    assert_eq!(r["data"]["redeemCode"]["name"], "Launch", "{r}");
    assert_eq!(r["data"]["redeemCode"]["badges"][0]["id"], badge.as_str());
    assert_eq!(
        w.sources(alice.id)
            .await
            .iter()
            .filter(|(s, _)| s == "code")
            .count(),
        2
    );
    let r = w
        .gql(Some(&alice), "{ myCosmetics { badges { id } } }", json!({}))
        .await;
    assert_eq!(r["data"]["myCosmetics"]["badges"][0]["id"], badge.as_str());
    // The same code again, and another code giving nothing new.
    assert_eq!(
        code(
            &w.gql(Some(&alice), REDEEM, json!({ "code": codes[0] }))
                .await
        ),
        "already_redeemed"
    );
    assert_eq!(
        code(
            &w.gql(Some(&alice), REDEEM, json!({ "code": codes[1] }))
                .await
        ),
        "already_owned"
    );
    // Used up: one use per code by default.
    assert_eq!(
        code(&w.gql(Some(&bob), REDEEM, json!({ "code": codes[0] })).await),
        "code_used_up"
    );
    // Expired.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE code_batches SET expires_at = now() - interval '1 minute'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        code(&w.gql(Some(&bob), REDEEM, json!({ "code": codes[1] })).await),
        "code_expired"
    );
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE code_batches SET expires_at = NULL")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    // Disabled.
    let r = w
        .gql(Some(&manager), DISABLE_BATCH, json!({ "id": batch }))
        .await;
    assert!(
        r["data"]["disableCodeBatch"]["disabledAt"].is_string(),
        "{r}"
    );
    assert_eq!(
        code(&w.gql(Some(&bob), REDEEM, json!({ "code": codes[1] })).await),
        "code_disabled"
    );
    let list = w.gql(Some(&manager), BATCHES, json!({})).await;
    assert_eq!(list["data"]["codeBatches"]["items"][0]["redemptions"], 1);

    // Checks on a batch.
    for (bad, expect) in [
        (
            json!({ "name": "x", "prefix": "A-B", "count": 1, "badgeIds": [badge] }),
            "bad_prefix",
        ),
        (
            json!({ "name": "x", "prefix": "AB", "count": 1001, "badgeIds": [badge] }),
            "bad_count",
        ),
        (
            json!({ "name": "x", "prefix": "AB", "count": 1, "usesPerCode": 0, "badgeIds": [badge] }),
            "bad_uses",
        ),
        (
            json!({ "name": "x", "prefix": "AB", "count": 1 }),
            "bad_cosmetics",
        ),
        (
            json!({ "name": "x", "prefix": "AB", "count": 1, "badgeIds": [badge], "expiresAt": "2020-01-01T00:00:00Z" }),
            "bad_time",
        ),
    ] {
        assert_eq!(
            code(
                &w.gql(Some(&manager), CREATE_BATCH, json!({ "input": bad }))
                    .await
            ),
            expect
        );
    }
    assert_eq!(w.audit_count("code_batch.created").await, 1);
    assert_eq!(w.audit_count("code_batch.disabled").await, 1);
    assert_eq!(w.audit_count("code.redeemed").await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn codes_of_an_item_with_many_uses() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let r = w
        .gql(
            Some(&owner),
            CREATE_BATCH,
            json!({ "input": { "name": "Stream", "prefix": "LIVE", "count": 1, "usesPerCode": 2, "itemId": item["id"] } }),
        )
        .await;
    let the_code = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(r["data"]["createCodeBatch"]["batch"]["itemId"], item["id"]);
    let (a, b, c) = (w.user("71").await, w.user("72").await, w.user("73").await);
    for u in [&a, &b] {
        let r = w.gql(Some(u), REDEEM, json!({ "code": the_code })).await;
        assert_eq!(
            r["data"]["redeemCode"]["badges"][0]["id"],
            badge.as_str(),
            "{r}"
        );
    }
    assert_eq!(
        code(&w.gql(Some(&c), REDEEM, json!({ "code": the_code })).await),
        "code_used_up"
    );
    w.db.close().await;
}

#[tokio::test]
async fn wrong_codes_lock_out_the_account_and_the_ip() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let r = w
        .gql(
            Some(&owner),
            CREATE_BATCH,
            json!({ "input": { "name": "x", "prefix": "X", "count": 1, "usesPerCode": 100, "badgeIds": [badge] } }),
        )
        .await;
    let good = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();

    // Five wrong codes lock the account, even for the right one.
    let guesser = w.user("81").await;
    for _ in 0..5 {
        let r = w
            .gql(
                Some(&guesser),
                REDEEM,
                json!({ "code": "X-AAAA-BBBB-CCCC-DDDD" }),
            )
            .await;
        assert_eq!(code(&r), "bad_code");
    }
    assert_eq!(
        code(&w.gql(Some(&guesser), REDEEM, json!({ "code": good })).await),
        "locked_out"
    );
    // Twenty from one IP (here every test request comes from 127.0.0.1) lock it for everyone
    // there. 5 + 4 + 4 + 4 + 3 = 20.
    for (n, tries) in [("82", 4), ("83", 4), ("84", 4), ("85", 3)] {
        let u = w.user(n).await;
        for _ in 0..tries {
            assert_eq!(
                code(&w.gql(Some(&u), REDEEM, json!({ "code": "nope" })).await),
                "bad_code"
            );
        }
    }
    let fresh = w.user("86").await;
    assert_eq!(
        code(&w.gql(Some(&fresh), REDEEM, json!({ "code": good })).await),
        "locked_out"
    );
    w.db.close().await;
}

#[tokio::test]
async fn wrong_codes_sent_at_once_are_all_counted() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let good = w.code_for(&owner, &[&badge], 100).await;
    let guesser = w.user("87").await;
    let wrong = || {
        w.gql(
            Some(&guesser),
            REDEEM,
            json!({ "code": "X-AAAA-BBBB-CCCC-DDDD" }),
        )
    };
    let tries = futures_util::future::join_all((0..12).map(|_| wrong())).await;
    let looked_up = tries.iter().filter(|r| code(r) == "bad_code").count();
    let refused = tries.iter().filter(|r| code(r) == "locked_out").count();
    assert_eq!((looked_up, refused), (5, 7), "{tries:?}");

    // A code that exists isn't held against anyone: after four wrong ones it still works, and
    // the fifth wrong one is the last.
    let fan = w.user("88").await;
    let redeem = |c: &str| w.gql(Some(&fan), REDEEM, json!({ "code": c }));
    for _ in 0..4 {
        assert_eq!(code(&redeem("nope").await), "bad_code");
    }
    let r = redeem(&good).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(code(&redeem("nope").await), "bad_code");
    assert_eq!(code(&redeem(&good).await), "locked_out");
    w.db.close().await;
}

#[tokio::test]
async fn payments_that_dont_match_their_order_are_not_fulfilled() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("91").await;
    let badge = w.badge("Rare").await;
    let item = w
        .item(&owner, bundle_input("Expensive", &[&badge], &[]))
        .await;
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    let txn = r["data"]["startCheckout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let order = r["data"]["startCheckout"]["order"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pending = || async {
        w.gql(Some(&buyer), ORDER, json!({ "id": order })).await["data"]["order"]["status"].clone()
    };

    // Less than the price, no amount, or another currency: not ours to fulfil.
    for (n, field, value) in [
        (1, "amount_total", json!(498)),
        (2, "amount_total", Value::Null),
        (3, "currency", json!("usd")),
    ] {
        w.stripe.finish(&txn, 594);
        w.stripe.set(&txn, field, value);
        let told = w.told_paid(&format!("evt_m{n}"), &txn).await;
        assert_eq!(told, StatusCode::OK);
        assert_eq!(pending().await, "PENDING");
    }
    w.stripe.set(&txn, "currency", json!("eur"));
    let why: Vec<Value> = w.audits("shop.order_mismatch").await;
    let why: Vec<&str> = why.iter().map(|a| a["why"].as_str().unwrap()).collect();
    assert_eq!(
        why,
        ["less than the price", "no amount", "another currency"]
    );
    assert!(w.sources(buyer.id).await.is_empty());

    // A checkout we never made, tagged with our order: ignored, even for a failed order.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE shop_orders SET status = 'failed'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let tag = json!({ "cyex_tv_order_id": order });
    w.stripe.set("cs_someone_elses", "metadata", tag);
    assert_eq!(w.pay("evt_m5", "cs_someone_elses").await, StatusCode::OK);
    // A failed order isn't fulfilled even by its own checkout.
    assert_eq!(w.pay("evt_m6", &txn).await, StatusCode::OK);
    assert_eq!(pending().await, "FAILED");
    assert!(w.sources(buyer.id).await.is_empty());

    // A refund that arrives before its order is paid is answered 503, so Stripe sends it again;
    // once the order is paid, the same event goes through.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE shop_orders SET status = 'pending'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        w.given_back("evt_m7", &txn, 594).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(w.pay("evt_m8", &txn).await, StatusCode::OK);
    assert_eq!(pending().await, "PAID");
    assert_eq!(w.sources(buyer.id).await.len(), 1);
    assert_eq!(w.given_back("evt_m7", &txn, 594).await, StatusCode::OK);
    assert_eq!(pending().await, "REFUNDED");
    assert!(w.sources(buyer.id).await.is_empty());
    w.db.close().await;
}

// Hardening (B1-B3, M1-M3, L1): each of these fails without its fix.

impl World {
    async fn sql(&self, query: &str) {
        let mut conn = self.db.conn().await;
        sqlx::query(query).execute(&mut *conn).await.unwrap();
    }

    /// Starts a checkout that has to work; gives the transaction and the order.
    async fn checkout(&self, by: &User, item: &Value, recipient: Option<&str>) -> (String, String) {
        let mut vars = json!({ "itemId": item["id"] });
        if let Some(login) = recipient {
            vars["recipient"] = json!({ "platform": "TWITCH", "login": login });
        }
        let r = self.gql(Some(by), CHECKOUT, vars).await;
        let c = &r["data"]["startCheckout"];
        assert!(r["errors"].is_null(), "{r}");
        (
            c["transactionId"].as_str().unwrap().to_owned(),
            c["order"]["id"].as_str().unwrap().to_owned(),
        )
    }

    /// An order `buyer` paid through `provider` some time ago, with its badge given.
    async fn paid_before(
        &self,
        buyer: &User,
        item: &Value,
        badge: &str,
        provider: &str,
        txn: &str,
    ) -> String {
        let order = ids::new_id();
        let b = buyer.id;
        let item = ids::from_text(item["id"].as_str().unwrap()).unwrap();
        let badge = ids::from_text(badge).unwrap();
        self.sql(&format!(
            "INSERT INTO shop_orders (id, account_id, recipient_id, item_id, item_name, status,
                                      amount_cents, currency, provider, provider_transaction_id,
                                      provider_order_id, paid_total_cents, paid_currency, paid_at)
             VALUES ('{order}', '{b}', '{b}', '{item}', 'Starter', 'paid', 499, 'EUR',
                     '{provider}', '{txn}', '{}', 594, 'EUR', now())",
            payment_of(txn)
        ))
        .await;
        self.sql(&format!(
            "INSERT INTO badge_entitlements (account_id, badge_id, source, reason, order_id)
             VALUES ('{b}', '{badge}', 'purchase', 'Order', '{order}')"
        ))
        .await;
        self.sql(&format!(
            "INSERT INTO shop_order_entitlements (order_id, account_id, kind, cosmetic_id)
             VALUES ('{order}', '{b}', 'badge', '{badge}')"
        ))
        .await;
        ids::to_text(order)
    }

    async fn status(&self, order: &str) -> String {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT status FROM shop_orders WHERE id = $1")
            .bind(ids::from_text(order).unwrap())
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    /// The `after_json` of each audit row with this action, oldest first.
    async fn audits(&self, action: &str) -> Vec<Value> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(
            "SELECT coalesce(after_json, 'null'::jsonb) FROM audit_log WHERE action = $1 ORDER BY id",
        )
        .bind(action)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }

    async fn notes(&self, account: Uuid) -> Vec<(String, Value)> {
        let mut conn = self.db.conn().await;
        sqlx::query_as("SELECT kind, payload FROM notifications WHERE account_id = $1 ORDER BY id")
            .bind(account)
            .fetch_all(&mut *conn)
            .await
            .unwrap()
    }

    /// Owned cosmetic IDs, sorted.
    async fn owned(&self, account: Uuid) -> Vec<String> {
        let mut conn = self.db.conn().await;
        let mut out: Vec<String> = sqlx::query_scalar::<_, Uuid>(
            "SELECT badge_id FROM badge_entitlements WHERE account_id = $1
             UNION ALL SELECT paint_id FROM paint_entitlements WHERE account_id = $1",
        )
        .bind(account)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
        .into_iter()
        .map(ids::to_text)
        .collect();
        out.sort();
        out
    }

    async fn code_for(&self, by: &User, badges: &[&str], uses: u32) -> String {
        let r = self
            .gql(
                Some(by),
                CREATE_BATCH,
                json!({ "input": { "name": "Giveaway", "prefix": "GIVE", "count": 1, "usesPerCode": uses, "badgeIds": badges } }),
            )
            .await;
        r["data"]["createCodeBatch"]["codes"][0]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }
}

fn sorted(ids: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
    v.sort();
    v
}

#[tokio::test]
async fn refunding_one_order_keeps_what_other_orders_and_codes_cover() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("101").await;
    let refunder = w.staff("102", &["shop.orders", "shop.refund"]).await;
    let (a, b, c, d) = (
        w.badge("A").await,
        w.badge("B").await,
        w.badge("C").await,
        w.badge("D").await,
    );
    let x = w.item(&owner, bundle_input("X", &[&a, &b], &[])).await;
    let y = w.item(&owner, bundle_input("Y", &[&b, &c], &[])).await;
    let (tx_x, order_x) = w.checkout(&buyer, &x, None).await;
    assert_eq!(w.pay("evt_x", &tx_x).await, StatusCode::OK);
    let (tx_y, order_y) = w.checkout(&buyer, &y, None).await;
    assert_eq!(w.pay("evt_y", &tx_y).await, StatusCode::OK);
    assert_eq!(w.owned(buyer.id).await, sorted(&[&a, &b, &c]));

    // Refunding X takes a back; b stays, because Y covers it, and now names Y.
    let r = w
        .gql(Some(&refunder), REFUND, json!({ "id": order_x }))
        .await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert_eq!(w.owned(buyer.id).await, sorted(&[&b, &c]));
    let y_uuid = ids::from_text(&order_y).unwrap();
    let mut conn = w.db.conn().await;
    let b_order: Option<Uuid> = sqlx::query_scalar(
        "SELECT order_id FROM badge_entitlements WHERE account_id = $1 AND badge_id = $2",
    )
    .bind(buyer.id)
    .bind(ids::from_text(&b).unwrap())
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(b_order, Some(y_uuid));

    // A code that gives c (and d) covers c from now on: refunding Y takes only b.
    let the_code = w.code_for(&owner, &[&c, &d], 1).await;
    let r = w
        .gql(Some(&buyer), REDEEM, json!({ "code": the_code }))
        .await;
    assert_eq!(
        r["data"]["redeemCode"]["badges"][0]["id"],
        d.as_str(),
        "{r}"
    );
    let r = w
        .gql(Some(&refunder), REFUND, json!({ "id": order_y }))
        .await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert_eq!(w.owned(buyer.id).await, sorted(&[&c, &d]));
    let sources: Vec<String> = w
        .sources(buyer.id)
        .await
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    assert!(sources.iter().all(|s| s == "code"), "{sources:?}");

    // Notifications: granted with source purchase (a, b; then c), taken back (a; then b), and
    // the code's d with source code.
    let notes = w.notes(buyer.id).await;
    let of = |kind: &str, source: &str| {
        notes
            .iter()
            .filter(|(k, p)| k == kind && p["source"] == source)
            .count()
    };
    assert_eq!(of("cosmetic.granted", "purchase"), 3, "{notes:?}");
    assert_eq!(of("cosmetic.revoked", "purchase"), 2, "{notes:?}");
    assert_eq!(of("cosmetic.granted", "code"), 1, "{notes:?}");
    let revoked: Vec<&Value> = notes
        .iter()
        .filter(|(k, _)| k == "cosmetic.revoked")
        .map(|(_, p)| p)
        .collect();
    assert_eq!(revoked[0]["cosmetic_id"], a.as_str());
    assert_eq!(revoked[0]["order_id"], order_x.as_str());
    assert_eq!(revoked[0]["name"], "A");
    // The staff reason is a staff note, not in the buyer's notification.
    assert!(
        !notes
            .iter()
            .any(|(_, p)| p.to_string().contains("asked by the buyer"))
    );

    // The export lists both orders and the code (no product ID, no staff note).
    let r = w.site_gql(&buyer, "mutation { exportMyData }").await;
    let text = r["data"]["exportMyData"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    let doc: Value = serde_json::from_str(text).unwrap();
    let orders = doc["orders"].as_array().unwrap();
    assert_eq!(orders.len(), 2);
    assert!(
        orders
            .iter()
            .all(|o| o["status"] == "refunded" && o["as_buyer"] == true)
    );
    assert!(
        orders
            .iter()
            .any(|o| o["provider_transaction_id"] == tx_x.as_str())
    );
    assert_eq!(doc["code_redemptions"].as_array().unwrap().len(), 1);
    assert_eq!(doc["code_redemptions"][0]["batch_name"], "Giveaway");
    assert!(!text.contains(PRODUCT) && !text.contains("asked by the buyer"));
    assert!(!text.contains(&the_code));
    w.db.close().await;
}

#[tokio::test]
async fn payments_that_give_nothing_are_audited() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("111").await;
    let friend = w.user("112").await;
    let other = w.user("113").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;

    // (a) Ran out at Stripe, then paid anyway: nothing given, audited with the transaction.
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let gone = json!({ "id": txn });
    assert_eq!(
        w.hook("evt_c1", "checkout.session.expired", gone).await,
        StatusCode::OK
    );
    assert_eq!(w.pay("evt_c2", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "failed");
    assert!(w.owned(buyer.id).await.is_empty());
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["provider_transaction_id"], txn.as_str());
    assert_eq!(rows[0]["status"], "failed");
    assert_eq!(rows[0]["reason"], "order_failed_canceled");

    // An order we failed ourselves (expired) still takes a late payment.
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    w.sql(&format!(
        "UPDATE shop_orders SET status = 'failed', failed_reason = 'expired' WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    assert_eq!(w.pay("evt_c3", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));

    // (b) A gift whose recipient deleted their account before paying: paid, nothing granted to
    // the deleted account, audited.
    let (txn, order) = w.checkout(&buyer, &item, Some("user112")).await;
    w.sql(&format!(
        "UPDATE accounts SET deleted_at = now() WHERE id = '{}'",
        friend.id
    ))
    .await;
    assert_eq!(w.pay("evt_c4", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "paid");
    assert!(w.owned(friend.id).await.is_empty());
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["reason"], "recipient_deleted");
    assert_eq!(rows[1]["provider_transaction_id"], txn.as_str());

    // A recipient that is gone entirely (NULL).
    let (txn, order) = w.checkout(&other, &item, None).await;
    w.sql(&format!(
        "UPDATE shop_orders SET recipient_id = NULL WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    assert_eq!(w.pay("evt_c5", &txn).await, StatusCode::OK);
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2]["reason"], "recipient_gone");

    // Two checkouts for the same recipient paid one after the other (a gift and their own):
    // the second gives nothing new, audited.
    let late = w.user("114").await;
    let (t1, o1) = w.checkout(&late, &item, None).await;
    let (t2, o2) = w.checkout(&other, &item, Some("user114")).await;
    assert_eq!(w.pay("evt_c6", &t1).await, StatusCode::OK);
    assert_eq!(w.status(&o1).await, "paid");
    assert_eq!(w.pay("evt_c7", &t2).await, StatusCode::OK);
    assert_eq!(w.status(&o2).await, "paid");
    let rows = w.audits("shop.order_paid_no_grant").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["provider_transaction_id"], t2.as_str());
    w.db.close().await;
}

#[tokio::test]
async fn a_transaction_that_cant_be_saved_is_retried_then_audited_with_its_id() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("121").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    // Saving a transaction ID fails while the sequence is at or under the budget.
    for q in [
        "CREATE SEQUENCE test_txn_fail",
        "CREATE TABLE test_txn_budget (n bigint NOT NULL)",
        "INSERT INTO test_txn_budget VALUES (1)",
        "CREATE FUNCTION test_txn_fail() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF NEW.provider_transaction_id IS DISTINCT FROM OLD.provider_transaction_id
              AND nextval('test_txn_fail') <= (SELECT n FROM test_txn_budget) THEN
             RAISE EXCEPTION 'test: saving the transaction fails';
           END IF;
           RETURN NEW;
         END $$",
        "CREATE TRIGGER test_txn_fail BEFORE UPDATE ON shop_orders
         FOR EACH ROW EXECUTE FUNCTION test_txn_fail()",
    ] {
        w.sql(q).await;
    }

    // One failure: the retry saves it.
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.status(&order).await, "pending");
    assert_eq!(w.pay("evt_s1", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "paid");

    // Always failing: the checkout fails, and the audit row has Stripe's checkout ID.
    w.sql("UPDATE test_txn_budget SET n = 1000000").await;
    let gift_to = w.user("122").await;
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT,
            json!({ "itemId": item["id"], "recipient": { "platform": "TWITCH", "login": "user122" } }),
        )
        .await;
    assert_eq!(code(&r), "checkout_failed", "{r}");
    let rows = w.audits("shop.checkout_failed").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["reason"], "transaction_not_saved");
    let lost = rows[0]["provider_transaction_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(lost.starts_with("cs_test"), "{lost}");
    let mut conn = w.db.conn().await;
    let (lost_order, status): (Uuid, String) =
        sqlx::query_as("SELECT id, status FROM shop_orders WHERE recipient_id = $1")
            .bind(gift_to.id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    drop(conn);
    assert_eq!(status, "failed");
    // If it is paid anyway, it isn't fulfilled from its metadata; staff see it.
    let tag = w.stripe.sessions.lock().unwrap()[&lost]["metadata"]["cyex_tv_order_id"].clone();
    assert_eq!(tag, ids::to_text(lost_order));
    assert_eq!(w.pay("evt_s2", &lost).await, StatusCode::OK);
    assert!(w.owned(gift_to.id).await.is_empty());
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["reason"], "transaction_not_saved");
    let paid = &rows[0]["provider_transaction_id"];
    assert_eq!(paid["checkout_id"], lost.as_str(), "{paid}");
    assert_eq!(paid["total_amount"], 594);
    w.db.close().await;
}

#[tokio::test]
async fn checkout_reads_the_item_again_under_its_lock() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("131").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let item_id = ids::from_text(item["id"].as_str().unwrap()).unwrap();

    // Staff hold the item's row and change it while the checkout waits for the lock.
    let change = |set: &'static str| {
        let pool = w.db.pool.clone();
        async move {
            let mut tx = pool.begin().await.unwrap();
            sqlx::query("SELECT 1 FROM shop_items WHERE id = $1 FOR UPDATE")
                .bind(item_id)
                .execute(&mut *tx)
                .await
                .unwrap();
            (tx, set)
        }
    };
    let finish = |tx: sqlx::Transaction<'static, sqlx::Postgres>, set: &'static str| async move {
        let mut tx = tx;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        sqlx::query(&format!("UPDATE shop_items SET {set} WHERE id = $1"))
            .bind(item_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    };

    // A new price: Stripe gets the locked row's, and the order stores it.
    let (tx, set) = change("price_cents = 599").await;
    let (r, ()) = tokio::join!(
        w.gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] })),
        finish(tx, set)
    );
    assert!(r["errors"].is_null(), "{r}");
    let asked = w.stripe.asked(SESSIONS);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["line_items[0][price_data][unit_amount]"], "599");
    let order = r["data"]["startCheckout"]["order"]["id"].as_str().unwrap();
    let mut conn = w.db.conn().await;
    let stored: i32 = sqlx::query_scalar("SELECT amount_cents FROM shop_orders WHERE id = $1")
        .bind(ids::from_text(order).unwrap())
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(stored, 599);

    // Hidden while the checkout waited: it can't be bought.
    let other = w.user("132").await;
    let calls = w.stripe.calls.lock().unwrap().len();
    let (tx, set) = change("visible = false").await;
    let (r, ()) = tokio::join!(
        w.gql(Some(&other), CHECKOUT, json!({ "itemId": item["id"] })),
        finish(tx, set)
    );
    assert_eq!(code(&r), "item_unavailable", "{r}");
    assert_eq!(w.stripe.calls.lock().unwrap().len(), calls);
    let mut conn = w.db.conn().await;
    let theirs: i64 = sqlx::query_scalar("SELECT count(*) FROM shop_orders WHERE account_id = $1")
        .bind(other.id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(theirs, 0);
    w.db.close().await;
}

#[tokio::test]
async fn one_pending_order_per_buyer_item_and_recipient() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("141").await;
    let badge = w.badge("Early").await;
    let mut input = bundle_input("Limited", &[&badge], &[]);
    input["stockLimit"] = json!(2);
    let item = w.item(&owner, input).await;

    // Asking again hands out the same order and checkout; Stripe is asked once.
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let (txn2, order2) = w.checkout(&buyer, &item, None).await;
    assert_eq!((&txn2, &order2), (&txn, &order));
    assert_eq!(w.stripe.calls.lock().unwrap().len(), 1);
    // So the buyer holds one copy, not two.
    let list = w.gql(None, ITEMS, json!({})).await;
    assert_eq!(list["data"]["shopItems"][0]["stockLeft"], 1);

    // While another request is still making the transaction: busy.
    let order_uuid = ids::from_text(&order).unwrap();
    w.sql(&format!(
        "UPDATE shop_orders SET provider_transaction_id = NULL WHERE id = '{order_uuid}'"
    ))
    .await;
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "checkout_busy", "{r}");
    w.sql(&format!(
        "UPDATE shop_orders SET provider_transaction_id = '{txn}' WHERE id = '{order_uuid}'"
    ))
    .await;

    // Once its hold ran out, a new checkout replaces it. Stripe refuses to close the old one
    // here (it was just paid), so its late payment is still taken.
    w.sql(&format!(
        "UPDATE shop_orders SET created_at = now() - interval '2 hours' WHERE id = '{order_uuid}'"
    ))
    .await;
    w.stripe.finish(&txn, 594);
    let (txn3, order3) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.stripe.closed(), std::slice::from_ref(&txn));
    let mut conn = w.db.conn().await;
    let named: Vec<(String, String, Value)> = sqlx::query_as(
        "SELECT target_kind, target_id, after_json FROM audit_log
          WHERE action = 'shop.transaction_cancel_failed'",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(named.len(), 1, "{named:?}");
    let (kind, target, after) = &named[0];
    assert_eq!((kind.as_str(), target), ("shop_order", &order));
    assert_eq!(after["provider_transaction_id"], txn.as_str());
    assert_eq!(after["reason"], "replaced");
    assert_ne!(order3, order);
    assert_eq!(w.status(&order).await, "failed");
    assert_eq!(w.audit_count("shop.order_replaced").await, 1);
    let mut conn = w.db.conn().await;
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM shop_orders WHERE account_id = $1 AND status = 'pending'",
    )
    .bind(buyer.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(pending, 1);

    // The old tab is paid after all: taken (late payment); the new one then gives nothing new.
    assert_eq!(w.pay("evt_p1", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));
    assert_eq!(w.pay("evt_p2", &txn3).await, StatusCode::OK);
    assert_eq!(w.audit_count("shop.order_paid_no_grant").await, 1);
    // Two sold of two: nothing oversold yet.
    assert_eq!(w.audit_count("shop.order_oversold").await, 0);

    // A pending order whose hold ran out lets another buyer take the copy; when it is paid
    // late, it gives nothing, and Stripe is asked to refund it.
    let mut input = bundle_input("One", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let one = w.item(&owner, input).await;
    let slow = w.user("142").await;
    let quick = w.user("143").await;
    let (slow_txn, slow_order) = w.checkout(&slow, &one, None).await;
    w.sql(&format!(
        "UPDATE shop_orders SET created_at = now() - interval '2 hours' WHERE id = '{}'",
        ids::from_text(&slow_order).unwrap()
    ))
    .await;
    let (quick_txn, quick_order) = w.checkout(&quick, &one, None).await;
    assert_eq!(w.pay("evt_p3", &quick_txn).await, StatusCode::OK);
    assert_eq!(w.status(&quick_order).await, "paid");
    assert_eq!(w.pay("evt_p4", &slow_txn).await, StatusCode::OK);
    assert_eq!(w.status(&slow_order).await, "refunded");
    assert!(w.owned(slow.id).await.is_empty());
    assert_eq!(w.owned(quick.id).await, std::slice::from_ref(&badge));
    assert_eq!(w.audit_count("shop.order_oversold").await, 0);
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["reason"], "sold_out");
    let asked = w.stripe.asked(REFUNDS);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["payment_intent"], payment_of(&slow_txn));
    assert!(!asked[0].contains_key("amount"));
    let notes = w.notes(slow.id).await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].0, "order.sold_out");
    assert_eq!(notes[0].1["name"], "One");
    // Stripe's own word on that refund changes nothing more.
    assert_eq!(w.given_back("evt_p5", &slow_txn, 594).await, StatusCode::OK);
    assert_eq!(w.audit_count("shop.order_refunded").await, 1);
    w.db.close().await;
}

impl World {
    /// An item with one copy, a checkout of it whose hold ran out, and another buyer's.
    async fn two_after_one_copy(&self, owner: &User, slow: &User, quick: &User) -> [String; 4] {
        let badge = self.badge("Last").await;
        let mut input = bundle_input("Last", &[&badge], &[]);
        input["stockLimit"] = json!(1);
        let item = self.item(owner, input).await;
        let (slow_txn, slow_order) = self.checkout(slow, &item, None).await;
        self.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
            .await;
        let (quick_txn, quick_order) = self.checkout(quick, &item, None).await;
        [slow_txn, slow_order, quick_txn, quick_order]
    }

    async fn copies_sold(&self) -> i64 {
        let mut conn = self.db.conn().await;
        let item: Uuid = sqlx::query_scalar("SELECT id FROM shop_items WHERE name = 'Last'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        shop::sold(&mut conn, item).await.unwrap()
    }
}

#[tokio::test]
async fn a_payment_within_its_hold_always_gets_its_copy() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Pair").await;
    let mut input = bundle_input("Pair", &[&badge], &[]);
    input["stockLimit"] = json!(2);
    let item = w.item(&owner, input).await;
    let buyers = [w.user("144").await, w.user("145").await];
    let mut orders = Vec::new();
    for buyer in &buyers {
        orders.push(w.checkout(buyer, &item, None).await);
    }
    // Staff lowering the limit under running checkouts doesn't take their copies away.
    w.sql("UPDATE shop_items SET stock_limit = 1").await;
    for (n, (txn, order)) in orders.iter().enumerate() {
        let paid = polar_order(txn, order, &format!("polar_in_time{n}"), 499);
        assert_eq!(
            w.polar_hook(&format!("in_time{n}"), "order.paid", paid)
                .await,
            StatusCode::OK
        );
        assert_eq!(w.status(order).await, "paid");
        assert_eq!(w.owned(buyers[n].id).await.len(), 1);
    }
    assert!(w.polar_calls("/v1/refunds/").await.is_empty());
    let rows = w.audits("shop.order_oversold").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0]["stock_limit"].as_i64(), rows[0]["sold"].as_i64()),
        (Some(1), Some(2))
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_late_payment_of_a_sold_out_item_is_refunded_and_takes_no_copy() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let (slow, quick) = (w.user("146").await, w.user("147").await);
    let [slow_txn, slow_order, quick_txn, quick_order] =
        w.two_after_one_copy(&owner, &slow, &quick).await;
    // Polar refuses the refund: the order is paid again, for staff, and holds no copy.
    *w.polar.refund_error.lock().unwrap() = Some("RequestValidationError".into());
    *w.polar.refund_status.lock().unwrap() = Some(422);
    let late = polar_order(&slow_txn, &slow_order, "polar_late", 594);
    assert_eq!(
        w.polar_hook("late", "order.paid", late).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&slow_order).await, "paid");
    assert!(w.owned(slow.id).await.is_empty());
    // The buyer's page tells it from a purchase that gave something.
    for (buyer, order, sold_out) in [(&slow, &slow_order, true), (&quick, &quick_order, false)] {
        let ask = "query($id: String!) { order(id: $id) { soldOut } }";
        let r = w.gql(Some(buyer), ask, json!({ "id": order })).await;
        assert_eq!(r["data"]["order"]["soldOut"], sold_out, "{r}");
    }
    let failed = w.audits("shop.refund_failed").await;
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["outcome"], "refused");
    assert_eq!(w.copies_sold().await, 0);
    let asked = w.polar_calls("/v1/refunds/").await;
    assert_eq!(asked[0]["order_id"], "polar_late");
    assert_eq!(asked[0]["amount"], 594);
    // The other buyer's checkout is untouched by it.
    let paid = polar_order(&quick_txn, &quick_order, "polar_quick", 499);
    assert_eq!(
        w.polar_hook("quick", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(quick.id).await.len(), 1);
    assert_eq!(w.copies_sold().await, 1);
    // Staff refund it once Polar takes it.
    *w.polar.refund_error.lock().unwrap() = None;
    let r = w
        .gql(Some(&owner), REFUND, json!({ "id": slow_order }))
        .await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert_eq!(w.copies_sold().await, 1);
    w.db.close().await;
}

/// Polar is away when the item turns out to be sold out: the refund is sent until it gets through.
#[tokio::test]
async fn a_sold_out_refund_that_did_not_get_through_is_sent_again() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let (slow, quick) = (w.user("146").await, w.user("147").await);
    let [slow_txn, slow_order, ..] = w.two_after_one_copy(&owner, &slow, &quick).await;
    *w.polar.refund_error.lock().unwrap() = Some("Internal".into());
    *w.polar.refund_status.lock().unwrap() = Some(500);
    let late = polar_order(&slow_txn, &slow_order, "polar_away", 594);
    assert_eq!(
        w.polar_hook("away", "order.paid", late).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&slow_order).await, "refund_requested");
    // The clean-up for staff refunds that got stuck leaves it alone, and it isn't due yet.
    let mut conn = w.db.conn().await;
    let soon = Utc::now() + Duration::minutes(1);
    let reverted = shop::revert_refund_requests(&mut conn, soon, 10)
        .await
        .unwrap();
    assert!(reverted.is_empty());
    drop(conn);
    cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);

    let later = "UPDATE shop_orders SET updated_at = now() - interval '10 minutes'";
    w.sql(later).await;
    cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 2);
    assert_eq!(w.status(&slow_order).await, "refund_requested");
    // A key that is wrong or may not refund says nothing about the payment: it stays due.
    *w.polar.refund_status.lock().unwrap() = Some(403);
    w.sql(later).await;
    cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 3);
    assert_eq!(w.status(&slow_order).await, "refund_requested");
    *w.polar.refund_error.lock().unwrap() = None;
    w.sql(later).await;
    cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
    assert_eq!(w.status(&slow_order).await, "refunded");
    // Done: nothing more is sent.
    w.sql(later).await;
    cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 4);
    w.db.close().await;
}

/// The hold is judged by when the buyer paid, not by when the provider told us.
#[tokio::test]
async fn a_payment_made_in_time_gets_its_copy_however_late_it_is_told() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let (slow, quick) = (w.user("146").await, w.user("147").await);
    let [slow_txn, slow_order, ..] = w.two_after_one_copy(&owner, &slow, &quick).await;
    let mut paid = polar_order(&slow_txn, &slow_order, "polar_told_late", 499);
    paid["created_at"] = json!((Utc::now() - Duration::minutes(90)).to_rfc3339());
    assert_eq!(
        w.polar_hook("told_late", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&slow_order).await, "paid");
    assert_eq!(w.owned(slow.id).await.len(), 1);
    assert!(w.polar_calls("/v1/refunds/").await.is_empty());
    w.db.close().await;
}

/// The old checkout's page still works after a new checkout replaced it: the copy the new one
/// holds is the buyer's own.
#[tokio::test]
async fn a_replaced_checkout_paid_late_takes_the_copy_of_the_new_one() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("146").await;
    let badge = w.badge("Last").await;
    let mut input = bundle_input("Last", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let item = w.item(&owner, input).await;
    let (old_txn, old_order) = w.checkout(&buyer, &item, None).await;
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    let (_, new_order) = w.checkout(&buyer, &item, None).await;
    assert_ne!(old_order, new_order);
    let paid = polar_order(&old_txn, &old_order, "polar_old_page", 499);
    assert_eq!(
        w.polar_hook("old_page", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&old_order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, [badge]);
    assert!(w.polar_calls("/v1/refunds/").await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn a_gift_that_had_sold_out_is_not_shown_to_its_recipient() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let (giver, quick) = (w.user("146").await, w.user("147").await);
    let friend = w.user("148").await;
    let badge = w.badge("Last").await;
    let mut input = bundle_input("Last", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let item = w.item(&owner, input).await;
    let (txn, order) = w.checkout(&giver, &item, Some("user148")).await;
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    w.checkout(&quick, &item, None).await;
    let paid = polar_order(&txn, &order, "polar_gift_late", 499);
    assert_eq!(
        w.polar_hook("gift_late", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "refunded");
    let one = "query($id: String!) { order(id: $id) { id } }";
    for (who, sees) in [(&giver, 1), (&friend, 0)] {
        let mine = w.gql(Some(who), MY_ORDERS, json!({})).await;
        assert_eq!(mine["data"]["myOrders"]["total"], sees, "{mine}");
        let r = w.gql(Some(who), one, json!({ "id": order })).await;
        assert_eq!(r["data"]["order"].is_object(), sees == 1, "{r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn two_late_payments_of_the_last_copy_at_once_give_it_once() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let (a, b) = (w.user("148").await, w.user("149").await);
    let [a_txn, a_order, b_txn, b_order] = w.two_after_one_copy(&owner, &a, &b).await;
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    let (x, y) = tokio::join!(
        w.polar_hook(
            "both_a",
            "order.paid",
            polar_order(&a_txn, &a_order, "polar_a", 499)
        ),
        w.polar_hook(
            "both_b",
            "order.paid",
            polar_order(&b_txn, &b_order, "polar_b", 499)
        ),
    );
    assert_eq!((x, y), (StatusCode::OK, StatusCode::OK));
    let owners = w.owned(a.id).await.len() + w.owned(b.id).await.len();
    assert_eq!(owners, 1);
    let mut states = [w.status(&a_order).await, w.status(&b_order).await];
    states.sort();
    assert_eq!(states, ["paid", "refunded"]);
    assert_eq!(w.copies_sold().await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn refunds_ask_the_provider_outside_the_lock_and_rejections_are_flagged() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("151").await;
    let refunder = w.staff("152", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[&paint]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.pay("evt_r1", &txn).await, StatusCode::OK);
    let order_uuid = ids::from_text(&order).unwrap();

    // Stripe says it was refunded already: a clear message, and nothing changes.
    *w.stripe.fail.lock().unwrap() = Some("charge_already_refunded".into());
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await.len(), 2);
    assert_eq!(w.audit_count("shop.refund_failed").await, 1);
    *w.stripe.fail.lock().unwrap() = None;

    // While Stripe is asked, the order isn't locked (it shows the refund as requested).
    w.stripe.delay_ms.store(700, Ordering::SeqCst);
    let probe = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let mut tx = w.db.pool.begin().await.unwrap();
        let status: Result<String, sqlx::Error> =
            sqlx::query_scalar("SELECT status FROM shop_orders WHERE id = $1 FOR UPDATE NOWAIT")
                .bind(order_uuid)
                .fetch_one(&mut *tx)
                .await;
        tx.rollback().await.unwrap();
        status
    };
    let (r, during) = tokio::join!(
        w.gql(Some(&refunder), REFUND, json!({ "id": order })),
        probe
    );
    w.stripe.delay_ms.store(0, Ordering::SeqCst);
    assert_eq!(
        during.expect("the order is free while Stripe is asked"),
        "refund_requested"
    );
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert!(w.owned(buyer.id).await.is_empty());
    assert_eq!(w.audit_count("shop.refund_requested").await, 2);

    // The refund fails later: audited, the order is flagged for staff, and the
    // cosmetics stay taken back.
    const STAFF_ORDER: &str = "query($id: String!) { order(id: $id) { status refundRejectedAt } }";
    let staff_view = w
        .gql(Some(&refunder), STAFF_ORDER, json!({ "id": order }))
        .await;
    assert!(staff_view["data"]["order"]["refundRejectedAt"].is_null());
    assert_eq!(w.refund_is("evt_r2", &txn, "failed").await, StatusCode::OK);
    let rows = w.audits("shop.refund_rejected").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["flagged"], true);
    let staff_view = w
        .gql(Some(&refunder), STAFF_ORDER, json!({ "id": order }))
        .await;
    assert!(
        staff_view["data"]["order"]["refundRejectedAt"].is_string(),
        "{staff_view}"
    );
    assert_eq!(staff_view["data"]["order"]["status"], "REFUNDED");
    let buyer_view = w
        .gql(Some(&buyer), STAFF_ORDER, json!({ "id": order }))
        .await;
    assert!(buyer_view["data"]["order"]["refundRejectedAt"].is_null());
    assert!(w.owned(buyer.id).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn redeem_ips_and_webhook_size() {
    let Some(w) = World::with(true, true, PaymentProvider::Stripe).await else {
        return;
    };
    let manager = w.staff("161", &["codes.manage"]).await;
    let viewer = w.user("162").await;
    let badge = w.badge("Early").await;

    // A redeem whose IP isn't known is refused, not counted under a shared "unknown".
    let the_code = w.code_for(&manager, &[&badge], 5).await;
    let r = w
        .gql_from(None, Some(&viewer), REDEEM, json!({ "code": the_code }))
        .await;
    assert_eq!(code(&r), "unknown_client", "{r}");
    let r = w
        .gql(Some(&viewer), REDEEM, json!({ "code": the_code }))
        .await;
    assert_eq!(
        r["data"]["redeemCode"]["badges"][0]["id"],
        badge.as_str(),
        "{r}"
    );

    // The webhooks refuse bodies over their size before reading them: 64 KB from Polar, 256 KB from
    // Stripe, whose events hold whole objects.
    let pad = |kb: usize| json!({ "pad": "x".repeat(kb * 1024) });
    assert_eq!(
        w.polar_hook("big", "x", pad(70)).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(
        w.hook("evt_big", "x", pad(260)).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(w.hook("evt_fits", "x", pad(70)).await, StatusCode::OK);
    w.db.close().await;
}

// Concurrency

#[tokio::test]
async fn two_checkouts_of_the_last_copy() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Rare").await;
    let mut input = bundle_input("Last", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let item = w.item(&owner, input).await;
    let (a, b) = (w.user("171").await, w.user("172").await);
    w.stripe.delay_ms.store(100, Ordering::SeqCst);
    let (ra, rb) = tokio::join!(
        w.gql(Some(&a), CHECKOUT, json!({ "itemId": item["id"] })),
        w.gql(Some(&b), CHECKOUT, json!({ "itemId": item["id"] }))
    );
    let mut outcomes = [
        if ra["errors"].is_null() {
            "ok"
        } else {
            code(&ra)
        },
        if rb["errors"].is_null() {
            "ok"
        } else {
            code(&rb)
        },
    ];
    outcomes.sort_unstable();
    assert_eq!(outcomes, ["ok", "sold_out"], "{ra} {rb}");
    let mut conn = w.db.conn().await;
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM shop_orders WHERE status = 'pending'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    drop(conn);
    assert_eq!(pending, 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_payment_and_a_staff_refund_at_once_stay_consistent() {
    // Through Polar: its webhook asks nobody first, so the two really meet.
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let refunder = w.staff("181", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    for n in 0..6 {
        let buyer = w.user(&format!("18{}", n + 2)).await;
        let (txn, order) = w.checkout(&buyer, &item, None).await;
        let event = format!("race{n}");
        let paid = polar_order(&txn, &order, &format!("polar_race{n}"), 594);
        let (status, r) = tokio::join!(
            w.polar_hook(&event, "order.paid", paid),
            w.gql(Some(&refunder), REFUND, json!({ "id": order }))
        );
        assert_eq!(status, StatusCode::OK);
        let owned = w.owned(buyer.id).await;
        if r["errors"].is_null() {
            // The refund went after the payment: refunded, nothing left.
            assert_eq!(w.status(&order).await, "refunded", "{r}");
            assert!(owned.is_empty(), "{owned:?}");
        } else {
            // The refund came first: the order wasn't paid yet, and then the payment gave it.
            assert_eq!(code(&r), "not_refundable", "{r}");
            assert_eq!(w.status(&order).await, "paid");
            assert_eq!(owned, std::slice::from_ref(&badge));
        }
    }
    w.db.close().await;
}

#[tokio::test]
async fn two_redemptions_of_a_single_use_code() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let r = w
        .gql(
            Some(&owner),
            CREATE_BATCH,
            json!({ "input": { "name": "One", "prefix": "ONE", "count": 1, "badgeIds": [badge], "paintIds": [paint] } }),
        )
        .await;
    let the_code = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let (a, b) = (w.user("191").await, w.user("192").await);
    let (ra, rb) = tokio::join!(
        w.gql(Some(&a), REDEEM, json!({ "code": the_code })),
        w.gql(Some(&b), REDEEM, json!({ "code": the_code }))
    );
    let mut outcomes = [
        if ra["errors"].is_null() {
            "ok"
        } else {
            code(&ra)
        },
        if rb["errors"].is_null() {
            "ok"
        } else {
            code(&rb)
        },
    ];
    outcomes.sort_unstable();
    assert_eq!(outcomes, ["code_used_up", "ok"], "{ra} {rb}");
    let owners = w.owned(a.id).await.len() + w.owned(b.id).await.len();
    assert_eq!(owners, 2);
    w.db.close().await;
}

// Sign-off fixes

#[tokio::test]
async fn replaced_checkouts_are_cancelled_and_take_no_late_payment() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("301").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    w.sql(&format!(
        "UPDATE shop_orders SET created_at = now() - interval '2 hours' WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    let (txn2, order2) = w.checkout(&buyer, &item, None).await;
    assert_ne!(order2, order);
    // Stripe was asked to close the old checkout, and did.
    assert_eq!(w.stripe.closed(), std::slice::from_ref(&txn));
    let mut conn = w.db.conn().await;
    let canceled: bool = sqlx::query_scalar(
        "SELECT provider_canceled_at IS NOT NULL FROM shop_orders WHERE id = $1",
    )
    .bind(ids::from_text(&order).unwrap())
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert!(canceled);
    assert_eq!(w.audit_count("shop.transaction_cancel_failed").await, 0);
    // A payment of the closed checkout gives nothing and is audited for staff.
    assert_eq!(w.pay("evt_rc1", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "failed");
    assert!(w.owned(buyer.id).await.is_empty());
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["reason"], "order_failed_replaced");
    // A refund of it is not held back either (it can't be paid): answered 200.
    assert_eq!(w.given_back("evt_rc2", &txn, 594).await, StatusCode::OK);
    // The new checkout is paid normally.
    assert_eq!(w.pay("evt_rc3", &txn2).await, StatusCode::OK);
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));
    w.db.close().await;
}

#[tokio::test]
async fn refunds_wait_while_the_order_can_still_be_paid() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("311").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    // Expired by us, its cancel failed: a late payment is still taken, so a refund arriving
    // first is answered 503 and Stripe sends it again.
    w.sql(&format!(
        "UPDATE shop_orders SET status = 'failed', failed_reason = 'expired', cancel_failed_at = now()
          WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    w.stripe.finish(&txn, 594);
    assert_eq!(
        w.given_back("evt_aw1", &txn, 594).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    // The payment lands, then the refund again: taken back.
    assert_eq!(w.pay("evt_aw2", &txn).await, StatusCode::OK);
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));
    assert_eq!(w.given_back("evt_aw3", &txn, 594).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "refunded");
    assert!(w.owned(buyer.id).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn stripe_links_outside_the_allowed_hosts_fail_the_checkout() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("321").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    w.stripe.bad_url.store(true, Ordering::SeqCst);
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "payment_provider_error", "{r}");
    assert_eq!(w.audit_count("shop.checkout_failed").await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn fulfilment_grants_what_was_sold_at_checkout() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("331").await;
    let early = w.badge("Early").await;
    let later = w.badge("Later").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&early], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    // Staff swap the item's badge (same price) before the payment lands.
    let r = w
        .gql(
            Some(&owner),
            UPDATE_ITEM,
            json!({ "id": item["id"], "input": bundle_input("Starter", &[&later], &[]) }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.pay("evt_sn1", &txn).await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "paid");
    // The buyer gets what they paid for, not what the item holds now.
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&early));

    // A pending checkout of the old bundle isn't handed out again: it is replaced.
    let other = w.user("332").await;
    let old = w.item(&owner, bundle_input("Swap", &[&early], &[])).await;
    let (_, first) = w.checkout(&other, &old, None).await;
    let r = w
        .gql(
            Some(&owner),
            UPDATE_ITEM,
            json!({ "id": old["id"], "input": bundle_input("Swap", &[&later], &[]) }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let (_, second) = w.checkout(&other, &old, None).await;
    assert_ne!(second, first);
    assert_eq!(w.status(&first).await, "failed");

    // Every cosmetic it sold was deleted since: paid, nothing granted, audited `item_empty`.
    let third = w.user("333").await;
    let gone = w.badge("Gone").await;
    let doomed = w.item(&owner, bundle_input("Doomed", &[&gone], &[])).await;
    let (t3, o3) = w.checkout(&third, &doomed, None).await;
    w.sql(&format!(
        "DELETE FROM badges WHERE id = '{}'",
        ids::from_text(&gone).unwrap()
    ))
    .await;
    assert_eq!(w.pay("evt_sn2", &t3).await, StatusCode::OK);
    assert_eq!(w.status(&o3).await, "paid");
    assert!(w.owned(third.id).await.is_empty());
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["reason"], "item_empty");
    w.db.close().await;
}

#[tokio::test]
async fn stuck_refunds_can_be_tried_again_after_ten_minutes() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let staff = w.staff("341", &["shop.orders", "shop.refund"]).await;
    let buyer = w.user("342").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.pay("evt_st1", &txn).await, StatusCode::OK);
    let order_uuid = ids::from_text(&order).unwrap();
    // The api stopped after recording the request: five minutes on, still in progress.
    w.sql(&format!(
        "UPDATE shop_orders SET status = 'refund_requested', refund_reason = 'asked',
                refund_requested_at = now() - interval '5 minutes' WHERE id = '{order_uuid}'"
    ))
    .await;
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "refund_in_progress", "{r}");
    // Eleven minutes on, staff may try again: Stripe is asked, the cosmetics go.
    w.sql(&format!(
        "UPDATE shop_orders SET refund_requested_at = now() - interval '11 minutes'
          WHERE id = '{order_uuid}'"
    ))
    .await;
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED");
    assert_eq!(w.stripe.asked(REFUNDS).len(), 1);
    assert!(w.owned(buyer.id).await.is_empty());

    // Stripe answers a retry of a refund it took as a duplicate: already_refunded.
    let buyer2 = w.user("343").await;
    let (txn, order) = w.checkout(&buyer2, &item, None).await;
    assert_eq!(w.pay("evt_st2", &txn).await, StatusCode::OK);
    w.sql(&format!(
        "UPDATE shop_orders SET status = 'refund_requested', refund_reason = 'asked',
                refund_requested_at = now() - interval '11 minutes' WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    *w.stripe.fail.lock().unwrap() = Some("charge_already_refunded".into());
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    *w.stripe.fail.lock().unwrap() = None;
    w.db.close().await;
}

#[tokio::test]
async fn staff_refunds_never_revoke_without_the_providers_keys() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w.staff("351", &["shop.orders", "shop.refund"]).await;
    let owner = w.user(OWNER).await;
    let buyer = w.user("352").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    // A paid order with a Stripe payment, made while Stripe was set up.
    let order = w
        .paid_before(&buyer, &item, &badge, "stripe", "cs_nokeys")
        .await;
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "refund_unavailable", "{r}");
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));
    w.db.close().await;
}

/// Orders of the provider that was closed (ADR 0108), as its migration left them: they stay for
/// staff and buyer, and no provider that is set up now is asked about them.
#[tokio::test]
async fn orders_of_the_closed_provider_stay_and_cant_be_refunded() {
    let Some(w) = World::with(true, true, PaymentProvider::Stripe).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let staff = w.staff("353", &["shop.orders", "shop.refund"]).await;
    let buyer = w.user("354").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let order = w
        .paid_before(&buyer, &item, &badge, "retired", "old_payment")
        .await;
    // Staff see it in the list and by itself, with the money and where it was paid.
    const ALL: &str = "{ orders { total items { id status provider paidTotalCents } } }";
    const ONE: &str = "query($id: String!) { order(id: $id) {
        id status provider itemName amountCents paidTotalCents providerTransactionId } }";
    let r = w.gql(Some(&staff), ALL, json!({})).await;
    assert_eq!(r["data"]["orders"]["total"], 1, "{r}");
    let seen = &r["data"]["orders"]["items"][0];
    assert_eq!(seen["id"], order.as_str());
    assert_eq!(seen["provider"], "retired");
    assert_eq!(seen["status"], "PAID");
    assert_eq!(seen["paidTotalCents"], 594);

    // Its refund is refused: nothing is asked, marked or taken back.
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "refund_unavailable", "{r}");
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.audit_count("shop.refund_requested").await, 0);
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));
    assert!(w.stripe.calls.lock().unwrap().is_empty());
    assert!(w.polar.calls.lock().unwrap().is_empty());

    // The buyer still sees it, as staff do.
    let r = w.gql(Some(&buyer), MY_ORDERS, json!({})).await;
    assert_eq!(r["data"]["myOrders"]["total"], 1, "{r}");
    assert_eq!(r["data"]["myOrders"]["items"][0]["id"], order.as_str());
    for who in [&staff, &buyer] {
        let r = w.gql(Some(who), ONE, json!({ "id": order })).await;
        let seen = &r["data"]["order"];
        assert_eq!(seen["status"], "PAID", "{r}");
        assert_eq!(seen["provider"], "retired");
        assert_eq!(seen["itemName"], "Starter");
        assert_eq!(seen["amountCents"], 499);
        assert_eq!(seen["paidTotalCents"], 594);
        assert_eq!(seen["providerTransactionId"], "old_payment");
    }

    // One that was still unpaid makes room for a checkout of the provider that sells now.
    let late = w.user("355").await;
    let unpaid = w.direct_order(&late, &item, "retired", "old_unpaid").await;
    let (txn, new) = w.checkout(&late, &item, None).await;
    assert_ne!(new, unpaid);
    assert!(txn.starts_with("cs_test"), "{txn}");
    assert_eq!(w.status(&unpaid).await, "failed");
    assert!(w.stripe.closed().is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn gift_recipients_see_paid_gifts_without_the_money() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("361").await;
    let friend = w.user("362").await;
    let staff = w.staff("363", &["shop.orders"]).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    const FULL: &str = "query($id: String!) { order(id: $id) { id gift amountCents paidTotalCents paidCurrency providerTransactionId } }";
    const LIST: &str =
        "{ myOrders { total items { id gift amountCents paidTotalCents providerTransactionId } } }";
    let (txn, order) = w.checkout(&buyer, &item, Some("user362")).await;
    // Unpaid: the recipient sees nothing of it.
    let r = w.gql(Some(&friend), FULL, json!({ "id": order })).await;
    assert!(r["data"]["order"].is_null(), "{r}");
    let r = w.gql(Some(&friend), LIST, json!({})).await;
    assert_eq!(r["data"]["myOrders"]["total"], 0, "{r}");
    assert_eq!(r["data"]["myOrders"]["items"], json!([]));

    assert_eq!(w.pay("evt_gf1", &txn).await, StatusCode::OK);
    // Paid: the recipient sees it, without what was paid or the transaction.
    let r = w.gql(Some(&friend), FULL, json!({ "id": order })).await;
    let seen = &r["data"]["order"];
    assert_eq!(seen["gift"], true, "{r}");
    assert_eq!(seen["amountCents"], 0);
    assert!(seen["paidTotalCents"].is_null());
    assert!(seen["paidCurrency"].is_null());
    assert!(seen["providerTransactionId"].is_null());
    let r = w.gql(Some(&friend), LIST, json!({})).await;
    assert_eq!(r["data"]["myOrders"]["total"], 1);
    assert_eq!(r["data"]["myOrders"]["items"][0]["amountCents"], 0);
    assert!(r["data"]["myOrders"]["items"][0]["providerTransactionId"].is_null());
    // The buyer sees the money.
    let r = w.gql(Some(&buyer), FULL, json!({ "id": order })).await;
    assert_eq!(r["data"]["order"]["amountCents"], 499);
    assert_eq!(r["data"]["order"]["paidTotalCents"], 594);
    assert_eq!(r["data"]["order"]["providerTransactionId"], txn.as_str());
    // The gift flag was stored at checkout: it stays when the buyer's account is gone.
    w.sql(&format!(
        "UPDATE shop_orders SET account_id = NULL WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    let r = w.gql(Some(&staff), FULL, json!({ "id": order })).await;
    assert_eq!(r["data"]["order"]["gift"], true, "{r}");
    assert_eq!(r["data"]["order"]["amountCents"], 499);
    w.db.close().await;
}

// Idempotency keys: a retry with the same key answers what the first request did.

const CHECKOUT_KEYED: &str =
    "mutation($itemId: String!, $recipient: RecipientInput, $key: String) {
    startCheckout(itemId: $itemId, recipient: $recipient, idempotencyKey: $key) {
        transactionId order { id status }
    }
}";
const REDEEM_KEYED: &str = "mutation($code: String!, $key: String) {
    redeemCode(code: $code, idempotencyKey: $key) { name badges { id } paints { id } }
}";

impl World {
    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }

    async fn sql_text(&self, sql: &str) -> String {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }
}

#[tokio::test]
async fn a_checkout_retried_with_its_key_starts_one_order() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("971").await;
    let other = w.user("972").await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let second = w.item(&owner, bundle_input("Second", &[], &[&paint])).await;
    let key = ids::new_id().to_string();
    let vars = json!({ "itemId": item["id"], "key": key });

    // Two at once with the same key (Stripe answers slowly): one starts the order, the other is
    // told it's in progress.
    w.stripe.delay_ms.store(300, Ordering::SeqCst);
    let (a, b) = tokio::join!(
        w.gql(Some(&buyer), CHECKOUT_KEYED, vars.clone()),
        w.gql(Some(&buyer), CHECKOUT_KEYED, vars.clone())
    );
    w.stripe.delay_ms.store(0, Ordering::SeqCst);
    let (first, busy) = if a["errors"].is_null() {
        (a, b)
    } else {
        (b, a)
    };
    assert!(first["errors"].is_null(), "{first}");
    assert_eq!(code(&busy), "idempotency_in_progress", "{busy}");
    let order = first["data"]["startCheckout"]["order"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let txn = first["data"]["startCheckout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(w.count("SELECT count(*) FROM shop_orders").await, 1);

    // Paid meanwhile; the retry still answers the first checkout, and nothing new starts.
    assert_eq!(w.pay("evt_key1", &txn).await, StatusCode::OK);
    let calls = w.stripe.calls.lock().unwrap().len();
    let again = w.gql(Some(&buyer), CHECKOUT_KEYED, vars.clone()).await;
    assert!(again["errors"].is_null(), "{again}");
    assert_eq!(
        again["data"]["startCheckout"]["order"]["id"],
        order.as_str()
    );
    assert_eq!(
        again["data"]["startCheckout"]["transactionId"],
        txn.as_str()
    );
    assert_eq!(w.stripe.calls.lock().unwrap().len(), calls);
    assert_eq!(w.count("SELECT count(*) FROM shop_orders").await, 1);
    // Without the key the same purchase is refused: they own it now.
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "already_owned", "{r}");

    // The same key for another item: refused, nothing started.
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT_KEYED,
            json!({ "itemId": second["id"], "key": key }),
        )
        .await;
    assert_eq!(code(&r), "idempotency_key_reused", "{r}");
    assert_eq!(w.count("SELECT count(*) FROM shop_orders").await, 1);
    // Keys are per account: someone else's request with it is their own.
    let r = w.gql(Some(&other), CHECKOUT_KEYED, vars.clone()).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_ne!(r["data"]["startCheckout"]["order"]["id"], order.as_str());
    // Not a UUID.
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT_KEYED,
            json!({ "itemId": item["id"], "key": "twice" }),
        )
        .await;
    assert_eq!(code(&r), "bad_idempotency_key", "{r}");

    // A request that fails gives its key back: the retry acts.
    let failing = ids::new_id().to_string();
    *w.stripe.fail.lock().unwrap() = Some("api_down".into());
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT_KEYED,
            json!({ "itemId": second["id"], "key": failing }),
        )
        .await;
    assert!(!r["errors"].is_null(), "{r}");
    *w.stripe.fail.lock().unwrap() = None;
    let r = w
        .gql(
            Some(&buyer),
            CHECKOUT_KEYED,
            json!({ "itemId": second["id"], "key": failing }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["startCheckout"]["order"]["status"], "PENDING");

    // Kept 24 hours: an older key is new again (the worker removes it).
    w.sql(&format!(
        "UPDATE idempotency_keys SET created_at = now() - interval '25 hours' WHERE key = '{key}'"
    ))
    .await;
    let r = w.gql(Some(&buyer), CHECKOUT_KEYED, vars).await;
    assert_eq!(code(&r), "already_owned", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_redeem_retried_with_its_key_redeems_once() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let manager = w.staff("981", &["codes.manage"]).await;
    let alice = w.user("982").await;
    let badge = w.badge("Early").await;
    let input = json!({ "name": "Launch", "prefix": "launch", "count": 2, "usesPerCode": 5, "badgeIds": [badge] });
    let r = w
        .gql(Some(&manager), CREATE_BATCH, json!({ "input": input }))
        .await;
    let codes: Vec<String> =
        serde_json::from_value(r["data"]["createCodeBatch"]["codes"].clone()).unwrap();
    assert_eq!(codes.len(), 2, "{r}");
    let key = ids::new_id().to_string();

    let first = w
        .gql(
            Some(&alice),
            REDEEM_KEYED,
            json!({ "code": codes[0], "key": key }),
        )
        .await;
    assert!(first["errors"].is_null(), "{first}");
    assert_eq!(
        first["data"]["redeemCode"]["badges"][0]["id"],
        badge.as_str()
    );
    // The retry (typed differently, the same code) answers the same, and redeems nothing more.
    let again = w
        .gql(
            Some(&alice),
            REDEEM_KEYED,
            json!({ "code": codes[0].to_lowercase(), "key": key }),
        )
        .await;
    assert_eq!(again["data"], first["data"], "{again}");
    assert_eq!(w.count("SELECT count(*) FROM code_redemptions").await, 1);
    assert_eq!(
        w.count("SELECT sum(uses)::bigint FROM redeem_codes").await,
        1
    );
    assert_eq!(w.audit_count("code.redeemed").await, 1);
    // Without the key it's a second try, and says so.
    let r = w
        .gql(Some(&alice), REDEEM, json!({ "code": codes[0] }))
        .await;
    assert_eq!(code(&r), "already_redeemed", "{r}");
    // Another code with the same key: refused, not redeemed.
    let r = w
        .gql(
            Some(&alice),
            REDEEM_KEYED,
            json!({ "code": codes[1], "key": key }),
        )
        .await;
    assert_eq!(code(&r), "idempotency_key_reused", "{r}");
    assert_eq!(w.count("SELECT count(*) FROM code_redemptions").await, 1);
    // Only a hash of the request is kept, never the code.
    let dump: String = w
        .sql_text(
            "SELECT coalesce(string_agg(row_to_json(k)::text, ' '), '') FROM idempotency_keys k",
        )
        .await;
    for c in &codes {
        let body = c.trim_start_matches("LAUNCH-").replace('-', "");
        assert!(!dump.contains(&body), "{c} stored with its key");
    }
    w.db.close().await;
}

// Polar (ADR 0049): the same shop through a fake Polar API and signed Polar events.

const POLAR_TOKEN: &str = "polar-test-access-token";
const PRODUCT: &str = "3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b90";
/// The monthly subscription's product.
const SUB_PRODUCT: &str = "7c1d9a40-2b3e-4f56-8a07-1e9d3c5b6a21";
/// The yearly subscription's product.
const SUB_YEARLY_PRODUCT: &str = "5e8a2c71-9d04-4b3f-a6e1-2c7b9f0d4a83";

/// Built from parts, so no scanner takes it for a real secret.
fn polar_secret() -> String {
    format!("{}{}", "whsec", "_dGVzdC1rZXk=")
}

#[derive(Default)]
struct FakePolar {
    held: Held,
    calls: Mutex<Vec<(String, Value)>>,
    tokens: Mutex<Vec<String>>,
    /// Refunds answer this error type (default: they work).
    refund_error: Mutex<Option<String>>,
    /// The status a failing refund answers with (default 403, a refusal).
    refund_status: Mutex<Option<u16>>,
    /// What `GET /v1/orders/{id}` says is left to refund, before tax (default: no amounts).
    order_refundable: Mutex<Option<i64>>,
    /// What `GET /v1/orders/{id}` says was refunded so far.
    order_refunded: Mutex<i64>,
    /// Checkouts come with a link on a host we don't hand out.
    bad_url: AtomicBool,
    /// A checkout asked with a trial comes without one.
    no_trial: AtomicBool,
    /// Revoking a subscription fails.
    revoke_fails: AtomicBool,
    /// The portal link is on a host we don't hand out.
    bad_portal: AtomicBool,
    /// Checkouts come priced in this currency (default `eur`).
    checkout_currency: Mutex<Option<String>>,
    next: AtomicUsize,
    /// The test database: a revoke checks from its own connection whether the webhook's
    /// changes were already committed (no call to Polar while its rows are locked).
    db: Mutex<Option<sqlx::PgPool>>,
    /// Per revoke: whether the subscription's row was already committed as revoked.
    revoked_committed: Mutex<Vec<bool>>,
    /// Products made through the API (a cart's, ADR 0073), with their price.
    products: Mutex<HashMap<String, i64>>,
}

async fn fake_polar() -> (String, Arc<FakePolar>) {
    use axum::extract::State;
    use axum::http::HeaderMap;
    use axum::routing::post;
    let fake = Arc::new(FakePolar::default());
    async fn answer(
        fake: &FakePolar,
        headers: &HeaderMap,
        path: &str,
        body: Value,
    ) -> (StatusCode, axum::Json<Value>) {
        fake.calls
            .lock()
            .unwrap()
            .push((path.to_owned(), body.clone()));
        let token = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        let version = headers
            .get("polar-version")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        fake.tokens
            .lock()
            .unwrap()
            .push(format!("{token} {version}"));
        let n = fake.next.fetch_add(1, Ordering::SeqCst);
        if path == "/v1/refunds/" {
            let failing = fake.refund_error.lock().unwrap().clone();
            if let Some(kind) = failing {
                let status = fake.refund_status.lock().unwrap().unwrap_or(403);
                return (
                    StatusCode::from_u16(status).unwrap(),
                    axum::Json(json!({ "error": kind, "detail": "no" })),
                );
            }
            return (
                StatusCode::OK,
                axum::Json(json!({ "id": format!("refund_test{n}"), "status": "succeeded" })),
            );
        }
        let currency = fake
            .checkout_currency
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| "eur".to_owned());
        let url = if fake.bad_url.load(Ordering::SeqCst) {
            format!("https://pay.example.test/c/test{n}")
        } else {
            format!("https://buy.polar.sh/polar_c_test{n}")
        };
        // A checkout of a product made through the API costs that product's price.
        let total = body["products"][0]
            .as_str()
            .and_then(|p| fake.products.lock().unwrap().get(p).copied())
            .unwrap_or(499);
        let mut checkout = json!({
            "id": format!("checkout_test{n}"), "url": url, "status": "open",
            "currency": currency, "total_amount": total,
            "expires_at": (Utc::now() + Duration::days(1)).to_rfc3339()
        });
        // A checkout asked with a trial says so, unless Polar "gives no trial" (trial abuse).
        if let Some(days) = body["trial_interval_count"].as_i64()
            && !fake.no_trial.load(Ordering::SeqCst)
        {
            checkout["trial_interval"] = body["trial_interval"].clone();
            checkout["trial_interval_count"] = json!(days);
            checkout["trial_end"] = json!((Utc::now() + Duration::days(days)).to_rfc3339());
        }
        (StatusCode::CREATED, axum::Json(checkout))
    }
    let app = Router::new()
        .route(
            "/v1/checkouts/",
            post(
                |State(f): State<Arc<FakePolar>>,
                 h: HeaderMap,
                 axum::Json(b): axum::Json<Value>| async move {
                    answer(&f, &h, "/v1/checkouts/", b).await
                },
            ),
        )
        .route(
            "/v1/products/",
            post(
                |State(f): State<Arc<FakePolar>>, axum::Json(b): axum::Json<Value>| async move {
                    let n = f.next.fetch_add(1, Ordering::SeqCst);
                    let id = format!("c0000000-0000-4000-8000-{n:012}");
                    let price = b["prices"][0]["price_amount"].as_i64().unwrap_or(0);
                    f.products.lock().unwrap().insert(id.clone(), price);
                    f.calls
                        .lock()
                        .unwrap()
                        .push(("/v1/products/".to_owned(), b.clone()));
                    (
                        StatusCode::CREATED,
                        axum::Json(json!({ "id": id, "name": b["name"], "prices": b["prices"] })),
                    )
                },
            ),
        )
        .route(
            "/v1/refunds/",
            post(
                |State(f): State<Arc<FakePolar>>,
                 h: HeaderMap,
                 axum::Json(b): axum::Json<Value>| async move {
                    answer(&f, &h, "/v1/refunds/", b).await
                },
            ),
        )
        .fallback(
            |State(f): State<Arc<FakePolar>>, request: axum::extract::Request| async move {
                // Subscriptions and customer sessions: recorded as "<METHOD> <path>".
                let method = request.method().to_string();
                let path = request.uri().path().to_owned();
                let headers = request.headers().clone();
                let bytes = request.into_body().collect().await.unwrap().to_bytes();
                let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                f.calls
                    .lock()
                    .unwrap()
                    .push((format!("{method} {path}"), body));
                let token = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default();
                let version = headers
                    .get("polar-version")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default();
                f.tokens.lock().unwrap().push(format!("{token} {version}"));
                let pool = f.db.lock().unwrap().clone();
                if method == "DELETE"
                    && let Some(pool) = pool
                {
                    let id = path.rsplit('/').next().unwrap_or_default().to_owned();
                    // `NOWAIT`: a row still locked by the webhook fails at once.
                    let committed: bool = sqlx::query_scalar(
                        "SELECT count(*) = 1 FROM (SELECT 1 FROM polar_subscriptions
                          WHERE polar_subscription_id = $1 AND status = 'revoked'
                          FOR UPDATE NOWAIT) x",
                    )
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap_or(false);
                    f.revoked_committed.lock().unwrap().push(committed);
                }
                if method == "DELETE" && f.revoke_fails.load(Ordering::SeqCst) {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        axum::Json(json!({ "error": "Internal", "detail": "no" })),
                    );
                }
                if method == "GET"
                    && let Some(id) = path.strip_prefix("/v1/orders/")
                {
                    let left = *f.order_refundable.lock().unwrap();
                    let refunded = *f.order_refunded.lock().unwrap();
                    return (
                        StatusCode::OK,
                        axum::Json(match left {
                            Some(left) => {
                                json!({ "id": id, "net_amount": left, "refundable_amount": left, "refunded_amount": refunded })
                            }
                            None => json!({ "id": id, "refunded_amount": refunded }),
                        }),
                    );
                }
                if path == "/v1/customer-sessions/" {
                    let url = if f.bad_portal.load(Ordering::SeqCst) {
                        "https://portal.example.test/x"
                    } else {
                        "https://polar.sh/cyex/portal?customer_session_token=test"
                    };
                    return (
                        StatusCode::CREATED,
                        axum::Json(json!({ "customer_portal_url": url })),
                    );
                }
                (StatusCode::OK, axum::Json(json!({ "id": "sub_ok" })))
            },
        )
        .layer(axum::middleware::from_fn_with_state(
            fake.clone(),
            |State(f): State<Arc<FakePolar>>,
             request: axum::extract::Request,
             next: Next| async move {
                let call = format!("{} {}", request.method(), request.uri().path());
                f.held.look(call).await;
                next.run(request).await
            },
        ))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), fake)
}

/// An `order.paid` payload for our order `order`, paid through checkout `checkout`.
fn polar_order(checkout: &str, order: &str, polar_order: &str, total: i64) -> Value {
    json!({
        "id": polar_order,
        "status": "paid",
        "checkout_id": checkout,
        "product_id": PRODUCT,
        "currency": "eur",
        "total_amount": total,
        "metadata": { "cyex_tv_order_id": order }
    })
}

impl World {
    async fn polar_hook_raw(
        &self,
        id: &str,
        body: &str,
        signature: Option<String>,
        at: i64,
    ) -> (StatusCode, Value) {
        let mut request = Request::post("/v1/shop/polar/webhook")
            .header("content-type", "application/json")
            .header("webhook-id", id)
            .header("webhook-timestamp", at.to_string());
        if let Some(sig) = signature {
            request = request.header("webhook-signature", sig);
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// A correctly signed Polar event.
    async fn polar_hook(&self, id: &str, event_type: &str, data: Value) -> StatusCode {
        let body = json!({ "type": event_type, "timestamp": "2027-01-01T00:00:00Z", "data": data })
            .to_string();
        let at = Utc::now().timestamp();
        let sig = cyex_tv_api::polar::sign(&polar_secret(), id, at, body.as_bytes());
        self.polar_hook_raw(id, &body, Some(sig), at).await.0
    }

    /// An order made through `provider`, as a checkout of that provider would have left it.
    async fn direct_order(&self, buyer: &User, item: &Value, provider: &str, txn: &str) -> String {
        let mut conn = self.db.conn().await;
        let item_id = ids::from_text(item["id"].as_str().unwrap()).unwrap();
        let row = shop::get_item(&mut conn, item_id).await.unwrap().unwrap();
        let bundle = shop::item_bundles(&mut conn, &[row.id])
            .await
            .unwrap()
            .remove(&row.id)
            .unwrap_or_default();
        let order = shop::create_order_with(&mut conn, buyer.id, buyer.id, &row, &bundle, provider)
            .await
            .unwrap();
        shop::set_transaction(&mut conn, order.id, txn, Some("EUR"), None)
            .await
            .unwrap();
        ids::to_text(order.id)
    }

    async fn polar_calls(&self, path: &str) -> Vec<Value> {
        self.polar
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b.clone())
            .collect()
    }

    async fn provider_order(&self, order: &str) -> Option<String> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT provider_order_id FROM shop_orders WHERE id = $1")
            .bind(ids::from_text(order).unwrap())
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn canceled_at_provider(&self, order: &str) -> bool {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT provider_canceled_at IS NOT NULL FROM shop_orders WHERE id = $1")
            .bind(ids::from_text(order).unwrap())
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn polar_checkout_goes_to_the_chosen_provider_and_needs_its_keys() {
    // Polar is chosen but has no token: unavailable, though Stripe has keys.
    let Some(w) = World::with(true, false, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("501").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "checkout_unavailable", "{r}");
    assert!(w.stripe.calls.lock().unwrap().is_empty());
    // Its webhook isn't open either.
    let now = Utc::now().timestamp();
    let (status, body) = w
        .polar_hook_raw("msg_1", "{}", Some("v1,AAAA".into()), now)
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"], "unavailable");
    w.db.close().await;

    // An item without a Polar product is still sold through Polar: its checkout makes one
    // (ADR 0076).
    let Some(w) = World::with(true, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("502").await;
    let badge = w.badge("Early").await;
    let mut input = bundle_input("Starter", &[&badge], &[]);
    input["polarProductId"] = Value::Null;
    let item = w.item(&owner, input).await;
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["startCheckout"]["provider"], "polar", "{r}");
    assert_eq!(w.polar_calls("/v1/products/").await.len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn polar_products_are_set_by_staff() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let mut input = bundle_input("Starter", &[&badge], &[]);
    input["polarProductId"] = json!("price_123");
    let r = w
        .gql(Some(&owner), CREATE_ITEM, json!({ "input": input }))
        .await;
    assert_eq!(code(&r), "bad_polar_product_id", "{r}");
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    const SEEN: &str = "query($all: Boolean) { shopItems(all: $all) { polarProductId } }";
    let r = w.gql(Some(&owner), SEEN, json!({ "all": true })).await;
    assert_eq!(r["data"]["shopItems"][0]["polarProductId"], PRODUCT, "{r}");
    // Only managers see it.
    let r = w.gql(None, SEEN, json!({})).await;
    assert!(r["data"]["shopItems"][0]["polarProductId"].is_null(), "{r}");
    // It can be cleared: the item's checkouts then make their own product (ADR 0076).
    let mut cleared = bundle_input("Starter", &[&badge], &[]);
    cleared["polarProductId"] = json!("");
    let r = w
        .gql(
            Some(&owner),
            UPDATE_ITEM,
            json!({ "id": item["id"], "input": cleared }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&owner), SEEN, json!({ "all": true })).await;
    assert!(r["data"]["shopItems"][0]["polarProductId"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn polar_order_paid_fulfils_once_and_only_when_signed() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("511").await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[&paint]))
        .await;
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    let checkout = &r["data"]["startCheckout"];
    assert_eq!(checkout["provider"], "polar", "{r}");
    assert_eq!(checkout["environment"], "production");
    let link = checkout["checkoutUrl"].as_str().unwrap();
    assert!(link.starts_with("https://buy.polar.sh/"));
    let txn = checkout["transactionId"].as_str().unwrap().to_owned();
    let order = checkout["order"]["id"].as_str().unwrap().to_owned();
    assert_eq!(checkout["order"]["providerTransactionId"], txn.as_str());
    // Polar got our product, tagged with the order and the buyer, and the token.
    {
        let calls = w.polar_calls("/v1/checkouts/").await;
        assert_eq!(calls.len(), 1);
        let body = &calls[0];
        assert_eq!(body["products"], json!([PRODUCT]));
        assert_eq!(body["metadata"]["cyex_tv_order_id"], order.as_str());
        assert_eq!(body["external_customer_id"], buyer.tid().as_str());
        assert_eq!(body["allow_discount_codes"], false);
        assert!(
            body["embed_origin"]
                .as_str()
                .unwrap()
                .starts_with("https://")
        );
        assert!(
            body["success_url"]
                .as_str()
                .unwrap()
                .contains("{CHECKOUT_ID}")
        );
        assert_eq!(
            *w.polar.tokens.lock().unwrap(),
            vec![format!("Bearer {POLAR_TOKEN} 2027-01")]
        );
    }
    // Asking again hands out the same checkout, without asking Polar again.
    let again = w.checkout(&buyer, &item, None).await;
    assert_eq!(again, (txn.clone(), order.clone()));
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);

    let body = json!({ "type": "order.paid", "timestamp": "2027-01-01T00:00:00Z",
        "data": polar_order(&txn, &order, "polar_order_1", 499) })
    .to_string();
    let now = Utc::now().timestamp();
    let secret = polar_secret();
    let sign = |id: &str, at: i64, body: &[u8]| cyex_tv_api::polar::sign(&secret, id, at, body);
    // Unsigned, wrongly signed, signed for another id or body, and stale: refused.
    assert_eq!(
        w.polar_hook_raw("msg_1", &body, None, now).await.0,
        StatusCode::UNAUTHORIZED
    );
    let wrong = cyex_tv_api::polar::sign("another", "msg_1", now, body.as_bytes());
    let (status, answer) = w.polar_hook_raw("msg_1", &body, Some(wrong), now).await;
    assert_eq!(
        (status, answer["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("bad_signature"))
    );
    let other_id = sign("msg_other", now, body.as_bytes());
    assert_eq!(
        w.polar_hook_raw("msg_1", &body, Some(other_id), now)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let other_body = sign("msg_1", now, b"{}");
    assert_eq!(
        w.polar_hook_raw("msg_1", &body, Some(other_body), now)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let stale = sign("msg_1", now - 600, body.as_bytes());
    let (status, answer) = w
        .polar_hook_raw("msg_1", &body, Some(stale), now - 600)
        .await;
    assert_eq!(
        (status, answer["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("stale_signature"))
    );
    assert_eq!(w.status(&order).await, "pending");
    assert!(w.owned(buyer.id).await.is_empty());

    // Signed: fulfilled, with what Polar says was paid, and Polar's order kept for refunds.
    let good = sign("msg_1", now, body.as_bytes());
    let ok = w
        .polar_hook_raw("msg_1", &body, Some(good.clone()), now)
        .await;
    assert_eq!(ok.0, StatusCode::OK, "{ok:?}");
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await.len(), 2);
    let r = w.gql(Some(&buyer), ORDER, json!({ "id": order })).await;
    assert_eq!(r["data"]["order"]["paidTotalCents"], 499);
    assert_eq!(r["data"]["order"]["paidCurrency"], "EUR");
    assert_eq!(
        w.provider_order(&order).await.as_deref(),
        Some("polar_order_1")
    );
    // Its event is stored under its provider's name.
    let mut conn = w.db.conn().await;
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM payment_events WHERE event_id = 'polar:msg_1'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    drop(conn);
    assert_eq!(stored, 1);
    // The same delivery again, and the same payment under a new event: nothing doubles.
    let replay = w.polar_hook_raw("msg_1", &body, Some(good), now).await;
    assert_eq!(replay.0, StatusCode::OK);
    let data = polar_order(&txn, &order, "polar_order_1", 499);
    assert_eq!(
        w.polar_hook("msg_2", "order.paid", data).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(buyer.id).await.len(), 2);
    assert_eq!(w.audit_count("shop.order_paid").await, 1);
    // Event types we don't use are acknowledged.
    assert_eq!(
        w.polar_hook("msg_3", "customer.created", json!({})).await,
        StatusCode::OK
    );
    w.db.close().await;
}

#[tokio::test]
async fn polar_payments_that_dont_match_their_order_are_not_fulfilled() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("521").await;
    let other = w.user("522").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let mut wrong_product = polar_order(&txn, &order, "polar_order_9", 499);
    wrong_product["product_id"] = json!("00000000-0000-4000-8000-000000000000");
    let mut wrong_currency = polar_order(&txn, &order, "polar_order_9", 499);
    wrong_currency["currency"] = json!("usd");
    let too_little = polar_order(&txn, &order, "polar_order_9", 100);
    let mut no_amount = polar_order(&txn, &order, "polar_order_9", 499);
    no_amount["total_amount"] = Value::Null;
    // Another product, another currency, less than the price: refused and audited.
    for (n, data) in [wrong_product, wrong_currency, too_little, no_amount]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            w.polar_hook(&format!("msg_m{n}"), "order.paid", data).await,
            StatusCode::OK
        );
        assert_eq!(w.status(&order).await, "pending", "{n}");
        assert!(w.owned(buyer.id).await.is_empty());
    }
    assert_eq!(w.audit_count("shop.order_mismatch").await, 4);
    // A payment for a checkout we never made, or one that names another order: ignored.
    let unknown = polar_order("checkout_unknown", &order, "polar_order_8", 499);
    assert_eq!(
        w.polar_hook("msg_u1", "order.paid", unknown).await,
        StatusCode::OK
    );
    let (_, other_order) = w.checkout(&other, &item, None).await;
    let names_another = polar_order(&txn, &other_order, "polar_order_7", 499);
    assert_eq!(
        w.polar_hook("msg_u2", "order.paid", names_another).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "pending");
    assert_eq!(w.status(&other_order).await, "pending");
    // A payment with tax on top is fine.
    let taxed = polar_order(&txn, &order, "polar_order_6", 594);
    assert_eq!(
        w.polar_hook("msg_ok", "order.paid", taxed).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    let r = w.gql(Some(&buyer), ORDER, json!({ "id": order })).await;
    assert_eq!(r["data"]["order"]["paidTotalCents"], 594);
    w.db.close().await;
}

#[tokio::test]
async fn polar_checkouts_expire_and_replaced_ones_still_take_a_late_payment() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("531").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    // An expired checkout fails its pending order.
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(
        w.polar_hook("msg_e1", "checkout.expired", json!({ "id": txn }))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "failed");
    // A replaced one is closed locally only: Polar was never asked to cancel anything, and a
    // payment before the checkout expires is still taken.
    let (txn2, order2) = w.checkout(&buyer, &item, None).await;
    w.sql(&format!(
        "UPDATE shop_orders SET created_at = now() - interval '2 hours' WHERE id = '{}'",
        ids::from_text(&order2).unwrap()
    ))
    .await;
    let (txn3, order3) = w.checkout(&buyer, &item, None).await;
    assert_ne!(order3, order2);
    assert_eq!(w.status(&order2).await, "failed");
    assert_eq!(w.polar.calls.lock().unwrap().len(), 3);
    assert!(!w.canceled_at_provider(&order2).await);
    let late = polar_order(&txn2, &order2, "polar_order_2", 499);
    assert_eq!(
        w.polar_hook("msg_e2", "order.paid", late).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order2).await, "paid");
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&badge));
    // Once Polar says the checkout expired, a replaced order takes nothing any more.
    w.sql(&format!(
        "UPDATE shop_orders SET status = 'failed', failed_reason = 'replaced'
         WHERE id = '{}'",
        ids::from_text(&order3).unwrap()
    ))
    .await;
    assert_eq!(
        w.polar_hook("msg_e3", "checkout.expired", json!({ "id": txn3 }))
            .await,
        StatusCode::OK
    );
    assert!(w.canceled_at_provider(&order3).await);
    let too_late = polar_order(&txn3, &order3, "polar_order_3", 499);
    assert_eq!(
        w.polar_hook("msg_e4", "order.paid", too_late).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order3).await, "failed");
    assert_eq!(w.audits("shop.order_paid_unfulfilled").await.len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn polar_checkout_in_another_currency_than_the_order_fails() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("543").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    // The Polar product is priced in yen (a misconfiguration): the checkout isn't handed out.
    *w.polar.checkout_currency.lock().unwrap() = Some("jpy".into());
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "payment_provider_error", "{r}");
    assert_eq!(w.audit_count("shop.checkout_failed").await, 1);
    // Priced right, it works.
    *w.polar.checkout_currency.lock().unwrap() = None;
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(r["data"]["startCheckout"]["provider"], "polar", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn polar_links_outside_the_allowed_hosts_fail_the_checkout() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("541").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    w.polar.bad_url.store(true, Ordering::SeqCst);
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "payment_provider_error", "{r}");
    assert_eq!(w.audit_count("shop.checkout_failed").await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn polar_refunds_go_to_polar_and_its_refund_events_change_nothing_more() {
    let Some(w) = World::with(true, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("551").await;
    let refunder = w.staff("552", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Early").await;
    let paint = w.paint("Sunset").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[&paint]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let paid = polar_order(&txn, &order, "polar_order_r", 594);
    assert_eq!(
        w.polar_hook("msg_r1", "order.paid", paid).await,
        StatusCode::OK
    );
    // Polar says it was refunded already: a clear message, nothing changes.
    *w.polar.refund_error.lock().unwrap() = Some("RefundedAlready".into());
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await.len(), 2);
    // Another refusal.
    *w.polar.refund_error.lock().unwrap() = Some("NotPermitted".into());
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.audit_count("shop.refund_failed").await, 2);
    *w.polar.refund_error.lock().unwrap() = None;
    // It works: Polar is asked for what was paid, with the staff reason as the comment.
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert!(w.owned(buyer.id).await.is_empty());
    let calls = w.polar_calls("/v1/refunds/").await;
    let last = calls.last().unwrap();
    assert_eq!(last["order_id"], "polar_order_r");
    assert_eq!(last["amount"], 594);
    assert_eq!(last["reason"], "customer_request");
    // Why staff did it stays here.
    assert_eq!(last["comment"], "Refunded by cyex.tv");
    assert!(w.stripe.calls.lock().unwrap().is_empty());
    assert_eq!(
        w.audits("shop.order_refunded").await[0]["via"],
        "staff_polar"
    );
    // Polar's own refund events afterwards: nothing is refunded twice.
    let succeeded = json!({ "id": "refund_x", "status": "succeeded", "order_id": "polar_order_r", "amount": 594 });
    assert_eq!(
        w.polar_hook("msg_r2", "refund.updated", succeeded).await,
        StatusCode::OK
    );
    let refunded = json!({ "id": "polar_order_r", "status": "refunded" });
    assert_eq!(
        w.polar_hook("msg_r3", "order.refunded", refunded).await,
        StatusCode::OK
    );
    assert_eq!(w.audit_count("shop.order_refunded").await, 1);
    // Polar rejects it later: flagged for staff, the cosmetics stay taken back.
    let failed =
        json!({ "id": "refund_x", "status": "failed", "order_id": "polar_order_r", "amount": 594 });
    assert_eq!(
        w.polar_hook("msg_r4", "refund.updated", failed).await,
        StatusCode::OK
    );
    assert_eq!(w.audits("shop.refund_rejected").await[0]["flagged"], true);
    assert!(w.owned(buyer.id).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn polar_refund_events_take_back_a_full_refund_only() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let pay = async |n: u32| {
        let buyer = w.user(&format!("56{n}")).await;
        let (txn, order) = w.checkout(&buyer, &item, None).await;
        let polar_order_id = format!("polar_order_p{n}");
        let paid = polar_order(&txn, &order, &polar_order_id, 499);
        assert_eq!(
            w.polar_hook(&format!("msg_p{n}"), "order.paid", paid).await,
            StatusCode::OK
        );
        (buyer, order, polar_order_id)
    };
    // order.refunded, fully.
    let (buyer, order, polar_id) = pay(1).await;
    let full = json!({ "id": polar_id, "status": "refunded" });
    assert_eq!(
        w.polar_hook("msg_a1", "order.refunded", full).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "refunded");
    assert!(w.owned(buyer.id).await.is_empty());
    // order.refunded, partly: audited only.
    let (buyer, order, polar_id) = pay(2).await;
    let partly = json!({ "id": polar_id, "status": "partially_refunded", "refunded_amount": 100 });
    assert_eq!(
        w.polar_hook("msg_a2", "order.refunded", partly).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await.len(), 1);
    assert_eq!(w.audit_count("shop.order_partial_refund").await, 1);
    // refund.created, pending and partly: nothing is taken back; then the whole amount.
    let (buyer, order, polar_id) = pay(3).await;
    for (n, status, amount) in [("a3", "pending", 499), ("a4", "succeeded", 100)] {
        let data =
            json!({ "id": "refund_p", "status": status, "order_id": polar_id, "amount": amount });
        assert_eq!(
            w.polar_hook(&format!("msg_{n}"), "refund.created", data)
                .await,
            StatusCode::OK
        );
        assert_eq!(w.status(&order).await, "paid");
    }
    let whole =
        json!({ "id": "refund_p", "status": "succeeded", "order_id": polar_id, "amount": 499 });
    assert_eq!(
        w.polar_hook("msg_a5", "refund.updated", whole).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "refunded");
    assert!(w.owned(buyer.id).await.is_empty());
    assert_eq!(
        w.audits("shop.order_refunded").await.last().unwrap()["provider_adjustment_id"],
        "refund_p"
    );
    // A refund for an order we don't know is acknowledged.
    let unknown = json!({ "id": "r", "status": "succeeded", "order_id": "nope", "amount": 1 });
    assert_eq!(
        w.polar_hook("msg_a6", "refund.updated", unknown).await,
        StatusCode::OK
    );
    w.db.close().await;
}

#[tokio::test]
async fn orders_are_refunded_through_the_provider_that_took_the_payment() {
    // Polar is chosen; an order paid through Stripe still refunds at Stripe.
    let Some(w) = World::with(true, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("571").await;
    let refunder = w.staff("572", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let order = w.direct_order(&buyer, &item, "stripe", "cs_before").await;
    // Both webhooks stay live: Stripe's completes it.
    assert_eq!(w.pay("evt_s1", "cs_before").await, StatusCode::OK);
    assert_eq!(w.status(&order).await, "paid");
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    let calls = w.stripe.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, REFUNDS);
    assert_eq!(calls[0].1["payment_intent"], payment_of("cs_before"));
    assert!(w.polar.calls.lock().unwrap().is_empty());
    // New checkouts go to Polar.
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(r["data"]["startCheckout"]["provider"], "polar", "{r}");
    w.db.close().await;

    // Stripe is chosen; an order paid through Polar still refunds at Polar.
    let Some(w) = World::with(true, true, PaymentProvider::Stripe).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("573").await;
    let refunder = w.staff("574", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let order = w
        .direct_order(&buyer, &item, "polar", "checkout_oldpolar")
        .await;
    let paid = polar_order("checkout_oldpolar", &order, "polar_order_s", 499);
    assert_eq!(
        w.polar_hook("msg_s2", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
    assert!(w.stripe.calls.lock().unwrap().is_empty());
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(r["data"]["startCheckout"]["provider"], "stripe", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_pending_order_of_the_other_provider_is_replaced_when_the_choice_changes() {
    let Some(w) = World::with(true, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("581").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let old = w.direct_order(&buyer, &item, "stripe", "cs_waiting").await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_ne!(order, old);
    assert_eq!(w.status(&old).await, "failed");
    assert!(txn.starts_with("checkout_test"));
    // The Stripe one is closed at Stripe.
    assert_eq!(w.stripe.closed(), ["cs_waiting"]);
    assert!(w.canceled_at_provider(&old).await);
    w.db.close().await;
}

#[tokio::test]
async fn polar_events_of_other_products_are_acknowledged_and_ignored() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("591").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    // Orders of something else the organisation sells: no tag, a tag that is no order of ours,
    // or one that isn't an order ID at all.
    let foreign = |tag: Value| {
        json!({
            "id": "polar_order_f", "status": "paid", "checkout_id": "checkout_foreign",
            "product_id": "00000000-0000-4000-8000-000000000000", "currency": "usd",
            "total_amount": 900, "metadata": tag
        })
    };
    let tags = [
        json!({}),
        json!({ "cyex_tv_order_id": ids::to_text(ids::new_id()) }),
        json!({ "cyex_tv_order_id": "not an id" }),
        json!({ "cyex_tv_order_id": 7 }),
    ];
    for (n, tag) in tags.into_iter().enumerate() {
        assert_eq!(
            w.polar_hook(&format!("msg_f{n}"), "order.paid", foreign(tag))
                .await,
            StatusCode::OK,
            "{n}"
        );
    }
    let mut no_metadata = foreign(json!({}));
    no_metadata.as_object_mut().unwrap().remove("metadata");
    assert_eq!(
        w.polar_hook("msg_f4", "order.paid", no_metadata).await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_hook(
            "msg_f5",
            "checkout.expired",
            json!({ "id": "checkout_foreign" })
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_hook(
            "msg_f6",
            "order.refunded",
            json!({ "id": "polar_order_f", "checkout_id": "checkout_foreign", "status": "refunded" })
        )
        .await,
        StatusCode::OK
    );
    for (n, kind) in ["refund.created", "refund.updated"].into_iter().enumerate() {
        let refund = json!({ "id": "refund_f", "status": "succeeded", "order_id": "polar_order_f", "amount": 900 });
        assert_eq!(
            w.polar_hook(&format!("msg_g{n}"), kind, refund).await,
            StatusCode::OK
        );
    }
    // Nothing of ours moved, and nothing was audited.
    assert_eq!(w.status(&order).await, "pending");
    assert!(w.owned(buyer.id).await.is_empty());
    for action in [
        "shop.order_paid",
        "shop.order_mismatch",
        "shop.order_paid_unfulfilled",
        "shop.order_refunded",
        "shop.refund_rejected",
    ] {
        assert_eq!(w.audit_count(action).await, 0, "{action}");
    }
    // Ours still works afterwards.
    let ours = polar_order(&txn, &order, "polar_order_ours", 499);
    assert_eq!(
        w.polar_hook("msg_ours", "order.paid", ours).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    w.db.close().await;
}

#[tokio::test]
async fn polar_payment_tagged_with_an_unsaved_order_is_audited_only_when_it_matches() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("595").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let (_, order) = w.checkout(&buyer, &item, None).await;
    // Saving the checkout on the order failed after Polar made it.
    w.sql(&format!(
        "UPDATE shop_orders SET provider_transaction_id = NULL WHERE id = '{}'",
        ids::from_text(&order).unwrap()
    ))
    .await;
    // Another product's cheaper checkout carrying our order's ID: not ours, nothing audited.
    let mut cheaper = polar_order("checkout_deck", &order, "polar_order_d", 100);
    cheaper["product_id"] = json!("00000000-0000-4000-8000-000000000000");
    assert_eq!(
        w.polar_hook("msg_t1", "order.paid", cheaper).await,
        StatusCode::OK
    );
    assert!(w.audits("shop.order_paid_unfulfilled").await.is_empty());
    // The order's own product, currency and price: audited for staff with what was paid.
    let real = polar_order("checkout_lost", &order, "polar_order_l", 499);
    assert_eq!(
        w.polar_hook("msg_t2", "order.paid", real).await,
        StatusCode::OK
    );
    let rows = w.audits("shop.order_paid_unfulfilled").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let paid = &rows[0]["provider_transaction_id"];
    assert_eq!(paid["checkout_id"], "checkout_lost", "{paid}");
    assert_eq!(paid["product_id"], PRODUCT);
    assert_eq!(paid["total_amount"], 499);
    // Nothing was given from the tag.
    assert!(w.owned(buyer.id).await.is_empty());
    w.db.close().await;
}

// The renewing subscription through Polar (ADR 0049).

const MY_SUBSCRIPTION: &str = "{ mySubscription { available state paidUntil renewsAt canManage } }";
const START_SUBSCRIPTION: &str =
    "mutation { startSubscriptionCheckout { transactionId checkoutUrl provider } }";
const CANCEL_SUBSCRIPTION: &str =
    "mutation { cancelSubscription { available state paidUntil renewsAt canManage } }";
const RESUME_SUBSCRIPTION: &str =
    "mutation { resumeSubscription { available state paidUntil renewsAt canManage } }";
const SUBSCRIPTION_PORTAL: &str = "mutation { subscriptionPortal }";

/// A subscription order as Polar's `order.paid` carries it.
fn sub_order(
    checkout: Option<&str>,
    subscription: &str,
    order: &str,
    reason: &str,
    period_end: chrono::DateTime<Utc>,
) -> Value {
    json!({
        "id": order,
        "status": "paid",
        "billing_reason": reason,
        "checkout_id": checkout,
        "product_id": SUB_PRODUCT,
        "currency": "eur",
        "total_amount": 300,
        "customer_id": "cus_1",
        "subscription_id": subscription,
        "subscription": {
            "id": subscription,
            "status": "active",
            "customer_id": "cus_1",
            "current_period_end": period_end.to_rfc3339(),
            "cancel_at_period_end": false,
        },
        "metadata": {},
    })
}

impl World {
    /// Starts a subscription checkout for `user`; returns Polar's checkout ID.
    async fn subscribe(&self, user: &User) -> String {
        let r = self.gql(Some(user), START_SUBSCRIPTION, json!({})).await;
        r["data"]["startSubscriptionCheckout"]["transactionId"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    /// The account's periods, oldest first: start, end, ended early.
    async fn periods(
        &self,
        account: Uuid,
    ) -> Vec<(chrono::DateTime<Utc>, chrono::DateTime<Utc>, bool)> {
        let mut conn = self.db.conn().await;
        sqlx::query_as(
            "SELECT starts_at, ends_at, revoked_at IS NOT NULL FROM account_subscriptions
              WHERE account_id = $1 ORDER BY starts_at, id",
        )
        .bind(account)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }

    async fn subscribed(&self, account: Uuid) -> bool {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT account_has_subscription($1)")
            .bind(account)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn billing(&self, user: &User) -> Value {
        self.gql(Some(user), MY_SUBSCRIPTION, json!({})).await["data"]["mySubscription"].clone()
    }
}

#[tokio::test]
async fn polar_subscription_needs_setup_and_refuses_a_second() {
    // Stripe is the provider and has no plans: subscribing isn't offered, though Polar has them.
    let Some(w) = World::with(true, true, PaymentProvider::Stripe).await else {
        return;
    };
    let buyer = w.user("601").await;
    let r = w.gql(Some(&buyer), START_SUBSCRIPTION, json!({})).await;
    assert_eq!(code(&r), "subscription_unavailable", "{r}");
    assert_eq!(w.billing(&buyer).await["available"], false);
    assert_eq!(w.billing(&buyer).await["state"], "NONE");

    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("602").await;
    assert_eq!(w.billing(&buyer).await["available"], true);
    let r = w.gql(Some(&buyer), START_SUBSCRIPTION, json!({})).await;
    let co = &r["data"]["startSubscriptionCheckout"];
    assert_eq!(co["provider"], "polar", "{r}");
    assert!(
        co["checkoutUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://buy.polar.sh/")
    );
    let checkout = co["transactionId"].as_str().unwrap().to_owned();
    // Polar got the subscription's product, tagged with the account; nothing is granted yet.
    let calls = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["products"], json!([SUB_PRODUCT]));
    assert_eq!(
        calls[0]["metadata"]["cyex_tv_account_id"],
        buyer.tid().as_str()
    );
    assert_eq!(calls[0]["metadata"]["cyex_tv_kind"], "subscription");
    assert_eq!(calls[0]["external_customer_id"], buyer.tid().as_str());
    assert!(w.periods(buyer.id).await.is_empty());
    assert_eq!(w.billing(&buyer).await["state"], "NONE");

    // A checkout nobody started for us (the same organisation sells other things) grants nothing,
    // metadata or not.
    let theirs = sub_order(
        Some("checkout_unknown"),
        "sub_theirs",
        "order_theirs",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    let mut theirs = theirs;
    theirs["metadata"] = json!({ "cyex_tv_account_id": buyer.tid() });
    assert_eq!(
        w.polar_hook("m_theirs", "order.paid", theirs).await,
        StatusCode::OK
    );
    assert!(w.periods(buyer.id).await.is_empty());

    // The first payment, named by the stored checkout.
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(
        w.polar_hook("m_s1", "order.paid", paid).await,
        StatusCode::OK
    );
    assert!(w.subscribed(buyer.id).await);
    let b = w.billing(&buyer).await;
    assert_eq!(b["state"], "ACTIVE", "{b}");
    assert_eq!(b["canManage"], true);
    // A second one is refused while this one renews.
    let r = w.gql(Some(&buyer), START_SUBSCRIPTION, json!({})).await;
    assert_eq!(code(&r), "already_subscribed", "{r}");
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);
}

#[tokio::test]
async fn polar_subscription_orders_add_one_period_each() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("611").await;
    let checkout = w.subscribe(&buyer).await;
    let first_end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        first_end,
    );
    assert_eq!(
        w.polar_hook("m1", "order.paid", paid.clone()).await,
        StatusCode::OK
    );
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 1);
    // A paid month stays active 31 days from its start (owner, 2026/12/22): a day past
    // Polar's 30-day period here.
    assert!(
        (periods[0].1 - (first_end + Duration::days(1)))
            .num_seconds()
            .abs()
            < 2,
        "{periods:?}"
    );
    assert!(!periods[0].2);

    // The same Polar order again (another delivery id, or a retry): nothing more.
    assert_eq!(
        w.polar_hook("m1b", "order.paid", paid.clone()).await,
        StatusCode::OK
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 1);

    // A renewal carries no checkout; the stored subscription names the account. Its period
    // starts where the running one ends.
    let second_end = first_end + Duration::days(30);
    let cycle = sub_order(None, "sub_1", "order_s2", "subscription_cycle", second_end);
    assert_eq!(
        w.polar_hook("m2", "order.paid", cycle).await,
        StatusCode::OK
    );
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 2);
    // It stacks on Polar's end, not on the first month's grace day: no drift.
    assert!(
        (periods[1].0 - first_end).num_seconds().abs() < 2,
        "{periods:?}"
    );
    assert!(
        (periods[1].1 - (second_end + Duration::days(1)))
            .num_seconds()
            .abs()
            < 2,
        "{periods:?}"
    );
    // What the account page shows is the end of access, the grace day included.
    let b = w.billing(&buyer).await;
    assert!(
        b["paidUntil"].as_str().unwrap().starts_with(
            &(second_end + Duration::days(1))
                .format("%Y-%m-%d")
                .to_string()
        ),
        "{b}"
    );

    // A change that doesn't move Polar's period end, or costs nothing, adds no time.
    let update = sub_order(None, "sub_1", "order_s3", "subscription_update", second_end);
    assert_eq!(
        w.polar_hook("m3", "order.paid", update).await,
        StatusCode::OK
    );
    let mut free = sub_order(
        None,
        "sub_1",
        "order_s3b",
        "subscription_update",
        second_end + Duration::days(30),
    );
    free["total_amount"] = json!(0);
    assert_eq!(
        w.polar_hook("m3b", "order.paid", free).await,
        StatusCode::OK
    );
    assert_eq!(w.periods(buyer.id).await.len(), 2);
    assert!(w.audits("shop.subscription_mismatch").await.is_empty());

    // A subscription we never stored is another product's: acknowledged, ignored.
    let foreign = sub_order(
        None,
        "sub_other",
        "order_x",
        "subscription_cycle",
        second_end,
    );
    assert_eq!(
        w.polar_hook("m4", "order.paid", foreign).await,
        StatusCode::OK
    );
    assert_eq!(w.periods(buyer.id).await.len(), 2);

    // Polar's events for a stranger's subscription are ignored too.
    for kind in [
        "subscription.updated",
        "subscription.canceled",
        "subscription.revoked",
    ] {
        let data = json!({ "id": "sub_other", "status": "canceled", "cancel_at_period_end": true });
        assert_eq!(
            w.polar_hook(&format!("e_{kind}"), kind, data).await,
            StatusCode::OK
        );
    }
    assert_eq!(w.billing(&buyer).await["state"], "ACTIVE");
}

#[tokio::test]
async fn polar_subscription_orders_must_be_the_product_in_its_currency_and_paid() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("615").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    // Another product of the same organisation, through our checkout: nothing granted.
    let mut cheaper = sub_order(
        Some(&checkout),
        "sub_1",
        "order_c0",
        "subscription_create",
        end,
    );
    cheaper["product_id"] = json!("another-product");
    assert_eq!(
        w.polar_hook("c0", "order.paid", cheaper).await,
        StatusCode::OK
    );
    assert!(w.periods(buyer.id).await.is_empty());
    assert_eq!(w.billing(&buyer).await["state"], "NONE");
    let rows = w.audits("shop.subscription_mismatch").await;
    assert_eq!(rows[0]["reason"], "another product", "{rows:?}");

    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_c1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("c1", "order.paid", paid).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 1);

    // Renewals that cost nothing, or are in another currency than the checkout's, add no time.
    let mut free = sub_order(
        None,
        "sub_1",
        "order_c2",
        "subscription_cycle",
        end + Duration::days(30),
    );
    free["total_amount"] = json!(0);
    assert_eq!(w.polar_hook("c2", "order.paid", free).await, StatusCode::OK);
    let mut yen = sub_order(
        None,
        "sub_1",
        "order_c3",
        "subscription_cycle",
        end + Duration::days(30),
    );
    yen["currency"] = json!("jpy");
    assert_eq!(w.polar_hook("c3", "order.paid", yen).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 1);
    let rows = w.audits("shop.subscription_mismatch").await;
    let reasons: Vec<&str> = rows.iter().map(|r| r["reason"].as_str().unwrap()).collect();
    assert_eq!(
        reasons,
        ["another product", "nothing paid", "another currency"]
    );

    // The right renewal still adds its period.
    let cycle = sub_order(
        None,
        "sub_1",
        "order_c4",
        "subscription_cycle",
        end + Duration::days(30),
    );
    assert_eq!(
        w.polar_hook("c4", "order.paid", cycle).await,
        StatusCode::OK
    );
    assert_eq!(w.periods(buyer.id).await.len(), 2);
}

#[tokio::test]
async fn polar_subscription_is_one_per_account() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("617").await;
    // A started checkout that can still be paid is handed out again, not a second one.
    let first = w.subscribe(&buyer).await;
    assert_eq!(w.subscribe(&buyer).await, first);
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);
    // Close to its end it isn't: a new checkout is made (the old one may still be paid).
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE polar_subscriptions SET checkout_expires_at = now() + interval '1 minute'
              WHERE checkout_id = $1",
        )
        .bind(&first)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let second = w.subscribe(&buyer).await;
    assert_ne!(second, first);
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 2);

    // The second checkout is paid: it is the account's subscription.
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&second),
        "sub_b",
        "order_b1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("d1", "order.paid", paid).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 1);

    // Then the old one is paid too: nothing more granted, revoked at Polar, audited for staff.
    let late = sub_order(
        Some(&first),
        "sub_a",
        "order_a1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("d2", "order.paid", late).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 1);
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_a").await.len(),
        1
    );
    let rows = w.audits("shop.subscription_duplicate").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["polar_subscription_id"], "sub_a");
    assert_eq!(rows[0]["live_subscription_id"], "sub_b");
    assert_eq!(rows[0]["refund"], "by_staff");
    let revokes = w.audits("shop.subscription_revoke").await;
    assert_eq!(
        revokes[0]["reason"], "duplicate_subscription",
        "{revokes:?}"
    );

    // Polar's events about it don't make it live again, and a renewal of it grants nothing.
    let data = json!({ "id": "sub_a", "status": "active", "cancel_at_period_end": false });
    assert_eq!(
        w.polar_hook("d3", "subscription.updated", data).await,
        StatusCode::OK
    );
    let renewal = sub_order(
        None,
        "sub_a",
        "order_a2",
        "subscription_cycle",
        end + Duration::days(30),
    );
    assert_eq!(
        w.polar_hook("d4", "order.paid", renewal).await,
        StatusCode::OK
    );
    assert_eq!(w.periods(buyer.id).await.len(), 1);
    assert_eq!(w.audit_count("shop.subscription_duplicate").await, 2);
    // Still renewing there, so its end is asked for again.
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_a").await.len(),
        2
    );
    assert!(w.revoke_jobs().await.is_empty());

    // Cancelling reaches the subscription that counts.
    let r = w.gql(Some(&buyer), CANCEL_SUBSCRIPTION, json!({})).await;
    assert_eq!(r["data"]["cancelSubscription"]["state"], "CANCELING", "{r}");
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_b").await.len(),
        1
    );

    // The database itself refuses a second live row for one account.
    let mut conn = w.db.conn().await;
    let twice = sqlx::query(
        "UPDATE polar_subscriptions SET status = 'active' WHERE polar_subscription_id = 'sub_a'",
    )
    .execute(&mut *conn)
    .await;
    assert!(twice.is_err());
}

#[tokio::test]
async fn billing_works_on_the_website_only() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("641", &["campaigns.manage", "codes.manage"]).await;
    let buyer = w.user("642").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_w",
        "order_w",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("w1", "order.paid", paid).await, StatusCode::OK);
    // What a token could reach: a campaign's trial and a code's.
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("Trial"))
        .await;
    let campaign = r["data"]["createCampaign"]["id"].clone();
    w.imported(buyer.id).await;
    let trial = json!({ "input": { "name": "Trial", "prefix": "", "count": 1,
        "subscriptionDays": 7 } });
    let r = w.gql(Some(&staff), CREATE_BATCH, trial).await;
    let trial = r["data"]["createCodeBatch"]["codes"][0].clone();
    assert!(campaign.is_string() && trial.is_string(), "{r}");

    let token = tokens::random_token();
    {
        let mut conn = w.db.conn().await;
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            buyer.id,
            SessionKind::Console,
            Duration::days(1),
        )
        .await
        .unwrap();
    }
    // Everything Polar was asked but the prices, which anyone may see.
    let asked = || {
        let calls = w.polar.calls.lock().unwrap();
        calls.iter().filter(|(p, _)| !p.starts_with("GET ")).count()
    };
    let before = asked();
    for (document, vars) in [
        (MY_SUBSCRIPTION, json!({})),
        (START_SUBSCRIPTION, json!({})),
        (CANCEL_SUBSCRIPTION, json!({})),
        (RESUME_SUBSCRIPTION, json!({})),
        (CHANGE_PLAN, json!({ "plan": "YEARLY" })),
        (KEEP_PLAN, json!({})),
        (SUBSCRIPTION_PORTAL, json!({})),
        (
            "mutation($r: String!) { startGiftCheckout(recipientId: $r, kind: MONTH) { transactionId } }",
            json!({ "r": staff.tid() }),
        ),
        (CLAIM, json!({ "c": campaign })),
        (REDEEM, json!({ "code": trial })),
    ] {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::from(
                json!({ "query": document, "variables": vars }).to_string(),
            ))
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = w.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let r: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(code(&r), "website_only", "{document}: {r}");
    }
    assert_eq!(asked(), before);
    // On the website nothing changes.
    assert_eq!(w.billing(&buyer).await["state"], "ACTIVE");
    w.db.close().await;
}

#[tokio::test]
async fn polar_subscription_cancel_keeps_the_paid_time_and_can_be_resumed() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("621").await;
    // Nothing to cancel before a payment.
    let r = w.gql(Some(&buyer), CANCEL_SUBSCRIPTION, json!({})).await;
    assert_eq!(code(&r), "no_subscription", "{r}");
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    let before = w.periods(buyer.id).await;

    let r = w.gql(Some(&buyer), CANCEL_SUBSCRIPTION, json!({})).await;
    assert_eq!(r["data"]["cancelSubscription"]["state"], "CANCELING", "{r}");
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_1").await,
        vec![json!({ "cancel_at_period_end": true })]
    );
    // The paid time stays; the subscriber stays a subscriber.
    assert_eq!(w.periods(buyer.id).await, before);
    assert!(w.subscribed(buyer.id).await);
    assert!(w.billing(&buyer).await["renewsAt"].is_null());

    // Polar's own events agree, and a revoke (nothing left to pay for) leaves the time too.
    let data = json!({ "id": "sub_1", "status": "active", "cancel_at_period_end": true,
        "current_period_end": end.to_rfc3339(), "customer_id": "cus_1" });
    assert_eq!(
        w.polar_hook("e1", "subscription.canceled", data).await,
        StatusCode::OK
    );
    assert_eq!(w.billing(&buyer).await["state"], "CANCELING");

    let r = w.gql(Some(&buyer), RESUME_SUBSCRIPTION, json!({})).await;
    assert_eq!(r["data"]["resumeSubscription"]["state"], "ACTIVE", "{r}");
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_1").await.last(),
        Some(&json!({ "cancel_at_period_end": false }))
    );
    let data = json!({ "id": "sub_1", "status": "active", "cancel_at_period_end": false,
        "current_period_end": end.to_rfc3339() });
    assert_eq!(
        w.polar_hook("e2", "subscription.uncanceled", data).await,
        StatusCode::OK
    );
    assert_eq!(w.billing(&buyer).await["state"], "ACTIVE");

    // Revoked at Polar: it is over, and what was paid for still runs.
    let data = json!({ "id": "sub_1", "status": "canceled" });
    assert_eq!(
        w.polar_hook("e3", "subscription.revoked", data).await,
        StatusCode::OK
    );
    let b = w.billing(&buyer).await;
    assert_eq!(b["state"], "ENDED", "{b}");
    assert_eq!(w.periods(buyer.id).await, before);
    assert!(w.subscribed(buyer.id).await);
    // Subscribing again is allowed once it is over.
    let again = w.gql(Some(&buyer), START_SUBSCRIPTION, json!({})).await;
    assert!(
        again["data"]["startSubscriptionCheckout"]["transactionId"].is_string(),
        "{again}"
    );
}

#[tokio::test]
async fn stopping_an_accounts_renewal_keeps_its_paid_time() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("628").await;
    let stop = || async {
        let mut conn = w.db.conn().await;
        cyex_tv_db::polar_subscriptions::stop_renewing(&mut conn, buyer.id, "account_blocked")
            .await
            .unwrap()
    };
    // A checkout that was never paid renews nothing.
    let checkout = w.subscribe(&buyer).await;
    assert_eq!(stop().await, 0);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    assert_eq!(w.polar_hook("b1", "order.paid", paid).await, StatusCode::OK);
    assert_eq!(stop().await, 1);
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_1");
    assert_eq!(jobs[0]["action"], "cancel");
    assert_eq!(jobs[0]["reason"], "account_blocked");
    assert!(w.subscribed(buyer.id).await);
    w.db.close().await;
}

/// A subscription paid for after its account was blocked for good, or asked to be deleted, renews
/// for nobody: its end is queued with the payment.
#[tokio::test]
async fn a_subscription_paid_for_a_closed_account_does_not_renew() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    for (n, (close, why)) in [
        ("blocked_at = now()", Some("account_blocked")),
        (
            "deleted_at = now(), erase_after = now() + interval '30 days'",
            Some("account_deletion"),
        ),
        (
            "blocked_at = now(), blocked_until = now() + interval '1 day'",
            None,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let buyer = w.user(&format!("66{n}")).await;
        let checkout = w.subscribe(&buyer).await;
        w.sql(&format!(
            "UPDATE accounts SET {close} WHERE id = '{}'",
            buyer.id
        ))
        .await;
        let before = w.revoke_jobs().await.len();
        let end = Utc::now() + Duration::days(30);
        let (sub, order) = (format!("sub_closed{n}"), format!("order_closed{n}"));
        let paid = sub_order(Some(&checkout), &sub, &order, "subscription_create", end);
        assert_eq!(
            w.polar_hook(&format!("closed{n}"), "order.paid", paid)
                .await,
            StatusCode::OK
        );
        let jobs = w.revoke_jobs().await;
        assert_eq!(jobs.len() - before, usize::from(why.is_some()), "{jobs:?}");
        if let Some(why) = why {
            let job = jobs.last().unwrap();
            assert_eq!(job["reason"], why);
            assert_eq!(job["action"], "cancel");
            assert_eq!(job["polar_subscription_id"], sub);
        }
    }
    w.db.close().await;
}

/// Staff blocking an account for good stops its renewal, whichever switch they use; a block that
/// ends on its own leaves it.
#[tokio::test]
async fn blocking_an_account_for_good_stops_its_renewal() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("631", &["users.restrict"]).await;
    let place = "mutation($a: String!, $u: String) { placeRestriction(accountId: $a, input: { kind: ACCOUNT, until: $u, reason: \"spam\" }) { blocked } }";
    let switch =
        "mutation($a: String!) { restrictAccount(accountId: $a, blocked: true) { blocked } }";
    let soon = (Utc::now() + Duration::days(3)).to_rfc3339();
    for (n, (query, until, stops, field)) in [
        (place, Some(soon.as_str()), 0, "placeRestriction"),
        (place, None, 1, "placeRestriction"),
        (switch, None, 1, "restrictAccount"),
    ]
    .into_iter()
    .enumerate()
    {
        let buyer = w.subscriber(&format!("64{n}"), &format!("block{n}")).await;
        let before = w.revoke_jobs().await.len();
        let vars = json!({ "a": ids::to_text(buyer.id), "u": until });
        let r = w.gql(Some(&staff), query, vars).await;
        assert_eq!(r["data"][field]["blocked"], true, "{r}");
        let jobs = w.revoke_jobs().await;
        assert_eq!(jobs.len() - before, stops, "{jobs:?}");
        if stops == 1 {
            let job = jobs.last().unwrap();
            assert_eq!(job["polar_subscription_id"], format!("sub_block{n}"));
            assert_eq!(job["action"], "cancel");
        }
    }
    w.db.close().await;
}

#[tokio::test]
async fn polar_subscription_events_out_of_order_keep_the_newest_state() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("625").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("o1", "order.paid", paid).await, StatusCode::OK);
    let revoked = json!({ "id": "sub_1", "status": "canceled",
        "modified_at": "2027-01-05T10:00:00Z" });
    assert_eq!(
        w.polar_hook("o2", "subscription.revoked", revoked).await,
        StatusCode::OK
    );
    assert_eq!(w.billing(&buyer).await["state"], "ENDED");
    // An `updated` from before the revoke, delivered late: ignored.
    let late = json!({ "id": "sub_1", "status": "active", "cancel_at_period_end": false,
        "modified_at": "2027-01-05T09:00:00Z" });
    assert_eq!(
        w.polar_hook("o3", "subscription.updated", late).await,
        StatusCode::OK
    );
    assert_eq!(w.billing(&buyer).await["state"], "ENDED");
    // A newer one is taken.
    let newer = json!({ "id": "sub_1", "status": "active", "cancel_at_period_end": true,
        "modified_at": "2027-01-05T11:00:00Z" });
    assert_eq!(
        w.polar_hook("o4", "subscription.updated", newer).await,
        StatusCode::OK
    );
    assert_eq!(w.billing(&buyer).await["state"], "CANCELING");
}

#[tokio::test]
async fn a_late_subscription_payment_gives_its_time_and_keeps_the_newer_state() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("626").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("l1", "order.paid", paid).await, StatusCode::OK);
    let later = Utc::now() + Duration::days(60);
    let canceled = json!({ "id": "sub_1", "status": "active", "cancel_at_period_end": true,
        "current_period_end": later.to_rfc3339(), "product_id": SUB_YEARLY_PRODUCT,
        "modified_at": "2027-01-05T10:00:00Z" });
    assert_eq!(
        w.polar_hook("l2", "subscription.canceled", canceled).await,
        StatusCode::OK
    );
    assert_eq!(w.billing(&buyer).await["state"], "CANCELING");
    // The renewal's payment from before the cancel arrives after it.
    let mut late = sub_order(None, "sub_1", "order_s2", "subscription_cycle", later);
    late["subscription"]["modified_at"] = json!("2027-01-05T09:00:00Z");
    assert_eq!(w.polar_hook("l3", "order.paid", late).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 2);
    assert_eq!(w.billing(&buyer).await["state"], "CANCELING");
    let mut conn = w.db.conn().await;
    let (plan, period_end): (String, chrono::DateTime<Utc>) = sqlx::query_as(
        "SELECT plan, current_period_end FROM polar_subscriptions WHERE polar_subscription_id = 'sub_1'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(plan, "yearly");
    assert!((period_end - later).num_seconds().abs() < 2);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_refund_that_arrives_while_its_payment_is_handled_ends_the_time() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    // Giving the time takes a second, with the subscription's row locked.
    for q in [
        "CREATE FUNCTION test_slow() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN PERFORM pg_sleep(1); RETURN NEW; END $$",
        "CREATE TRIGGER test_slow BEFORE INSERT ON account_subscriptions
         FOR EACH ROW EXECUTE FUNCTION test_slow()",
    ] {
        w.sql(q).await;
    }
    let buyer = w.user("627").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    let mut refunded = paid.clone();
    refunded["status"] = json!("refunded");
    let refund = async {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        w.polar_hook("q2", "order.refunded", refunded).await
    };
    let (a, b) = tokio::join!(w.polar_hook("q1", "order.paid", paid), refund);
    assert_eq!((a, b), (StatusCode::OK, StatusCode::OK));
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 1);
    assert!(periods[0].2, "the refunded period is over");
    assert!(!w.subscribed(buyer.id).await);
    assert_eq!(w.billing(&buyer).await["state"], "ENDED");
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_1").await.len(),
        1
    );
    w.db.close().await;
}

#[tokio::test]
async fn polar_subscription_refund_ends_it_at_once() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("631").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    assert!(w.subscribed(buyer.id).await);

    // A partial refund changes nothing.
    let partial =
        json!({ "id": "order_s1", "status": "partially_refunded", "subscription_id": "sub_1" });
    assert_eq!(
        w.polar_hook("r0", "order.refunded", partial).await,
        StatusCode::OK
    );
    assert!(w.subscribed(buyer.id).await);
    assert!(
        w.polar_calls("DELETE /v1/subscriptions/sub_1")
            .await
            .is_empty()
    );

    // A refund of an order that isn't a period of ours: ignored.
    let other =
        json!({ "id": "order_other", "status": "refunded", "subscription_id": "sub_other" });
    assert_eq!(
        w.polar_hook("r1", "order.refunded", other).await,
        StatusCode::OK
    );
    assert!(w.subscribed(buyer.id).await);

    // The full refund: the period ends now and Polar is told to stop renewing.
    let full = json!({ "id": "order_s1", "status": "refunded", "subscription_id": "sub_1" });
    assert_eq!(
        w.polar_hook("r2", "order.refunded", full.clone()).await,
        StatusCode::OK
    );
    assert!(!w.subscribed(buyer.id).await);
    assert!(w.periods(buyer.id).await[0].2);
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_1").await.len(),
        1
    );
    // Polar was called after the webhook committed, with no row of it still locked.
    assert_eq!(*w.polar.revoked_committed.lock().unwrap(), vec![true]);
    let ended = w.audits("shop.subscription_ended").await;
    assert_eq!(ended[0]["revoke"], "pending", "{ended:?}");
    let revokes = w.audits("shop.subscription_revoke").await;
    assert_eq!(revokes.len(), 1);
    assert_eq!(revokes[0]["outcome"], "revoked", "{revokes:?}");
    assert_eq!(revokes[0]["polar_subscription_id"], "sub_1");
    assert_eq!(w.billing(&buyer).await["state"], "ENDED");
    // Again: nothing more is done.
    assert_eq!(
        w.polar_hook("r3", "order.refunded", full).await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_1").await.len(),
        1
    );

    // Polar refusing the revoke doesn't keep the refunded buyer subscribed.
    let buyer = w.user("632").await;
    let checkout = w.subscribe(&buyer).await;
    let paid = sub_order(
        Some(&checkout),
        "sub_2",
        "order_s2",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("m2", "order.paid", paid).await, StatusCode::OK);
    w.polar.revoke_fails.store(true, Ordering::SeqCst);
    let full = json!({ "id": "order_s2", "status": "refunded", "subscription_id": "sub_2" });
    assert_eq!(
        w.polar_hook("r4", "order.refunded", full).await,
        StatusCode::OK
    );
    assert!(!w.subscribed(buyer.id).await);
    // The failure is audited after the commit, for staff.
    let revokes = w.audits("shop.subscription_revoke").await;
    assert_eq!(revokes.len(), 2);
    assert_eq!(revokes[1]["outcome"], "failed", "{revokes:?}");
    // The worker has it, once; nothing is left of the one that got through.
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_2");
    assert_eq!(jobs[0]["polar_order_id"], "order_s2");
}

/// The end of a refunded subscription is stored with the refund itself: the api may stop before it
/// asks Polar, and the event isn't sent again.
#[tokio::test]
async fn the_end_of_a_refunded_subscription_is_queued_with_the_refund() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("641").await;
    let checkout = w.subscribe(&buyer).await;
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    // Nothing can be recorded once the refund is committed, as when the api stops there.
    w.sql(
        "CREATE FUNCTION stopped() RETURNS trigger LANGUAGE plpgsql AS
             $$ BEGIN RAISE EXCEPTION 'stopped'; END $$",
    )
    .await;
    w.sql(
        "CREATE TRIGGER stopped BEFORE INSERT ON audit_log FOR EACH ROW
             WHEN (NEW.action = 'shop.subscription_revoke') EXECUTE FUNCTION stopped()",
    )
    .await;
    w.polar.revoke_fails.store(true, Ordering::SeqCst);
    let full = json!({ "id": "order_s1", "status": "refunded", "subscription_id": "sub_1" });
    assert_eq!(
        w.polar_hook("r1", "order.refunded", full).await,
        StatusCode::OK
    );
    assert!(!w.subscribed(buyer.id).await);
    assert_eq!(w.audit_count("shop.subscription_revoke").await, 0);
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_1");
    assert_eq!(jobs[0]["action"], "revoke");
    w.db.close().await;
}

/// The provider's own portal can turn renewal on again for an account that is closed here.
#[tokio::test]
async fn a_blocked_account_s_resumed_subscription_is_stopped_again() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("642").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    let event = |cancel: bool| {
        json!({ "id": "sub_1", "status": "active", "cancel_at_period_end": cancel,
            "current_period_end": end.to_rfc3339() })
    };
    w.sql("UPDATE accounts SET blocked_at = now()").await;
    assert_eq!(
        w.polar_hook("e1", "subscription.canceled", event(true))
            .await,
        StatusCode::OK
    );
    assert!(w.revoke_jobs().await.is_empty());
    assert_eq!(
        w.polar_hook("e2", "subscription.uncanceled", event(false))
            .await,
        StatusCode::OK
    );
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["action"], "cancel");
    assert_eq!(jobs[0]["reason"], "account_blocked");
    w.db.close().await;
}

#[tokio::test]
async fn polar_subscription_refund_before_the_payment_is_not_lost() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("635").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    // The payment failed here (or comes late); the buyer was refunded in Polar meanwhile.
    let refunded = json!({ "id": "order_s1", "status": "refunded", "billing_reason": "subscription_create",
        "checkout_id": checkout, "product_id": SUB_PRODUCT, "subscription_id": "sub_1" });
    assert_eq!(
        w.polar_hook("r1", "order.refunded", refunded.clone()).await,
        StatusCode::OK
    );
    let rows = w.audits("shop.subscription_refunded_unpaid").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["polar_order_id"], "order_s1");
    assert_eq!(rows[0]["revoke"], "pending");
    // Its subscription is ours (the stored checkout): revoked at Polar after the commit.
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_1").await.len(),
        1
    );
    // The same refund again changes nothing more.
    assert_eq!(
        w.polar_hook("r1b", "order.refunded", refunded).await,
        StatusCode::OK
    );
    assert_eq!(w.audit_count("shop.subscription_refunded_unpaid").await, 1);

    // Now the payment's retry arrives: nothing is granted, and it is audited.
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    assert!(w.periods(buyer.id).await.is_empty());
    assert!(!w.subscribed(buyer.id).await);
    assert_eq!(
        w.audit_count("shop.subscription_paid_after_refund").await,
        1
    );
    assert_eq!(w.billing(&buyer).await["state"], "ENDED");
    // Revoked once only.
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_1").await.len(),
        1
    );

    // A refund of another product's subscription order is not remembered.
    let theirs = json!({ "id": "order_x", "status": "refunded", "billing_reason": "subscription_cycle",
        "product_id": "another", "subscription_id": "sub_x" });
    assert_eq!(
        w.polar_hook("r2", "order.refunded", theirs).await,
        StatusCode::OK
    );
    assert_eq!(w.audit_count("shop.subscription_refunded_unpaid").await, 1);
}

#[tokio::test]
async fn polar_subscription_of_an_erased_account_is_revoked_and_its_renewals_audited() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("638").await;
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);

    // The erase queues the revoke at Polar for the worker (retried until Polar answers).
    {
        let mut conn = w.db.conn().await;
        cyex_tv_db::privacy::erase_account(&mut conn, buyer.id)
            .await
            .unwrap();
        let queued: Vec<Value> =
            sqlx::query_scalar("SELECT payload FROM jobs WHERE kind = 'polar.subscription_revoke'")
                .fetch_all(&mut *conn)
                .await
                .unwrap();
        assert_eq!(queued.len(), 1, "{queued:?}");
        assert_eq!(queued[0]["polar_subscription_id"], "sub_1");
        assert_eq!(queued[0]["action"], "revoke");
        assert_eq!(queued[0]["reason"], "account_erased");
        assert_eq!(queued[0]["account_id"], buyer.tid().as_str());
    }

    // A renewal Polar charged anyway names a subscription we no longer know: audited, not
    // dropped, because the product is ours.
    let renewal = sub_order(
        None,
        "sub_1",
        "order_s2",
        "subscription_cycle",
        end + Duration::days(30),
    );
    assert_eq!(
        w.polar_hook("m2", "order.paid", renewal).await,
        StatusCode::OK
    );
    let rows = w.audits("shop.subscription_order_unknown").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["polar_order_id"], "order_s2");
    assert_eq!(rows[0]["total_amount"], 300);
    // Tagged as ours by metadata only: audited too.
    let mut tagged = sub_order(None, "sub_9", "order_s9", "subscription_cycle", end);
    tagged["product_id"] = json!("renamed-product");
    tagged["metadata"] = json!({ "cyex_tv_kind": "subscription" });
    assert_eq!(
        w.polar_hook("m3", "order.paid", tagged).await,
        StatusCode::OK
    );
    assert_eq!(w.audit_count("shop.subscription_order_unknown").await, 2);
    // Another product's subscription: ignored, not audited.
    let mut theirs = sub_order(None, "sub_x", "order_x", "subscription_cycle", end);
    theirs["product_id"] = json!("deck-product");
    assert_eq!(
        w.polar_hook("m4", "order.paid", theirs).await,
        StatusCode::OK
    );
    assert_eq!(w.audit_count("shop.subscription_order_unknown").await, 2);
}

#[tokio::test]
async fn polar_subscription_portal_is_polars_and_only_after_a_payment() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("641").await;
    let r = w.gql(Some(&buyer), SUBSCRIPTION_PORTAL, json!({})).await;
    assert_eq!(code(&r), "no_subscription", "{r}");
    let checkout = w.subscribe(&buyer).await;
    // Still only a started checkout: no customer yet.
    let r = w.gql(Some(&buyer), SUBSCRIPTION_PORTAL, json!({})).await;
    assert_eq!(code(&r), "no_subscription", "{r}");
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    let r = w.gql(Some(&buyer), SUBSCRIPTION_PORTAL, json!({})).await;
    assert!(
        r["data"]["subscriptionPortal"]
            .as_str()
            .unwrap()
            .starts_with("https://polar.sh/"),
        "{r}"
    );
    let calls = w.polar_calls("POST /v1/customer-sessions/").await;
    assert_eq!(calls[0]["external_customer_id"], buyer.tid().as_str());
    assert!(
        calls[0]["return_url"]
            .as_str()
            .unwrap()
            .ends_with("/me/settings/billing")
    );
    // A link on another host is never handed out.
    w.polar.bad_portal.store(true, Ordering::SeqCst);
    let r = w.gql(Some(&buyer), SUBSCRIPTION_PORTAL, json!({})).await;
    assert_eq!(code(&r), "payment_provider_error", "{r}");
    // Every call carried the token and the pinned version.
    assert!(
        w.polar
            .tokens
            .lock()
            .unwrap()
            .iter()
            .all(|t| t == &format!("Bearer {POLAR_TOKEN} 2027-01"))
    );
}

// Staff refunds of a subscription payment (ADR 0049, amendment 2027/01/12).

const SUB_PAYMENTS: &str = "query($a: String!) { accountSubscriptionPayments(accountId: $a) {
    polarOrderId polarSubscriptionId amountCents currency billingReason granted status paidAt
    refundRequestedAt refundedAt } }";
const SUB_REFUND: &str = "mutation($id: String!, $reason: String!) {
    refundSubscriptionPayment(polarOrderId: $id, reason: $reason) {
    polarOrderId status refundRequestedAt refundedAt } }";

impl World {
    /// A subscriber with one paid order (`order_<tag>` of `sub_<tag>`, 300 cents).
    async fn subscriber(&self, twitch_id: &str, tag: &str) -> User {
        let buyer = self.user(twitch_id).await;
        let checkout = self.subscribe(&buyer).await;
        let paid = sub_order(
            Some(&checkout),
            &format!("sub_{tag}"),
            &format!("order_{tag}"),
            "subscription_create",
            Utc::now() + Duration::days(30),
        );
        assert_eq!(
            self.polar_hook(&format!("paid_{tag}"), "order.paid", paid)
                .await,
            StatusCode::OK
        );
        assert!(self.subscribed(buyer.id).await);
        buyer
    }

    async fn sub_refund(&self, by: &User, order: &str) -> Value {
        self.gql(
            Some(by),
            SUB_REFUND,
            json!({ "id": order, "reason": "asked by the subscriber" }),
        )
        .await
    }

    async fn sub_payments(&self, by: &User, account: &User) -> Value {
        self.gql(Some(by), SUB_PAYMENTS, json!({ "a": account.tid() }))
            .await
    }
}

/// The end of the renewal is queued with the deletion itself, so nothing that happens to the request
/// afterwards can leave a deleted account being charged.
#[tokio::test]
async fn deleting_an_account_queues_the_end_of_its_renewal() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("639").await;
    let checkout = w.subscribe(&buyer).await;
    let paid = sub_order(
        Some(&checkout),
        "sub_1",
        "order_s1",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    assert_eq!(w.polar_hook("m1", "order.paid", paid).await, StatusCode::OK);
    let r = w
        .gql(
            Some(&buyer),
            "mutation { deleteAccount(confirm: \"user639\") }",
            json!({}),
        )
        .await;
    assert_eq!(r["data"]["deleteAccount"], true, "{r}");
    let mut conn = w.db.conn().await;
    let queued: Vec<Value> =
        sqlx::query_scalar("SELECT payload FROM jobs WHERE kind = 'polar.subscription_revoke'")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert_eq!(queued[0]["polar_subscription_id"], "sub_1");
    assert_eq!(queued[0]["action"], "cancel");
    assert_eq!(queued[0]["reason"], "account_deletion");
    assert_eq!(queued[0]["account_id"], buyer.tid().as_str());
    drop(conn);
    // The worker tells Polar, not the request.
    assert!(
        w.polar_calls("PATCH /v1/subscriptions/sub_1")
            .await
            .is_empty()
    );
    w.db.close().await;
}

#[tokio::test]
async fn staff_refund_a_subscription_payment_and_the_webhook_ends_it() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.subscriber("701", "r1").await;
    let staff = w
        .staff("702", &["shop.orders", "subscriptions.refund"])
        .await;
    let reader = w.staff("703", &["shop.orders"]).await;
    let refunder_only = w.staff("704", &["subscriptions.refund"]).await;
    let plain = w.user("705").await;

    // The payment is listed for staff, as Polar took it.
    let r = w.sub_payments(&reader, &buyer).await;
    let p = &r["data"]["accountSubscriptionPayments"][0];
    assert_eq!(p["polarOrderId"], "order_r1", "{r}");
    assert_eq!(p["polarSubscriptionId"], "sub_r1");
    assert_eq!(p["amountCents"], 300);
    assert_eq!(p["currency"], "EUR");
    assert_eq!(p["billingReason"], "subscription_create");
    assert_eq!(p["granted"], true);
    assert_eq!(p["status"], "PAID");
    // A refund permission alone doesn't read them; nobody without one refunds.
    assert_eq!(
        code(&w.sub_payments(&refunder_only, &buyer).await),
        "forbidden"
    );
    assert_eq!(code(&w.sub_payments(&plain, &buyer).await), "forbidden");
    for who in [&reader, &plain] {
        let r = w.sub_refund(who, "order_r1").await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    // `shop.orders` alone no longer refunds one-time orders either.
    let r = w
        .gql(
            Some(&reader),
            REFUND,
            json!({ "id": ids::to_text(ids::new_id()) }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    assert!(w.polar_calls("/v1/refunds/").await.is_empty());

    // Unknown orders, and a reason is required.
    assert_eq!(code(&w.sub_refund(&staff, "order_nope").await), "not_found");
    let r = w
        .gql(
            Some(&staff),
            SUB_REFUND,
            json!({ "id": "order_r1", "reason": " " }),
        )
        .await;
    assert_eq!(code(&r), "bad_reason", "{r}");

    // The refund: Polar is asked for the whole payment, before tax (it adds the tax); nothing
    // else changes until its webhook.
    *w.polar.order_refundable.lock().unwrap() = Some(252);
    let r = w.sub_refund(&staff, "order_r1").await;
    let out = &r["data"]["refundSubscriptionPayment"];
    assert_eq!(out["status"], "REFUND_REQUESTED", "{r}");
    assert!(out["refundedAt"].is_null());
    let calls = w.polar_calls("/v1/refunds/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["order_id"], "order_r1");
    assert_eq!(calls[0]["amount"], 252);
    assert_eq!(w.polar_calls("GET /v1/orders/order_r1").await.len(), 1);
    assert_eq!(calls[0]["reason"], "customer_request");
    assert_eq!(calls[0]["comment"], "Refunded by cyex.tv");
    assert!(w.subscribed(buyer.id).await);
    // Audited with the staff member as actor.
    {
        let mut conn = w.db.conn().await;
        let actors: Vec<Option<Uuid>> = sqlx::query_scalar(
            "SELECT actor_account_id FROM audit_log
              WHERE action IN ('shop.subscription_refund_requested', 'shop.subscription_refund')
              ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap();
        assert_eq!(actors, vec![Some(staff.id), Some(staff.id)]);
    }
    let requested = w.audits("shop.subscription_refund_requested").await;
    assert_eq!(requested[0]["reason"], "asked by the subscriber");
    assert_eq!(requested[0]["amount_cents"], 300);
    // A second click while Polar's webhook is on its way: no second refund.
    let r = w.sub_refund(&staff, "order_r1").await;
    assert_eq!(code(&r), "refund_in_progress", "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);

    // Polar's webhook: the subscription ends at once and is revoked at Polar.
    let full = json!({ "id": "order_r1", "status": "refunded", "subscription_id": "sub_r1" });
    assert_eq!(
        w.polar_hook("refunded_r1", "order.refunded", full).await,
        StatusCode::OK
    );
    assert!(!w.subscribed(buyer.id).await);
    assert_eq!(w.billing(&buyer).await["state"], "ENDED");
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_r1").await.len(),
        1
    );
    let r = w.sub_payments(&reader, &buyer).await;
    let p = &r["data"]["accountSubscriptionPayments"][0];
    assert_eq!(p["status"], "REFUNDED", "{r}");
    assert!(p["refundedAt"].is_string());
    // Refunded: a clear answer, and Polar isn't asked again.
    let r = w.sub_refund(&staff, "order_r1").await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
}

#[tokio::test]
async fn a_subscription_refund_polar_refuses_changes_nothing() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.subscriber("711", "f1").await;
    let staff = w
        .staff("712", &["shop.orders", "subscriptions.refund"])
        .await;
    *w.polar.refund_error.lock().unwrap() = Some("Internal".into());
    let r = w.sub_refund(&staff, "order_f1").await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    // Nothing changed: still paid, still subscribed, the failure audited.
    let r = w.sub_payments(&staff, &buyer).await;
    let p = &r["data"]["accountSubscriptionPayments"][0];
    assert_eq!(p["status"], "PAID", "{r}");
    assert!(p["refundRequestedAt"].is_null());
    assert!(w.subscribed(buyer.id).await);
    assert_eq!(w.audit_count("shop.subscription_refund_failed").await, 1);
    assert_eq!(w.audit_count("shop.subscription_refund").await, 0);
    // Polar saying it was refunded already: the clear code, nothing changed here either.
    *w.polar.refund_error.lock().unwrap() = Some("AlreadyRefunded".into());
    let r = w.sub_refund(&staff, "order_f1").await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    assert!(w.subscribed(buyer.id).await);
    // Polar works again: the refund can be asked for.
    *w.polar.refund_error.lock().unwrap() = None;
    let r = w.sub_refund(&staff, "order_f1").await;
    assert_eq!(
        r["data"]["refundSubscriptionPayment"]["status"], "REFUND_REQUESTED",
        "{r}"
    );
}

#[tokio::test]
async fn two_refunds_of_one_subscription_payment_at_once_make_one() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    w.subscriber("721", "c1").await;
    let staff = w.staff("722", &["subscriptions.refund"]).await;
    let (a, b) = tokio::join!(
        w.sub_refund(&staff, "order_c1"),
        w.sub_refund(&staff, "order_c1")
    );
    let ok = [&a, &b]
        .iter()
        .filter(|r| r["data"]["refundSubscriptionPayment"]["status"] == "REFUND_REQUESTED")
        .count();
    let busy = [&a, &b]
        .iter()
        .filter(|r| code(r) == "refund_in_progress")
        .count();
    assert_eq!((ok, busy), (1, 1), "{a} {b}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
}

#[tokio::test]
async fn subscription_refunds_need_polar_and_payments_outlive_an_erase() {
    // No Polar: a stored payment can't be refunded, and nothing is marked.
    let Some(w) = World::with(false, false, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("731").await;
    let staff = w
        .staff("732", &["shop.orders", "subscriptions.refund"])
        .await;
    {
        let mut conn = w.db.conn().await;
        cyex_tv_db::polar_subscriptions::record_payment(
            &mut conn,
            cyex_tv_db::polar_subscriptions::NewPayment {
                provider: "polar",
                polar_order_id: "order_u1",
                polar_subscription_id: "sub_u1",
                account: buyer.id,
                amount_cents: 300,
                currency: "EUR",
                billing_reason: Some("subscription_cycle"),
                granted: true,
            },
        )
        .await
        .unwrap();
    }
    let r = w.sub_refund(&staff, "order_u1").await;
    assert_eq!(code(&r), "refund_unavailable", "{r}");
    let r = w.sub_payments(&staff, &buyer).await;
    assert_eq!(
        r["data"]["accountSubscriptionPayments"][0]["status"], "PAID",
        "{r}"
    );
    assert_eq!(w.audit_count("shop.subscription_refund_requested").await, 0);

    // Erasing the account keeps its payments (like its orders), still naming it.
    let mut conn = w.db.conn().await;
    cyex_tv_db::privacy::erase_account(&mut conn, buyer.id)
        .await
        .unwrap();
    let kept: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT account_id FROM polar_subscription_payments WHERE polar_order_id = 'order_u1'",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(kept, vec![Some(buyer.id)]);
}

#[tokio::test]
async fn a_refund_polar_doesnt_answer_stays_requested() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.subscriber("741", "u1").await;
    let staff = w
        .staff("742", &["shop.orders", "subscriptions.refund"])
        .await;
    // A 500: Polar may have refunded it. The mark stays, so a second click sends nothing.
    *w.polar.refund_error.lock().unwrap() = Some("Internal".into());
    *w.polar.refund_status.lock().unwrap() = Some(500);
    let r = w.sub_refund(&staff, "order_u1").await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("may still go through"),
        "{r}"
    );
    let r = w.sub_payments(&staff, &buyer).await;
    assert_eq!(
        r["data"]["accountSubscriptionPayments"][0]["status"], "REFUND_REQUESTED",
        "{r}"
    );
    let failed = w.audits("shop.subscription_refund_failed").await;
    assert_eq!(failed[0]["outcome"], "unknown", "{failed:?}");
    *w.polar.refund_error.lock().unwrap() = None;
    let r = w.sub_refund(&staff, "order_u1").await;
    assert_eq!(code(&r), "refund_in_progress", "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
    assert!(w.subscribed(buyer.id).await);

    // A 422: Polar refused. The mark goes, and the refund can be asked for again at once.
    let buyer = w.subscriber("743", "u2").await;
    *w.polar.refund_error.lock().unwrap() = Some("RequestValidationError".into());
    *w.polar.refund_status.lock().unwrap() = Some(422);
    let r = w.sub_refund(&staff, "order_u2").await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    let r = w.sub_payments(&staff, &buyer).await;
    assert_eq!(
        r["data"]["accountSubscriptionPayments"][0]["status"], "PAID",
        "{r}"
    );
    assert_eq!(
        w.audits("shop.subscription_refund_failed").await[1]["outcome"],
        "refused"
    );
    *w.polar.refund_error.lock().unwrap() = None;
    let r = w.sub_refund(&staff, "order_u2").await;
    assert_eq!(
        r["data"]["refundSubscriptionPayment"]["status"], "REFUND_REQUESTED",
        "{r}"
    );
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 3);
}

#[tokio::test]
async fn an_order_refund_polar_doesnt_answer_stays_requested() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("751").await;
    let refunder = w.staff("752", &["shop.orders", "shop.refund"]).await;
    let badge = w.badge("Unknown").await;
    let item = w
        .item(&owner, bundle_input("Unknown", &[&badge], &[]))
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let paid = polar_order(&txn, &order, "polar_order_unk", 499);
    assert_eq!(
        w.polar_hook("msg_unk", "order.paid", paid).await,
        StatusCode::OK
    );
    *w.polar.refund_error.lock().unwrap() = Some("Internal".into());
    *w.polar.refund_status.lock().unwrap() = Some(503);
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    // Still requested: a second click sends nothing, and the cosmetics stay until it settles.
    let r = w.gql(Some(&refunder), REFUND, json!({ "id": order })).await;
    assert_eq!(code(&r), "refund_in_progress", "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
    let failed = w.audits("shop.refund_failed").await;
    assert_eq!(failed[0]["outcome"], "unknown", "{failed:?}");
}

const START_YEARLY: &str =
    "mutation { startSubscriptionCheckout(plan: YEARLY) { transactionId checkoutUrl provider } }";
const MY_PLAN: &str = "{ mySubscription { available state plan offers { plan } } }";

#[tokio::test]
async fn polar_yearly_plan_buys_a_year_and_its_renewal_stays_a_year_behind_gifted_time() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("691").await;
    let b = w.gql(Some(&buyer), MY_PLAN, json!({})).await;
    let offers = &b["data"]["mySubscription"]["offers"];
    assert_eq!(
        offers,
        &json!([{ "plan": "MONTHLY" }, { "plan": "YEARLY" }]),
        "{b}"
    );
    assert!(b["data"]["mySubscription"]["plan"].is_null(), "{b}");

    let r = w.gql(Some(&buyer), START_YEARLY, json!({})).await;
    let checkout = r["data"]["startSubscriptionCheckout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let calls = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["products"], json!([SUB_YEARLY_PRODUCT]));
    // Asking for the monthly plan now neither hands out the yearly checkout nor opens a second.
    let r = w.gql(Some(&buyer), START_SUBSCRIPTION, json!({})).await;
    assert_eq!(code(&r), "checkout_open", "{r}");
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);

    // The first payment, of the yearly product: a year.
    let start = Utc::now();
    let end = start + Duration::days(365);
    let mut paid = sub_order(
        Some(&checkout),
        "sub_y",
        "order_y1",
        "subscription_create",
        end,
    );
    paid["product_id"] = json!(SUB_YEARLY_PRODUCT);
    paid["subscription"]["current_period_start"] = json!(start.to_rfc3339());
    assert_eq!(w.polar_hook("y1", "order.paid", paid).await, StatusCode::OK);
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 1);
    // Access lasts a day past the year, until the renewal is paid (ADR 0104).
    let renewed_by = end + Duration::days(1);
    assert!(
        (periods[0].1 - renewed_by).num_seconds().abs() < 2,
        "{periods:?}"
    );
    let b = w.gql(Some(&buyer), MY_PLAN, json!({})).await;
    assert_eq!(b["data"]["mySubscription"]["plan"], "YEARLY", "{b}");

    // Thirty gifted days after the paid year.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
             VALUES ($1, $2, 'subscriber', 'gift', $3, $3 + interval '30 days')",
        )
        .bind(cyex_tv_db::ids::new_id())
        .bind(buyer.id)
        .bind(periods[0].1)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    // The renewal comes after the gifted days and is still a whole year, though Polar's own
    // period ends 30 days earlier.
    let renew_end = end + Duration::days(365);
    let mut cycle = sub_order(None, "sub_y", "order_y2", "subscription_cycle", renew_end);
    cycle["product_id"] = json!(SUB_YEARLY_PRODUCT);
    cycle["subscription"]["current_period_start"] = json!(end.to_rfc3339());
    assert_eq!(
        w.polar_hook("y2", "order.paid", cycle).await,
        StatusCode::OK
    );
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 3, "{periods:?}");
    assert_eq!(periods[2].0, periods[1].1);
    assert_eq!((periods[2].1 - periods[2].0).num_days(), 366, "{periods:?}");

    // A period end Polar sets far away is not believed: the plan's year counts.
    let mut far = sub_order(
        None,
        "sub_y",
        "order_y3",
        "subscription_cycle",
        end + Duration::days(4000),
    );
    far["product_id"] = json!(SUB_YEARLY_PRODUCT);
    assert_eq!(w.polar_hook("y3", "order.paid", far).await, StatusCode::OK);
    let periods = w.periods(buyer.id).await;
    assert_eq!((periods[3].1 - periods[3].0).num_days(), 366, "{periods:?}");
}

// Account editors and the owner's subscription (ADR 0014's billing flags).

const OWNER_BILLING: &str =
    "query($a: String) { mySubscription(accountId: $a) { state plan nextPlan canManage } }";
const OWNER_CANCEL: &str = "mutation($o: String) { cancelSubscription(ownerId: $o) { state } }";
const OWNER_RESUME: &str = "mutation($o: String) { resumeSubscription(ownerId: $o) { state } }";
const OWNER_CHANGE: &str = "mutation($o: String, $plan: SubscriptionPlan!) { changeSubscriptionPlan(ownerId: $o, plan: $plan) { plan nextPlan } }";
const OWNER_KEEP: &str =
    "mutation($o: String) { keepSubscriptionPlan(ownerId: $o) { plan nextPlan } }";
const OWNER_PORTAL: &str = "mutation($o: String) { subscriptionPortal(ownerId: $o) }";
const OWNER_START: &str =
    "mutation($o: String) { startSubscriptionCheckout(ownerId: $o) { transactionId provider } }";

impl World {
    /// Makes `editor` an account editor of `owner` with these stored flags.
    async fn editor_of(&self, owner: &User, editor: &User, flags: &[&str]) {
        let mut conn = self.db.conn().await;
        let flags: Vec<String> = flags.iter().map(|f| (*f).to_owned()).collect();
        cyex_tv_db::editors::add(&mut conn, owner.id, editor.id, &flags, Some(owner.id))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn polar_subscription_follows_the_editors_billing_flags() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user("710").await;
    let sub_only = w.user("711").await;
    let pay_only = w.user("712").await;
    let both = w.user("713").await;
    let other_flags = w.user("714").await;
    let stranger = w.user("715").await;
    w.editor_of(&owner, &sub_only, &["billing_subscription"])
        .await;
    w.editor_of(&owner, &pay_only, &["billing_payment"]).await;
    w.editor_of(&owner, &both, &["billing_subscription", "billing_payment"])
        .await;
    w.editor_of(
        &owner,
        &other_flags,
        &["emotes", "sets", "profile", "editors"],
    )
    .await;
    let checkout = w.subscribe(&owner).await;
    let paid = sub_order(
        Some(&checkout),
        "sub_e",
        "order_e1",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    assert_eq!(
        w.polar_hook("ed1", "order.paid", paid).await,
        StatusCode::OK
    );
    let o = json!({ "o": owner.tid() });

    // Reading it: either billing flag. Nobody else, and an editor's own stays their own.
    for who in [&sub_only, &pay_only, &both] {
        let r = w
            .gql(Some(who), OWNER_BILLING, json!({ "a": owner.tid() }))
            .await;
        assert_eq!(r["data"]["mySubscription"]["state"], "ACTIVE", "{r}");
    }
    for who in [&other_flags, &stranger] {
        let r = w
            .gql(Some(who), OWNER_BILLING, json!({ "a": owner.tid() }))
            .await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    assert_eq!(w.billing(&sub_only).await["state"], "NONE");

    // Cancelling, resuming and switching the plan: Manage subscription only.
    for who in [&pay_only, &other_flags, &stranger] {
        for q in [OWNER_CANCEL, OWNER_RESUME, OWNER_KEEP] {
            let r = w.gql(Some(who), q, o.clone()).await;
            assert_eq!(code(&r), "forbidden", "{r}");
        }
        let mut v = o.clone();
        v["plan"] = json!("YEARLY");
        let r = w.gql(Some(who), OWNER_CHANGE, v).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    assert!(
        w.polar_calls("PATCH /v1/subscriptions/sub_e")
            .await
            .is_empty()
    );

    let r = w.gql(Some(&sub_only), OWNER_CANCEL, o.clone()).await;
    assert_eq!(r["data"]["cancelSubscription"]["state"], "CANCELING", "{r}");
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_e").await,
        vec![json!({ "cancel_at_period_end": true })]
    );
    let r = w.gql(Some(&sub_only), OWNER_RESUME, o.clone()).await;
    assert_eq!(r["data"]["resumeSubscription"]["state"], "ACTIVE", "{r}");
    let mut v = o.clone();
    v["plan"] = json!("YEARLY");
    let r = w.gql(Some(&sub_only), OWNER_CHANGE, v).await;
    assert_eq!(
        r["data"]["changeSubscriptionPlan"]["nextPlan"], "YEARLY",
        "{r}"
    );
    let r = w.gql(Some(&sub_only), OWNER_KEEP, o.clone()).await;
    assert!(
        r["data"]["keepSubscriptionPlan"]["nextPlan"].is_null(),
        "{r}"
    );
    // The owner sees what the editor did.
    assert_eq!(w.billing(&owner).await["state"], "ACTIVE");

    // Polar's portal changes the card and the subscription alike: both flags.
    for who in [&sub_only, &pay_only, &other_flags, &stranger] {
        let r = w.gql(Some(who), OWNER_PORTAL, o.clone()).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    assert!(
        w.polar_calls("POST /v1/customer-sessions/")
            .await
            .is_empty()
    );
    let r = w.gql(Some(&both), OWNER_PORTAL, o.clone()).await;
    assert!(
        r["data"]["subscriptionPortal"]
            .as_str()
            .is_some_and(|u| u.starts_with("https://polar.sh/")),
        "{r}"
    );
    let calls = w.polar_calls("POST /v1/customer-sessions/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["external_customer_id"], owner.tid().as_str());

    // Starting one for an account without: both flags (Polar's checkout saves the card as the
    // account's), tagged with the owner, not the editor.
    let owner2 = w.user("716").await;
    w.editor_of(&owner2, &sub_only, &["billing_subscription"])
        .await;
    w.editor_of(&owner2, &both, &["billing_subscription", "billing_payment"])
        .await;
    let o2 = json!({ "o": owner2.tid() });
    let before = w.polar_calls("/v1/checkouts/").await.len();
    let r = w.gql(Some(&sub_only), OWNER_START, o2.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), before);
    let r = w.gql(Some(&both), OWNER_START, o2).await;
    assert_eq!(
        r["data"]["startSubscriptionCheckout"]["provider"], "polar",
        "{r}"
    );
    let calls = w.polar_calls("/v1/checkouts/").await;
    let last = calls.last().unwrap();
    assert_eq!(
        last["metadata"]["cyex_tv_account_id"],
        owner2.tid().as_str()
    );
    assert_eq!(last["external_customer_id"], owner2.tid().as_str());
    // Already subscribed: refused for the editor as for the owner.
    let r = w.gql(Some(&both), OWNER_START, o.clone()).await;
    assert_eq!(code(&r), "already_subscribed", "{r}");

    // Every editor action is audited on the owner's account; the owner's own calls aren't.
    let rows = w.audits("subscription.editor_action").await;
    let what: Vec<&str> = rows.iter().filter_map(|r| r["what"].as_str()).collect();
    assert_eq!(
        what,
        [
            "cancel",
            "resume",
            "plan_change",
            "plan_kept",
            "portal",
            "checkout"
        ],
        "{rows:?}"
    );
    let r = w.gql(Some(&owner), OWNER_CANCEL, json!({})).await;
    assert_eq!(r["data"]["cancelSubscription"]["state"], "CANCELING", "{r}");
    assert_eq!(w.audit_count("subscription.editor_action").await, 6);

    // A removed grant stops at once.
    let mut conn = w.db.conn().await;
    cyex_tv_db::editors::remove(&mut conn, owner.id, sub_only.id)
        .await
        .unwrap();
    drop(conn);
    let r = w.gql(Some(&sub_only), OWNER_RESUME, o).await;
    assert_eq!(code(&r), "forbidden", "{r}");
}

const CHANGE_PLAN: &str = "mutation($plan: SubscriptionPlan!) { changeSubscriptionPlan(plan: $plan) { state plan nextPlan nextPlanAt renewsAt } }";
const KEEP_PLAN: &str =
    "mutation { keepSubscriptionPlan { state plan nextPlan nextPlanAt renewsAt } }";

#[tokio::test]
async fn polar_plan_switch_waits_for_the_renewal_and_can_be_taken_back() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("692").await;
    // Nothing to switch before a payment.
    let r = w
        .gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "YEARLY" }))
        .await;
    assert_eq!(code(&r), "no_subscription", "{r}");
    let checkout = w.subscribe(&buyer).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_p",
        "order_p1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("p1", "order.paid", paid).await, StatusCode::OK);
    let before = w.periods(buyer.id).await;

    // Monthly to yearly: Polar is told to wait for the next period, and the page shows it.
    let r = w
        .gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "YEARLY" }))
        .await;
    let b = &r["data"]["changeSubscriptionPlan"];
    assert_eq!(b["plan"], "MONTHLY", "{r}");
    assert_eq!(b["nextPlan"], "YEARLY", "{r}");
    assert!(b["nextPlanAt"].is_string(), "{r}");
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_p").await,
        vec![json!({ "product_id": SUB_YEARLY_PRODUCT, "proration_behavior": "next_period" })]
    );
    // Nothing is cut or added now.
    assert_eq!(w.periods(buyer.id).await, before);

    // Asking for the same switch again changes nothing at Polar.
    let r = w
        .gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "YEARLY" }))
        .await;
    assert_eq!(r["data"]["changeSubscriptionPlan"]["nextPlan"], "YEARLY");
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_p").await.len(),
        1
    );

    // Back to the plan it has: the scheduled change is cleared at Polar.
    let r = w
        .gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "MONTHLY" }))
        .await;
    assert!(
        r["data"]["changeSubscriptionPlan"]["nextPlan"].is_null(),
        "{r}"
    );
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_p").await.last(),
        Some(&json!({ "pending_update": null }))
    );
    // The same plan with nothing scheduled changes nothing.
    let calls = w.polar_calls("PATCH /v1/subscriptions/sub_p").await.len();
    let r = w
        .gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "MONTHLY" }))
        .await;
    assert!(
        r["data"]["changeSubscriptionPlan"]["nextPlan"].is_null(),
        "{r}"
    );
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_p").await.len(),
        calls
    );

    // Scheduled again, then taken back with keepSubscriptionPlan.
    let r = w
        .gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "YEARLY" }))
        .await;
    assert_eq!(r["data"]["changeSubscriptionPlan"]["nextPlan"], "YEARLY");
    let r = w.gql(Some(&buyer), KEEP_PLAN, json!({})).await;
    assert!(
        r["data"]["keepSubscriptionPlan"]["nextPlan"].is_null(),
        "{r}"
    );
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_p").await.last(),
        Some(&json!({ "pending_update": null }))
    );

    // Polar's event with the scheduled change sets it; the same event without it clears it.
    let applies = end.to_rfc3339();
    let data = json!({ "id": "sub_p", "status": "active", "cancel_at_period_end": false,
        "product_id": SUB_PRODUCT, "current_period_end": end.to_rfc3339(),
        "pending_update": { "id": "pu_1", "applies_at": applies,
            "product_id": SUB_YEARLY_PRODUCT } });
    assert_eq!(
        w.polar_hook("p2", "subscription.updated", data).await,
        StatusCode::OK
    );
    let b = w.gql(Some(&buyer), MY_NEXT, json!({})).await["data"]["mySubscription"].clone();
    assert_eq!(b["nextPlan"], "YEARLY", "{b}");
    assert!(b["nextPlanAt"].is_string(), "{b}");

    // Cancelling keeps it as Polar reports it, but the page offers no switch while it runs out,
    // and a change is refused until it is resumed.
    let r = w.gql(Some(&buyer), CANCEL_SUBSCRIPTION, json!({})).await;
    assert_eq!(r["data"]["cancelSubscription"]["state"], "CANCELING", "{r}");
    let b = w.gql(Some(&buyer), MY_NEXT, json!({})).await["data"]["mySubscription"].clone();
    assert!(b["nextPlan"].is_null(), "{b}");
    let calls = w.polar_calls("PATCH /v1/subscriptions/sub_p").await.len();
    for r in [
        w.gql(Some(&buyer), CHANGE_PLAN, json!({ "plan": "MONTHLY" }))
            .await,
        w.gql(Some(&buyer), KEEP_PLAN, json!({})).await,
    ] {
        assert_eq!(code(&r), "subscription_canceling", "{r}");
    }
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_p").await.len(),
        calls
    );
    let r = w.gql(Some(&buyer), RESUME_SUBSCRIPTION, json!({})).await;
    assert_eq!(r["data"]["resumeSubscription"]["state"], "ACTIVE", "{r}");
    let b = w.gql(Some(&buyer), MY_NEXT, json!({})).await["data"]["mySubscription"].clone();
    assert_eq!(b["nextPlan"], "YEARLY", "{b}");

    // The period turns over: Polar's event names the yearly product and no pending update.
    let data = json!({ "id": "sub_p", "status": "active", "cancel_at_period_end": false,
        "product_id": SUB_YEARLY_PRODUCT, "pending_update": null,
        "current_period_end": (end + Duration::days(365)).to_rfc3339() });
    assert_eq!(
        w.polar_hook("p3", "subscription.updated", data).await,
        StatusCode::OK
    );
    let b = w.gql(Some(&buyer), MY_NEXT, json!({})).await["data"]["mySubscription"].clone();
    assert_eq!(b["plan"], "YEARLY", "{b}");
    assert!(b["nextPlan"].is_null() && b["nextPlanAt"].is_null(), "{b}");

    // And the renewal's order is booked as a year.
    let renew_end = end + Duration::days(365);
    let mut cycle = sub_order(None, "sub_p", "order_p2", "subscription_cycle", renew_end);
    cycle["product_id"] = json!(SUB_YEARLY_PRODUCT);
    cycle["subscription"]["current_period_start"] = json!(end.to_rfc3339());
    assert_eq!(
        w.polar_hook("p4", "order.paid", cycle).await,
        StatusCode::OK
    );
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    assert_eq!((periods[1].1 - periods[1].0).num_days(), 366, "{periods:?}");
    w.db.close().await;
}

const MY_NEXT: &str = "{ mySubscription { state plan nextPlan nextPlanAt } }";

#[tokio::test]
async fn a_paid_switch_to_the_yearly_plan_extends_to_polars_new_period_end() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("693").await;
    let checkout = w.subscribe(&buyer).await;
    let month_end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_s",
        "order_w1",
        "subscription_create",
        month_end,
    );
    assert_eq!(w.polar_hook("w1", "order.paid", paid).await, StatusCode::OK);
    // Switched in Polar's portal a few days in: a prorated charge for the year, and the
    // subscription's period now ends a year from the switch.
    let year_end = Utc::now() + Duration::days(365);
    let mut switch = sub_order(None, "sub_s", "order_w2", "subscription_update", year_end);
    switch["product_id"] = json!(SUB_YEARLY_PRODUCT);
    switch["total_amount"] = json!(3500);
    assert_eq!(
        w.polar_hook("w2", "order.paid", switch.clone()).await,
        StatusCode::OK
    );
    let periods = w.periods(buyer.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    // The year stacks on the month's billing end (day 30), not on its 31-day access end: the
    // grace day overlaps the year instead of being added to the chain (owner, 2026/12/22).
    assert!(
        (periods[1].0 - month_end).num_seconds().abs() < 2,
        "{periods:?}"
    );
    assert_eq!((periods[0].1 - periods[0].0).num_days(), 31, "{periods:?}");
    assert!(
        (periods[1].1 - year_end - Duration::days(1))
            .num_seconds()
            .abs()
            < 2,
        "{periods:?}"
    );
    let b = w.gql(Some(&buyer), MY_PLAN, json!({})).await;
    assert_eq!(b["data"]["mySubscription"]["plan"], "YEARLY", "{b}");
    // The same order again adds nothing.
    assert_eq!(
        w.polar_hook("w2b", "order.paid", switch).await,
        StatusCode::OK
    );
    assert_eq!(w.periods(buyer.id).await.len(), 2);
    // An end further out than a year and some is not believed.
    let mut odd = sub_order(
        None,
        "sub_s",
        "order_w3",
        "subscription_update",
        year_end + Duration::days(400),
    );
    odd["product_id"] = json!(SUB_YEARLY_PRODUCT);
    assert_eq!(w.polar_hook("w3", "order.paid", odd).await, StatusCode::OK);
    assert_eq!(w.periods(buyer.id).await.len(), 2);
}

#[tokio::test]
async fn a_payable_checkout_of_one_plan_blocks_a_checkout_of_the_other() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let buyer = w.user("694").await;
    let monthly = w.subscribe(&buyer).await;
    let r = w.gql(Some(&buyer), START_YEARLY, json!({})).await;
    assert_eq!(code(&r), "checkout_open", "{r}");
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);
    // The same plan is handed out again.
    assert_eq!(w.subscribe(&buyer).await, monthly);
    // Once it can't be paid any more, the other plan can start.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE polar_subscriptions SET checkout_expires_at = now() - interval '1 minute'
              WHERE account_id = $1",
        )
        .bind(buyer.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let r = w.gql(Some(&buyer), START_YEARLY, json!({})).await;
    assert!(
        r["data"]["startSubscriptionCheckout"]["transactionId"].is_string(),
        "{r}"
    );
}

// Subscription time without a payment, and codes' free trials (ADR 0055).

const TRIAL_BATCH: &str = "mutation($input: CodeBatchInput!) {
    createCodeBatch(input: $input) { codes batch { id subscriptionDays skipCheckout } } }";
const TRIAL_REDEEM: &str = "mutation($code: String!) { redeemCode(code: $code) {
    subscriptionDays subscriptionEndsAt badges { id }
    checkout { transactionId checkoutUrl provider heldUntil } } }";
const GRANT: &str = "mutation($a: String!, $d: Int!, $r: String!) {
    grantSubscription(accountId: $a, days: $d, reason: $r) { state source startsAt endsAt } }";

/// A `subscription.*` payload of a trial that began at `checkout`.
fn trialing(checkout: &str, subscription: &str, days: i64) -> Value {
    let now = Utc::now();
    json!({
        "id": subscription,
        "status": "trialing",
        "checkout_id": checkout,
        "product_id": SUB_PRODUCT,
        "customer_id": "cus_t",
        "trial_start": now.to_rfc3339(),
        "trial_end": (now + Duration::days(days)).to_rfc3339(),
        "current_period_end": (now + Duration::days(days)).to_rfc3339(),
        "cancel_at_period_end": false,
    })
}

#[tokio::test]
async fn a_code_with_days_starts_a_free_trial_at_polar() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("811", &["codes.manage"]).await;
    let fan = w.user("812").await;
    let badge = w.badge("Trial").await;
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "Two weeks", "prefix": "", "count": 1,
                "subscriptionDays": 14, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(
        r["data"]["createCodeBatch"]["batch"]["skipCheckout"], false,
        "{r}"
    );
    let key = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();

    // Redeeming gives nothing yet: it answers Polar's checkout, asked with a 14-day trial.
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    let got = &r["data"]["redeemCode"];
    assert_eq!(got["checkout"]["provider"], "polar", "{r}");
    assert!(got["badges"].as_array().unwrap().is_empty());
    assert!(got["subscriptionEndsAt"].is_null());
    assert_eq!(got["subscriptionDays"], 14);
    // The use is held as long as Polar's checkout can be finished (a day here).
    let held = |r: &Value| {
        chrono::DateTime::parse_from_rfc3339(
            r["data"]["redeemCode"]["checkout"]["heldUntil"]
                .as_str()
                .unwrap(),
        )
        .unwrap()
    };
    assert!(held(&r) > Utc::now() + Duration::hours(23), "{r}");
    let checkout = got["checkout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        got["checkout"]["checkoutUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://buy.polar.sh/")
    );
    let calls = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["products"], json!([SUB_PRODUCT]));
    assert_eq!(calls[0]["trial_interval"], "day");
    assert_eq!(calls[0]["trial_interval_count"], 14);
    assert_eq!(calls[0]["allow_discount_codes"], false);
    assert!(!w.subscribed(fan.id).await);
    assert!(w.owned(fan.id).await.is_empty());

    // Again: the same checkout, and Polar isn't asked twice.
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    assert_eq!(
        r["data"]["redeemCode"]["checkout"]["transactionId"],
        checkout.as_str(),
        "{r}"
    );
    assert!(held(&r) > Utc::now() + Duration::hours(23), "{r}");
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);

    // Polar says the trial started: the days and the badge are given, once.
    let event = trialing(&checkout, "sub_t1", 14);
    assert_eq!(
        w.polar_hook("t1", "subscription.created", event.clone())
            .await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_hook("t2", "subscription.updated", event).await,
        StatusCode::OK
    );
    assert!(w.subscribed(fan.id).await);
    assert_eq!(w.owned(fan.id).await.len(), 1);
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 1);
    assert!(
        (periods[0].1 - periods[0].0 - Duration::days(15))
            .num_minutes()
            .abs()
            < 5,
        "14 days and the day until the first payment is in: {periods:?}"
    );
    let r = w
        .gql(
            Some(&fan),
            "{ mySubscription { state trial renewsAt } }",
            json!({}),
        )
        .await;
    assert_eq!(r["data"]["mySubscription"]["state"], "ACTIVE", "{r}");
    assert_eq!(r["data"]["mySubscription"]["trial"], true);
    assert!(r["data"]["mySubscription"]["renewsAt"].is_string());
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    assert_eq!(code(&r), "already_redeemed", "{r}");

    // The first payment after the trial is an ordinary renewal after the trial's days.
    let end = Utc::now() + Duration::days(44);
    let paid = sub_order(None, "sub_t1", "order_t1", "subscription_cycle", end);
    assert_eq!(w.polar_hook("t3", "order.paid", paid).await, StatusCode::OK);
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    // It starts where the 14 days end; the day on top of them overlaps it.
    let trial_end = periods[0].1 - Duration::days(1);
    assert!(
        (periods[1].0 - trial_end).num_minutes().abs() < 5,
        "{periods:?}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn trial_codes_need_a_provider_and_no_running_subscription() {
    // Without a provider a code with days can't be redeemed (nothing is given for free).
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w.staff("821", &["codes.manage"]).await;
    let fan = w.user("822").await;
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "Week", "prefix": "", "count": 1, "subscriptionDays": 7 } }),
        )
        .await;
    let key = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    assert_eq!(code(&r), "trial_unavailable", "{r}");
    assert!(!w.subscribed(fan.id).await);
    // More days than the longest free trial are refused when the batch is made.
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "Long", "prefix": "", "count": 1, "subscriptionDays": 1001 } }),
        )
        .await;
    assert_eq!(code(&r), "bad_days", "{r}");
    w.db.close().await;

    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("823", &["codes.manage"]).await;
    let fan = w.user("824").await;
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "Week", "prefix": "", "count": 2, "subscriptionDays": 7 } }),
        )
        .await;
    let codes: Vec<String> = r["data"]["createCodeBatch"]["codes"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    // Polar gives no trial: the checkout isn't handed out and the use isn't held.
    w.polar.no_trial.store(true, Ordering::SeqCst);
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": codes[0] }))
        .await;
    assert_eq!(code(&r), "trial_used", "{r}");
    w.polar.no_trial.store(false, Ordering::SeqCst);
    // A renewing subscription: a trial can't be added to it.
    let checkout = w.subscribe(&fan).await;
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": codes[0] }))
        .await;
    assert_eq!(code(&r), "checkout_open", "{r}");
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_p1",
        "order_p1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("p1", "order.paid", paid).await, StatusCode::OK);
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": codes[0] }))
        .await;
    assert_eq!(code(&r), "already_subscribed", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_trial_checkout_paid_in_full_gives_the_code_without_the_days() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("831", &["codes.manage"]).await;
    let fan = w.user("832").await;
    let badge = w.badge("Paid trial").await;
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "Week", "prefix": "", "count": 1,
                "subscriptionDays": 7, "badgeIds": [badge] } }),
        )
        .await;
    let key = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    let checkout = r["data"]["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    // Polar charged the first period instead of starting a trial.
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_q1",
        "order_q1",
        "subscription_create",
        end,
    );
    assert_eq!(w.polar_hook("q1", "order.paid", paid).await, StatusCode::OK);
    assert!(w.subscribed(fan.id).await);
    assert_eq!(w.owned(fan.id).await.len(), 1);
    // The paid month only: the code's days weren't added on top.
    assert_eq!(w.periods(fan.id).await.len(), 1);
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    assert_eq!(code(&r), "already_redeemed", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn staff_with_the_grant_permission_give_days_without_a_checkout() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let coder = w.staff("841", &["codes.manage"]).await;
    let giver = w
        .staff("842", &["codes.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("843").await;
    let fan_id = ids::to_text(fan.id);
    let input = json!({ "input": { "name": "Partners", "prefix": "", "count": 1,
        "subscriptionDays": 30, "skipCheckout": true } });

    // Skipping the checkout needs the permission of its own, and days to give.
    let r = w.gql(Some(&coder), TRIAL_BATCH, input.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(
            Some(&giver),
            TRIAL_BATCH,
            json!({ "input": { "name": "None", "prefix": "", "count": 1,
                "badgeIds": [w.badge("Plain").await], "skipCheckout": true } }),
        )
        .await;
    assert_eq!(code(&r), "bad_skip_checkout", "{r}");
    let r = w.gql(Some(&giver), TRIAL_BATCH, input).await;
    assert_eq!(
        r["data"]["createCodeBatch"]["batch"]["skipCheckout"], true,
        "{r}"
    );
    let key = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    // Its code gives the days at once; Polar is never asked.
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    assert!(r["data"]["redeemCode"]["checkout"].is_null(), "{r}");
    assert!(r["data"]["redeemCode"]["subscriptionEndsAt"].is_string());
    assert!(w.subscribed(fan.id).await);
    assert!(w.polar_calls("/v1/checkouts/").await.is_empty());

    // Days straight to an account: the permission, the bounds, a reason, a live account.
    let grant = |a: &str, d: i64, r: &str| json!({ "a": a, "d": d, "r": r });
    let r = w
        .gql(Some(&coder), GRANT, grant(&fan_id, 10, "Partner"))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(Some(&giver), GRANT, grant(&fan_id, 0, "Partner"))
        .await;
    assert_eq!(code(&r), "bad_days", "{r}");
    let r = w.gql(Some(&giver), GRANT, grant(&fan_id, 10, " ")).await;
    assert_eq!(code(&r), "bad_reason", "{r}");
    let r = w
        .gql(Some(&giver), GRANT, grant(&giver.tid(), 10, "Partner"))
        .await;
    assert_eq!(code(&r), "own_account", "{r}");
    let r = w
        .gql(
            Some(&giver),
            GRANT,
            grant(&ids::to_text(ids::new_id()), 10, "Partner"),
        )
        .await;
    assert_eq!(code(&r), "not_found", "{r}");
    let r = w
        .gql(Some(&giver), GRANT, grant(&fan_id, 3650, "Partner"))
        .await;
    assert_eq!(code(&r), "subscription_limit_reached", "{r}");
    assert_eq!(w.periods(fan.id).await.len(), 1);
    let r = w
        .gql(Some(&giver), GRANT, grant(&fan_id, 10, "Partner"))
        .await;
    let got = &r["data"]["grantSubscription"];
    assert_eq!(got["source"], "staff", "{r}");
    // Queued after the code's days.
    assert_eq!(got["state"], "FUTURE");
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 2);
    assert!(
        (periods[1].1 - periods[1].0 - Duration::days(10))
            .num_minutes()
            .abs()
            < 5
    );
    assert_eq!(w.audit_count("subscription.granted").await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn finer_item_permissions_each_do_one_thing() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let manager = w.staff("1501", &["shop.manage"]).await;
    let badge = w.badge("Finer").await;
    let item = w
        .item(&manager, bundle_input("Finer", &[&badge], &[]))
        .await;
    let id = item["id"].as_str().unwrap().to_owned();
    let input = || json!({ "input": bundle_input("Made", &[&badge], &[]) });

    // Only shop.items_view: sees every item, changes none.
    let viewer = w.staff("1502", &["shop.items_view"]).await;
    let r = w.gql(Some(&viewer), ITEMS, json!({ "all": true })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        code(&w.gql(Some(&viewer), CREATE_ITEM, input()).await),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(Some(&viewer), DELETE_ITEM, json!({ "id": id })).await),
        "forbidden"
    );

    // Only shop.items_edit: makes and changes items and sees them, can't delete.
    let editor = w.staff("1503", &["shop.items_edit"]).await;
    let r = w.gql(Some(&editor), CREATE_ITEM, input()).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&editor), ITEMS, json!({ "all": true })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        code(&w.gql(Some(&editor), DELETE_ITEM, json!({ "id": id })).await),
        "forbidden"
    );

    // Only shop.items_delete: deletes, can't make an item.
    let remover = w.staff("1504", &["shop.items_delete"]).await;
    assert_eq!(
        code(&w.gql(Some(&remover), CREATE_ITEM, input()).await),
        "forbidden"
    );
    let r = w
        .gql(Some(&remover), DELETE_ITEM, json!({ "id": id }))
        .await;
    assert_eq!(r["data"]["deleteShopItem"], true, "{r}");
    w.db.close().await;
}

const ARRANGE: &str = "mutation($ids: [String!]!) { arrangeShopItems(ids: $ids) { id sortOrder } }";

/// ADR 0118: staff put the items in order in one go; only those allowed to, and never losing one.
#[tokio::test]
async fn staff_arrange_the_shop() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let admin = w.staff("1601", &["shop.manage"]).await;
    let badge = w.badge("Arranged").await;
    let make = |name: &str, sort: Option<i32>| {
        let mut input = json!({ "name": name, "priceCents": 100, "currency": "EUR",
            "badgeIds": [badge], "paintIds": [], "visible": true });
        if let Some(n) = sort {
            input["sortOrder"] = json!(n);
        }
        json!({ "input": input })
    };
    let mut ids = Vec::new();
    for name in ["One", "Two", "Three", "Four"] {
        let r = w.gql(Some(&admin), CREATE_ITEM, make(name, None)).await;
        ids.push(
            r["data"]["createShopItem"]["id"]
                .as_str()
                .expect("an item")
                .to_owned(),
        );
    }
    let order = |r: &Value| -> Vec<String> {
        r["data"]["arrangeShopItems"]
            .as_array()
            .unwrap_or_else(|| panic!("no order: {r}"))
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let listed = async || -> Vec<String> {
        let r = w.gql(None, ITEMS, json!({ "all": false })).await;
        r["data"]["shopItems"]
            .as_array()
            .unwrap_or_else(|| panic!("no items: {r}"))
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    };
    // A new item without a place goes last.
    assert_eq!(listed().await, ids);

    // Nobody, a plain account, and staff with other item permissions can't.
    let plain = w.user("1602").await;
    let editor = w
        .staff(
            "1603",
            &["shop.items_edit", "shop.items_delete", "shop.items_view"],
        )
        .await;
    let back = json!({ "ids": [ids[3], ids[2], ids[1], ids[0]] });
    assert_eq!(
        code(&w.gql(None, ARRANGE, back.clone()).await),
        "signed_out"
    );
    for sid in [&plain, &editor] {
        assert_eq!(
            code(&w.gql(Some(sid), ARRANGE, back.clone()).await),
            "forbidden"
        );
    }
    assert_eq!(listed().await, ids);

    // The permission of its own does, and gives nothing else.
    let arranger = w.staff("1604", &["shop.items_arrange"]).await;
    let r = w.gql(Some(&arranger), ARRANGE, back.clone()).await;
    let turned: Vec<String> = ids.iter().rev().cloned().collect();
    assert_eq!(order(&r), turned);
    assert_eq!(listed().await, turned);
    assert_eq!(
        code(
            &w.gql(Some(&arranger), DELETE_ITEM, json!({ "id": ids[0] }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(Some(&arranger), CREATE_ITEM, make("No", None)).await),
        "forbidden"
    );
    // The same order again changes and records nothing.
    w.gql(Some(&arranger), ARRANGE, back).await;
    assert_eq!(w.audit_count("shop_items.arranged").await, 1);

    // Items left out keep their order, last; one deleted or never there is passed over.
    w.gql(Some(&admin), DELETE_ITEM, json!({ "id": ids[3] }))
        .await;
    let r = w
        .gql(
            Some(&arranger),
            ARRANGE,
            json!({ "ids": ["01JD8XSHP00000000000000999", ids[3], ids[0]] }),
        )
        .await;
    assert_eq!(order(&r), [&ids[0], &ids[2], &ids[1]].map(Clone::clone));

    // Twice the same, nothing, too many, or no ID at all.
    let many: Vec<&str> = vec![ids[0].as_str(); 1001];
    for wrong in [
        json!([ids[0], ids[0]]),
        json!([]),
        json!(many),
        json!(["' OR 1=1 --"]),
    ] {
        let r = w
            .gql(Some(&arranger), ARRANGE, json!({ "ids": wrong }))
            .await;
        assert_eq!(code(&r), "bad_order", "{r}");
    }

    // Changing an item from an old form without a place leaves it where it is.
    let r = w
        .gql(
            Some(&admin),
            UPDATE_ITEM,
            json!({ "id": ids[2], "input": make("Three again", None)["input"] }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        listed().await,
        [&ids[0], &ids[2], &ids[1]].map(Clone::clone)
    );

    // Two at once: one order or the other, with every item in it once.
    let a = json!({ "ids": [ids[0], ids[1], ids[2]] });
    let b = json!({ "ids": [ids[2], ids[1], ids[0]] });
    let (x, y) = tokio::join!(
        w.gql(Some(&arranger), ARRANGE, a),
        w.gql(Some(&admin), ARRANGE, b)
    );
    assert!(x["errors"].is_null() && y["errors"].is_null(), "{x} {y}");
    let now = listed().await;
    assert!(
        now == [&ids[0], &ids[1], &ids[2]].map(Clone::clone)
            || now == [&ids[2], &ids[1], &ids[0]].map(Clone::clone),
        "{now:?}"
    );
    w.db.close().await;
}

const SAVE_LAYOUT: &str = "mutation($input: ShopLayoutInput!) { saveShopLayout(input: $input) {
    version rest rows { height blocks { width columns itemIds } } } }";
const LAYOUT: &str = "query($all: Boolean) { shopLayout(all: $all) {
    version rest rows { height blocks { width columns itemIds } } } }";

/// A block of the shop's layout.
fn block(width: i64, columns: i64, items: &[&str]) -> Value {
    json!({ "width": width, "columns": columns, "itemIds": items })
}

fn layout_row(blocks: &[Value]) -> Value {
    json!({ "height": "LARGE", "blocks": blocks })
}

fn layout_input(version: i64, rest: &str, rows: &[Value], order: &[&str]) -> Value {
    json!({ "input": { "version": version, "rest": rest, "rows": rows, "order": order } })
}

impl World {
    /// Items on sale with these names, in this order.
    async fn shelf(&self, by: &User, names: &[&str]) -> Vec<String> {
        let badge = self.badge("On the shelf").await;
        let mut made = Vec::new();
        for name in names {
            let item = self.item(by, bundle_input(name, &[&badge], &[])).await;
            made.push(item["id"].as_str().expect("an item").to_owned());
        }
        made
    }

    /// The layout as `user` reads it; it has to work.
    async fn layout(&self, user: Option<&User>, all: bool) -> Value {
        let r = self.gql(user, LAYOUT, json!({ "all": all })).await;
        assert!(r["errors"].is_null(), "{r}");
        r["data"]["shopLayout"].clone()
    }

    /// Every item that isn't deleted, in the shop's order, straight from the database.
    async fn shop_order(&self) -> Vec<String> {
        let mut conn = self.db.conn().await;
        let found = shop::items(&mut conn, None).await.unwrap();
        found.iter().map(|i| ids::to_text(i.id)).collect()
    }
}

/// ADR 0119: only those who arrange the shop save its layout, and nothing malformed gets in.
#[tokio::test]
async fn the_shop_layout_takes_only_what_it_should() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let admin = w.staff("1701", &["shop.manage"]).await;
    let plain = w.user("1702").await;
    let other = w
        .staff(
            "1703",
            &[
                "shop.items_edit",
                "shop.items_delete",
                "shop.items_view",
                "shop.status",
                "shop.orders",
            ],
        )
        .await;
    let arranger = w.staff("1704", &["shop.items_arrange"]).await;
    let made = w.shelf(&admin, &["One", "Two", "Three"]).await;
    let [a, b, c] = [&made[0], &made[1], &made[2]].map(String::as_str);
    let row = layout_row(&[block(60, 1, &[a]), block(40, 2, &[b, c])]);
    let good = layout_input(0, "SHELVES", std::slice::from_ref(&row), &[c, b, a]);

    // Nothing is saved yet.
    assert!(w.layout(None, false).await.is_null());
    assert!(w.layout(Some(&arranger), true).await.is_null());

    // Nobody, a plain account, and staff with other shop permissions can't save.
    assert_eq!(
        code(&w.gql(None, SAVE_LAYOUT, good.clone()).await),
        "signed_out"
    );
    for who in [&plain, &other] {
        assert_eq!(
            code(&w.gql(Some(who), SAVE_LAYOUT, good.clone()).await),
            "forbidden"
        );
    }
    // The whole layout is for those who see hidden items.
    let all = json!({ "all": true });
    assert_eq!(code(&w.gql(None, LAYOUT, all.clone()).await), "signed_out");
    assert_eq!(
        code(&w.gql(Some(&plain), LAYOUT, all.clone()).await),
        "forbidden"
    );
    assert!(w.layout(Some(&other), true).await.is_null());

    // Rows, widths, columns and items out of range, and items named twice or that are no IDs.
    let one = || layout_row(&[block(100, 1, &[a])]);
    let thirteen: Vec<String> = (0..13).map(|_| ids::to_text(ids::new_id())).collect();
    let thirteen: Vec<&str> = thirteen.iter().map(String::as_str).collect();
    let many: Vec<Value> = (0..51)
        .map(|_| layout_row(&[block(100, 1, &[&ids::to_text(ids::new_id())])]))
        .collect();
    let lower = a.to_lowercase();
    for rows in [
        vec![layout_row(&[])],
        vec![layout_row(&[block(99, 1, &[a])])],
        vec![layout_row(&[block(19, 1, &[a]), block(81, 1, &[b])])],
        vec![layout_row(&[block(120, 1, &[a]), block(-20, 1, &[b])])],
        vec![layout_row(&[
            block(2_147_483_647, 1, &[a]),
            block(2_147_483_647, 1, &[b]),
            block(102, 1, &[c]),
        ])],
        vec![layout_row(&[block(100, 0, &[a])])],
        vec![layout_row(&[block(100, 5, &[a])])],
        vec![layout_row(&[block(100, 2_147_483_647, &[a])])],
        vec![layout_row(&[block(100, 1, &[])])],
        vec![layout_row(&[block(100, 4, &thirteen)])],
        vec![layout_row(&[block(100, 2, &[a, a])])],
        vec![one(), layout_row(&[block(100, 1, &[&lower])])],
        vec![layout_row(&[block(100, 1, &["' OR 1=1 --"])])],
        vec![layout_row(&[block(100, 1, &["<script>"])])],
        many,
    ] {
        let sent = layout_input(0, "SHELVES", &rows, &[c, b, a]);
        let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
        assert_eq!(code(&r), "bad_layout", "{rows:?}: {r}");
    }
    let r = w
        .gql(
            Some(&arranger),
            SAVE_LAYOUT,
            layout_input(-1, "SHELVES", &[one()], &[a]),
        )
        .await;
    assert_eq!(code(&r), "bad_layout", "{r}");
    // Numbers that don't fit, and text where a number or a known word belongs.
    for (pointer, value) in [
        ("/input/rows/0/blocks/0/width", json!(4_294_967_396_i64)),
        ("/input/rows/0/blocks/0/width", json!(60.5)),
        ("/input/rows/0/blocks/0/width", json!("60%;color:red")),
        ("/input/rows/0/height", json!("100vh")),
        ("/input/version", json!(4_294_967_296_i64)),
        ("/input/rest", json!("LIST")),
    ] {
        let mut sent = good.clone();
        *sent.pointer_mut(pointer).expect("a field") = value;
        let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
        assert!(!r["errors"].is_null(), "{pointer}: {r}");
    }
    // The order has the rules of `arrangeShopItems`.
    let long = vec![a; 1001];
    for order in [vec![], vec![a, a], vec!["nope"], long] {
        let sent = layout_input(0, "SHELVES", &[one()], &order);
        let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
        assert_eq!(code(&r), "bad_order", "{r}");
    }
    assert!(w.layout(Some(&admin), true).await.is_null());
    assert_eq!(w.shop_order().await, made);
    assert_eq!(w.audit_count("shop_layout.saved").await, 0);

    // The permission of its own saves, and everyone reads it.
    let r = w.gql(Some(&arranger), SAVE_LAYOUT, good).await;
    let want = json!({ "version": 1, "rest": "SHELVES", "rows": [row] });
    assert_eq!(r["data"]["saveShopLayout"], want, "{r}");
    assert_eq!(w.layout(None, false).await, want);
    assert_eq!(w.shop_order().await, [c, b, a]);

    // The same again is a new version, with nothing to record. An unknown item isn't stored, and
    // its block and row go with it.
    let same = layout_input(1, "SHELVES", std::slice::from_ref(&row), &[c, b, a]);
    let r = w.gql(Some(&arranger), SAVE_LAYOUT, same).await;
    assert_eq!(r["data"]["saveShopLayout"]["version"], 2, "{r}");
    assert_eq!(w.audit_count("shop_layout.saved").await, 1);
    let unknown = [0; 3].map(|_| ids::to_text(ids::new_id()));
    let rows = [
        layout_row(&[
            block(50, 1, &[&unknown[0]]),
            block(50, 2, &[&lower, &unknown[1]]),
        ]),
        layout_row(&[block(100, 1, &[&unknown[2]])]),
    ];
    let sent = layout_input(2, "GRID", &rows, &[c, b, a]);
    let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
    assert!(r["errors"].is_null(), "{r}");
    let want = json!({ "version": 3, "rest": "GRID", "rows": [layout_row(&[block(50, 2, &[a])])] });
    assert_eq!(w.layout(Some(&admin), true).await, want);
    let rows = w
        .sql_text("SELECT rows::text FROM shop_layout WHERE id")
        .await;
    assert!(!unknown.iter().any(|id| rows.contains(id)), "{rows}");

    // The audit log has the layout and the order, before and after.
    let after = w.audits("shop_layout.saved").await;
    assert_eq!(after.len(), 2);
    assert_eq!(after[0]["order"], json!([c, b, a]));
    assert_eq!(after[1]["layout"]["rest"], "grid");
    let first = w
        .sql_text(
            "SELECT before_json::text FROM audit_log WHERE action = 'shop_layout.saved'
             ORDER BY id LIMIT 1",
        )
        .await;
    let first: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first, json!({ "layout": null, "order": [a, b, c] }));
    w.db.close().await;
}

/// Visitors never learn of an item that isn't on sale from the layout, and buying goes on as ever.
#[tokio::test]
async fn the_shop_layout_names_only_items_on_sale() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let admin = w.staff("1711", &["shop.manage"]).await;
    let viewer = w.staff("1712", &["shop.items_view"]).await;
    let buyer = w.user("1713").await;
    let made = w
        .shelf(&admin, &["Shown", "Gone later", "Also shown"])
        .await;
    let [shown, gone, also] = [&made[0], &made[1], &made[2]].map(String::as_str);
    let badge = w.badge("Secret").await;
    let mut input = bundle_input("Hidden", &[&badge], &[]);
    input["visible"] = json!(false);
    let hidden = w.item(&admin, input).await;
    let mut input = bundle_input("Scheduled", &[&badge], &[]);
    input["activeFrom"] = json!((Utc::now() + Duration::days(2)).to_rfc3339());
    let scheduled = w.item(&admin, input).await;
    let secret = [&hidden, &scheduled].map(|i| i["id"].as_str().expect("an item"));

    let rows = [
        layout_row(&[
            block(60, 1, &[secret[0]]),
            block(40, 2, &[shown, secret[1]]),
        ]),
        layout_row(&[block(50, 1, &[gone]), block(50, 1, &[also])]),
    ];
    let sent = layout_input(0, "GRID", &rows, &[shown, gone, also]);
    let r = w.gql(Some(&admin), SAVE_LAYOUT, sent).await;
    assert!(r["errors"].is_null(), "{r}");

    // Staff see all of it; a visitor, a buyer and staff who don't ask for it see what is on sale.
    assert_eq!(w.layout(Some(&viewer), true).await["rows"], json!(rows));
    for who in [None, Some(&buyer), Some(&admin)] {
        let seen = w.layout(who, false).await;
        assert_eq!(
            seen["rows"],
            json!([layout_row(&[block(40, 2, &[shown])]), rows[1]])
        );
        for id in secret {
            assert!(!seen.to_string().contains(id), "{seen}");
        }
    }

    // A deleted item is gone for everyone, and its block with it.
    w.gql(Some(&admin), DELETE_ITEM, json!({ "id": gone }))
        .await;
    for (who, all) in [(None, false), (Some(&admin), true)] {
        let seen = w.layout(who, all).await;
        assert_eq!(
            seen["rows"][1],
            layout_row(&[block(50, 1, &[also])]),
            "{seen}"
        );
        assert!(!seen.to_string().contains(gone), "{seen}");
    }
    // It isn't stored again either.
    let sent = layout_input(1, "GRID", &rows, &[shown, gone, also]);
    w.gql(Some(&admin), SAVE_LAYOUT, sent).await;
    let stored = w
        .sql_text("SELECT rows::text FROM shop_layout WHERE id")
        .await;
    assert!(!stored.contains(gone), "{stored}");

    // An item whose sale starts shows at once, and one that is hidden goes at once.
    w.sql("UPDATE shop_items SET active_from = now() - interval '1 hour' WHERE name = 'Scheduled'")
        .await;
    w.sql("UPDATE shop_items SET visible = false WHERE name = 'Also shown'")
        .await;
    let seen = w.layout(None, false).await;
    assert_eq!(
        seen["rows"],
        json!([layout_row(&[block(40, 2, &[shown, secret[1]])])])
    );

    // A place in the layout sells nothing that isn't on sale, and a save stops no checkout.
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": secret[0] }))
        .await;
    assert_eq!(code(&r), "item_unavailable", "{r}");
    let sent = layout_input(2, "SHELVES", &rows[..1], &[also, shown]);
    let (bought, saved) = tokio::join!(
        w.gql(Some(&buyer), CHECKOUT, json!({ "itemId": shown })),
        w.gql(Some(&admin), SAVE_LAYOUT, sent)
    );
    assert!(bought["errors"].is_null(), "{bought}");
    assert!(saved["errors"].is_null(), "{saved}");
    assert_eq!(
        bought["data"]["startCheckout"]["order"]["amountCents"], 499,
        "{bought}"
    );
    w.db.close().await;
}

/// Saves of the same version: one wins, also when none was saved before, and the others leave no
/// trace. The order and the layout are saved together or not at all.
#[tokio::test]
async fn one_save_of_the_shop_layout_wins() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let admin = w.staff("1721", &["shop.manage"]).await;
    let arranger = w.staff("1722", &["shop.items_arrange"]).await;
    let made = w.shelf(&admin, &["One", "Two", "Three"]).await;
    let [a, b, c] = [&made[0], &made[1], &made[2]].map(String::as_str);

    // The first save, and some after it.
    for version in 0..5 {
        let save = |who, first, order: [&str; 3]| {
            let row = layout_row(&[block(100, 1, &[first])]);
            w.gql(
                Some(who),
                SAVE_LAYOUT,
                layout_input(version, "SHELVES", &[row], &order),
            )
        };
        let (x, y) = tokio::join!(save(&admin, a, [a, b, c]), save(&arranger, c, [c, b, a]));
        let (won, lost, lead, order) = if x["errors"].is_null() {
            (x, y, a, [a, b, c])
        } else {
            (y, x, c, [c, b, a])
        };
        assert_eq!(
            won["data"]["saveShopLayout"]["version"],
            version + 1,
            "{won}"
        );
        assert_eq!(code(&lost), "layout_changed", "{lost}");
        let now = w.layout(None, false).await;
        assert_eq!(now["version"], version + 1);
        assert_eq!(now["rows"], json!([layout_row(&[block(100, 1, &[lead])])]));
        assert_eq!(w.shop_order().await, order);
    }

    // An old version, and one that isn't there yet, change neither the layout nor the order.
    let (before, order) = (w.layout(None, false).await, w.shop_order().await);
    let logged = w.audit_count("shop_layout.saved").await;
    for version in [0, 4, 6, i64::from(i32::MAX)] {
        let sent = layout_input(version, "GRID", &[], &[b, a, c]);
        let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
        assert_eq!(code(&r), "layout_changed", "{r}");
    }
    // The layout can't be written: the order, written before it, goes back too.
    w.sql("ALTER TABLE shop_layout ADD CONSTRAINT no_grid CHECK (rest <> 'grid')")
        .await;
    let sent = layout_input(5, "GRID", &[], &[b, a, c]);
    let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent.clone()).await;
    assert!(!r["errors"].is_null(), "{r}");
    assert_eq!(w.layout(None, false).await, before);
    assert_eq!(w.shop_order().await, order);
    assert_eq!(w.audit_count("shop_layout.saved").await, logged);
    w.sql("ALTER TABLE shop_layout DROP CONSTRAINT no_grid")
        .await;
    let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
    assert_eq!(r["data"]["saveShopLayout"]["version"], 6, "{r}");
    assert_eq!(w.shop_order().await, [b, a, c]);

    // The first save doesn't get through a failure half done either.
    w.sql("DELETE FROM shop_layout").await;
    w.sql("ALTER TABLE shop_layout ADD CONSTRAINT no_grid CHECK (rest <> 'grid')")
        .await;
    let sent = layout_input(0, "GRID", &[], &[a, b, c]);
    let r = w.gql(Some(&arranger), SAVE_LAYOUT, sent).await;
    assert!(!r["errors"].is_null(), "{r}");
    assert!(w.layout(Some(&admin), true).await.is_null());
    assert_eq!(w.shop_order().await, [b, a, c]);
    w.db.close().await;
}

// Campaigns (ADR 0056, 0081): free subscription days given at once, or a Polar trial through a
// checkout, for accounts that imported their emotes.

const CREATE_CAMPAIGN: &str = "mutation($input: CampaignInput!) {
    createCampaign(input: $input) { id active autoRenew trialDays triggered started claimed } }";
const OFFERS: &str =
    "{ myCampaignOffers { campaignId state dismissed reason trialDays autoRenew } }";
const CLAIM: &str = "mutation($c: String!) {
    claimCampaignOffer(campaignId: $c) { offer { campaignId state }
        checkout { transactionId checkoutUrl provider } } }";
const DISMISS: &str = "mutation($c: String!) { dismissCampaignOffer(campaignId: $c) }";
const DELETE_CAMPAIGN: &str = "mutation($id: String!) { deleteCampaign(id: $id) }";

/// `campaign_input` as a Polar trial (`SUBSCRIPTION_TRIAL`).
fn trial_input(name: &str) -> Value {
    let mut input = campaign_input(name);
    input["input"]["reward"] = json!("SUBSCRIPTION_TRIAL");
    input
}

fn campaign_input(name: &str) -> Value {
    json!({ "input": { "name": name, "title": "Your first month is on us",
        "body": "Try a subscription free for 30 days.", "trigger": "EMOTE_IMPORT",
        "trialDays": 30, "enabled": true } })
}

impl World {
    /// An import of `account` that brought one emote in.
    async fn imported(&self, account: Uuid) {
        let mut conn = self.db.conn().await;
        let import = ids::new_id();
        sqlx::query(
            "INSERT INTO emote_imports (id, account_id, provider, state, total, finished_at)
             VALUES ($1, $2, '7tv', 'done', 1, now())",
        )
        .bind(import)
        .bind(account)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO emote_import_items (import_id, external_id, name, outcome)
             VALUES ($1, 'ext1', 'Wave', 'imported')",
        )
        .bind(import)
        .execute(&mut *conn)
        .await
        .unwrap();
        // The event the import raises for that emote (ADR 0060), as `import_one` does.
        cyex_tv_api::campaign_rules::emotes_imported(&mut conn, account, import, "7tv", false)
            .await;
        // Then the gift of every campaign the import opened (ADR 0081), as `import_one` does.
        cyex_tv_api::campaigns::give_open_quietly(&mut conn, account).await;
    }

    /// The event an upload to `account` raises (ADR 0060), as the upload does. No emote is
    /// stored, so `uploads_total` reads 0.
    async fn uploaded(&self, account: Uuid) -> Vec<String> {
        let mut conn = self.db.conn().await;
        cyex_tv_api::campaign_rules::emotes_uploaded(&mut conn, account, false, false).await
    }

    async fn revoke_jobs(&self) -> Vec<Value> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(
            "SELECT payload FROM jobs WHERE kind = 'polar.subscription_revoke' ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }
}

// Campaign trigger rules (ADR 0060).

const RULES: &str = "{ campaignRules { id name event enabled oncePerAccount givesCampaignId
    givesTrigger json fired lastFiredAt } }";
const CATALOG: &str = "{ campaignRuleCatalog { version events { name template
    fields { name kind ops values } } } }";
const VALIDATE: &str = "query($j: String!) { validateCampaignRule(json: $j) {
    ok problems { path message } json notes } }";
const IMPORT_RULE: &str = "mutation($j: String!) { importCampaignRule(json: $j) {
    id name event enabled fired json } }";
const SET_RULE: &str = "mutation($id: String!, $on: Boolean!) {
    setCampaignRuleEnabled(id: $id, enabled: $on) { id enabled } }";
const DELETE_RULE: &str = "mutation($id: String!) { deleteCampaignRule(id: $id) }";

fn rules_campaign(name: &str) -> Value {
    let mut input = campaign_input(name);
    input["input"]["trigger"] = json!("RULES");
    input
}

fn upload_rule(id: &str, campaign: &str, min: i64, enabled: bool) -> String {
    json!({
        "version": 1, "id": id, "name": format!("Uploads {min}+"), "event": "emotes.uploaded",
        "when": [{ "field": "uploads_total", "op": "gte", "value": min }],
        "gives": { "campaign": campaign }, "once_per_account": false, "enabled": enabled,
    })
    .to_string()
}

fn offered(r: &Value) -> Vec<String> {
    r["data"]["myCampaignOffers"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .map(|o| o["campaignId"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_seeded_import_rule_opens_import_campaigns_as_the_old_trigger_did() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("851", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("852").await;
    let late = w.user("853").await;

    // The old trigger is a rule now, on, listening to imports.
    let r = w.gql(Some(&staff), RULES, json!({})).await;
    let rules = r["data"]["campaignRules"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"));
    assert_eq!(rules.len(), 1, "{r}");
    assert_eq!(rules[0]["id"], "emote-import");
    assert_eq!(rules[0]["event"], "emotes.imported");
    assert_eq!(rules[0]["enabled"], true);
    assert_eq!(rules[0]["givesTrigger"], "EMOTE_IMPORT");
    let doc: Value = serde_json::from_str(rules[0]["json"].as_str().unwrap()).unwrap();
    assert_eq!(
        doc["when"],
        json!([{ "field": "imported_total", "op": "gte", "value": 1 }])
    );
    let r = w.gql(Some(&fan), RULES, json!({})).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("December"))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Before an import: nothing offered, a claim refused. After one: offered, counted once.
    assert!(offered(&w.gql(Some(&fan), OFFERS, json!({})).await).is_empty());
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(code(&r), "campaign_not_eligible", "{r}");
    w.imported(fan.id).await;
    w.imported(fan.id).await;
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(offered(&r), std::slice::from_ref(&id));
    assert_eq!(
        r["data"]["myCampaignOffers"][0]["state"], "CLAIMED",
        "given at once: {r}"
    );
    let r = w.gql(Some(&staff), RULES, json!({})).await;
    assert_eq!(
        r["data"]["campaignRules"][0]["fired"], 1,
        "once per account: {r}"
    );

    // Switched off, it fires for nobody new. An import campaign still opens for everyone who
    // imported, as before the rules (the fallback for imports no rule saw).
    let r = w
        .gql(
            Some(&staff),
            SET_RULE,
            json!({ "id": "emote-import", "on": false }),
        )
        .await;
    assert_eq!(r["data"]["setCampaignRuleEnabled"]["enabled"], false, "{r}");
    assert_eq!(w.audits("campaign_rule.disabled").await.len(), 1);
    w.imported(late.id).await;
    let r = w.gql(Some(&staff), RULES, json!({})).await;
    assert_eq!(r["data"]["campaignRules"][0]["fired"], 1, "{r}");
    assert_eq!(
        offered(&w.gql(Some(&late), OFFERS, json!({})).await),
        std::slice::from_ref(&id)
    );
    // A lost fire (a backfill that didn't run) doesn't close it either; both count once.
    {
        let mut conn = w.db.conn().await;
        sqlx::query("DELETE FROM campaign_rule_fires WHERE account_id = $1")
            .bind(fan.id)
            .execute(&mut *conn)
            .await
            .unwrap();
        let counts = cyex_tv_db::campaign_rules::opened_counts(&mut conn)
            .await
            .unwrap();
        assert_eq!(counts.get(&ids::from_text(&id).unwrap()), Some(&2));
    }
    assert_eq!(
        offered(&w.gql(Some(&fan), OFFERS, json!({})).await),
        std::slice::from_ref(&id)
    );

    // A rule that has fired can't be deleted (turn it off instead); one that hasn't can.
    w.imported(fan.id).await;
    w.gql(
        Some(&staff),
        SET_RULE,
        json!({ "id": "emote-import", "on": true }),
    )
    .await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), DELETE_RULE, json!({ "id": "emote-import" }))
        .await;
    assert_eq!(code(&r), "rule_in_use", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Turn it off instead"),
        "{r}"
    );
    assert!(w.audits("campaign_rule.deleted").await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn an_imported_rule_fires_on_its_event_and_a_disabled_one_doesnt() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("855", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("856").await;
    let mut ids = Vec::new();
    for name in ["Uploaders", "Later", "Busy"] {
        let r = w
            .gql(Some(&staff), CREATE_CAMPAIGN, rules_campaign(name))
            .await;
        ids.push(
            r["data"]["createCampaign"]["id"]
                .as_str()
                .unwrap_or_else(|| panic!("{r}"))
                .to_owned(),
        );
    }

    // The catalog lists every event with a template.
    let r = w.gql(Some(&staff), CATALOG, json!({})).await;
    let events = r["data"]["campaignRuleCatalog"]["events"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"));
    assert!(events.iter().any(|e| e["name"] == "emotes.uploaded"));
    assert!(events.iter().all(|e| {
        e["template"]
            .as_str()
            .unwrap()
            .contains("PASTE_CAMPAIGN_ID")
    }));

    // A dry run lists every problem with its path, and notes on a good rule; nothing is saved.
    let bad = json!({ "version": 1, "name": "x", "event": "emotes.uploaded",
        "when": [{ "field": "animated", "op": "gte", "value": 1 }], "gives": {}, "color": 1 });
    let r = w
        .gql(Some(&staff), VALIDATE, json!({ "j": bad.to_string() }))
        .await;
    let check = &r["data"]["validateCampaignRule"];
    assert_eq!(check["ok"], false, "{r}");
    let paths: Vec<&str> = check["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        ["color", "when[0].op", "when[0].value", "gives"],
        "{r}"
    );
    let r = w
        .gql(
            Some(&staff),
            VALIDATE,
            json!({ "j": upload_rule("uploads", &ids[0], 1, true) }),
        )
        .await;
    assert_eq!(r["data"]["validateCampaignRule"]["ok"], true, "{r}");
    let r = w.gql(Some(&staff), RULES, json!({})).await;
    assert_eq!(
        r["data"]["campaignRules"].as_array().unwrap().len(),
        1,
        "a dry run saves nothing"
    );
    let r = w
        .gql(
            Some(&fan),
            VALIDATE,
            json!({ "j": upload_rule("uploads", &ids[0], 1, true) }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // Import: a bad rule is refused with every problem; good ones are made.
    let r = w
        .gql(Some(&staff), IMPORT_RULE, json!({ "j": bad.to_string() }))
        .await;
    assert_eq!(code(&r), "bad_rule", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("when[0].op:"),
        "{r}"
    );
    for (rule, id, min, on) in [
        ("uploads", &ids[0], 0, true),
        ("later", &ids[1], 0, false),
        ("busy", &ids[2], 5, true),
    ] {
        let r = w
            .gql(
                Some(&staff),
                IMPORT_RULE,
                json!({ "j": upload_rule(rule, id, min, on) }),
            )
            .await;
        assert_eq!(r["data"]["importCampaignRule"]["id"], rule, "{r}");
    }
    assert_eq!(w.audits("campaign_rule.created").await.len(), 3);

    // An upload fires the rule that's on and whose condition holds: not the one that's off,
    // not the one wanting five uploads.
    assert!(offered(&w.gql(Some(&fan), OFFERS, json!({})).await).is_empty());
    assert_eq!(w.uploaded(fan.id).await, ["uploads"]);
    assert_eq!(
        offered(&w.gql(Some(&fan), OFFERS, json!({})).await),
        std::slice::from_ref(&ids[0])
    );
    // Not once per account: it counts again.
    assert_eq!(w.uploaded(fan.id).await, ["uploads"]);
    {
        let mut conn = w.db.conn().await;
        let n = cyex_tv_db::campaign_rules::fired_count(&mut conn, "uploads", fan.id)
            .await
            .unwrap();
        assert_eq!(n, 2);
    }

    // Switched on, the other rule fires too; replaced by id, a rule keeps its fires.
    let r = w
        .gql(Some(&staff), SET_RULE, json!({ "id": "later", "on": true }))
        .await;
    assert_eq!(r["data"]["setCampaignRuleEnabled"]["enabled"], true, "{r}");
    assert_eq!(w.audits("campaign_rule.enabled").await.len(), 1);
    assert_eq!(w.uploaded(fan.id).await, ["later", "uploads"]);
    let r = w
        .gql(
            Some(&staff),
            IMPORT_RULE,
            json!({ "j": upload_rule("uploads", &ids[0], 2, true) }),
        )
        .await;
    assert_eq!(r["data"]["importCampaignRule"]["fired"], 1, "{r}");
    assert_eq!(w.audits("campaign_rule.updated").await.len(), 1);

    // Once it fired, a rule keeps its event and what it gives: a dry run says so with the
    // paths, and an import over it is refused. Conditions can still change (above).
    let moved = upload_rule("uploads", &ids[2], 1, true);
    let r = w.gql(Some(&staff), VALIDATE, json!({ "j": moved })).await;
    let check = &r["data"]["validateCampaignRule"];
    assert_eq!(check["ok"], false, "{r}");
    assert_eq!(check["problems"][0]["path"], "gives", "{r}");
    let r = w
        .gql(Some(&staff), IMPORT_RULE, json!({ "j": moved }))
        .await;
    assert_eq!(code(&r), "rule_in_use", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Make a new rule for a different reward"),
        "{r}"
    );
    let mut other_event: Value =
        serde_json::from_str(&upload_rule("uploads", &ids[0], 1, true)).unwrap();
    other_event["event"] = json!("account.linked");
    other_event["when"] = json!([{ "field": "identities_total", "op": "gte", "value": 2 }]);
    let r = w
        .gql(
            Some(&staff),
            IMPORT_RULE,
            json!({ "j": other_event.to_string() }),
        )
        .await;
    assert_eq!(code(&r), "rule_in_use", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("event:"),
        "{r}"
    );
    let r = w
        .gql(
            Some(&staff),
            VALIDATE,
            json!({ "j": upload_rule("uploads", &ids[0], 3, true) }),
        )
        .await;
    let notes = r["data"]["validateCampaignRule"]["notes"].to_string();
    assert!(
        notes.contains("make a new rule for a different reward"),
        "{r}"
    );

    // Deleting: refused once it fired (turn it off instead), allowed while it never did.
    let r = w
        .gql(Some(&staff), DELETE_RULE, json!({ "id": "uploads" }))
        .await;
    assert_eq!(code(&r), "rule_in_use", "{r}");
    let r = w
        .gql(
            Some(&staff),
            SET_RULE,
            json!({ "id": "uploads", "on": false }),
        )
        .await;
    assert_eq!(r["data"]["setCampaignRuleEnabled"]["enabled"], false, "{r}");
    assert_eq!(
        offered(&w.gql(Some(&fan), OFFERS, json!({})).await).len(),
        2,
        "switched off, its fires keep the offer"
    );
    let r = w
        .gql(Some(&staff), DELETE_RULE, json!({ "id": "busy" }))
        .await;
    assert_eq!(r["data"]["deleteCampaignRule"], true, "{r}");
    assert_eq!(w.audits("campaign_rule.deleted").await.len(), 1);
    let r = w
        .gql(Some(&staff), DELETE_RULE, json!({ "id": "busy" }))
        .await;
    assert_eq!(r["data"]["deleteCampaignRule"], false, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn an_import_campaign_gives_its_days_at_once() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("861", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("862").await;

    // Only staff with the permission make campaigns.
    let r = w
        .gql(Some(&fan), CREATE_CAMPAIGN, campaign_input("December"))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("December"))
        .await;
    let campaign = &r["data"]["createCampaign"];
    assert_eq!(campaign["active"], true, "{r}");
    let id = campaign["id"].as_str().unwrap().to_owned();

    // Nothing is offered before an import, and a claim is refused.
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"], json!([]), "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(code(&r), "campaign_not_eligible", "{r}");

    // The import gives 30 days at once: no checkout, no card, nothing at Polar.
    w.imported(fan.id).await;
    assert!(w.subscribed(fan.id).await);
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 1, "{periods:?}");
    assert!(
        (periods[0].1 - periods[0].0 - Duration::days(30))
            .num_minutes()
            .abs()
            < 5
    );
    assert!(w.polar_calls("/v1/checkouts/").await.is_empty());
    assert!(w.revoke_jobs().await.is_empty());
    let claimed = w.audits("campaign.claimed").await;
    assert_eq!(claimed.len(), 1);
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    let offer = &r["data"]["myCampaignOffers"][0];
    assert_eq!(offer["state"], "CLAIMED", "{r}");
    assert_eq!(offer["dismissed"], false);
    assert!(offer["reason"].is_null(), "{r}");

    // More imports give nothing more, and neither does a claim.
    w.imported(fan.id).await;
    assert_eq!(w.periods(fan.id).await.len(), 1);
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(code(&r), "campaign_claimed", "{r}");
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);

    // Putting the pop-up away is remembered.
    let r = w.gql(Some(&fan), DISMISS, json!({ "c": id })).await;
    assert_eq!(r["data"]["dismissCampaignOffer"], true, "{r}");
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"][0]["dismissed"], true, "{r}");

    // A campaign that gave days can only be turned off.
    let r = w
        .gql(Some(&staff), DELETE_CAMPAIGN, json!({ "id": id }))
        .await;
    assert_eq!(code(&r), "campaign_in_use", "{r}");
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("Unused"))
        .await;
    let unused = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // `fan` imported before this one started: offered, given on claim, and then in use.
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    let later = r["data"]["myCampaignOffers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["campaignId"] == unused.as_str())
        .cloned()
        .unwrap_or_else(|| panic!("{r}"));
    assert_eq!(later["state"], "ELIGIBLE", "{r}");
    let other = w.user("863").await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("Nobody"))
        .await;
    let nobody = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w
        .gql(Some(&staff), DELETE_CAMPAIGN, json!({ "id": nobody }))
        .await;
    assert_eq!(r["data"]["deleteCampaign"], true, "{r}");
    let r = w.gql(Some(&other), CLAIM, json!({ "c": unused })).await;
    assert_eq!(code(&r), "campaign_not_eligible", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_campaign_that_gives_days_needs_the_permission_to_give_them() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let editor = w.staff("885", &["campaigns.manage"]).await;
    let giver = w
        .staff("886", &["campaigns.edit", "subscriptions.grant"])
        .await;
    let make = |by, input| w.gql(Some(by), CREATE_CAMPAIGN, input);
    let r = make(&editor, campaign_input("Days")).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    // A trial asks for a card: the campaign permission is enough.
    let r = make(&editor, trial_input("Trial")).await;
    let trial = r["data"]["createCampaign"]["id"].clone();
    assert!(trial.is_string(), "{r}");
    let r = make(&giver, campaign_input("Days")).await;
    let days = r["data"]["createCampaign"]["id"].clone();
    assert!(days.is_string(), "{r}");

    // Neither turning a trial into days nor changing days that are on gets around it. Turning
    // them off doesn't need it; turning them on again does.
    let change = |by, id: &Value, on: bool| {
        let mut vars = campaign_input("Changed");
        vars["input"]["enabled"] = json!(on);
        vars["id"] = id.clone();
        w.gql(Some(by), UPDATE_CAMPAIGN, vars)
    };
    for id in [&trial, &days] {
        let r = change(&editor, id, true).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    let r = change(&editor, &days, false).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = change(&editor, &days, true).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = change(&giver, &days, true).await;
    assert!(r["errors"].is_null(), "{r}");

    // Nor does a rule that opens such a campaign: it needs the permission once it is on.
    let days = days.as_str().unwrap();
    let import = |by, on| {
        let rule = json!({ "j": upload_rule("days", days, 1, on) });
        w.gql(Some(by), IMPORT_RULE, rule)
    };
    let r = import(&editor, true).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = import(&editor, false).await;
    assert!(r["errors"].is_null(), "{r}");
    let on = |by| w.gql(Some(by), SET_RULE, json!({ "id": "days", "on": true }));
    let r = on(&editor).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = on(&giver).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn an_import_campaign_counts_a_moved_login_once() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("871", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("872").await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("December"))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let kick = Profile {
        platform: Platform::Kick,
        platform_user_id: "8720",
        login: "fan872",
        display_name: "fan872",
        avatar: None,
    };
    // Both logins are the fan's when the import gives the days.
    {
        let mut conn = w.db.conn().await;
        accounts::link(&mut conn, fan.id, kick).await.unwrap();
    }
    w.imported(fan.id).await;
    assert_eq!(w.periods(fan.id).await.len(), 1);
    // The Kick login moves to an account of its own: its import gives and offers nothing.
    let moved = {
        let mut conn = w.db.conn().await;
        accounts::unlink(&mut conn, fan.id, Platform::Kick)
            .await
            .unwrap();
        let signed = accounts::sign_in(&mut conn, kick).await.unwrap();
        assert!(signed.created);
        signed.account.id
    };
    w.imported(moved).await;
    assert!(w.periods(moved).await.is_empty());
    {
        let mut conn = w.db.conn().await;
        let rows = cyex_tv_db::campaigns::active(&mut conn).await.unwrap();
        let row = rows.iter().find(|c| c.name == "December").unwrap();
        assert!(
            !cyex_tv_db::campaigns::triggered(&mut conn, moved, row)
                .await
                .unwrap()
        );
    }
    // Nor when the login had come to another account first, before the one that got the days.
    let first = w.user("874").await;
    let owner = w.user("875").await;
    let handed = Profile {
        platform_user_id: "8740",
        login: "handed874",
        display_name: "handed874",
        ..kick
    };
    {
        let mut conn = w.db.conn().await;
        accounts::link(&mut conn, first.id, handed).await.unwrap();
        accounts::unlink(&mut conn, first.id, Platform::Kick)
            .await
            .unwrap();
        accounts::link(&mut conn, owner.id, handed).await.unwrap();
    }
    w.imported(owner.id).await;
    assert_eq!(w.periods(owner.id).await.len(), 1);
    let again = {
        let mut conn = w.db.conn().await;
        accounts::unlink(&mut conn, owner.id, Platform::Kick)
            .await
            .unwrap();
        accounts::sign_in(&mut conn, handed)
            .await
            .unwrap()
            .account
            .id
    };
    w.imported(again).await;
    assert!(w.periods(again).await.is_empty());
    // A login moved from an account that never got the days still gets them.
    let other = w.user("873").await;
    let late = Profile {
        platform_user_id: "8730",
        login: "late873",
        display_name: "late873",
        ..kick
    };
    let fresh = {
        let mut conn = w.db.conn().await;
        accounts::link(&mut conn, other.id, late).await.unwrap();
        accounts::unlink(&mut conn, other.id, Platform::Kick)
            .await
            .unwrap();
        accounts::sign_in(&mut conn, late).await.unwrap().account.id
    };
    w.imported(fresh).await;
    assert_eq!(w.periods(fresh).await.len(), 1);
    w.db.close().await;
}

impl World {
    /// The account behind `login` (made when it is new), signed in on the website.
    async fn signed_in(&self, login: Profile<'_>) -> User {
        let mut conn = self.db.conn().await;
        let id = accounts::sign_in(&mut conn, login)
            .await
            .unwrap()
            .account
            .id;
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

    /// Links `linking` to the account, then unlinks its login on `leaving`.
    async fn swap_login(&self, account: Uuid, linking: Profile<'_>, leaving: Platform) {
        let mut conn = self.db.conn().await;
        accounts::link(&mut conn, account, linking).await.unwrap();
        accounts::unlink(&mut conn, account, leaving).await.unwrap();
    }
}

fn login_on(platform: Platform, id: &str) -> Profile<'_> {
    Profile {
        platform,
        platform_user_id: id,
        login: id,
        display_name: id,
        avatar: None,
    }
}

#[tokio::test]
async fn unlinking_the_login_that_had_an_offer_doesnt_open_it_again() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("881", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("December"))
        .await;
    let december = r["data"]["createCampaign"]["id"].clone();
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, rules_campaign("Uploads"))
        .await;
    let uploads = r["data"]["createCampaign"]["id"].clone();
    let rule = upload_rule("any-upload", uploads.as_str().unwrap(), 0, true);
    let r = w.gql(Some(&staff), IMPORT_RULE, json!({ "j": rule })).await;
    assert!(r["errors"].is_null(), "{r}");

    // The first account has both offers with this Kick login, which then moves on.
    let first = w.user("882").await;
    let kick = login_on(Platform::Kick, "8820");
    {
        let mut conn = w.db.conn().await;
        accounts::link(&mut conn, first.id, kick).await.unwrap();
    }
    w.imported(first.id).await;
    w.uploaded(first.id).await;
    assert_eq!(w.periods(first.id).await.len(), 2);
    {
        let mut conn = w.db.conn().await;
        accounts::unlink(&mut conn, first.id, Platform::Kick)
            .await
            .unwrap();
    }
    let second = w.signed_in(kick).await;
    assert_ne!(second.id, first.id);
    w.imported(second.id).await;
    w.uploaded(second.id).await;
    assert!(w.periods(second.id).await.is_empty());

    // Changing the login for a new one changes nothing: the account had it.
    w.swap_login(
        second.id,
        login_on(Platform::Twitch, "8821"),
        Platform::Kick,
    )
    .await;
    let r = w.gql(Some(&second), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"], json!([]), "{r}");
    for campaign in [&december, &uploads] {
        let r = w.gql(Some(&second), CLAIM, json!({ "c": campaign })).await;
        assert_eq!(code(&r), "campaign_not_eligible", "{r}");
    }
    assert!(w.periods(second.id).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn an_import_campaign_is_claimed_once_only() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("863", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("864").await;
    const MADE: &str =
        "mutation($input: CampaignInput!) { createCampaign(input: $input) { id repeat } }";

    // An import happens once: only a rule campaign can be claimed once per platform linked.
    let mut repeated = campaign_input("Per import");
    repeated["input"]["repeat"] = json!("PER_TRIGGER");
    let r = w.gql(Some(&staff), MADE, repeated).await;
    assert_eq!(code(&r), "bad_repeat", "{r}");
    let mut rules = campaign_input("Per platform");
    rules["input"]["trigger"] = json!("RULES");
    rules["input"]["repeat"] = json!("PER_TRIGGER");
    let r = w.gql(Some(&staff), MADE, rules).await;
    assert_eq!(r["data"]["createCampaign"]["repeat"], "PER_TRIGGER", "{r}");
    let r = w.gql(Some(&staff), MADE, campaign_input("Import")).await;
    assert_eq!(r["data"]["createCampaign"]["repeat"], "ONCE", "{r}");

    // Two imports: one claim.
    w.imported(fan.id).await;
    w.imported(fan.id).await;
    assert_eq!(w.periods(fan.id).await.len(), 1);
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn earlier_subscribers_get_every_campaign_too() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("871", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("872").await;

    // Time from staff first: the campaign's days come after it, not instead of it.
    let r = w
        .gql(
            Some(&staff),
            GRANT,
            json!({ "a": fan.tid(), "d": 3, "r": "a thank you" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("December"))
        .await;
    let december = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Imported before December started: still offered, and a claim gives it at once.
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"][0]["state"], "ELIGIBLE", "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": december })).await;
    assert_eq!(
        r["data"]["claimCampaignOffer"]["offer"]["state"], "CLAIMED",
        "{r}"
    );
    assert!(r["data"]["claimCampaignOffer"]["checkout"].is_null(), "{r}");
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    assert_eq!(periods[1].0, periods[0].1, "queued after the staff days");

    // A later campaign gives again: one gift per campaign, not one per account.
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("Spring"))
        .await;
    let spring = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.imported(fan.id).await;
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 3, "{periods:?}");
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    let states: Vec<&str> = r["data"]["myCampaignOffers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["CLAIMED", "CLAIMED"], "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": spring })).await;
    assert_eq!(code(&r), "campaign_claimed", "{r}");
    assert!(w.polar_calls("/v1/checkouts/").await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn a_trial_campaign_goes_through_a_polar_checkout() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("861", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("862").await;

    // Renewal is off unless asked, and days never renew.
    let mut days = campaign_input("Days");
    days["input"]["autoRenew"] = json!(true);
    let r = w.gql(Some(&staff), CREATE_CAMPAIGN, days).await;
    assert_eq!(r["data"]["createCampaign"]["autoRenew"], false, "{r}");
    let days = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w
        .gql(Some(&staff), DELETE_CAMPAIGN, json!({ "id": days }))
        .await;
    assert_eq!(r["data"]["deleteCampaign"], true, "{r}");
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("December"))
        .await;
    let campaign = &r["data"]["createCampaign"];
    assert_eq!(campaign["active"], true, "{r}");
    assert_eq!(campaign["autoRenew"], false);
    let id = campaign["id"].as_str().unwrap().to_owned();

    // Nothing is offered before an import, and a claim is refused.
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"], json!([]), "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(code(&r), "campaign_not_eligible", "{r}");

    // An import opens it but gives nothing: a trial needs a card, so the offer waits.
    w.imported(fan.id).await;
    assert!(!w.subscribed(fan.id).await);
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    let offer = &r["data"]["myCampaignOffers"][0];
    assert_eq!(offer["state"], "ELIGIBLE", "{r}");
    assert_eq!(offer["dismissed"], false);

    // Putting the pop-up away keeps the offer.
    let r = w.gql(Some(&fan), DISMISS, json!({ "c": id })).await;
    assert_eq!(r["data"]["dismissCampaignOffer"], true, "{r}");
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"][0]["dismissed"], true, "{r}");

    // Claiming asks Polar for a 30-day trial checkout; backing out leaves it pending, and the
    // next claim hands the same checkout out again.
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    assert_eq!(
        r["data"]["claimCampaignOffer"]["checkout"]["provider"],
        "polar"
    );
    let calls = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["products"], json!([SUB_PRODUCT]));
    assert_eq!(calls[0]["trial_interval_count"], 30);
    assert_eq!(calls[0]["metadata"]["cyex_tv_trial"], "campaign");
    assert_eq!(
        r["data"]["claimCampaignOffer"]["offer"]["state"], "PENDING",
        "{r}"
    );
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"][0]["state"], "PENDING", "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(
        r["data"]["claimCampaignOffer"]["checkout"]["transactionId"],
        checkout.as_str(),
        "{r}"
    );
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), 1);
    assert!(!w.subscribed(fan.id).await);

    // Polar says the trial started: claimed once, 30 days given, renewal cancelled by the worker.
    let event = trialing(&checkout, "sub_c1", 30);
    assert_eq!(
        w.polar_hook("c1", "subscription.created", event.clone())
            .await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_hook("c2", "subscription.updated", event).await,
        StatusCode::OK
    );
    assert!(w.subscribed(fan.id).await);
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 1, "{periods:?}");
    assert!(
        (periods[0].1 - periods[0].0 - Duration::days(30))
            .num_minutes()
            .abs()
            < 5
    );
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_c1");
    assert_eq!(jobs[0]["action"], "cancel");
    assert_eq!(jobs[0]["reason"], "campaign_trial");
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"][0]["state"], "CLAIMED", "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(code(&r), "campaign_claimed", "{r}");

    // A campaign people started claiming can only be turned off.
    let r = w
        .gql(Some(&staff), DELETE_CAMPAIGN, json!({ "id": id }))
        .await;
    assert_eq!(code(&r), "campaign_in_use", "{r}");
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, campaign_input("Unused"))
        .await;
    let unused = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w
        .gql(Some(&staff), DELETE_CAMPAIGN, json!({ "id": unused }))
        .await;
    assert_eq!(r["data"]["deleteCampaign"], true, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_trial_code_can_be_made_not_to_renew() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("881", &["codes.manage"]).await;
    let fan = w.user("882").await;

    // Turning renewal off is only for codes with days.
    let badge = w.badge("Plain").await;
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "Plain", "prefix": "", "count": 1,
                "badgeIds": [badge], "autoRenew": false } }),
        )
        .await;
    assert_eq!(code(&r), "bad_auto_renew", "{r}");
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "No renew", "prefix": "", "count": 1,
                "subscriptionDays": 14, "autoRenew": false } }),
        )
        .await;
    let key = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    let checkout = r["data"]["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    assert_eq!(
        w.polar_hook(
            "n1",
            "subscription.created",
            trialing(&checkout, "sub_n1", 14)
        )
        .await,
        StatusCode::OK
    );
    assert!(w.subscribed(fan.id).await);
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["action"], "cancel");
    assert_eq!(jobs[0]["reason"], "trial_no_renew");
    w.db.close().await;
}

const UPDATE_CAMPAIGN: &str = "mutation($id: String!, $input: CampaignInput!) {
    updateCampaign(id: $id, input: $input) { id autoRenew } }";

/// `trial_input` with renewal set.
fn renewing(name: &str, renews: bool) -> Value {
    let mut input = trial_input(name);
    input["input"]["autoRenew"] = json!(renews);
    input
}

#[tokio::test]
async fn a_campaign_trial_keeps_the_renewal_promised_at_checkout() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("891", &["campaigns.manage"]).await;
    let fan = w.user("892").await;
    let other = w.user("893").await;
    w.imported(fan.id).await;
    w.imported(other.id).await;

    // Off at checkout, switched on before the trial starts: still cancelled.
    let r = w
        .gql(
            Some(&staff),
            CREATE_CAMPAIGN,
            renewing("Off then on", false),
        )
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let mut input = renewing("Off then on", true);
    input["id"] = json!(id);
    let r = w.gql(Some(&staff), UPDATE_CAMPAIGN, input).await;
    assert_eq!(r["data"]["updateCampaign"]["autoRenew"], true, "{r}");
    assert_eq!(
        w.polar_hook(
            "p1",
            "subscription.created",
            trialing(&checkout, "sub_p1", 30)
        )
        .await,
        StatusCode::OK
    );
    assert!(w.subscribed(fan.id).await);
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_p1");
    assert_eq!(jobs[0]["action"], "cancel");
    assert_eq!(jobs[0]["reason"], "campaign_trial");

    // On at checkout, switched off before the trial starts: it renews as promised.
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, renewing("On then off", true))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w.gql(Some(&other), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let mut input = renewing("On then off", false);
    input["id"] = json!(id);
    let r = w.gql(Some(&staff), UPDATE_CAMPAIGN, input).await;
    assert_eq!(r["data"]["updateCampaign"]["autoRenew"], false, "{r}");
    assert_eq!(
        w.polar_hook(
            "p2",
            "subscription.created",
            trialing(&checkout, "sub_p2", 30)
        )
        .await,
        StatusCode::OK
    );
    assert!(w.subscribed(other.id).await);
    assert_eq!(w.revoke_jobs().await.len(), 1, "no cancel for sub_p2");
    w.db.close().await;
}

#[tokio::test]
async fn a_campaign_trial_queues_after_time_given_meanwhile() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("894", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("895").await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("December"))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();

    // Staff give days while the checkout is open: the trial is still honoured (ADR 0081) and
    // its days queue after them.
    let r = w
        .gql(
            Some(&staff),
            GRANT,
            json!({ "a": fan.tid(), "d": 3, "r": "a thank you" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        w.polar_hook(
            "q1",
            "subscription.created",
            trialing(&checkout, "sub_q1", 30)
        )
        .await,
        StatusCode::OK
    );
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    assert_eq!(periods[1].0, periods[0].1, "queued after the staff days");
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);
    assert!(w.audits("campaign.claim_refused").await.is_empty());
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["action"], "cancel", "the trial still ends as set");
    let r = w.gql(Some(&fan), OFFERS, json!({})).await;
    assert_eq!(r["data"]["myCampaignOffers"][0]["state"], "CLAIMED", "{r}");
    w.db.close().await;
}

const OFFER_START: &str = "{ myCampaignOffers { campaignId state trialStartsAt } }";

#[tokio::test]
async fn a_campaign_trial_without_running_time_keeps_its_length() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("896", &["campaigns.manage"]).await;
    let fan = w.user("897").await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("Plain"))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    // Nothing runs: the trial starts when claimed, and Polar's trial is the campaign's days.
    let r = w.gql(Some(&fan), OFFER_START, json!({})).await;
    assert!(
        r["data"]["myCampaignOffers"][0]["trialStartsAt"].is_null(),
        "{r}"
    );
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let calls = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(calls[0]["trial_interval"], "day");
    assert_eq!(calls[0]["trial_interval_count"], 30);
    assert_eq!(
        w.polar_hook(
            "s0",
            "subscription.created",
            trialing(&checkout, "sub_s0", 30)
        )
        .await,
        StatusCode::OK
    );
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 1, "{periods:?}");
    assert!(
        (periods[0].1 - periods[0].0 - Duration::days(30))
            .num_minutes()
            .abs()
            < 5,
        "{periods:?}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_campaign_trial_starts_after_the_time_running_and_a_cancel_keeps_it() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("898", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("899").await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("After"))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();

    // Ten gifted days run before the claim.
    let r = w
        .gql(
            Some(&staff),
            GRANT,
            json!({ "a": fan.tid(), "d": 10, "r": "a thank you" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let before = w.periods(fan.id).await;
    assert_eq!(before.len(), 1, "{before:?}");
    let old_end = before[0].1;

    // The offer says when the trial would start: when that time ends.
    let r = w.gql(Some(&fan), OFFER_START, json!({})).await;
    let starts = r["data"]["myCampaignOffers"][0]["trialStartsAt"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    let starts = chrono::DateTime::parse_from_rfc3339(starts)
        .unwrap()
        .with_timezone(&Utc);
    assert!(
        (starts - old_end).num_seconds().abs() < 2,
        "{starts} {old_end}"
    );

    // Polar's trial covers the running time (rounded up to whole days) and the campaign's.
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let calls = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["trial_interval"], "day");
    assert_eq!(calls[0]["trial_interval_count"], 40);

    // The trial started: the gifted time stays as it was, and the campaign's period comes after
    // it and lasts until Polar's first charge.
    let event = trialing(&checkout, "sub_s1", 40);
    let first_charge = chrono::DateTime::parse_from_rfc3339(event["trial_end"].as_str().unwrap())
        .unwrap()
        .with_timezone(&Utc);
    assert_eq!(
        w.polar_hook("s1", "subscription.created", event.clone())
            .await,
        StatusCode::OK
    );
    let periods = w.periods(fan.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    assert_eq!(periods[0].1, old_end, "the gifted time isn't cut");
    assert_eq!(periods[1].0, old_end, "the trial starts after it");
    assert!(
        (periods[1].1 - first_charge).num_milliseconds().abs() < 5,
        "access lasts until the first charge: {periods:?}"
    );
    assert!(
        periods[1].1 - periods[1].0 >= Duration::days(30),
        "{periods:?}"
    );
    let claimed = w.audits("campaign.claimed").await;
    assert_eq!(claimed.len(), 1);

    // Cancelled during the trial, then ended at Polar: the time had before claiming stays.
    let mut canceled = event.clone();
    canceled["cancel_at_period_end"] = json!(true);
    assert_eq!(
        w.polar_hook("s2", "subscription.canceled", canceled).await,
        StatusCode::OK
    );
    let mut revoked = event;
    revoked["status"] = json!("canceled");
    assert_eq!(
        w.polar_hook("s3", "subscription.revoked", revoked).await,
        StatusCode::OK
    );
    let after = w.periods(fan.id).await;
    assert_eq!(after.len(), 2, "{after:?}");
    assert!(after.iter().all(|p| !p.2), "nothing is revoked: {after:?}");
    assert_eq!(after[0].1, old_end, "the old end date is kept");
    assert!(w.subscribed(fan.id).await);
    w.db.close().await;
}

#[tokio::test]
async fn a_campaign_trial_gives_only_its_days_when_the_time_before_it_is_gone() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("887", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("888").await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("After"))
        .await;
    let id = r["data"]["createCampaign"]["id"].clone();
    let days = json!({ "a": fan.tid(), "d": 300, "r": "a thank you" });
    let r = w.gql(Some(&staff), GRANT, days).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    // The 300 days are taken back before the trial starts.
    {
        let mut conn = w.db.conn().await;
        let period: Uuid =
            sqlx::query_scalar("SELECT id FROM account_subscriptions WHERE account_id = $1")
                .bind(fan.id)
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        cyex_tv_db::subscriptions::revoke_period(&mut conn, period)
            .await
            .unwrap();
    }
    assert_eq!(
        w.polar_hook(
            "g1",
            "subscription.created",
            trialing(checkout, "sub_g1", 330)
        )
        .await,
        StatusCode::OK
    );
    let live: Vec<_> = w
        .periods(fan.id)
        .await
        .into_iter()
        .filter(|p| !p.2)
        .collect();
    assert_eq!(live.len(), 1, "{live:?}");
    assert_eq!((live[0].1 - live[0].0).num_days(), 30, "{live:?}");
    w.db.close().await;
}

#[tokio::test]
async fn a_second_checkout_of_a_claimed_campaign_is_revoked() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("896", &["campaigns.manage"]).await;
    let fan = w.user("897").await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("December"))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let first = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    // An older checkout of the same claim, still open in another tab.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "INSERT INTO polar_subscriptions
                    (id, account_id, checkout_id, plan, product_id, campaign_id, auto_renew)
             VALUES ($1, $2, 'chk_second', 'monthly', $3, $4, false)",
        )
        .bind(ids::new_id())
        .bind(fan.id)
        .bind(SUB_PRODUCT)
        .bind(ids::from_text(&id).unwrap())
        .execute(&mut *conn)
        .await
        .unwrap();
    }

    // The first trial starts and is claimed, then ends at Polar.
    let event = trialing(&first, "sub_r1", 30);
    assert_eq!(
        w.polar_hook("r1", "subscription.created", event.clone())
            .await,
        StatusCode::OK
    );
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);
    let mut ended = event;
    ended["status"] = json!("revoked");
    ended["modified_at"] = json!((Utc::now() + Duration::seconds(5)).to_rfc3339());
    assert_eq!(
        w.polar_hook("r2", "subscription.revoked", ended).await,
        StatusCode::OK
    );

    // The other checkout finishes later: nothing more is given and its subscription is revoked.
    assert_eq!(
        w.polar_hook(
            "r3",
            "subscription.created",
            trialing("chk_second", "sub_r2", 30)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(w.periods(fan.id).await.len(), 1);
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);
    assert_eq!(w.audits("campaign.claim_refused").await.len(), 1);
    let jobs = w.revoke_jobs().await;
    let second: Vec<&Value> = jobs
        .iter()
        .filter(|j| j["polar_subscription_id"] == "sub_r2")
        .collect();
    assert_eq!(second.len(), 1, "{jobs:?}");
    assert_eq!(second[0]["action"], "revoke");
    assert_eq!(second[0]["reason"], "campaign_claimed");
    w.db.close().await;
}

#[tokio::test]
async fn a_trial_checkout_finished_after_the_days_were_given_is_revoked() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("898", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("899").await;
    w.imported(fan.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("December"))
        .await;
    let id = r["data"]["createCampaign"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    let checkout = r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    // Staff switch the campaign to days while the checkout is open, and the account claims them.
    let mut input = campaign_input("December");
    input["id"] = json!(id);
    let r = w.gql(Some(&staff), UPDATE_CAMPAIGN, input).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&fan), CLAIM, json!({ "c": id })).await;
    assert_eq!(
        r["data"]["claimCampaignOffer"]["offer"]["state"], "CLAIMED",
        "{r}"
    );
    assert_eq!(w.periods(fan.id).await.len(), 1);

    // The checkout finishes later: nothing more is given and its subscription is revoked.
    assert_eq!(
        w.polar_hook(
            "s1",
            "subscription.created",
            trialing(&checkout, "sub_s1", 30)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(w.periods(fan.id).await.len(), 1);
    assert_eq!(w.audits("campaign.claimed").await.len(), 1);
    assert_eq!(w.audits("campaign.claim_refused").await.len(), 1);
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_s1");
    assert_eq!(jobs[0]["action"], "revoke");
    assert_eq!(jobs[0]["reason"], "campaign_claimed");
    w.db.close().await;
}

/// Two accounts that had the same login each open the trial's checkout; only the first one that
/// finishes gets it.
#[tokio::test]
async fn a_trial_started_after_the_login_claimed_it_elsewhere_is_revoked() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w
        .staff("888", &["campaigns.manage", "subscriptions.grant"])
        .await;
    let (one, two) = (w.user("889").await, w.user("890").await);
    w.imported(one.id).await;
    w.imported(two.id).await;
    let r = w
        .gql(Some(&staff), CREATE_CAMPAIGN, trial_input("December"))
        .await;
    let id = r["data"]["createCampaign"]["id"].clone();
    let mut checkouts = Vec::new();
    for who in [&one, &two] {
        let r = w.gql(Some(who), CLAIM, json!({ "c": id })).await;
        checkouts.push(
            r["data"]["claimCampaignOffer"]["checkout"]["transactionId"]
                .as_str()
                .unwrap_or_else(|| panic!("{r}"))
                .to_owned(),
        );
    }
    w.sql(&format!(
        "INSERT INTO account_login_history (account_id, key)
         SELECT '{}', key FROM account_login_history WHERE account_id = '{}'",
        two.id, one.id
    ))
    .await;
    for (n, checkout) in checkouts.iter().enumerate() {
        let event = trialing(checkout, &format!("sub_l{n}"), 30);
        assert_eq!(
            w.polar_hook(&format!("l{n}"), "subscription.created", event)
                .await,
            StatusCode::OK
        );
    }
    assert_eq!(w.periods(one.id).await.len(), 1);
    assert!(w.periods(two.id).await.is_empty());
    assert_eq!(w.audits("campaign.claim_refused").await.len(), 1);
    let jobs = w.revoke_jobs().await;
    let refused: Vec<&Value> = jobs
        .iter()
        .filter(|j| j["polar_subscription_id"] == "sub_l1")
        .collect();
    assert_eq!(refused.len(), 1, "{jobs:?}");
    assert_eq!(refused[0]["action"], "revoke");
    w.db.close().await;
}

#[tokio::test]
async fn a_no_renew_code_trial_is_cancelled_even_when_the_code_gave_nothing() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let staff = w.staff("898", &["codes.manage"]).await;
    let fan = w.user("899").await;
    let r = w
        .gql(
            Some(&staff),
            TRIAL_BATCH,
            json!({ "input": { "name": "No renew", "prefix": "", "count": 1,
                "subscriptionDays": 14, "autoRenew": false } }),
        )
        .await;
    let key = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w
        .gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await;
    let checkout = r["data"]["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    {
        let mut conn = w.db.conn().await;
        let promised: Option<bool> =
            sqlx::query_scalar("SELECT auto_renew FROM polar_subscriptions WHERE checkout_id = $1")
                .bind(&checkout)
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        assert_eq!(
            promised,
            Some(false),
            "the renewal is kept with the checkout"
        );
        // The batch changes and the use was counted already: neither changes the promise.
        sqlx::query("UPDATE code_batches SET auto_renew = true")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query("UPDATE code_redemptions SET status = 'done' WHERE account_id = $1")
            .bind(fan.id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    assert_eq!(
        w.polar_hook(
            "s1",
            "subscription.created",
            trialing(&checkout, "sub_s1", 14)
        )
        .await,
        StatusCode::OK
    );
    let jobs = w.revoke_jobs().await;
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["polar_subscription_id"], "sub_s1");
    assert_eq!(jobs[0]["action"], "cancel");
    assert_eq!(jobs[0]["reason"], "trial_no_renew");
    w.db.close().await;
}

// The cart (ADR 0073): several items, one order with a line each, one Polar product for the
// total.

const CART: &str = "mutation($ids: [String!]!) {
    startCartCheckout(itemIds: $ids) {
        transactionId checkoutUrl provider
        order { id status cart amountCents currency itemName lines { id itemId itemName amountCents status } }
    }
}";
const CART_ORDER: &str = "query($id: String!) {
    order(id: $id) { id status cart lines { id itemId status amountCents unfulfilledReason refundReason refundedAt } }
}";
const REFUND_LINE: &str = "mutation($order: String!, $line: String!) {
    refundOrderLine(orderId: $order, lineId: $line, reason: \"asked by the buyer\") {
        id status lines { id status refundReason }
    }
}";

#[tokio::test]
async fn a_cart_counts_towards_the_unpaid_copies_of_a_limited_item() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Rare").await;
    let mut input = bundle_input("Limited", &[&badge], &[]);
    input["stockLimit"] = json!(20);
    let item = w.item(&owner, input).await;
    let buyer = w.user("1250").await;
    for n in 1251..=1255 {
        w.user(&n.to_string()).await;
    }
    // One in the cart and four gifts: the fifth gift is one too many.
    let r = w.cart(&buyer, &[&item]).await;
    assert!(r["errors"].is_null(), "{r}");
    let gift = |n: i32| {
        json!({ "itemId": item["id"],
            "recipient": { "platform": "TWITCH", "login": format!("user{n}") } })
    };
    for n in 1251..=1254 {
        let r = w.gql(Some(&buyer), CHECKOUT, gift(n)).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let r = w.gql(Some(&buyer), CHECKOUT, gift(1255)).await;
    assert_eq!(code(&r), "too_many_unpaid", "{r}");
    // The other way round: with five gifts open, a cart can't take one more.
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours' WHERE is_cart")
        .await;
    let r = w.gql(Some(&buyer), CHECKOUT, gift(1255)).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.cart(&buyer, &[&item]).await;
    assert_eq!(code(&r), "too_many_unpaid", "{r}");
    w.db.close().await;
}

/// An `order.paid` payload for a cart's checkout, of the cart's own product.
fn cart_paid(checkout: &str, order: &str, product: &str, paid_as: &str, total: i64) -> Value {
    let mut data = polar_order(checkout, order, paid_as, total);
    data["product_id"] = json!(product);
    data
}

impl World {
    /// Three items on sale (two badges and a paint), each 4,99 EUR.
    async fn three_items(&self, owner: &User) -> (Vec<Value>, Vec<String>) {
        let a = self.badge("Gold").await;
        let b = self.badge("Silver").await;
        let c = self.paint("Dusk").await;
        let items = vec![
            self.item(owner, bundle_input("Gold", &[&a], &[])).await,
            self.item(owner, bundle_input("Silver", &[&b], &[])).await,
            self.item(owner, bundle_input("Dusk", &[], &[&c])).await,
        ];
        (items, vec![a, b, c])
    }

    async fn cart(&self, by: &User, items: &[&Value]) -> Value {
        let ids: Vec<&Value> = items.iter().map(|i| &i["id"]).collect();
        self.gql(Some(by), CART, json!({ "ids": ids })).await
    }

    /// The product the last cart checkout made.
    fn cart_product(&self) -> String {
        self.polar
            .calls
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(p, _)| p == "/v1/checkouts/")
            .map(|(_, b)| b["products"][0].as_str().unwrap().to_owned())
            .unwrap()
    }
}

#[tokio::test]
async fn a_cart_is_one_polar_product_for_its_total_and_paid_once() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1201").await;
    let (items, _) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0], &items[1], &items[2]]).await;
    assert!(r["errors"].is_null(), "{r}");
    let c = &r["data"]["startCartCheckout"];
    assert_eq!(c["provider"], "polar");
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    assert_eq!(c["order"]["cart"], true);
    assert_eq!(c["order"]["amountCents"], 1497);
    assert_eq!(c["order"]["itemName"], "Gold + 2 more");
    let lines = c["order"]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["itemId"], items[0]["id"]);
    assert!(
        lines
            .iter()
            .all(|l| l["status"] == "PENDING" && l["amountCents"] == 499)
    );
    // One private, one-time product at the total, and a checkout of it tagged with the order.
    let made = w.polar_calls("/v1/products/").await;
    assert_eq!(made.len(), 1);
    assert_eq!(made[0]["visibility"], "private");
    assert!(made[0]["recurring_interval"].is_null());
    assert_eq!(made[0]["prices"][0]["price_amount"], 1497);
    assert_eq!(made[0]["prices"][0]["price_currency"], "eur");
    assert_eq!(made[0]["metadata"]["cyex_tv_order_id"], order.as_str());
    let product = w.cart_product();
    let checkouts = w.polar_calls("/v1/checkouts/").await;
    assert_eq!(checkouts[0]["metadata"]["cyex_tv_order_id"], order.as_str());
    // The same cart again hands out the same checkout, without a new product.
    let again = w.cart(&buyer, &[&items[0], &items[1], &items[2]]).await;
    assert_eq!(
        again["data"]["startCartCheckout"]["transactionId"],
        txn.as_str()
    );
    assert_eq!(w.polar_calls("/v1/products/").await.len(), 1);

    // Paid less than the total: nothing is given.
    let short = cart_paid(&txn, &order, &product, "polar_cart_1", 999);
    assert_eq!(
        w.polar_hook("cart_m1", "order.paid", short).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "pending");
    assert_eq!(w.audit_count("shop.order_mismatch").await, 1);
    // Paid (tax on top): every line is given, once.
    let paid = cart_paid(&txn, &order, &product, "polar_cart_1", 1781);
    assert_eq!(
        w.polar_hook("cart_1", "order.paid", paid.clone()).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await.len(), 3);
    // Delivered again, and again under a new event: nothing doubles.
    assert_eq!(
        w.polar_hook("cart_1", "order.paid", paid.clone()).await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_hook("cart_2", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(buyer.id).await.len(), 3);
    assert_eq!(w.audit_count("shop.order_paid").await, 1);
    let r = w
        .gql(Some(&buyer), CART_ORDER, json!({ "id": order }))
        .await;
    let o = &r["data"]["order"];
    assert_eq!(o["status"], "PAID", "{r}");
    assert!(
        o["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["status"] == "GRANTED")
    );
    // The buyer's own list shows it with its lines.
    let mine = w
        .gql(
            Some(&buyer),
            "{ myOrders { items { cart lines { itemName } } } }",
            json!({}),
        )
        .await;
    assert_eq!(
        mine["data"]["myOrders"]["items"][0]["lines"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // The items' stock counts the lines.
    let mut conn = w.db.conn().await;
    let id = ids::from_text(items[1]["id"].as_str().unwrap()).unwrap();
    assert_eq!(shop::sold(&mut conn, id).await.unwrap(), 1);
    // Past checkout, its product is due for archiving.
    assert_eq!(shop::to_archive(&mut conn, 10).await.unwrap().len(), 1);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_cart_line_refund_takes_back_only_that_line() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1211").await;
    let staff = w.staff("1212", &["shop.refund", "shop.orders"]).await;
    let (items, cosmetics) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0], &items[1], &items[2]]).await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    let first = c["order"]["lines"][0]["id"].as_str().unwrap().to_owned();
    let product = w.cart_product();
    let paid = cart_paid(&txn, &order, &product, "polar_cart_2", 1781);
    assert_eq!(
        w.polar_hook("cl_1", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(buyer.id).await.len(), 3);

    // The buyer can't refund; staff refund one line through Polar, for that line's price.
    let r = w
        .gql(
            Some(&buyer),
            REFUND_LINE,
            json!({ "order": order, "line": first }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(
            Some(&staff),
            REFUND_LINE,
            json!({ "order": order, "line": first }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let o = &r["data"]["refundOrderLine"];
    assert_eq!(o["status"], "PAID");
    assert_eq!(o["lines"][0]["status"], "REFUNDED");
    assert_eq!(o["lines"][0]["refundReason"], "asked by the buyer");
    assert_eq!(o["lines"][1]["status"], "GRANTED");
    let refunds = w.polar_calls("/v1/refunds/").await;
    assert_eq!(refunds.len(), 1);
    assert_eq!(refunds[0]["order_id"], "polar_cart_2");
    assert_eq!(refunds[0]["amount"], 499);
    let mut left = vec![cosmetics[1].clone(), cosmetics[2].clone()];
    left.sort();
    assert_eq!(w.owned(buyer.id).await, left);
    // Again: refused, nothing sent.
    let r = w
        .gql(
            Some(&staff),
            REFUND_LINE,
            json!({ "order": order, "line": first }),
        )
        .await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);

    // Polar's partial refund events change nothing more.
    let partial = json!({ "id": "polar_cart_2", "status": "partially_refunded", "checkout_id": txn,
        "total_amount": 1781, "refunded_amount": 594 });
    assert_eq!(
        w.polar_hook("cl_2", "order.refunded", partial).await,
        StatusCode::OK
    );
    let refund = json!({ "id": "refund_x", "status": "succeeded", "order_id": "polar_cart_2", "amount": 594 });
    assert_eq!(
        w.polar_hook("cl_3", "refund.updated", refund).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(buyer.id).await, left);
    assert_eq!(w.status(&order).await, "paid");

    // The whole order: the rest is refunded, everything taken back.
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED");
    assert!(w.owned(buyer.id).await.is_empty());
    let r = w
        .gql(Some(&staff), CART_ORDER, json!({ "id": order }))
        .await;
    assert!(
        r["data"]["order"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["status"] == "REFUNDED")
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_cart_line_refund_whose_answer_was_lost_is_not_sent_again() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1241").await;
    let staff = w.staff("1242", &["shop.refund", "shop.orders"]).await;
    let (items, _) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0], &items[1]]).await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    let line = c["order"]["lines"][0]["id"].as_str().unwrap().to_owned();
    let paid = cart_paid(&txn, &order, &w.cart_product(), "polar_cart_3", 1188);
    assert_eq!(
        w.polar_hook("cr_1", "order.paid", paid).await,
        StatusCode::OK
    );

    // Polar made the refund, but its answer was an error on the way back.
    *w.polar.refund_error.lock().unwrap() = Some("Internal".into());
    *w.polar.refund_status.lock().unwrap() = Some(500);
    let refund = json!({ "order": order, "line": line });
    let r = w.gql(Some(&staff), REFUND_LINE, refund.clone()).await;
    assert!(r["errors"].is_array(), "{r}");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
    *w.polar.refund_error.lock().unwrap() = None;
    *w.polar.refund_status.lock().unwrap() = None;
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE shop_order_lines SET refund_requested_at = now() - interval '1 hour' WHERE status = 'refund_requested'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);

    // The retry sees it at Polar: the item is settled and nothing is sent.
    *w.polar.order_refunded.lock().unwrap() = 499;
    let r = w.gql(Some(&staff), REFUND_LINE, refund).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        r["data"]["refundOrderLine"]["lines"][0]["status"],
        "REFUNDED"
    );
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
    assert_eq!(w.owned(buyer.id).await.len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_lost_dispute_takes_everything_back() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    let buyer = w.user("1251").await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let paid = polar_order(&txn, &order, "order_d1", 499);
    assert_eq!(
        w.polar_hook("d_1", "order.paid", paid).await,
        StatusCode::OK
    );
    let dispute = |order: &str, status: &str| {
        json!({ "id": "dispute_1", "order_id": order, "status": status, "amount": 499,
            "currency": "eur", "reason": "fraudulent" })
    };
    // Open, then won: staff see it, nothing changes.
    for (n, event, status) in [
        ("d_2", "dispute.created", "needs_response"),
        ("d_3", "dispute.updated", "won"),
    ] {
        assert_eq!(
            w.polar_hook(n, event, dispute("order_d1", status)).await,
            StatusCode::OK
        );
    }
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.audit_count("shop.dispute_open").await, 1);
    assert_eq!(w.audit_count("shop.dispute_won").await, 1);
    // Lost: like a full refund, once.
    for n in ["d_4", "d_5"] {
        assert_eq!(
            w.polar_hook(n, "dispute.updated", dispute("order_d1", "lost"))
                .await,
            StatusCode::OK
        );
    }
    assert_eq!(w.status(&order).await, "refunded");
    assert!(w.owned(buyer.id).await.is_empty());
    assert_eq!(w.audit_count("shop.order_refunded").await, 1);

    // A subscription's payment: the time ends and the subscription is revoked.
    let sub = w.user("1252").await;
    let checkout = w.subscribe(&sub).await;
    let end = Utc::now() + Duration::days(30);
    let paid = sub_order(
        Some(&checkout),
        "sub_d",
        "order_d2",
        "subscription_create",
        end,
    );
    assert_eq!(
        w.polar_hook("d_6", "order.paid", paid).await,
        StatusCode::OK
    );
    assert!(w.subscribed(sub.id).await);
    assert_eq!(
        w.polar_hook("d_7", "dispute.updated", dispute("order_d2", "lost"))
            .await,
        StatusCode::OK
    );
    assert!(!w.subscribed(sub.id).await);
    assert_eq!(
        w.polar_calls("DELETE /v1/subscriptions/sub_d").await.len(),
        1
    );

    // Somebody else's order in the same Polar organisation: nothing.
    assert_eq!(
        w.polar_hook("d_8", "dispute.updated", dispute("order_other", "lost"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.audit_count("shop.dispute_lost").await, 3);
    w.db.close().await;
}

#[tokio::test]
async fn a_cart_line_that_gives_nothing_is_left_for_staff() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1221").await;
    let (items, cosmetics) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0], &items[1]]).await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    let product = w.cart_product();
    // Between checkout and payment, the buyer got the second item's badge some other way.
    let mut conn = w.db.conn().await;
    sqlx::query(
        "INSERT INTO badge_entitlements (account_id, badge_id, source, reason) VALUES ($1, $2, 'grant', 'test')",
    )
    .bind(buyer.id)
    .bind(ids::from_text(&cosmetics[1]).unwrap())
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    let paid = cart_paid(&txn, &order, &product, "polar_cart_3", 1188);
    assert_eq!(
        w.polar_hook("cu_1", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    let staff = w.staff("1222", &["shop.orders"]).await;
    let r = w
        .gql(Some(&staff), CART_ORDER, json!({ "id": order }))
        .await;
    let lines = &r["data"]["order"]["lines"];
    assert_eq!(lines[0]["status"], "GRANTED", "{r}");
    assert_eq!(lines[1]["status"], "UNFULFILLED");
    assert_eq!(lines[1]["unfulfilledReason"], "owned_already");
    assert_eq!(w.audit_count("shop.order_line_unfulfilled").await, 1);
    // The buyer doesn't see staff reasons.
    let r = w
        .gql(Some(&buyer), CART_ORDER, json!({ "id": order }))
        .await;
    assert!(r["data"]["order"]["lines"][1]["unfulfilledReason"].is_null());
    w.db.close().await;
}

#[tokio::test]
async fn a_cart_line_that_had_sold_out_is_refunded_by_itself() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1231").await;
    let quick = w.user("1232").await;
    let (items, cosmetics) = w.three_items(&owner).await;
    let badge = w.badge("Rare").await;
    let mut input = bundle_input("Rare", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let rare = w.item(&owner, input).await;
    let r = w.cart(&buyer, &[&rare, &items[0]]).await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    let product = w.cart_product();
    // The cart's hold ran out, and someone else bought the last copy.
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    let (quick_txn, quick_order) = w.checkout(&quick, &rare, None).await;
    let paid = polar_order(&quick_txn, &quick_order, "polar_rare", 499);
    assert_eq!(
        w.polar_hook("rare_1", "order.paid", paid).await,
        StatusCode::OK
    );

    let paid = cart_paid(&txn, &order, &product, "polar_cart_so", 998);
    assert_eq!(
        w.polar_hook("rare_2", "order.paid", paid).await,
        StatusCode::OK
    );
    // The other item is given; the sold out one is refunded for its price, and the buyer told.
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, std::slice::from_ref(&cosmetics[0]));
    let r = w
        .gql(Some(&owner), CART_ORDER, json!({ "id": order }))
        .await;
    let lines = &r["data"]["order"]["lines"];
    assert_eq!(lines[0]["status"], "REFUNDED", "{r}");
    assert_eq!(lines[0]["unfulfilledReason"], "sold_out");
    assert_eq!(lines[1]["status"], "GRANTED");
    let refunds = w.polar_calls("/v1/refunds/").await;
    assert_eq!(refunds.len(), 1);
    assert_eq!(refunds[0]["order_id"], "polar_cart_so");
    assert_eq!(refunds[0]["amount"], 499);
    let told: Vec<_> = w
        .notes(buyer.id)
        .await
        .into_iter()
        .filter(|(kind, _)| kind == "order.sold_out")
        .collect();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].1["name"], "Rare");
    w.db.close().await;
}

/// The first try got through at Polar without its answer reaching us: a line isn't refunded twice.
#[tokio::test]
async fn a_cart_lines_refund_is_not_sent_twice() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let (buyer, quick) = (w.user("1231").await, w.user("1232").await);
    let (items, _) = w.three_items(&owner).await;
    let badge = w.badge("Rare").await;
    let mut input = bundle_input("Rare", &[&badge], &[]);
    input["stockLimit"] = json!(1);
    let rare = w.item(&owner, input).await;
    let r = w.cart(&buyer, &[&rare, &items[0]]).await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    let product = w.cart_product();
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    w.checkout(&quick, &rare, None).await;
    *w.polar.refund_error.lock().unwrap() = Some("Internal".into());
    *w.polar.refund_status.lock().unwrap() = Some(500);
    let paid = cart_paid(&txn, &order, &product, "polar_cart_twice", 998);
    assert_eq!(
        w.polar_hook("twice", "order.paid", paid).await,
        StatusCode::OK
    );
    let line = async || {
        let r = w
            .gql(Some(&owner), CART_ORDER, json!({ "id": order }))
            .await;
        r["data"]["order"]["lines"][0]["status"].clone()
    };
    assert_eq!(line().await, "UNFULFILLED");
    *w.polar.refund_error.lock().unwrap() = None;
    *w.polar.order_refunded.lock().unwrap() = 499;
    w.sql("UPDATE shop_orders SET updated_at = now() - interval '10 minutes'")
        .await;
    cyex_tv_api::shop::refund_due(&w.state).await.unwrap();
    assert_eq!(line().await, "REFUNDED");
    assert_eq!(w.polar_calls("/v1/refunds/").await.len(), 1);
    assert_eq!(w.status(&order).await, "paid");
    w.db.close().await;
}

#[tokio::test]
async fn carts_refuse_what_cant_be_sold_together() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1231").await;
    let other = w.user("1232").await;
    let (items, cosmetics) = w.three_items(&owner).await;
    // Empty, too many, twice the same.
    let r = w.gql(Some(&buyer), CART, json!({ "ids": [] })).await;
    assert_eq!(code(&r), "cart_empty", "{r}");
    let many: Vec<String> = (0..26).map(|_| ids::to_text(ids::new_id())).collect();
    let r = w.gql(Some(&buyer), CART, json!({ "ids": many })).await;
    assert_eq!(code(&r), "cart_too_large", "{r}");
    let r = w.cart(&buyer, &[&items[0], &items[0]]).await;
    assert_eq!(code(&r), "cart_duplicate", "{r}");
    // Another currency.
    let d = w.badge("Dollar").await;
    let mut usd = bundle_input("Dollar", &[&d], &[]);
    usd["currency"] = json!("USD");
    let usd = w.item(&owner, usd).await;
    let r = w.cart(&buyer, &[&items[0], &usd]).await;
    assert_eq!(code(&r), "cart_mixed_currency", "{r}");
    // Not on sale.
    let h = w.badge("Hidden").await;
    let mut hidden = bundle_input("Hidden", &[&h], &[]);
    hidden["visible"] = json!(false);
    let hidden = w.item(&owner, hidden).await;
    let r = w.cart(&buyer, &[&items[0], &hidden]).await;
    assert_eq!(code(&r), "item_unavailable", "{r}");
    assert!(
        r["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Hidden")
    );
    // Sold out: the last copy is held by another buyer's checkout.
    let l = w.badge("Last").await;
    let mut last = bundle_input("Last", &[&l], &[]);
    last["stockLimit"] = json!(1);
    let last = w.item(&owner, last).await;
    w.checkout(&other, &last, None).await;
    let r = w.cart(&buyer, &[&items[0], &last]).await;
    assert_eq!(code(&r), "sold_out", "{r}");
    assert!(r["errors"][0]["message"].as_str().unwrap().contains("Last"));
    // Owned already.
    let mut conn = w.db.conn().await;
    sqlx::query(
        "INSERT INTO badge_entitlements (account_id, badge_id, source, reason) VALUES ($1, $2, 'grant', 'test')",
    )
    .bind(buyer.id)
    .bind(ids::from_text(&cosmetics[0]).unwrap())
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    let r = w.cart(&buyer, &[&items[0], &items[1]]).await;
    assert_eq!(code(&r), "already_owned", "{r}");
    assert!(r["errors"][0]["message"].as_str().unwrap().contains("Gold"));
    // "All cosmetics" owns everything: no cart, and no one-item checkout either.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE accounts SET all_cosmetics_at = now() WHERE id = $1")
        .bind(other.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let r = w.cart(&other, &[&items[1]]).await;
    assert_eq!(code(&r), "already_owned", "{r}");
    let r = w
        .gql(Some(&other), CHECKOUT, json!({ "itemId": items[2]["id"] }))
        .await;
    assert_eq!(code(&r), "already_owned", "{r}");
    // Nothing reached Polar's products, and signed out is refused.
    assert!(w.polar_calls("/v1/products/").await.is_empty());
    let r = w.gql(None, CART, json!({ "ids": [items[1]["id"]] })).await;
    assert_eq!(code(&r), "signed_out", "{r}");
    w.db.close().await;

    // Carts need the provider that sells to be set up; the other one's keys don't count.
    let Some(w) = World::with(false, true, PaymentProvider::Stripe).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1233").await;
    let (items, _) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0]]).await;
    assert_eq!(code(&r), "checkout_unavailable", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn buying_one_item_leaves_the_pending_cart_alone() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1235").await;
    let (items, _) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0], &items[1]]).await;
    let c = &r["data"]["startCartCheckout"];
    let cart = c["order"]["id"].as_str().unwrap_or_else(|| panic!("{r}"));
    let (_, single) = w.checkout(&buyer, &items[0], None).await;
    assert_ne!(single, cart);
    assert_eq!(w.status(cart).await, "pending");
    assert_eq!(w.audit_count("shop.order_replaced").await, 0);
    let again = w.cart(&buyer, &[&items[0], &items[1]]).await;
    assert_eq!(
        again["data"]["startCartCheckout"]["transactionId"],
        c["transactionId"]
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_new_cart_replaces_the_pending_one() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1241").await;
    let (items, _) = w.three_items(&owner).await;
    let first = w.cart(&buyer, &[&items[0], &items[1]]).await;
    let first_order = first["data"]["startCartCheckout"]["order"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let second = w.cart(&buyer, &[&items[0], &items[2]]).await;
    assert!(second["errors"].is_null(), "{second}");
    assert_ne!(
        second["data"]["startCartCheckout"]["order"]["id"]
            .as_str()
            .unwrap(),
        first_order
    );
    assert_eq!(w.status(&first_order).await, "failed");
    assert_eq!(w.polar_calls("/v1/products/").await.len(), 2);
    // A one-item order of a cart's item is still its own pending order.
    let (_, single) = w.checkout(&buyer, &items[0], None).await;
    assert_ne!(single, first_order);
    w.db.close().await;
}

// Gifts in the cart (ADR 0074): each line goes to the buyer or to another account.

const GIFT_CART: &str = "mutation($lines: [CartLineInput!]!) {
    startCartCheckout(lines: $lines) {
        transactionId
        order { id status cart amountCents itemName
                lines { id itemId amountCents status gift recipient { id displayName } } }
    }
}";
const GIFT_ORDER: &str = "query($id: String!) {
    order(id: $id) { id status gift amountCents itemName recipient { id } buyer { id }
                     lines { id itemId status gift amountCents recipient { id } } }
}";
const GIFT_CHECK: &str = "query($lines: [CartLineInput!]!) {
    cartGiftCheck(lines: $lines) { itemId recipientId canReceive owned recipient { displayName } }
}";

/// A cart line: the item, for the buyer (`None`) or as a gift.
fn line(item: &Value, to: Option<&User>) -> Value {
    match to {
        Some(u) => json!({ "itemId": item["id"], "recipientId": u.tid() }),
        None => json!({ "itemId": item["id"] }),
    }
}

impl World {
    async fn gift_cart(&self, by: &User, lines: &[Value]) -> Value {
        self.gql(Some(by), GIFT_CART, json!({ "lines": lines }))
            .await
    }

    async fn own_badge(&self, account: Uuid, badge: &str) {
        let mut conn = self.db.conn().await;
        sqlx::query(
            "INSERT INTO badge_entitlements (account_id, badge_id, source, reason) VALUES ($1, $2, 'grant', 'test')",
        )
        .bind(account)
        .bind(ids::from_text(badge).unwrap())
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_cart_mixes_your_items_and_gifts_for_two_people() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1251").await;
    let ann = w.user("1252").await;
    let bob = w.user("1253").await;
    let (items, cosmetics) = w.three_items(&owner).await;
    // Gold for yourself, Gold for Ann and for Bob, Silver for Ann.
    let r = w
        .gift_cart(
            &buyer,
            &[
                line(&items[0], None),
                line(&items[0], Some(&ann)),
                line(&items[0], Some(&bob)),
                line(&items[1], Some(&ann)),
            ],
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    assert_eq!(c["order"]["amountCents"], 4 * 499);
    let lines = c["order"]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["gift"], false);
    assert_eq!(
        lines[0]["recipient"]["id"],
        w.db.public(buyer.id).await.as_str()
    );
    assert_eq!(lines[1]["gift"], true);
    assert_eq!(
        lines[1]["recipient"]["id"],
        w.db.public(ann.id).await.as_str()
    );
    assert_eq!(lines[1]["recipient"]["displayName"], "user1252");
    assert_eq!(
        lines[2]["recipient"]["id"],
        w.db.public(bob.id).await.as_str()
    );
    // The same cart again is the same checkout; the lines held three copies of Gold.
    let again = w
        .gift_cart(
            &buyer,
            &[
                line(&items[0], None),
                line(&items[0], Some(&ann)),
                line(&items[0], Some(&bob)),
                line(&items[1], Some(&ann)),
            ],
        )
        .await;
    assert_eq!(
        again["data"]["startCartCheckout"]["transactionId"],
        txn.as_str()
    );
    let mut conn = w.db.conn().await;
    let gold = ids::from_text(items[0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(shop::taken(&mut conn, &[gold]).await.unwrap()[&gold], 3);
    drop(conn);

    // Paid: each line goes to its recipient, once.
    let product = w.cart_product();
    let paid = cart_paid(&txn, &order, &product, "polar_gift_cart_1", 4 * 499);
    assert_eq!(
        w.polar_hook("gc_1", "order.paid", paid.clone()).await,
        StatusCode::OK
    );
    assert_eq!(
        w.polar_hook("gc_2", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, vec![cosmetics[0].clone()]);
    let mut ann_has = vec![cosmetics[0].clone(), cosmetics[1].clone()];
    ann_has.sort();
    assert_eq!(w.owned(ann.id).await, ann_has);
    assert_eq!(w.owned(bob.id).await, vec![cosmetics[0].clone()]);
    let mut conn = w.db.conn().await;
    assert_eq!(shop::sold(&mut conn, gold).await.unwrap(), 3);
    drop(conn);
    // Told like a one-item gift: "A gift: <item>" for them, "Bought <item>" for the buyer.
    let notes = w.notes(ann.id).await;
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().all(|(k, p)| k == "cosmetic.granted"
        && p["reason"].as_str().unwrap().starts_with("A gift: ")
        && p["order_id"] == order.as_str()));
    let notes = w.notes(bob.id).await;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].1["reason"], "A gift: Gold");
    let notes = w.notes(buyer.id).await;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].1["reason"], "Bought Gold");

    // Ann sees a gift to her, with her lines only and no money.
    let r = w.gql(Some(&ann), GIFT_ORDER, json!({ "id": order })).await;
    let o = &r["data"]["order"];
    assert_eq!(o["gift"], true, "{r}");
    assert_eq!(o["amountCents"], 0);
    assert_eq!(o["itemName"], "Gold + 1 more");
    assert_eq!(o["recipient"]["id"], w.db.public(ann.id).await.as_str());
    assert_eq!(o["buyer"]["id"], w.db.public(buyer.id).await.as_str());
    let seen = o["lines"].as_array().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(
        seen.iter()
            .all(|l| l["amountCents"] == 0 && l["status"] == "GRANTED")
    );
    let mine = w
        .gql(
            Some(&bob),
            "{ myOrders { items { id gift lines { itemName } } } }",
            json!({}),
        )
        .await;
    let list = mine["data"]["myOrders"]["items"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{mine}");
    assert_eq!(list[0]["gift"], true);
    assert_eq!(list[0]["lines"].as_array().unwrap().len(), 1);
    // The buyer and staff see every line with its recipient.
    let r = w
        .gql(Some(&buyer), GIFT_ORDER, json!({ "id": order }))
        .await;
    assert_eq!(r["data"]["order"]["lines"].as_array().unwrap().len(), 4);
    assert_eq!(r["data"]["order"]["gift"], false);
    let staff = w.staff("1254", &["shop.orders"]).await;
    let r = w
        .gql(
            Some(&staff),
            "query($a: String) { orders(accountId: $a) { total items { id lines { recipient { id } } } } }",
            json!({ "a": bob.tid() }),
        )
        .await;
    assert_eq!(r["data"]["orders"]["total"], 1, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_gift_line_refund_takes_back_from_its_recipient_only() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1261").await;
    let ann = w.user("1262").await;
    let staff = w.staff("1263", &["shop.refund", "shop.orders"]).await;
    let (items, cosmetics) = w.three_items(&owner).await;
    let r = w
        .gift_cart(
            &buyer,
            &[line(&items[0], None), line(&items[0], Some(&ann))],
        )
        .await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap().to_owned();
    let txn = c["transactionId"].as_str().unwrap().to_owned();
    let gift_line = c["order"]["lines"][1]["id"].as_str().unwrap().to_owned();
    let product = w.cart_product();
    let paid = cart_paid(&txn, &order, &product, "polar_gift_cart_2", 998);
    assert_eq!(
        w.polar_hook("gr_1", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(ann.id).await, vec![cosmetics[0].clone()]);
    assert_eq!(w.owned(buyer.id).await, vec![cosmetics[0].clone()]);

    let r = w
        .gql(
            Some(&staff),
            REFUND_LINE,
            json!({ "order": order, "line": gift_line }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        r["data"]["refundOrderLine"]["lines"][1]["status"],
        "REFUNDED"
    );
    assert_eq!(
        r["data"]["refundOrderLine"]["lines"][0]["status"],
        "GRANTED"
    );
    assert_eq!(w.polar_calls("/v1/refunds/").await[0]["amount"], 499);
    // Ann loses it and is told; the buyer keeps the same cosmetic from their own line.
    assert!(w.owned(ann.id).await.is_empty());
    assert_eq!(w.owned(buyer.id).await, vec![cosmetics[0].clone()]);
    assert!(
        w.notes(ann.id)
            .await
            .iter()
            .any(|(k, p)| k == "cosmetic.revoked" && p["order_id"] == order.as_str())
    );
    assert!(
        !w.notes(buyer.id)
            .await
            .iter()
            .any(|(k, _)| k == "cosmetic.revoked")
    );
    // The rest of the order: the buyer's line too.
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert!(w.owned(buyer.id).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn cart_gifts_are_refused_when_they_cant_be_given() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1271").await;
    let ann = w.user("1272").await;
    let banned = w.user("1273").await;
    let (items, cosmetics) = w.three_items(&owner).await;
    // Not to yourself, not twice to the same person.
    let r = w.gift_cart(&buyer, &[line(&items[0], Some(&buyer))]).await;
    assert_eq!(code(&r), "self_gift", "{r}");
    let r = w
        .gift_cart(
            &buyer,
            &[line(&items[0], Some(&ann)), line(&items[0], Some(&ann))],
        )
        .await;
    assert_eq!(code(&r), "cart_duplicate", "{r}");
    // Ann owns Gold: its gift to her is refused, naming the item and her.
    w.own_badge(ann.id, &cosmetics[0]).await;
    let r = w
        .gift_cart(
            &buyer,
            &[line(&items[0], None), line(&items[0], Some(&ann))],
        )
        .await;
    assert_eq!(code(&r), "already_owned", "{r}");
    let said = r["errors"][0]["message"].as_str().unwrap();
    assert!(said.contains("Gold") && said.contains("user1272"), "{said}");
    // A blocked account can't get a gift, as for a one-item gift.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE accounts SET blocked_at = now() WHERE id = $1")
        .bind(banned.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let r = w
        .gift_cart(
            &buyer,
            &[line(&items[1], None), line(&items[1], Some(&banned))],
        )
        .await;
    assert_eq!(code(&r), "recipient_not_found", "{r}");
    assert!(w.polar_calls("/v1/products/").await.is_empty());
    // The cart sheet's check flags both before checkout; lines for yourself are left out.
    let r = w
        .gql(
            Some(&buyer),
            GIFT_CHECK,
            json!({ "lines": [
                line(&items[0], None),
                line(&items[0], Some(&ann)),
                line(&items[1], Some(&ann)),
                line(&items[1], Some(&banned)),
            ] }),
        )
        .await;
    let checks = r["data"]["cartGiftCheck"].as_array().unwrap();
    assert_eq!(checks.len(), 3, "{r}");
    assert_eq!(checks[0]["owned"], true);
    assert_eq!(checks[0]["canReceive"], true);
    assert_eq!(checks[0]["recipient"]["displayName"], "user1272");
    assert_eq!(checks[1]["owned"], false);
    assert_eq!(checks[2]["canReceive"], false);
    assert!(checks[2]["recipient"].is_null());
    w.db.close().await;
}

#[tokio::test]
async fn a_cart_gift_goes_only_to_who_still_has_the_login_shown() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1275").await;
    let ann = w.user("1276").await;
    let bob = w.user("1277").await;
    let (items, _) = w.three_items(&owner).await;
    let shown = |to: &User, login: &str| {
        let mut l = line(&items[0], Some(to));
        l["recipientPlatform"] = json!("TWITCH");
        l["recipientLogin"] = json!(login);
        l
    };
    let set = async |sql: &str, account: Uuid| {
        let mut conn = w.db.conn().await;
        sqlx::query(sql)
            .bind(account)
            .execute(&mut *conn)
            .await
            .unwrap();
    };
    let both = [
        line(&items[0], None),
        shown(&ann, "user1276"),
        shown(&bob, "User1277"),
    ];
    let r = w.gift_cart(&buyer, &both).await;
    assert!(r["errors"].is_null(), "{r}");

    // Learned a while ago, and Twitch can't be asked: nothing is sold on a guess.
    let a_while_ago =
        "UPDATE identities SET refreshed_at = now() - interval '2 days' WHERE account_id = $1";
    set(a_while_ago, ann.id).await;
    let r = w.gift_cart(&buyer, &both).await;
    assert_eq!(code(&r), "unavailable", "{r}");
    // Somebody else has that login now: the refusal says which.
    let carl = w.user("1278").await;
    set(
        "UPDATE identities SET login = 'user1276' WHERE account_id = $1",
        carl.id,
    )
    .await;
    let r = w.gift_cart(&buyer, &both).await;
    assert_eq!(code(&r), "recipient_not_found", "{r}");
    let said = r["errors"][0]["message"].as_str().unwrap();
    assert!(said.contains("user1276"), "{said}");
    // By the ID alone it works as before.
    let r = w.gift_cart(&buyer, &[line(&items[1], Some(&ann))]).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

// Items without a Polar product (ADR 0076): each checkout makes a private one-time product for
// its order, as carts do; the order is fulfilled when a payment of that product arrives. And the
// pause: no new checkouts, while payments of checkouts made before still go through.

const SET_PAUSED: &str =
    "mutation($p: Boolean!) { setShopPaused(paused: $p) { paused pausedAt updatedBy { id } } }";
const SHOP_STATUS: &str = "{ shopStatus { paused banner { text version } } }";

/// An item on sale through Polar with no product of its own.
fn productless(name: &str, badges: &[&str]) -> Value {
    let mut input = bundle_input(name, badges, &[]);
    input["polarProductId"] = Value::Null;
    input
}

impl World {
    /// Whether the order holds a product made for it alone.
    async fn one_off(&self, order: &str) -> (Option<String>, bool) {
        let mut conn = self.db.conn().await;
        sqlx::query_as(
            "SELECT polar_product_id, polar_product_one_off FROM shop_orders WHERE id = $1",
        )
        .bind(ids::from_text(order).unwrap())
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn a_single_buy_without_a_polar_product_makes_one_and_is_fulfilled_when_paid() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1501").await;
    let badge = w.badge("Early").await;
    let item = w.item(&owner, productless("Starter", &[&badge])).await;
    assert!(item["polarProductId"].is_null(), "{item}");
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    // One private one-time product at the item's price, tagged with the order, and the
    // checkout is of that product.
    let made = w.polar_calls("/v1/products/").await;
    assert_eq!(made.len(), 1);
    assert_eq!(made[0]["visibility"], "private");
    assert_eq!(made[0]["prices"][0]["price_amount"], 499);
    assert_eq!(made[0]["metadata"]["cyex_tv_order_id"], order.as_str());
    let product = w.cart_product();
    let (stored, one_off) = w.one_off(&order).await;
    assert_eq!(stored.as_deref(), Some(product.as_str()));
    assert!(one_off);
    // Asking again hands out the same checkout, without a second product.
    let again = w.checkout(&buyer, &item, None).await;
    assert_eq!(again, (txn.clone(), order.clone()));
    assert_eq!(w.polar_calls("/v1/products/").await.len(), 1);
    // A payment of another product doesn't fulfil it.
    let other = polar_order(&txn, &order, "polar_single_0", 499);
    assert_eq!(
        w.polar_hook("single_m", "order.paid", other).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "pending");
    // Paid with its own product: fulfilled once.
    let paid = cart_paid(&txn, &order, &product, "polar_single_1", 499);
    assert_eq!(
        w.polar_hook("single_1", "order.paid", paid.clone()).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await, vec![badge.clone()]);
    assert_eq!(
        w.polar_hook("single_2", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.owned(buyer.id).await.len(), 1);
    // Past checkout its product is archived, as a cart's is; an item's own product never is.
    let mut conn = w.db.conn().await;
    let due = shop::to_archive(&mut conn, 10).await.unwrap();
    assert_eq!(due.len(), 1);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_gift_without_a_polar_product_makes_one_and_reaches_the_recipient() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1511").await;
    let friend = w.user("1512").await;
    let badge = w.badge("Early").await;
    let item = w.item(&owner, productless("Starter", &[&badge])).await;
    let (txn, order) = w.checkout(&buyer, &item, Some("user1512")).await;
    let made = w.polar_calls("/v1/products/").await;
    assert_eq!(made.len(), 1);
    let product = w.cart_product();
    assert_eq!(w.one_off(&order).await, (Some(product.clone()), true));
    let paid = cart_paid(&txn, &order, &product, "polar_gift_1", 499);
    assert_eq!(
        w.polar_hook("gift_1", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(friend.id).await, vec![badge]);
    assert!(w.owned(buyer.id).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn a_paused_shop_refuses_new_checkouts_but_takes_payments_of_earlier_ones() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1521").await;
    let (items, _) = w.three_items(&owner).await;
    // A checkout started before the pause.
    let (txn, order) = w.checkout(&buyer, &items[0], None).await;
    // Only shop managers pause.
    let r = w.gql(Some(&buyer), SET_PAUSED, json!({ "p": true })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&owner), SET_PAUSED, json!({ "p": true })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["setShopPaused"]["paused"], true);
    assert!(r["data"]["setShopPaused"]["pausedAt"].is_string());
    assert_eq!(w.audit_count("shop.paused").await, 1);
    // Pausing again changes nothing.
    w.gql(Some(&owner), SET_PAUSED, json!({ "p": true })).await;
    assert_eq!(w.audit_count("shop.paused").await, 1);
    // Everyone sees it.
    let r = w.gql(None, SHOP_STATUS, json!({})).await;
    assert_eq!(r["data"]["shopStatus"]["paused"], true, "{r}");
    // One item, a gift, the same checkout again, and a cart: all refused.
    let products = w.polar_calls("/v1/products/").await.len();
    let checkouts = w.polar_calls("/v1/checkouts/").await.len();
    for vars in [
        json!({ "itemId": items[1]["id"] }),
        json!({ "itemId": items[1]["id"], "recipient": { "platform": "TWITCH", "login": "user900" } }),
        json!({ "itemId": items[0]["id"] }),
    ] {
        let r = w.gql(Some(&buyer), CHECKOUT, vars).await;
        assert_eq!(code(&r), "shop_paused", "{r}");
    }
    let r = w.cart(&buyer, &[&items[1], &items[2]]).await;
    assert_eq!(code(&r), "shop_paused", "{r}");
    assert_eq!(w.polar_calls("/v1/products/").await.len(), products);
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), checkouts);
    // The checkout made before still gets its cosmetics when paid.
    let paid = polar_order(&txn, &order, "polar_paused_1", 499);
    assert_eq!(
        w.polar_hook("paused_1", "order.paid", paid).await,
        StatusCode::OK
    );
    assert_eq!(w.status(&order).await, "paid");
    assert_eq!(w.owned(buyer.id).await.len(), 1);
    // Resumed: checkouts work again.
    let r = w.gql(Some(&owner), SET_PAUSED, json!({ "p": false })).await;
    assert_eq!(r["data"]["setShopPaused"]["paused"], false, "{r}");
    assert_eq!(w.audit_count("shop.resumed").await, 1);
    let r = w.cart(&buyer, &[&items[1], &items[2]]).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn the_shop_banner_is_checked_versioned_and_shown_in_its_times() {
    let Some(w) = World::with(false, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1531").await;
    const SET: &str = "mutation($input: ShopBannerInput) {
        setShopBanner(input: $input) { bannerLive banner { text linkUrl tone version enabled } }
    }";
    let r = w
        .gql(Some(&buyer), SET, json!({ "input": { "text": "Hi" } }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    for (input, err) in [
        (json!({ "text": " " }), "bad_text"),
        (json!({ "text": "a\nb" }), "bad_text"),
        (
            json!({ "text": "Hi", "linkUrl": "javascript:alert(1)" }),
            "bad_link",
        ),
        (
            json!({ "text": "Hi", "endsAt": "2020-01-01T00:00:00Z" }),
            "bad_time",
        ),
    ] {
        let r = w.gql(Some(&owner), SET, json!({ "input": input })).await;
        assert_eq!(code(&r), err, "{r}");
    }
    let r = w
        .gql(
            Some(&owner),
            SET,
            json!({ "input": { "text": "Winter sale", "linkUrl": "/shop", "tone": "WARNING" } }),
        )
        .await;
    let b = &r["data"]["setShopBanner"];
    assert_eq!(b["bannerLive"], true, "{r}");
    assert_eq!(b["banner"]["version"], 1);
    let r = w.gql(None, SHOP_STATUS, json!({})).await;
    assert_eq!(
        r["data"]["shopStatus"]["banner"]["text"], "Winter sale",
        "{r}"
    );
    // The same text again keeps its version; a new text shows it again to those who closed it.
    let r = w
        .gql(
            Some(&owner),
            SET,
            json!({ "input": { "text": "Winter sale", "linkUrl": "/shop", "tone": "WARNING", "enabled": false } }),
        )
        .await;
    assert_eq!(r["data"]["setShopBanner"]["banner"]["version"], 1, "{r}");
    assert_eq!(r["data"]["setShopBanner"]["bannerLive"], false);
    let r = w.gql(None, SHOP_STATUS, json!({})).await;
    assert!(r["data"]["shopStatus"]["banner"].is_null(), "{r}");
    let r = w
        .gql(
            Some(&owner),
            SET,
            json!({ "input": { "text": "Winter sale, last day" } }),
        )
        .await;
    assert_eq!(r["data"]["setShopBanner"]["banner"]["version"], 2, "{r}");
    // Not yet started: saved, not shown.
    let r = w
        .gql(
            Some(&owner),
            SET,
            json!({ "input": { "text": "Winter sale, last day", "startsAt": "2099-01-01T00:00:00Z" } }),
        )
        .await;
    assert_eq!(r["data"]["setShopBanner"]["bannerLive"], false, "{r}");
    // Removed.
    let r = w.gql(Some(&owner), SET, json!({ "input": null })).await;
    assert!(r["data"]["setShopBanner"]["banner"].is_null(), "{r}");
    assert_eq!(w.audit_count("shop.banner_changed").await, 5);
    w.db.close().await;
}

#[tokio::test]
async fn no_connection_is_held_while_polar_answers() {
    let Some(w) = World::on_pool(false, true, PaymentProvider::Polar, true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let staff = w.staff("1401", &["shop.refund", "shop.orders"]).await;
    let buyer = w.user("1402").await;
    let ok = |r: Value| assert!(r["errors"].is_null(), "{r}");

    // One item with a one-off product, paid and refunded.
    let badge = w.badge("Alone").await;
    let item = w.item(&owner, productless("Alone", &[&badge])).await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    let paid = cart_paid(&txn, &order, &w.cart_product(), "polar_h1", 499);
    assert_eq!(w.polar_hook("h1", "order.paid", paid).await, StatusCode::OK);
    ok(w.gql(Some(&staff), REFUND, json!({ "id": order })).await);

    // A cart, and one line of it refunded.
    let (items, _) = w.three_items(&owner).await;
    let r = w.cart(&buyer, &[&items[0], &items[1]]).await;
    let c = &r["data"]["startCartCheckout"];
    let order = c["order"]["id"].as_str().unwrap_or_else(|| panic!("{r}"));
    let line = c["order"]["lines"][0]["id"].as_str().unwrap();
    let paid = cart_paid(
        c["transactionId"].as_str().unwrap(),
        order,
        &w.cart_product(),
        "polar_h2",
        998,
    );
    assert_eq!(w.polar_hook("h2", "order.paid", paid).await, StatusCode::OK);
    ok(w.gql(
        Some(&staff),
        REFUND_LINE,
        json!({ "order": order, "line": line }),
    )
    .await);

    // A payment that finds its item sold out: refunded with no connection held either.
    let quick = w.user("1403").await;
    let [late_txn, late_order, _, _] = w.two_after_one_copy(&owner, &buyer, &quick).await;
    let late = polar_order(&late_txn, &late_order, "polar_h4", 499);
    assert_eq!(w.polar_hook("h4", "order.paid", late).await, StatusCode::OK);
    assert_eq!(w.status(&late_order).await, "refunded");

    // The subscription: started, switched, switched back, cancelled and resumed.
    let checkout = w.subscribe(&buyer).await;
    let paid = sub_order(
        Some(&checkout),
        "sub_h",
        "order_h",
        "subscription_create",
        Utc::now() + Duration::days(30),
    );
    assert_eq!(w.polar_hook("h3", "order.paid", paid).await, StatusCode::OK);
    for (document, plan) in [
        (CHANGE_PLAN, json!({ "plan": "YEARLY" })),
        (CHANGE_PLAN, json!({ "plan": "MONTHLY" })),
        (CHANGE_PLAN, json!({ "plan": "YEARLY" })),
        (KEEP_PLAN, json!({})),
        (CANCEL_SUBSCRIPTION, json!({})),
        (RESUME_SUBSCRIPTION, json!({})),
        (SUBSCRIPTION_PORTAL, json!({})),
    ] {
        ok(w.gql(Some(&buyer), document, plan).await);
    }
    assert_eq!(
        w.polar_calls("PATCH /v1/subscriptions/sub_h").await.len(),
        6
    );

    // A code that opens a checkout first.
    let fan = w.user("1404").await;
    let batch = json!({ "name": "Week", "prefix": "", "count": 1, "subscriptionDays": 7 });
    let r = w
        .gql(Some(&owner), TRIAL_BATCH, json!({ "input": batch }))
        .await;
    let key = r["data"]["createCodeBatch"]["codes"][0].clone();
    let asked = w.polar_calls("/v1/checkouts/").await.len();
    ok(w.gql(Some(&fan), TRIAL_REDEEM, json!({ "code": key }))
        .await);
    assert_eq!(w.polar_calls("/v1/checkouts/").await.len(), asked + 1);

    let held = w.polar.held.calls.lock().unwrap().clone();
    assert!(held.is_empty(), "asked with the connection held: {held:?}");

    // A wrong code is counted with one connection too.
    let r = w.gql(Some(&buyer), REDEEM, json!({ "code": "nope" })).await;
    assert_eq!(code(&r), "bad_code", "{r}");
    let mut conn = w.db.conn().await;
    let counted: i64 = sqlx::query_scalar("SELECT count(*) FROM redeem_failures")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(counted, 2, "the account and the address");
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn no_connection_is_held_while_stripe_answers() {
    let Some(w) = World::on_pool(true, false, PaymentProvider::Stripe, true).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let staff = w.staff("1411", &["shop.refund", "shop.orders"]).await;
    let buyer = w.user("1412").await;
    let badge = w.badge("Early").await;
    let item = w
        .item(&owner, bundle_input("Starter", &[&badge], &[]))
        .await;
    // The first checkout's hold runs out, so the second closes it at Stripe.
    let (first, _) = w.checkout(&buyer, &item, None).await;
    w.sql("UPDATE shop_orders SET created_at = now() - interval '2 hours'")
        .await;
    let (txn, order) = w.checkout(&buyer, &item, None).await;
    assert_eq!(w.stripe.closed(), [first]);
    assert_eq!(w.pay("evt_h1", &txn).await, StatusCode::OK);
    let r = w.gql(Some(&staff), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    // A checkout Stripe refuses to make fails its order.
    *w.stripe.fail.lock().unwrap() = Some("api_down".into());
    let r = w
        .gql(Some(&buyer), CHECKOUT, json!({ "itemId": item["id"] }))
        .await;
    assert_eq!(code(&r), "payment_provider_error", "{r}");
    assert_eq!(w.audit_count("shop.checkout_failed").await, 1);
    *w.stripe.fail.lock().unwrap() = None;
    let held = w.stripe.held.calls.lock().unwrap().clone();
    assert!(held.is_empty(), "asked with the connection held: {held:?}");
    w.db.close().await;
}

// Subscription days in shop items (ADR 0117). Stacking, the next charge and refunds of one of two
// sources are in stripe_flow.rs.

/// What a day costs is decided by whoever may give days away: the shop's own permission isn't
/// enough to set them, nor to change the price of an item that has some.
#[tokio::test]
async fn days_in_an_item_need_the_permission_to_give_them() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let shop = w.staff("1601", &["shop.manage", "codes.manage"]).await;
    let giver = w
        .staff(
            "1602",
            &["shop.items_edit", "codes.manage", "subscriptions.grant"],
        )
        .await;
    let badge = w.badge("Days").await;
    let input = |name: &str, cents: i64, days: Value| {
        let mut input = bundle_input(name, &[&badge], &[]);
        input["priceCents"] = json!(cents);
        input["subscriptionDays"] = days;
        input
    };
    let create = |days: Value| json!({ "input": input("Bundle", 499, days) });
    let r = w.gql(Some(&shop), CREATE_ITEM, create(json!(30))).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    for days in [0, 3651] {
        let r = w.gql(Some(&giver), CREATE_ITEM, create(json!(days))).await;
        assert_eq!(code(&r), "bad_days", "{r}");
    }
    let r = w.gql(Some(&giver), CREATE_ITEM, create(json!(30))).await;
    let id = r["data"]["createShopItem"]["id"].clone();
    assert!(id.is_string(), "{r}");

    let update = |name: &str, cents, days| json!({ "id": id, "input": input(name, cents, days) });
    for (cents, days) in [(1, json!(30)), (499, json!(31))] {
        let r = w
            .gql(Some(&shop), UPDATE_ITEM, update("Bundle", cents, days))
            .await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    let r = w
        .gql(Some(&shop), UPDATE_ITEM, update("Renamed", 499, json!(30)))
        .await;
    assert!(r["errors"].is_null(), "{r}");

    // A batch that gives the item gives its days too: the same permission.
    let batch = json!({ "input": { "name": "Bundles", "prefix": "", "count": 1, "usesPerCode": 5,
        "itemId": id } });
    let r = w.gql(Some(&shop), CREATE_BATCH, batch.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&giver), CREATE_BATCH, batch).await;
    let key = r["data"]["createCodeBatch"]["codes"][0].clone();
    assert!(key.is_string(), "{r}");
    // Taking the days out of the item needs no more than the shop's permission, and changes
    // nothing for codes made before.
    let r = w
        .gql(
            Some(&shop),
            UPDATE_ITEM,
            update("Renamed", 499, Value::Null),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    let fan = w.user("1603").await;
    let redeem = json!({ "code": key });
    let r = w.gql(Some(&fan), TRIAL_REDEEM, redeem.clone()).await;
    let got = &r["data"]["redeemCode"];
    assert!(got["checkout"].is_null(), "{r}");
    assert_eq!(got["subscriptionDays"], 30, "{r}");
    assert!(got["subscriptionEndsAt"].is_string(), "{r}");
    assert_eq!(w.periods(fan.id).await.len(), 1);
    let r = w.gql(Some(&fan), TRIAL_REDEEM, redeem.clone()).await;
    assert_eq!(code(&r), "already_redeemed", "{r}");
    assert_eq!(w.periods(fan.id).await.len(), 1);
    // Owning the badge already is no reason to keep the days from someone.
    let other = w.user("1604").await;
    w.sql(&format!(
        "INSERT INTO badge_entitlements (account_id, badge_id, source, reason)
         VALUES ('{}', '{}', 'grant', 'Gift')",
        other.id,
        ids::from_text(&badge).unwrap()
    ))
    .await;
    let r = w.gql(Some(&other), TRIAL_REDEEM, redeem).await;
    assert_eq!(r["data"]["redeemCode"]["subscriptionDays"], 30, "{r}");
    assert_eq!(w.periods(other.id).await.len(), 1);
    w.db.close().await;
}

/// An order with days that Polar took: paid twice it gives them once, and its refund ends them.
#[tokio::test]
async fn polar_orders_give_their_days_once_and_a_refund_takes_them_back() {
    let Some(w) = World::with(true, true, PaymentProvider::Polar).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let buyer = w.user("1605").await;
    let badge = w.badge("Early").await;
    let mut input = bundle_input("Bundle", &[&badge], &[]);
    input["subscriptionDays"] = json!(30);
    let item = w.item(&owner, input).await;
    let order = w
        .direct_order(&buyer, &item, "polar", "checkout_days")
        .await;
    let paid = polar_order("checkout_days", &order, "polar_order_d", 499);
    for event in ["msg_1", "msg_1", "msg_2"] {
        let done = w.polar_hook(event, "order.paid", paid.clone()).await;
        assert_eq!(done, StatusCode::OK);
        assert_eq!(w.periods(buyer.id).await.len(), 1);
    }
    assert!(w.subscribed(buyer.id).await);
    let notes = w.notes(buyer.id).await;
    let told = notes.iter().filter(|(k, _)| k == "subscription.days_added");
    assert_eq!(told.count(), 1, "{notes:?}");

    let r = w.gql(Some(&owner), REFUND, json!({ "id": order })).await;
    assert_eq!(r["data"]["refundOrder"]["status"], "REFUNDED", "{r}");
    assert!(!w.subscribed(buyer.id).await);
    // The payment told again after the refund.
    let done = w.polar_hook("msg_3", "order.paid", paid).await;
    assert_eq!(done, StatusCode::OK);
    assert!(!w.subscribed(buyer.id).await);
    w.db.close().await;
}
