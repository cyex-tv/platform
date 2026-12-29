//! Gifted subscriptions (ADR 0053) end to end through the real router against a real Postgres,
//! with a fake Polar API on a local port: every check of `startGiftCheckout` in order, signed
//! webhooks granting once from our own row (never from metadata), replays, mismatches, refund
//! orderings, undeliverable gifts, the anonymous buyer kept out of everything the recipient
//! sees, and staff refunds. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips
//! otherwise. Made-up products and orders only; no real money and no real Polar.

mod common;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use chrono::{Duration, Utc};
use common::TestDb;
use cyex_tv_api::polar::{Polar, PolarConfig, PolarEnv};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::ids;
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40000,
);
const POLAR_TOKEN: &str = "polar-test-access-token";
const SUB_PRODUCT: &str = "7c1d9a40-2b3e-4f56-8a07-1e9d3c5b6a21";
const GIFT_MONTH: &str = "2a6f0c3e-8b1d-4e7a-9f52-6c0d3b8e1a47";
const GIFT_YEAR: &str = "9d4b7e21-3c6a-4f08-b1e5-7a2c9d0f6b38";

/// Built from parts, so no scanner takes it for a real secret.
fn polar_secret() -> String {
    format!("{}{}", "whsec", "_dGVzdC1rZXk=")
}

#[derive(Default)]
struct FakePolar {
    calls: Mutex<Vec<(String, Value)>>,
    /// Refunds answer this status with an error (default: they work).
    refund_status: Mutex<Option<u16>>,
    next: AtomicUsize,
}

async fn fake_polar() -> (String, Arc<FakePolar>) {
    use axum::extract::{Path, State};
    use axum::routing::{get, post};
    let fake = Arc::new(FakePolar::default());
    let app = Router::new()
        .route(
            "/v1/checkouts/",
            post(
                |State(f): State<Arc<FakePolar>>, axum::Json(b): axum::Json<Value>| async move {
                    f.calls.lock().unwrap().push(("/v1/checkouts/".into(), b));
                    let n = f.next.fetch_add(1, Ordering::SeqCst);
                    (
                        StatusCode::CREATED,
                        axum::Json(json!({
                            "id": format!("checkout_g{n}"),
                            "url": format!("https://buy.polar.sh/polar_c_g{n}"),
                            "status": "open", "currency": "usd", "total_amount": 399,
                            "expires_at": (Utc::now() + Duration::hours(1)).to_rfc3339()
                        })),
                    )
                },
            ),
        )
        .route(
            "/v1/refunds/",
            post(
                |State(f): State<Arc<FakePolar>>, axum::Json(b): axum::Json<Value>| async move {
                    f.calls.lock().unwrap().push(("/v1/refunds/".into(), b));
                    let n = f.next.fetch_add(1, Ordering::SeqCst);
                    if let Some(status) = *f.refund_status.lock().unwrap() {
                        return (
                            StatusCode::from_u16(status).unwrap(),
                            axum::Json(json!({ "error": "Refused", "detail": "no" })),
                        );
                    }
                    (
                        StatusCode::OK,
                        axum::Json(json!({ "id": format!("refund_g{n}"), "status": "succeeded" })),
                    )
                },
            ),
        )
        .route(
            "/v1/orders/{id}",
            get(|Path(id): Path<String>| async move { axum::Json(json!({ "id": id })) }),
        )
        .route(
            "/v1/products/{id}",
            get(
                |State(f): State<Arc<FakePolar>>, Path(id): Path<String>| async move {
                    f.calls
                        .lock()
                        .unwrap()
                        .push((format!("GET /v1/products/{id}"), Value::Null));
                    let amount = match id.as_str() {
                        GIFT_MONTH => 399,
                        GIFT_YEAR => 3990,
                        _ => 399,
                    };
                    axum::Json(json!({ "id": id, "prices": [
                        { "amount_type": "fixed", "price_amount": 1, "price_currency": "usd", "is_archived": true },
                        { "amount_type": "fixed", "price_amount": amount, "price_currency": "usd", "is_archived": false }
                    ] }))
                },
            ),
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
    polar: Arc<FakePolar>,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const GIFT: &str = "mutation($to: String!, $kind: GiftKind!, $anon: Boolean = false) {
    startGiftCheckout(recipientId: $to, kind: $kind, anonymous: $anon) {
        transactionId checkoutUrl provider giftId
    }
}";
const RECEIVED: &str = "query($limit: Int) { myReceivedGifts(limit: $limit) {
    id kind anonymous startsAt endsAt state from { id displayName login platform }
} }";
const SENT: &str =
    "{ mySentGifts { id kind anonymous status paidAt checkoutId recipient { id } } }";
const OFFERS: &str =
    "{ mySubscription { available giftOffers { kind months days priceCents currency } } }";
const STAFF_GIFTS: &str = "query($id: String!) { accountSubscriptionGifts(accountId: $id) {
    id kind anonymous status amountCents currency polarOrderId refundRequestedAt refundedAt
    buyer { id } recipient { id }
} }";
const REFUND: &str = "mutation($id: String!) {
    refundSubscriptionGift(giftId: $id, reason: \"asked by the buyer\") { id status refundRequestedAt }
}";

impl World {
    async fn new(gifts: bool) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let (url, polar) = fake_polar().await;
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_cdn_url("https://cdn.example.test")
            .with_payment_provider(PaymentProvider::Polar)
            .with_polar(
                Polar::new(PolarConfig {
                    env: PolarEnv::Production,
                    access_token: Some(POLAR_TOKEN.into()),
                    webhook_secret: Some(polar_secret()),
                    subscription_product_id: Some(SUB_PRODUCT.into()),
                    subscription_yearly_product_id: None,
                    gift_month_product_id: gifts.then(|| GIFT_MONTH.into()),
                    gift_year_product_id: gifts.then(|| GIFT_YEAR.into()),
                    api_url: url,
                })
                .unwrap(),
            );
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
            polar,
        })
    }

    async fn close(self) {
        self.db.close().await;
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

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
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
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// Starts a gift; returns (checkout ID, gift ID).
    async fn gift(&self, buyer: &User, to: &User, kind: &str, anon: bool) -> (String, String) {
        let r = self
            .gql(
                Some(buyer),
                GIFT,
                json!({ "to": to.tid(), "kind": kind, "anon": anon }),
            )
            .await;
        let c = &r["data"]["startGiftCheckout"];
        (
            c["transactionId"]
                .as_str()
                .unwrap_or_else(|| panic!("{r}"))
                .to_owned(),
            c["giftId"].as_str().unwrap().to_owned(),
        )
    }

    async fn hook_signed(&self, id: &str, body: &str, signature: Option<String>) -> StatusCode {
        let at = Utc::now().timestamp();
        let mut request = Request::post("/v1/shop/polar/webhook")
            .header("content-type", "application/json")
            .header("webhook-id", id)
            .header("webhook-timestamp", at.to_string());
        if let Some(sig) = signature {
            request = request.header("webhook-signature", sig);
        }
        self.app
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap()
            .status()
    }

    /// A correctly signed Polar event.
    async fn hook(&self, id: &str, event_type: &str, data: Value) -> StatusCode {
        let body = json!({ "type": event_type, "timestamp": "2027-01-01T00:00:00Z", "data": data })
            .to_string();
        let at = Utc::now().timestamp();
        let sig = cyex_tv_api::polar::sign(&polar_secret(), id, at, body.as_bytes());
        self.hook_signed(id, &body, Some(sig)).await
    }

    fn calls(&self, path: &str) -> Vec<Value> {
        self.polar
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b.clone())
            .collect()
    }

    /// Live gifted and paid periods of an account, oldest first: start, end.
    async fn periods(&self, account: Uuid) -> Vec<(chrono::DateTime<Utc>, chrono::DateTime<Utc>)> {
        let mut conn = self.db.conn().await;
        sqlx::query_as(
            "SELECT starts_at, ends_at FROM account_subscriptions
              WHERE account_id = $1 AND revoked_at IS NULL ORDER BY starts_at, id",
        )
        .bind(account)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }

    async fn status(&self, gift: &str) -> String {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT status FROM subscription_gifts WHERE id = $1")
            .bind(ids::from_text(gift).unwrap())
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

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

    /// The ID the API shows for an account (its Snowflake).
    async fn public(&self, account: Uuid) -> String {
        let mut conn = self.db.conn().await;
        cyex_tv_db::public_ids::public_text(&mut conn, account)
            .await
            .unwrap()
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

    async fn sql(&self, sql: &str, account: Uuid) {
        let mut conn = self.db.conn().await;
        sqlx::query(sql)
            .bind(account)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
}

/// An `order.paid` of a gift's checkout, as Polar carries it.
fn gift_order(checkout: &str, order: &str, product: &str) -> Value {
    json!({
        "id": order,
        "status": "paid",
        "billing_reason": "purchase",
        "checkout_id": checkout,
        "product_id": product,
        "currency": "usd",
        "total_amount": 399,
        "customer_id": "cus_g",
        "subscription_id": null,
        "metadata": {},
    })
}

fn refunded(order: &Value, status: &str) -> Value {
    let mut r = order.clone();
    r["status"] = json!(status);
    r["refunded_amount"] = r["total_amount"].clone();
    r
}

#[tokio::test]
async fn gifting_needs_its_products_and_checks_in_order() {
    // Not set up: refused before anything else, and no gift is offered.
    let Some(w) = World::new(false).await else {
        return;
    };
    let buyer = w.user("100").await;
    let to = w.user("101").await;
    let r = w
        .gql(
            Some(&buyer),
            GIFT,
            json!({ "to": to.tid(), "kind": "MONTH", "anon": false }),
        )
        .await;
    assert_eq!(code(&r), "gift_unavailable", "{r}");
    let r = w.gql(Some(&buyer), OFFERS, json!({})).await;
    assert_eq!(r["data"]["mySubscription"]["giftOffers"], json!([]), "{r}");
    assert!(w.calls("/v1/checkouts/").is_empty());

    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("110").await;
    let to = w.user("111").await;
    // Signed out.
    let r = w
        .gql(None, GIFT, json!({ "to": to.tid(), "kind": "MONTH" }))
        .await;
    assert_eq!(code(&r), "signed_out", "{r}");
    // Offers with Polar's live prices.
    let r = w.gql(Some(&buyer), OFFERS, json!({})).await;
    assert_eq!(
        r["data"]["mySubscription"]["giftOffers"],
        json!([
            { "kind": "MONTH", "months": 1, "days": 30, "priceCents": 399, "currency": "USD" },
            { "kind": "YEAR", "months": 12, "days": 365, "priceCents": 3990, "currency": "USD" },
        ]),
        "{r}"
    );

    // Unknown, malformed, deleted and blocked recipients all get the very same answer.
    let deleted = w.user("112").await;
    w.sql(
        "UPDATE accounts SET deleted_at = now() WHERE id = $1",
        deleted.id,
    )
    .await;
    let blocked = w.user("113").await;
    w.sql(
        "UPDATE accounts SET blocked_at = now() WHERE id = $1",
        blocked.id,
    )
    .await;
    let mut answers = Vec::new();
    for id in [
        ids::to_text(cyex_tv_db::ids::new_id()),
        "not an id".to_owned(),
        deleted.tid(),
        blocked.tid(),
    ] {
        let r = w
            .gql(Some(&buyer), GIFT, json!({ "to": id, "kind": "MONTH" }))
            .await;
        assert_eq!(code(&r), "recipient_not_found", "{r}");
        answers.push(r["errors"].clone());
    }
    assert!(answers.windows(2).all(|p| p[0] == p[1]), "{answers:?}");
    // Yourself.
    let r = w
        .gql(
            Some(&buyer),
            GIFT,
            json!({ "to": buyer.tid(), "kind": "YEAR" }),
        )
        .await;
    assert_eq!(code(&r), "self_gift", "{r}");
    // Ten years queued already.
    let full = w.user("114").await;
    w.sql(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
         VALUES (gen_random_uuid(), $1, 'subscriber', 'staff', now(), now() + interval '3640 days')",
        full.id,
    )
    .await;
    let r = w
        .gql(
            Some(&buyer),
            GIFT,
            json!({ "to": full.tid(), "kind": "MONTH" }),
        )
        .await;
    assert_eq!(code(&r), "gift_limit_reached", "{r}");
    assert!(w.calls("/v1/checkouts/").is_empty());

    // A gift: Polar gets the gift's product, tagged as a gift, with discounts off.
    let (checkout, gift) = w.gift(&buyer, &to, "MONTH", false).await;
    let calls = w.calls("/v1/checkouts/");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["products"], json!([GIFT_MONTH]));
    assert_eq!(calls[0]["metadata"]["cyex_tv_kind"], "gift");
    assert_eq!(calls[0]["metadata"]["cyex_tv_gift_id"], gift.as_str());
    assert_eq!(calls[0]["external_customer_id"], buyer.tid().as_str());
    assert_eq!(calls[0]["allow_discount_codes"], false);
    assert!(
        calls[0]["success_url"]
            .as_str()
            .unwrap()
            .contains("{CHECKOUT_ID}")
    );
    // Our row holds the recipient, anonymity and product.
    {
        let mut conn = w.db.conn().await;
        let row: (Uuid, bool, String, String) = sqlx::query_as(
            "SELECT recipient_id, anonymous, product_id, checkout_id FROM subscription_gifts WHERE id = $1",
        )
        .bind(ids::from_text(&gift).unwrap())
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(row, (to.id, false, GIFT_MONTH.to_owned(), checkout.clone()));
    }
    // The same gift again hands out the same checkout without asking Polar.
    assert_eq!(w.gift(&buyer, &to, "MONTH", false).await.0, checkout);
    assert_eq!(w.calls("/v1/checkouts/").len(), 1);
    // Anonymous, or a year, is another checkout; a fourth open one is refused.
    w.gift(&buyer, &to, "MONTH", true).await;
    w.gift(&buyer, &to, "YEAR", false).await;
    let other = w.user("115").await;
    let r = w
        .gql(
            Some(&buyer),
            GIFT,
            json!({ "to": other.tid(), "kind": "MONTH" }),
        )
        .await;
    assert_eq!(code(&r), "too_many_open_gifts", "{r}");
    assert_eq!(w.calls("/v1/checkouts/").len(), 3);
    let r = w.gql(Some(&buyer), SENT, json!({})).await;
    assert_eq!(r["data"]["mySentGifts"].as_array().unwrap().len(), 3, "{r}");
    assert_eq!(r["data"]["mySentGifts"][0]["status"], "PENDING");
    // Limits.
    let r = w.gql(Some(&to), RECEIVED, json!({ "limit": 0 })).await;
    assert_eq!(code(&r), "bad_limit", "{r}");
    let r = w.gql(Some(&to), RECEIVED, json!({ "limit": 51 })).await;
    assert_eq!(code(&r), "bad_limit", "{r}");
}

#[tokio::test]
async fn a_paid_gift_grants_once_to_the_stored_recipient_only() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("200").await;
    let to = w.user("201").await;
    let bystander = w.user("202").await;
    // The recipient has paid time; the gift comes after it.
    w.sql(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
         VALUES (gen_random_uuid(), $1, 'subscriber', 'staff', now() - interval '5 days',
                 now() + interval '10 days')",
        to.id,
    )
    .await;
    let paid_end = w.periods(to.id).await[0].1;
    let (checkout, gift) = w.gift(&buyer, &to, "MONTH", false).await;

    // Unsigned: refused, nothing given.
    let mut order = gift_order(&checkout, "order_g1", GIFT_MONTH);
    order["metadata"] = json!({ "cyex_tv_kind": "gift", "cyex_tv_gift_id": gift,
        "recipient_id": bystander.tid(), "anonymous": true });
    let body = json!({ "type": "order.paid", "timestamp": "2027-01-01T00:00:00Z", "data": order })
        .to_string();
    assert_ne!(
        w.hook_signed("g0", &body, Some("v1,AAAA".into())).await,
        StatusCode::OK
    );
    assert_ne!(w.hook_signed("g0", &body, None).await, StatusCode::OK);
    assert_eq!(w.periods(to.id).await.len(), 1);

    // Signed, with metadata naming someone else: the stored recipient gets it.
    assert_eq!(
        w.hook("g1", "order.paid", order.clone()).await,
        StatusCode::OK
    );
    let periods = w.periods(to.id).await;
    assert_eq!(periods.len(), 2, "{periods:?}");
    assert_eq!(periods[1].0, paid_end);
    // A gifted month stays active 31 days (owner, 2026/12/22).
    assert_eq!((periods[1].1 - periods[1].0).num_days(), 31);
    assert!(w.periods(bystander.id).await.is_empty());
    assert_eq!(w.status(&gift).await, "paid");

    // Replays: the same delivery, the same order again, a second order of the same checkout.
    assert_eq!(
        w.hook("g1", "order.paid", order.clone()).await,
        StatusCode::OK
    );
    assert_eq!(
        w.hook("g1b", "order.paid", order.clone()).await,
        StatusCode::OK
    );
    let mut second = order.clone();
    second["id"] = json!("order_g2");
    assert_eq!(w.hook("g2", "order.paid", second).await, StatusCode::OK);
    assert_eq!(w.periods(to.id).await.len(), 2);
    assert_eq!(w.audits("shop.gift_duplicate_order").await.len(), 1);
    assert_eq!(w.audits("shop.gift_paid").await.len(), 1);

    // The recipient is told, by name (not anonymous); both sides see it.
    let notes = w.notes(to.id).await;
    let received: Vec<_> = notes
        .iter()
        .filter(|(k, _)| k == "subscription.gift_received")
        .collect();
    assert_eq!(received.len(), 1, "{notes:?}");
    assert_eq!(received[0].1["from"]["id"], buyer.tid().as_str());
    assert_eq!(received[0].1["days"], 30);
    let r = w.gql(Some(&to), RECEIVED, json!({})).await;
    let g = &r["data"]["myReceivedGifts"][0];
    assert_eq!(g["from"]["id"], w.public(buyer.id).await.as_str(), "{r}");
    assert_eq!(g["state"], "QUEUED");
    let r = w.gql(Some(&buyer), SENT, json!({})).await;
    assert_eq!(r["data"]["mySentGifts"][0]["status"], "PAID", "{r}");
    let r = w.gql(Some(&to), "{ me { subscribed } }", json!({})).await;
    assert_eq!(r["data"]["me"]["subscribed"], true, "{r}");
    // A buyer never shows in someone else's received gifts.
    let r = w.gql(Some(&bystander), RECEIVED, json!({})).await;
    assert_eq!(r["data"]["myReceivedGifts"], json!([]), "{r}");
}

#[tokio::test]
async fn an_anonymous_buyer_appears_nowhere_the_recipient_looks() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("300").await;
    let to = w.user("301").await;
    let staff = w.staff("302", &["billing.view"]).await;
    let (checkout, gift) = w.gift(&buyer, &to, "YEAR", true).await;
    let order = gift_order(&checkout, "order_a1", GIFT_YEAR);
    assert_eq!(w.hook("a1", "order.paid", order).await, StatusCode::OK);
    assert_eq!(w.status(&gift).await, "paid");
    let traces = [buyer.tid(), "user300".to_owned()];
    let leaks = |text: &str| traces.iter().any(|t| text.contains(t.as_str()));

    let notes = w.notes(to.id).await;
    let (_, payload) = notes
        .iter()
        .find(|(k, _)| k == "subscription.gift_received")
        .unwrap();
    assert!(payload["from"].is_null(), "{payload}");
    assert_eq!(payload["days"], 365);
    assert!(!leaks(&payload.to_string()), "{payload}");
    let r = w.gql(Some(&to), RECEIVED, json!({})).await;
    let g = &r["data"]["myReceivedGifts"][0];
    assert!(g["from"].is_null(), "{r}");
    assert_eq!(g["anonymous"], true);
    assert_eq!(g["state"], "RUNNING");
    assert!(!leaks(&r.to_string()), "{r}");
    // The recipient's data export.
    let r = w
        .gql(Some(&to), "mutation { exportMyData }", json!({}))
        .await;
    let text = r["data"]["exportMyData"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    assert!(!leaks(text), "{text}");
    let doc: Value = serde_json::from_str(text).unwrap();
    assert_eq!(doc["subscription_gifts"]["received"][0]["anonymous"], true);
    assert!(doc["subscription_gifts"]["received"][0]["from_id"].is_null());
    // The buyer's own export and staff still know.
    let r = w
        .gql(Some(&buyer), "mutation { exportMyData }", json!({}))
        .await;
    let doc: Value = serde_json::from_str(r["data"]["exportMyData"].as_str().unwrap()).unwrap();
    assert_eq!(
        doc["subscription_gifts"]["sent"][0]["recipient_id"],
        w.public(to.id).await.as_str()
    );
    let r = w
        .gql(Some(&staff), STAFF_GIFTS, json!({ "id": to.tid() }))
        .await;
    assert_eq!(
        r["data"]["accountSubscriptionGifts"][0]["buyer"]["id"],
        w.public(buyer.id).await.as_str(),
        "{r}"
    );
    // Without a staff permission, no.
    let r = w
        .gql(Some(&buyer), STAFF_GIFTS, json!({ "id": to.tid() }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
}

#[tokio::test]
async fn payments_that_dont_match_or_cant_be_delivered_give_nothing() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("400").await;
    let to = w.user("401").await;
    // Another product (the metadata calls it the gift; that changes nothing).
    let (checkout, gift) = w.gift(&buyer, &to, "MONTH", false).await;
    let mut order = gift_order(&checkout, "order_m1", GIFT_YEAR);
    order["metadata"] = json!({ "cyex_tv_kind": "gift", "cyex_tv_gift_id": gift });
    assert_eq!(w.hook("m1", "order.paid", order).await, StatusCode::OK);
    assert_eq!(w.status(&gift).await, "mismatch");
    // Another currency, nothing paid, a renewing order: each a mismatch.
    for (n, change) in [
        ("currency", json!("eur")),
        ("total_amount", json!(0)),
        ("subscription_id", json!("sub_x")),
    ]
    .into_iter()
    .enumerate()
    {
        let (checkout, gift) = w.gift(&buyer, &to, "MONTH", n % 2 == 0).await;
        let mut order = gift_order(&checkout, &format!("order_m{}", n + 2), GIFT_MONTH);
        order[change.0] = change.1;
        if change.0 == "subscription_id" {
            order["billing_reason"] = json!("subscription_create");
        }
        assert_eq!(
            w.hook(&format!("m{}", n + 2), "order.paid", order).await,
            StatusCode::OK
        );
        assert_eq!(w.status(&gift).await, "mismatch", "{}", change.0);
        // Clears any checkout left open, so each round starts afresh.
        w.sql(
            "UPDATE subscription_gifts SET status = 'expired' WHERE buyer_id = $1 AND status = 'pending'",
            buyer.id,
        )
        .await;
    }
    assert!(w.periods(to.id).await.is_empty());
    assert_eq!(w.audits("shop.gift_mismatch").await.len(), 4);

    // The recipient's account went away before the payment: undeliverable, audited.
    let gone = w.user("402").await;
    let (checkout, gift) = w.gift(&buyer, &gone, "MONTH", false).await;
    w.sql(
        "UPDATE accounts SET deleted_at = now() WHERE id = $1",
        gone.id,
    )
    .await;
    let order = gift_order(&checkout, "order_u1", GIFT_MONTH);
    assert_eq!(w.hook("u1", "order.paid", order).await, StatusCode::OK);
    assert_eq!(w.status(&gift).await, "undeliverable");
    assert!(w.periods(gone.id).await.is_empty());
    assert_eq!(w.audits("shop.gift_undeliverable").await.len(), 1);

    // A gift product paid through a checkout we never saved: audited, nothing granted, even
    // with metadata naming a recipient.
    let mut stray = gift_order("checkout_unknown", "order_x1", GIFT_MONTH);
    stray["metadata"] = json!({ "cyex_tv_kind": "gift", "recipient_id": to.tid() });
    assert_eq!(w.hook("x1", "order.paid", stray).await, StatusCode::OK);
    assert_eq!(w.audits("shop.gift_order_unknown").await.len(), 1);
    assert!(w.periods(to.id).await.is_empty());
}

#[tokio::test]
async fn refunds_take_the_days_back_in_any_order() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("500").await;
    let to = w.user("501").await;

    // Refunded before the payment arrived: the payment never grants.
    let (checkout, early) = w.gift(&buyer, &to, "MONTH", false).await;
    let order = gift_order(&checkout, "order_r1", GIFT_MONTH);
    assert_eq!(
        w.hook("r1", "order.refunded", refunded(&order, "refunded"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.status(&early).await, "refunded");
    assert_eq!(w.hook("r1p", "order.paid", order).await, StatusCode::OK);
    assert!(w.periods(to.id).await.is_empty());
    assert_eq!(w.audits("shop.gift_paid_after_refund").await.len(), 1);

    // Two paid gifts; the first refunded: its time goes and the second moves up.
    let (c1, g1) = w.gift(&buyer, &to, "MONTH", false).await;
    let o1 = gift_order(&c1, "order_r2", GIFT_MONTH);
    assert_eq!(w.hook("r2", "order.paid", o1.clone()).await, StatusCode::OK);
    let (c2, g2) = w.gift(&buyer, &to, "MONTH", true).await;
    let o2 = gift_order(&c2, "order_r3", GIFT_MONTH);
    assert_eq!(w.hook("r3", "order.paid", o2).await, StatusCode::OK);
    assert_eq!(w.periods(to.id).await.len(), 2);
    // A partial refund changes nothing but the trail.
    assert_eq!(
        w.hook("r2p", "order.refunded", refunded(&o1, "partially_refunded"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.periods(to.id).await.len(), 2);
    assert_eq!(w.audits("shop.gift_partial_refund").await.len(), 1);
    assert_eq!(
        w.hook("r2r", "order.refunded", refunded(&o1, "refunded"))
            .await,
        StatusCode::OK
    );
    let periods = w.periods(to.id).await;
    assert_eq!(periods.len(), 1, "{periods:?}");
    assert!(
        (periods[0].0 - Utc::now()).num_seconds().abs() < 5,
        "{periods:?}"
    );
    assert_eq!((periods[0].1 - periods[0].0).num_days(), 31);
    assert_eq!(w.status(&g1).await, "refunded");
    assert_eq!(w.status(&g2).await, "paid");
    // Told, never who bought it.
    let notes = w.notes(to.id).await;
    let revoked: Vec<_> = notes
        .iter()
        .filter(|(k, _)| k == "subscription.gift_revoked")
        .collect();
    assert_eq!(revoked.len(), 1);
    assert!(!revoked[0].1.to_string().contains(&buyer.tid()));
    // The same refund again: nothing more.
    assert_eq!(
        w.hook("r2r2", "order.refunded", refunded(&o1, "refunded"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.periods(to.id).await.len(), 1);
    assert_eq!(w.audits("shop.gift_refunded").await.len(), 1);
    let r = w.gql(Some(&to), RECEIVED, json!({})).await;
    let states: Vec<&str> = r["data"]["myReceivedGifts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["RUNNING", "REFUNDED"], "{r}");

    // An expired checkout paid late is still delivered.
    let (c3, g3) = w.gift(&buyer, &to, "MONTH", false).await;
    assert_eq!(
        w.hook(
            "e3",
            "checkout.expired",
            json!({ "id": c3, "status": "expired" })
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(w.status(&g3).await, "expired");
    let o3 = gift_order(&c3, "order_r4", GIFT_MONTH);
    assert_eq!(w.hook("r4", "order.paid", o3).await, StatusCode::OK);
    assert_eq!(w.status(&g3).await, "paid");
    assert_eq!(w.periods(to.id).await.len(), 2);
}

#[tokio::test]
async fn staff_refund_a_gift_through_polar_once() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("600").await;
    let to = w.user("601").await;
    let staff = w
        .staff("602", &["subscriptions.refund", "billing.view"])
        .await;
    let viewer = w.staff("603", &["billing.view"]).await;
    let (checkout, gift) = w.gift(&buyer, &to, "MONTH", true).await;
    // Not paid: nothing to refund.
    let r = w.gql(Some(&staff), REFUND, json!({ "id": gift })).await;
    assert_eq!(code(&r), "no_gift", "{r}");
    let order = gift_order(&checkout, "order_s1", GIFT_MONTH);
    assert_eq!(
        w.hook("s1", "order.paid", order.clone()).await,
        StatusCode::OK
    );
    // Seeing gifts isn't refunding them.
    let r = w.gql(Some(&viewer), REFUND, json!({ "id": gift })).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // Polar refuses: nothing kept, it can be asked again.
    *w.polar.refund_status.lock().unwrap() = Some(422);
    let r = w.gql(Some(&staff), REFUND, json!({ "id": gift })).await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    assert_eq!(
        w.audits("shop.gift_refund_failed").await[0]["outcome"],
        "refused"
    );
    // Polar doesn't answer: the mark stays, so a second click sends nothing.
    *w.polar.refund_status.lock().unwrap() = Some(500);
    let r = w.gql(Some(&staff), REFUND, json!({ "id": gift })).await;
    assert_eq!(code(&r), "refund_failed", "{r}");
    assert_eq!(
        w.audits("shop.gift_refund_failed").await[1]["outcome"],
        "unknown"
    );
    *w.polar.refund_status.lock().unwrap() = None;
    let r = w.gql(Some(&staff), REFUND, json!({ "id": gift })).await;
    assert_eq!(code(&r), "refund_in_progress", "{r}");
    assert_eq!(w.calls("/v1/refunds/").len(), 2);

    // Another paid gift: refunded in one go, for its order and amount.
    let (c2, g2) = w.gift(&buyer, &to, "YEAR", false).await;
    let mut o2 = gift_order(&c2, "order_s2", GIFT_YEAR);
    o2["total_amount"] = json!(3990);
    assert_eq!(w.hook("s2", "order.paid", o2.clone()).await, StatusCode::OK);
    let r = w.gql(Some(&staff), REFUND, json!({ "id": g2 })).await;
    assert!(
        r["data"]["refundSubscriptionGift"]["refundRequestedAt"].is_string(),
        "{r}"
    );
    let refunds = w.calls("/v1/refunds/");
    assert_eq!(refunds[2]["order_id"], "order_s2");
    assert_eq!(refunds[2]["amount"], 3990);
    let r = w.gql(Some(&staff), REFUND, json!({ "id": g2 })).await;
    assert_eq!(code(&r), "refund_in_progress", "{r}");
    // Only Polar's webhook takes the days back.
    assert_eq!(w.periods(to.id).await.len(), 2);
    assert_eq!(
        w.hook("s2r", "order.refunded", refunded(&o2, "refunded"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.periods(to.id).await.len(), 1);
    let r = w.gql(Some(&staff), REFUND, json!({ "id": g2 })).await;
    assert_eq!(code(&r), "already_refunded", "{r}");
    let r = w
        .gql(Some(&staff), STAFF_GIFTS, json!({ "id": buyer.tid() }))
        .await;
    let list = r["data"]["accountSubscriptionGifts"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{r}");
    assert_eq!(list[0]["status"], "REFUNDED");
    assert_eq!(list[1]["anonymous"], true);
    assert_eq!(list[1]["buyer"]["id"], w.public(buyer.id).await.as_str());
    w.close().await;
}

#[tokio::test]
async fn the_ten_year_cap_counts_your_open_gifts_and_is_audited_when_payments_pass_it() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let a = w.user("700").await;
    let b = w.user("701").await;
    let to = w.user("702").await;
    w.sql(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
         VALUES (gen_random_uuid(), $1, 'subscriber', 'staff', now(), now() + interval '3250 days')",
        to.id,
    )
    .await;
    // One open year fits; a second from the same buyer would pass ten years.
    let (checkout, gift) = w.gift(&a, &to, "YEAR", false).await;
    let r = w
        .gql(
            Some(&a),
            GIFT,
            json!({ "to": to.tid(), "kind": "YEAR", "anon": true }),
        )
        .await;
    assert_eq!(code(&r), "gift_limit_reached", "{r}");
    // Someone else's unpaid checkout doesn't stand in another buyer's way.
    w.gift(&b, &to, "YEAR", false).await;
    // Its own open checkout is still handed out again.
    assert_eq!(w.gift(&a, &to, "YEAR", false).await.0, checkout);

    // Time added meanwhile: the payment still gives the days, and staff are told.
    w.sql(
        "UPDATE account_subscriptions SET ends_at = now() + interval '3600 days' WHERE account_id = $1",
        to.id,
    )
    .await;
    let mut order = gift_order(&checkout, "order_c1", GIFT_YEAR);
    order["total_amount"] = json!(3990);
    assert_eq!(w.hook("c1", "order.paid", order).await, StatusCode::OK);
    assert_eq!(w.status(&gift).await, "paid");
    assert_eq!(w.periods(to.id).await.len(), 2);
    assert_eq!(w.audits("shop.gift_over_cap").await.len(), 1);
    w.close().await;
}

/// A badge made straight in the database, launched as the "every subscriber" reward or not.
async fn reward_badge(w: &World, name: &str, by: Uuid, step: Option<i32>) -> Uuid {
    use cyex_tv_db::cosmetics::{self, NewImage};
    use cyex_tv_db::subscriber_rewards::{self as rewards, RewardFields};
    use cyex_tv_shared::model::CosmeticKind;
    let mut conn = w.db.conn().await;
    let mut sha = [0u8; 32];
    sha[..16].copy_from_slice(ids::new_id().as_bytes());
    sha[16..].copy_from_slice(ids::new_id().as_bytes());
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
            storage_key: &format!("originals/cosmetics/{name}"),
            created_by: None,
        },
    )
    .await
    .unwrap();
    let badge = cosmetics::create_badge(&mut conn, name, name, image.id, None)
        .await
        .unwrap()
        .id;
    if let Some(step) = step {
        let reward = rewards::create(
            &mut conn,
            &RewardFields {
                min_months: step,
                note: None,
                launch_at: None,
                launch_now: true,
                ends_at: None,
            },
            by,
        )
        .await
        .unwrap();
        rewards::set_items(&mut conn, reward.id, &[(CosmeticKind::Badge, badge)])
            .await
            .unwrap();
    }
    badge
}

async fn owns_badge(w: &World, account: Uuid, badge: Uuid) -> bool {
    let mut conn = w.db.conn().await;
    cyex_tv_db::cosmetics::owns(
        &mut conn,
        cyex_tv_shared::model::CosmeticKind::Badge,
        account,
        badge,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn a_refunded_gift_takes_back_the_subscriber_reward_it_earned() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let staff = w.user("700").await;
    let buyer = w.user("701").await;
    let alt = w.user("702").await;
    let every = reward_badge(&w, "every", staff.id, Some(0)).await;
    let other = reward_badge(&w, "other", staff.id, None).await;
    {
        let mut conn = w.db.conn().await;
        cyex_tv_db::cosmetics::grant(
            &mut conn,
            cyex_tv_shared::model::CosmeticKind::Badge,
            alt.id,
            other,
            "grant",
            None,
            Some(staff.id),
        )
        .await
        .unwrap();
    }

    // The gift arrives: the alt is a subscriber and gets the "every subscriber" badge at once.
    let (checkout, gift) = w.gift(&buyer, &alt, "MONTH", false).await;
    let order = gift_order(&checkout, "order_rw1", GIFT_MONTH);
    assert_eq!(
        w.hook("rw1", "order.paid", order.clone()).await,
        StatusCode::OK
    );
    assert!(owns_badge(&w, alt.id, every).await);

    // Charged back: the days and the reward go; the granted badge stays.
    assert_eq!(
        w.hook("rw2", "order.refunded", refunded(&order, "refunded"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.status(&gift).await, "refunded");
    assert!(w.periods(alt.id).await.is_empty());
    assert!(!owns_badge(&w, alt.id, every).await);
    assert!(owns_badge(&w, alt.id, other).await);
    let audits = w.audits("shop.gift_refunded").await;
    assert_eq!(audits.len(), 1);
    let taken = &audits[0]["subscriber_rewards_taken_back"];
    assert_eq!(taken.as_array().map(Vec::len), Some(1), "{taken}");
    assert_eq!(taken[0]["cosmetic_id"], ids::to_text(every));
    assert_eq!(taken[0]["entitlement_removed"], true);
    let lost: Vec<_> = w
        .notes(alt.id)
        .await
        .into_iter()
        .filter(|(k, _)| k == "cosmetic.revoked")
        .collect();
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].1["cosmetic_id"], ids::to_text(every));

    // Delivered again: nothing more.
    assert_eq!(
        w.hook("rw3", "order.refunded", refunded(&order, "refunded"))
            .await,
        StatusCode::OK
    );
    assert_eq!(w.audits("shop.gift_refunded").await.len(), 1);
    let lost = w
        .notes(alt.id)
        .await
        .into_iter()
        .filter(|(k, _)| k == "cosmetic.revoked")
        .count();
    assert_eq!(lost, 1);

    // A new gift that stays paid: the reward comes back at once.
    let (checkout, _) = w.gift(&buyer, &alt, "MONTH", false).await;
    let order = gift_order(&checkout, "order_rw2", GIFT_MONTH);
    assert_eq!(w.hook("rw4", "order.paid", order).await, StatusCode::OK);
    assert!(owns_badge(&w, alt.id, every).await);
    w.close().await;
}

#[tokio::test]
async fn a_refunded_gift_takes_back_a_limited_time_reward_only_it_earned() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let staff = w.user("710").await;
    let buyer = w.user("711").await;
    let every = reward_badge(&w, "every", staff.id, Some(0)).await;
    // The second reward runs for a week, for the subscribers of that week.
    let week = reward_badge(&w, "week", staff.id, Some(1)).await;
    w.sql(
        "UPDATE subscriber_rewards SET ends_at = now() + interval '7 days'
          WHERE id = (SELECT reward_id FROM subscriber_reward_items WHERE badge_id = $1)",
        week,
    )
    .await;
    // Both were subscribed two months ago; one of them is subscribed again by a paid month.
    let (lapsed, renewed) = (w.user("712").await, w.user("713").await);
    for who in [&lapsed, &renewed] {
        w.sql(
            "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
             VALUES (gen_random_uuid(), $1, 'subscriber', 'staff', now() - interval '76 days', now() - interval '46 days')",
            who.id,
        )
        .await;
    }
    w.sql(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
         VALUES (gen_random_uuid(), $1, 'subscriber', 'staff', now() - interval '1 day', now() + interval '30 days')",
        renewed.id,
    )
    .await;
    for (n, who) in [&lapsed, &renewed].into_iter().enumerate() {
        let (checkout, _) = w.gift(&buyer, who, "MONTH", false).await;
        let order = gift_order(&checkout, &format!("order_lt{n}"), GIFT_MONTH);
        assert_eq!(
            w.hook(&format!("lt{n}p"), "order.paid", order.clone())
                .await,
            StatusCode::OK
        );
        assert!(owns_badge(&w, who.id, week).await);
        let back = refunded(&order, "refunded");
        assert_eq!(
            w.hook(&format!("lt{n}r"), "order.refunded", back).await,
            StatusCode::OK
        );
        // What the older time earned stays.
        assert!(owns_badge(&w, who.id, every).await);
    }
    assert!(!owns_badge(&w, lapsed.id, week).await);
    assert!(owns_badge(&w, renewed.id, week).await);
    w.close().await;
}

/// The page sends whom it showed and under which login: the gift is sold only while that login is
/// still theirs. An ID alone works as before.
#[tokio::test]
async fn a_gift_goes_only_to_who_still_has_the_login_shown() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let buyer = w.user("881").await;
    let ann = w.user("882").await;
    let bob = w.user("883").await;
    let gift = async |login: Option<&str>| {
        let r = w
            .gql(
                Some(&buyer),
                "mutation($to: String!, $login: String) {
                    startGiftCheckout(recipientId: $to, kind: MONTH, recipientPlatform: TWITCH,
                                      recipientLogin: $login) { transactionId }
                }",
                json!({ "to": ann.tid(), "login": login }),
            )
            .await;
        match r["data"]["startGiftCheckout"]["transactionId"].as_str() {
            Some(_) => "sold".to_owned(),
            None => code(&r).to_owned(),
        }
    };
    assert_eq!(gift(Some("user882")).await, "sold");
    // Learned a while ago, and Twitch can't be asked.
    let a_while_ago =
        "UPDATE identities SET refreshed_at = now() - interval '2 days' WHERE account_id = $1";
    w.sql(a_while_ago, ann.id).await;
    assert_eq!(gift(Some("user882")).await, "unavailable");
    // Bob has that login now.
    w.sql(
        "UPDATE identities SET login = 'user882' WHERE account_id = $1",
        bob.id,
    )
    .await;
    assert_eq!(gift(Some("user882")).await, "recipient_not_found");
    assert_eq!(gift(None).await, "sold");
    w.close().await;
}
