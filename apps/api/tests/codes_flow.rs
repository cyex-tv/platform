//! The code generator, subscription grants, the checkout gate and subscriber-only cosmetics
//! (ADR 0047) end to end through the real router against a real Postgres, with a fake Paddle API
//! on a local port: batch generation (unique codes from the readable alphabet, custom codes),
//! several cosmetics plus subscription days on one redeem, limits per code, per batch and per
//! account, the validity window, revoking one code, the redemption list, checkout-gated codes
//! (held, handed out again, given on Paddle's completion, released on cancel), and subscriber-only
//! cosmetics (picking refused, shown once subscribed, none again when the subscription lapses,
//! still owned), and a running period giving the Subscriber role's limits. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Duration, Utc};
use common::TestDb;
use cyex_tv_api::codes_key::CodesKey;
use cyex_tv_api::limits::{Limits, Rates};
use cyex_tv_api::paddle::{Paddle, PaddleConfig, PaddleEnv, sign};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, NewImage, PaintFields};
use cyex_tv_db::ids;
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SECRET: &str = "pdl_ntfset_codes_test_only";
const PRICE: &str = "pri_01codetrial";
const ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40001,
);

/// A fake Paddle API: makes transactions, cancels them, remembers what it was sent.
#[derive(Default)]
struct Fake {
    transactions: Mutex<Vec<Value>>,
    cancels: Mutex<Vec<String>>,
    next: AtomicUsize,
}

async fn fake_paddle() -> (String, Arc<Fake>) {
    use axum::extract::{Path, State};
    use axum::routing::{patch, post};
    let fake = Arc::new(Fake::default());
    let app = Router::new()
        .route(
            "/transactions",
            post(
                |State(f): State<Arc<Fake>>, axum::Json(b): axum::Json<Value>| async move {
                    f.transactions.lock().unwrap().push(b);
                    let n = f.next.fetch_add(1, Ordering::SeqCst);
                    (
                        StatusCode::CREATED,
                        axum::Json(json!({ "data": {
                            "id": format!("txn_code{n}"), "status": "ready", "currency_code": "EUR",
                            "checkout": { "url": format!("https://sandbox-buy.paddle.com/checkout?_ptxn=txn_code{n}") }
                        } })),
                    )
                },
            ),
        )
        .route(
            "/transactions/{id}",
            patch(
                |State(f): State<Arc<Fake>>, Path(id): Path<String>| async move {
                    f.cancels.lock().unwrap().push(id.clone());
                    axum::Json(json!({ "data": { "id": id, "status": "canceled" } }))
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

struct World {
    db: TestDb,
    app: Router,
    fake: Arc<Fake>,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn at(raw: &Value) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw.as_str().expect("a time"))
        .expect("RFC 3339")
        .with_timezone(&Utc)
}

const CREATE: &str = "mutation($input: CodeBatchInput!) {
    createCodeBatch(input: $input) { codes revealable batch { id prefix custom customCode codeLength codeCount usesPerCode
        maxUses perAccountLimit startsAt note subscriptionDays requiresCheckout checkoutPriceId status
        badgeIds paintIds redemptions pending } }
}";
const REDEEM: &str = "mutation($code: String!) { redeemCode(code: $code) {
    name badges { id } paints { id } subscriptionDays subscriptionEndsAt
    checkout { transactionId checkoutUrl clientToken environment heldUntil } } }";
const CODES: &str = "query($b: String!, $page: Int) { redeemCodes(batchId: $b, page: $page, perPage: 100) { total items { id hint uses pending disabledAt revealable } } }";
const REVEAL: &str = "mutation($b: String!) { revealRedeemCodes(batchId: $b, perPage: 100) { total items { id hint code } } }";
const REDEMPTIONS: &str = "query($b: String!) { codeRedemptions(batchId: $b) { total items { codeId codeHint status account { id } completedAt heldUntil } } }";
const BATCH: &str = "query($id: String!) { codeBatch(id: $id) { id status redemptions pending disabledCodes disabledAt } }";
const MINE: &str = "{ myCosmetics { badgeId paintId subscribed subscriptionEndsAt badges { id requiresSubscription } paints { id requiresSubscription } } }";

impl World {
    async fn new(with_paddle: bool) -> Option<Self> {
        Self::with_key(with_paddle, None).await
    }

    /// With `key`, generated codes are kept sealed so `codes.reveal` can show them (ADR 0059).
    async fn with_key(with_paddle: bool, key: Option<[u8; 32]>) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let (url, fake) = fake_paddle().await;
        // Limits are read from the roles on every request, so a lapse shows at once.
        let mut state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_cdn_url("https://cdn.example.test")
            .with_limits(
                Limits::new(Rates::default(), false).with_account_ttl(std::time::Duration::ZERO),
            );
        if let Some(key) = key {
            state = state.with_codes_key(CodesKey::new(key));
        }
        if with_paddle {
            state = state.with_paddle(
                Paddle::new(PaddleConfig {
                    env: PaddleEnv::Sandbox,
                    api_key: Some("pdl_sdbx_apikey_codes_test_only".into()),
                    webhook_secret: Some(SECRET.into()),
                    client_token: Some("test_client_token".into()),
                    api_url: url,
                })
                .unwrap(),
            );
        }
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
            fake,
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

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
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
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// Makes a batch; panics on an error.
    async fn batch(&self, staff: &User, input: Value) -> (String, Vec<String>, Value) {
        let r = self.gql(staff, CREATE, json!({ "input": input })).await;
        assert!(r["errors"].is_null(), "{r}");
        let made = &r["data"]["createCodeBatch"];
        let codes = made["codes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_owned())
            .collect();
        (
            made["batch"]["id"].as_str().unwrap().to_owned(),
            codes,
            made["batch"].clone(),
        )
    }

    async fn redeem(&self, user: &User, c: &str) -> Value {
        self.gql(user, REDEEM, json!({ "code": c })).await
    }

    async fn hook(&self, event: Value) -> StatusCode {
        let body = event.to_string();
        let sig = sign(SECRET, body.as_bytes(), Utc::now().timestamp());
        let request = Request::post("/v1/shop/paddle/webhook")
            .header("content-type", "application/json")
            .header("paddle-signature", sig)
            .body(Body::from(body))
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap().status()
    }

    async fn sql(&self, query: &str, id: &str) {
        let mut conn = self.db.conn().await;
        sqlx::query(query)
            .bind(ids::from_text(id).expect("an ID"))
            .execute(&mut *conn)
            .await
            .unwrap();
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
}

fn completed(event_id: &str, txn: &str, price: &str) -> Value {
    json!({
        "event_id": event_id,
        "event_type": "transaction.completed",
        "occurred_at": "2026-12-01T12:00:00Z",
        "notification_id": format!("ntf_{event_id}"),
        "data": {
            "id": txn,
            "status": "completed",
            "currency_code": "EUR",
            "custom_data": { "cyex_tv_code_redemption": "x" },
            "items": [{ "price": { "id": price }, "quantity": 1 }],
            "details": { "totals": { "grand_total": "0" } }
        }
    })
}

#[tokio::test]
async fn batches_are_unique_readable_and_custom_codes_work() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w.staff("101", &["codes.manage"]).await;
    let fan = w.user("102").await;
    let badge = w.badge("Gen").await;

    let (id, codes, batch) = w
        .batch(
            &staff,
            json!({ "name": "Big drop", "prefix": "gw", "count": 300, "length": 10, "badgeIds": [badge],
                    "note": "Stream giveaway" }),
        )
        .await;
    assert_eq!(codes.len(), 300);
    assert_eq!(batch["codeLength"], 10);
    assert_eq!(batch["prefix"], "GW");
    assert_eq!(batch["note"], "Stream giveaway");
    assert_eq!(batch["status"], "ACTIVE");
    assert_eq!(batch["custom"], false);
    assert!(batch["customCode"].is_null());
    let unique: HashSet<&String> = codes.iter().collect();
    assert_eq!(unique.len(), 300, "every code is different");
    // One string of 10 characters (ADR 0059): the prefix, then 8 random ones.
    for c in &codes {
        assert_eq!(c.len(), 10, "{c}");
        let body = c.strip_prefix("GW").expect("the prefix");
        assert!(body.chars().all(|ch| ALPHABET.contains(ch)), "{c}");
        assert!(!body.contains(['0', '1', 'I', 'L', 'O', '-']), "{c}");
    }
    // Staff see each code's last two characters (8 random ones keep 6 hidden), never the code (no
    // key here: not revealable).
    // Three pages of 100 (the most a page holds).
    let mut hints: HashSet<String> = HashSet::new();
    let mut listed = Value::Null;
    for page in 1..=3 {
        listed = w.gql(&staff, CODES, json!({ "b": id, "page": page })).await;
        assert_eq!(listed["data"]["redeemCodes"]["total"], 300, "{listed}");
        let items = listed["data"]["redeemCodes"]["items"].as_array().unwrap();
        assert_eq!(items.len(), 100);
        assert!(items.iter().all(|c| c["revealable"] == false));
        hints.extend(items.iter().map(|c| c["hint"].as_str().unwrap().to_owned()));
        assert!(!listed.to_string().contains(&codes[0]));
    }
    let last2 = |c: &str| c[c.len() - 2..].to_owned();
    assert!(
        codes
            .iter()
            .all(|c| hints.contains(&format!("…{}", last2(c))))
    );
    assert!(!listed.is_null());

    // A custom code: shown in full to staff, redeemed however it is typed.
    let (cid, ccodes, cbatch) = w
        .batch(
            &staff,
            json!({ "name": "Stream word", "prefix": "", "code": "stream2026", "count": 1, "usesPerCode": 50,
                    "badgeIds": [badge] }),
        )
        .await;
    assert_eq!(ccodes, vec!["STREAM2026".to_owned()]);
    assert_eq!(cbatch["custom"], true);
    assert_eq!(cbatch["customCode"], "STREAM2026");
    // The audit log only says how it starts.
    let mut conn = w.db.conn().await;
    let logged: Vec<String> = sqlx::query_scalar(
        "SELECT after_json ->> 'custom_code' FROM audit_log
          WHERE action = 'code_batch.created' AND after_json ->> 'custom_code' IS NOT NULL",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(logged, ["ST…"]);
    drop(conn);
    let again = w
        .gql(
            &staff,
            CREATE,
            json!({ "input": { "name": "Dup", "prefix": "", "code": "Stream 2026", "count": 1, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(
        code(&again),
        "bad_custom_code",
        "spaces aren't allowed in a custom code"
    );
    let again = w
        .gql(
            &staff,
            CREATE,
            json!({ "input": { "name": "Dup", "prefix": "", "code": "stream-2026", "count": 1, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(code(&again), "bad_custom_code", "nor dashes");
    let again = w
        .gql(
            &staff,
            CREATE,
            json!({ "input": { "name": "Dup", "prefix": "", "code": "Stream2026", "count": 1, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(code(&again), "code_taken");
    // Redeeming still takes spaces, dashes and lower case.
    let r = w.redeem(&fan, "stream-20 26").await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["redeemCode"]["badges"][0]["id"], badge.as_str());
    let b = w.gql(&staff, BATCH, json!({ "id": cid })).await;
    assert_eq!(b["data"]["codeBatch"]["redemptions"], 1);

    // Checked input.
    for (input, expected) in [
        (
            json!({ "name": "x", "prefix": "", "count": 1, "code": "ABCDE", "badgeIds": [badge] }),
            "bad_custom_code",
        ),
        (
            json!({ "name": "x", "prefix": "", "count": 2, "length": 5, "badgeIds": [badge] }),
            "bad_length",
        ),
        (
            json!({ "name": "x", "prefix": "", "count": 2, "length": 13, "badgeIds": [badge] }),
            "bad_length",
        ),
        (
            json!({ "name": "x", "prefix": "gift", "count": 2, "length": 9, "badgeIds": [badge] }),
            "bad_prefix",
        ),
        (
            json!({ "name": "x", "prefix": "", "count": 2, "requiresCheckout": true, "badgeIds": [badge] }),
            "bad_checkout",
        ),
        (
            json!({ "name": "x", "prefix": "", "count": 2, "subscriptionDays": 0, "badgeIds": [badge] }),
            "bad_days",
        ),
    ] {
        let r = w.gql(&staff, CREATE, json!({ "input": input })).await;
        assert_eq!(code(&r), expected, "{r}");
    }
    // Not staff: forbidden.
    let r = w.gql(&fan, CODES, json!({ "b": id })).await;
    assert_eq!(code(&r), "forbidden");
    w.db.close().await;
}

#[tokio::test]
async fn one_code_gives_several_cosmetics_and_subscription_days() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w
        .staff(
            "201",
            &["codes.manage", "billing.view", "subscriptions.grant"],
        )
        .await;
    let fan = w.user("202").await;
    let (b1, b2, p1) = (
        w.badge("One").await,
        w.badge("Two").await,
        w.paint("Glow").await,
    );
    let (_, codes, batch) = w
        .batch(
            &staff,
            json!({ "name": "Bundle", "prefix": "B", "count": 1, "badgeIds": [b1, b2], "paintIds": [p1],
                    "subscriptionDays": 30, "skipCheckout": true }),
        )
        .await;
    assert_eq!(batch["subscriptionDays"], 30);
    let r = w.redeem(&fan, &codes[0]).await;
    assert!(r["errors"].is_null(), "{r}");
    let got = &r["data"]["redeemCode"];
    assert_eq!(got["badges"].as_array().unwrap().len(), 2);
    assert_eq!(got["paints"].as_array().unwrap().len(), 1);
    assert_eq!(got["subscriptionDays"], 30);
    assert!(got["checkout"].is_null());
    let ends = at(&got["subscriptionEndsAt"]);
    assert!(
        (ends - (Utc::now() + Duration::days(30)))
            .num_minutes()
            .abs()
            < 5
    );

    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(mine["data"]["myCosmetics"]["subscribed"], true);
    assert_eq!(
        mine["data"]["myCosmetics"]["badges"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Days only: added after the running period.
    let (_, more, _) = w
        .batch(
            &staff,
            json!({ "name": "Ten days", "prefix": "", "count": 1, "subscriptionDays": 10, "skipCheckout": true }),
        )
        .await;
    let r = w.redeem(&fan, &more[0]).await;
    assert!(r["errors"].is_null(), "{r}");
    let extended = at(&r["data"]["redeemCode"]["subscriptionEndsAt"]);
    assert!((extended - ends - Duration::days(10)).num_minutes().abs() < 1);

    let subs = w
        .gql(
            &staff,
            "query($a: String!) { accountSubscriptions(accountId: $a) { plan state source startsAt endsAt } }",
            json!({ "a": ids::to_text(fan.id) }),
        )
        .await;
    let list = subs["data"]["accountSubscriptions"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{subs}");
    assert_eq!(list[0]["state"], "FUTURE");
    assert_eq!(list[1]["state"], "CURRENT");
    assert!(
        list.iter()
            .all(|s| s["source"] == "code" && s["plan"] == "subscriber")
    );
    // A subscription is something new: the same bundle again still redeems for its days.
    let (_, again, _) = w
        .batch(
            &staff,
            json!({ "name": "Bundle again", "prefix": "", "count": 1, "badgeIds": [b1], "subscriptionDays": 1, "skipCheckout": true }),
        )
        .await;
    let r = w.redeem(&fan, &again[0]).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        r["data"]["redeemCode"]["badges"].as_array().unwrap().len(),
        0
    );
    w.db.close().await;
}

#[tokio::test]
async fn limits_windows_revoking_and_the_redemption_list() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w.staff("301", &["codes.manage"]).await;
    let users = [
        w.user("302").await,
        w.user("303").await,
        w.user("304").await,
        w.user("305").await,
    ];
    let badge = w.badge("Lim").await;
    let paint = w.paint("LimP").await;
    // The revoke part gives a paint nobody here owns yet.
    let other_paint = w.paint("RevP").await;
    // 3 codes, 2 uses each, 3 uses in all, one code per account.
    let (id, codes, batch) = w
        .batch(
            &staff,
            json!({ "name": "Limited", "prefix": "L", "count": 3, "usesPerCode": 2, "maxUses": 3,
                    "perAccountLimit": 1, "badgeIds": [badge], "paintIds": [paint] }),
        )
        .await;
    assert_eq!(
        (batch["maxUses"].clone(), batch["perAccountLimit"].clone()),
        (json!(3), json!(1))
    );
    let ok = |r: &Value| assert!(r["errors"].is_null(), "{r}");
    ok(&w.redeem(&users[0], &codes[0]).await);
    assert_eq!(
        code(&w.redeem(&users[0], &codes[1]).await),
        "code_limit_reached"
    );
    assert_eq!(
        code(&w.redeem(&users[0], &codes[0]).await),
        "already_redeemed"
    );
    ok(&w.redeem(&users[1], &codes[0]).await);
    assert_eq!(
        code(&w.redeem(&users[2], &codes[0]).await),
        "code_used_up",
        "2 uses per code"
    );
    ok(&w.redeem(&users[2], &codes[1]).await);
    assert_eq!(
        code(&w.redeem(&users[3], &codes[2]).await),
        "code_used_up",
        "3 uses in all"
    );
    let b = w.gql(&staff, BATCH, json!({ "id": id })).await;
    assert_eq!(b["data"]["codeBatch"]["status"], "USED_UP");
    let list = w.gql(&staff, REDEMPTIONS, json!({ "b": id })).await;
    assert_eq!(list["data"]["codeRedemptions"]["total"], 3, "{list}");
    assert!(
        list["data"]["codeRedemptions"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "DONE" && r["account"]["id"].is_string())
    );

    // A window: not started, then expired.
    let (later_id, later, batch) = w
        .batch(
            &staff,
            json!({ "name": "Later", "prefix": "", "count": 1, "badgeIds": [badge],
                    "startsAt": (Utc::now() + Duration::hours(2)).to_rfc3339(),
                    "expiresAt": (Utc::now() + Duration::days(2)).to_rfc3339() }),
        )
        .await;
    assert_eq!(batch["status"], "SCHEDULED");
    assert_eq!(
        code(&w.redeem(&users[3], &later[0]).await),
        "code_not_started"
    );
    w.sql("UPDATE code_batches SET starts_at = now() - interval '2 days', expires_at = now() - interval '1 day' WHERE id = $1", &later_id).await;
    assert_eq!(code(&w.redeem(&users[3], &later[0]).await), "code_expired");

    // Revoking one code, and a batch, and turning them back on.
    let (rid, rcodes, _) = w
        .batch(
            &staff,
            json!({ "name": "Revoke", "prefix": "", "count": 2, "paintIds": [other_paint] }),
        )
        .await;
    let listed = w.gql(&staff, CODES, json!({ "b": rid })).await;
    let items = listed["data"]["redeemCodes"]["items"].as_array().unwrap();
    let first = items
        .iter()
        .find(|c| {
            c["hint"]
                .as_str()
                .unwrap()
                .ends_with(&rcodes[0][rcodes[0].len() - 4..])
        })
        .expect("the first code");
    let set = "mutation($id: String!, $d: Boolean!) { setRedeemCodeDisabled(id: $id, disabled: $d) { id disabledAt } }";
    let r = w
        .gql(&staff, set, json!({ "id": first["id"], "d": true }))
        .await;
    assert!(
        r["data"]["setRedeemCodeDisabled"]["disabledAt"].is_string(),
        "{r}"
    );
    assert_eq!(
        code(&w.redeem(&users[3], &rcodes[0]).await),
        "code_disabled"
    );
    ok(&w.redeem(&users[3], &rcodes[1]).await);
    w.gql(&staff, set, json!({ "id": first["id"], "d": false }))
        .await;
    let r = w
        .gql(
            &staff,
            "mutation($id: String!) { disableCodeBatch(id: $id) { status } }",
            json!({ "id": rid }),
        )
        .await;
    assert_eq!(r["data"]["disableCodeBatch"]["status"], "DISABLED");
    assert_eq!(
        code(&w.redeem(&users[2], &rcodes[0]).await),
        "code_disabled"
    );
    let r = w
        .gql(
            &staff,
            "mutation($id: String!) { enableCodeBatch(id: $id) { status } }",
            json!({ "id": rid }),
        )
        .await;
    assert_eq!(r["data"]["enableCodeBatch"]["status"], "ACTIVE");
    ok(&w.redeem(&users[2], &rcodes[0]).await);
    w.db.close().await;
}

#[tokio::test]
async fn checkout_gated_codes_give_only_after_paddle_confirms() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let staff = w.staff("401", &["codes.manage"]).await;
    let fan = w.user("402").await;
    let other = w.user("403").await;
    let badge = w.badge("Trial").await;
    let (id, codes, batch) = w
        .batch(
            &staff,
            json!({ "name": "Trial", "prefix": "T", "count": 1, "usesPerCode": 1, "badgeIds": [badge],
                    "subscriptionDays": 7, "requiresCheckout": true, "checkoutPriceId": PRICE }),
        )
        .await;
    assert_eq!(batch["requiresCheckout"], true);
    assert_eq!(batch["checkoutPriceId"], PRICE);

    let r = w.redeem(&fan, &codes[0]).await;
    assert!(r["errors"].is_null(), "{r}");
    let got = &r["data"]["redeemCode"];
    assert_eq!(
        got["badges"].as_array().unwrap().len(),
        0,
        "nothing given yet"
    );
    assert!(got["subscriptionEndsAt"].is_null());
    let txn = got["checkout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(got["checkout"]["environment"], "sandbox");
    assert!(at(&got["checkout"]["heldUntil"]) > Utc::now() + Duration::minutes(55));
    let sent = w.fake.transactions.lock().unwrap().clone();
    assert_eq!(sent[0]["items"][0]["price_id"], PRICE);
    assert!(sent[0]["custom_data"]["cyex_tv_code_redemption"].is_string());

    // Held: the code's one use is taken for someone else, and the list shows it pending.
    assert_eq!(code(&w.redeem(&other, &codes[0]).await), "code_used_up");
    let list = w.gql(&staff, REDEMPTIONS, json!({ "b": id })).await;
    assert_eq!(
        list["data"]["codeRedemptions"]["items"][0]["status"],
        "PENDING"
    );
    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(
        mine["data"]["myCosmetics"]["badges"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(mine["data"]["myCosmetics"]["subscribed"], false);

    // Asking again hands out the same checkout.
    let again = w.redeem(&fan, &codes[0]).await;
    assert_eq!(
        again["data"]["redeemCode"]["checkout"]["transactionId"],
        txn.as_str()
    );
    assert_eq!(w.fake.transactions.lock().unwrap().len(), 1);

    // A completion for another price gives nothing.
    assert_eq!(
        w.hook(completed("evt_c1", &txn, "pri_01other")).await,
        StatusCode::OK
    );
    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(
        mine["data"]["myCosmetics"]["badges"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // Paddle confirms: the badge and the days are given, the use is counted.
    assert_eq!(
        w.hook(completed("evt_c2", &txn, PRICE)).await,
        StatusCode::OK
    );
    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(
        mine["data"]["myCosmetics"]["badges"][0]["id"],
        badge.as_str()
    );
    assert_eq!(mine["data"]["myCosmetics"]["subscribed"], true);
    let b = w.gql(&staff, BATCH, json!({ "id": id })).await;
    assert_eq!(b["data"]["codeBatch"]["redemptions"], 1);
    assert_eq!(b["data"]["codeBatch"]["pending"], 0);
    // Replayed or repeated, nothing more.
    assert_eq!(
        w.hook(completed("evt_c3", &txn, PRICE)).await,
        StatusCode::OK
    );
    assert_eq!(code(&w.redeem(&fan, &codes[0]).await), "already_redeemed");

    // A cancelled checkout frees its use.
    let (_, more, _) = w
        .batch(
            &staff,
            json!({ "name": "Trial 2", "prefix": "", "count": 1, "badgeIds": [badge],
                    "requiresCheckout": true, "checkoutPriceId": PRICE }),
        )
        .await;
    let r = w.redeem(&other, &more[0]).await;
    let txn2 = r["data"]["redeemCode"]["checkout"]["transactionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let canceled = json!({ "event_id": "evt_x1", "event_type": "transaction.canceled",
        "occurred_at": "2026-12-01T12:00:00Z", "notification_id": "ntf_x1",
        "data": { "id": txn2, "status": "canceled" } });
    assert_eq!(w.hook(canceled).await, StatusCode::OK);
    let third = w.user("404").await;
    let r = w.redeem(&third, &more[0]).await;
    assert!(
        r["data"]["redeemCode"]["checkout"]["transactionId"].is_string(),
        "{r}"
    );

    // Someone with a running subscription can't start another trial.
    let (_, sub, _) = w
        .batch(
            &staff,
            json!({ "name": "Trial 3", "prefix": "", "count": 1, "subscriptionDays": 7,
                    "requiresCheckout": true, "checkoutPriceId": PRICE }),
        )
        .await;
    assert_eq!(code(&w.redeem(&fan, &sub[0]).await), "already_subscribed");
    w.db.close().await;
}

#[tokio::test]
async fn checkout_codes_need_paddle() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w.staff("501", &["codes.manage"]).await;
    let fan = w.user("502").await;
    let badge = w.badge("NoPaddle").await;
    let (_, codes, _) = w
        .batch(
            &staff,
            json!({ "name": "Gate", "prefix": "", "count": 1, "badgeIds": [badge],
                    "requiresCheckout": true, "checkoutPriceId": PRICE }),
        )
        .await;
    assert_eq!(
        code(&w.redeem(&fan, &codes[0]).await),
        "checkout_unavailable"
    );
    // Nothing was held or given.
    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(
        mine["data"]["myCosmetics"]["badges"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    w.db.close().await;
}

#[tokio::test]
async fn subscriber_only_cosmetics_need_a_running_subscription() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w
        .staff(
            "601",
            &["codes.manage", "cosmetics.manage", "subscriptions.grant"],
        )
        .await;
    let fan = w.user("602").await;
    let paint = w.paint("Gold").await;
    let plain = w.badge("Plain").await;
    let r = w
        .gql(
            &staff,
            "mutation($id: String!) { setCosmeticRequiresSubscription(kind: PAINT, id: $id, required: true) }",
            json!({ "id": paint }),
        )
        .await;
    assert_eq!(r["data"]["setCosmeticRequiresSubscription"], true, "{r}");
    // Not staff: forbidden.
    let r = w
        .gql(
            &fan,
            "mutation($id: String!) { setCosmeticRequiresSubscription(kind: PAINT, id: $id, required: false) }",
            json!({ "id": paint }),
        )
        .await;
    assert_eq!(code(&r), "forbidden");

    {
        let mut conn = w.db.conn().await;
        for (kind, id) in [(CosmeticKind::Paint, &paint), (CosmeticKind::Badge, &plain)] {
            cosmetics::grant(
                &mut conn,
                kind,
                fan.id,
                ids::from_text(id).unwrap(),
                "grant",
                None,
                None,
            )
            .await
            .unwrap();
        }
    }
    let select = "mutation($p: String, $b: String) { selectCosmetics(paintId: $p, badgeId: $b) { paintId badgeId subscribed } }";
    let r = w.gql(&fan, select, json!({ "p": paint, "b": plain })).await;
    assert_eq!(code(&r), "subscription_required");
    let mine = w.gql(&fan, MINE, json!({})).await;
    let owned = &mine["data"]["myCosmetics"];
    assert_eq!(
        owned["paints"][0]["requiresSubscription"], true,
        "owned, shown as locked"
    );
    assert!(owned["paintId"].is_null());

    // Subscribed through a code: the pick works and shows to chat.
    let (_, codes, _) = w
        .batch(
            &staff,
            json!({ "name": "Sub", "prefix": "", "count": 1, "subscriptionDays": 3, "skipCheckout": true }),
        )
        .await;
    assert!(w.redeem(&fan, &codes[0]).await["errors"].is_null());
    let r = w.gql(&fan, select, json!({ "p": paint, "b": plain })).await;
    assert_eq!(
        r["data"]["selectCosmetics"]["paintId"],
        paint.as_str(),
        "{r}"
    );
    let users = "{ userCosmetics(platform: TWITCH, userIds: [\"602\"]) { paintId badgeId } }";
    let shown = w.gql(&fan, users, json!({})).await;
    assert_eq!(shown["data"]["userCosmetics"][0]["paintId"], paint.as_str());

    // The subscription lapses: the paint shows as none, the badge stays, nothing is taken.
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '5 days', ends_at = now() - interval '1 minute' WHERE account_id = $1",
        &ids::to_text(fan.id),
    )
    .await;
    let mine = w.gql(&fan, MINE, json!({})).await;
    let owned = &mine["data"]["myCosmetics"];
    assert_eq!(owned["subscribed"], false);
    assert!(owned["paintId"].is_null(), "{mine}");
    assert_eq!(owned["badgeId"], plain.as_str());
    assert_eq!(owned["paints"][0]["id"], paint.as_str(), "still owned");
    let shown = w.gql(&fan, users, json!({})).await;
    assert!(
        shown["data"]["userCosmetics"][0]["paintId"].is_null(),
        "{shown}"
    );
    assert_eq!(shown["data"]["userCosmetics"][0]["badgeId"], plain.as_str());
    // Picking something else still works; picking the paint again doesn't.
    let r = w
        .gql(
            &fan,
            "mutation { selectCosmetics(badgeId: null) { badgeId } }",
            json!({}),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&fan, select, json!({ "p": paint, "b": plain })).await;
    assert_eq!(code(&r), "subscription_required");
    w.db.close().await;
}

/// The caller's effective per-account limits, by key.
async fn effective(w: &World, user: &User) -> std::collections::HashMap<String, i64> {
    let r = w
        .gql(user, "{ limits { account { key effective } } }", json!({}))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    r["data"]["limits"]["account"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["key"].as_str().unwrap().to_owned(),
                l["effective"].as_i64().unwrap(),
            )
        })
        .collect()
}

async fn overrides(w: &World, id: Uuid) -> Vec<Value> {
    let mut conn = w.db.conn().await;
    roles::limit_overrides_of(&mut conn, id).await.unwrap()
}

#[tokio::test]
async fn a_running_period_counts_as_the_subscriber_role_for_every_limit() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let staff = w
        .staff("701", &["codes.manage", "subscriptions.grant"])
        .await;
    let fan = w.user("702").await;
    // The Subscriber role (ADR 0038) raises three kinds of limit.
    let role: Uuid = {
        let mut conn = w.db.conn().await;
        let id: Uuid = sqlx::query_scalar("SELECT id FROM roles WHERE lower(name) = 'subscriber'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        roles::set_limits(
            &mut conn,
            id,
            &json!({ "personal_set_slots": 10, "set_capacity_max": 2500, "uploads_per_hour": 77 }),
        )
        .await
        .unwrap();
        id
    };
    let before = effective(&w, &fan).await;
    assert_eq!(before["set_capacity_max"], 1000);
    assert_ne!(before["uploads_per_hour"], 77);
    assert_eq!(before["personal_set_slots"], 3);

    // A code with days: a period only, no role.
    let (_, codes, _) = w
        .batch(
            &staff,
            json!({ "name": "Days", "prefix": "", "count": 1, "subscriptionDays": 3, "skipCheckout": true }),
        )
        .await;
    assert!(w.redeem(&fan, &codes[0]).await["errors"].is_null());
    let during = effective(&w, &fan).await;
    assert_eq!(during["set_capacity_max"], 2500);
    assert_eq!(during["uploads_per_hour"], 77);
    assert_eq!(during["personal_set_slots"], 10);
    assert_eq!(overrides(&w, fan.id).await.len(), 1);

    // Holding the role as well doesn't count it twice.
    {
        let mut conn = w.db.conn().await;
        roles::assign(&mut conn, fan.id, role, None).await.unwrap();
    }
    assert_eq!(overrides(&w, fan.id).await.len(), 1);
    assert_eq!(effective(&w, &fan).await, during);
    {
        let mut conn = w.db.conn().await;
        roles::unassign(&mut conn, fan.id, role).await.unwrap();
    }

    // The period lapses: back to the defaults.
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '5 days', ends_at = now() - interval '1 minute' WHERE account_id = $1",
        &ids::to_text(fan.id),
    )
    .await;
    assert!(overrides(&w, fan.id).await.is_empty());
    assert_eq!(effective(&w, &fan).await, before);
    w.db.close().await;
}

#[tokio::test]
async fn finer_code_permissions_each_do_one_thing() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let maker = w.staff("1101", &["codes.manage"]).await;
    let badge = w.badge("Finer").await;
    let (id, _, _) = w
        .batch(
            &maker,
            json!({ "name": "Finer", "prefix": "fp", "count": 2, "badgeIds": [badge] }),
        )
        .await;
    let disable = "mutation($id: String!) { disableCodeBatch(id: $id) { status } }";
    let create =
        json!({ "input": { "name": "Mine", "prefix": "fp", "count": 1, "badgeIds": [badge] } });

    // Only codes.view: reads, changes nothing.
    let viewer = w.staff("1102", &["codes.view"]).await;
    let r = w.gql(&viewer, BATCH, json!({ "id": id })).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&viewer, CODES, json!({ "b": id })).await;
    assert_eq!(r["data"]["redeemCodes"]["total"], 2, "{r}");
    assert_eq!(
        code(&w.gql(&viewer, CREATE, create.clone()).await),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(&viewer, disable, json!({ "id": id })).await),
        "forbidden"
    );

    // Only codes.create: makes a batch and sees batches, can't disable.
    let creator = w.staff("1103", &["codes.create"]).await;
    let r = w.gql(&creator, CREATE, create).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&creator, BATCH, json!({ "id": id })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        code(&w.gql(&creator, disable, json!({ "id": id })).await),
        "forbidden"
    );

    // Only codes.disable: disables, can't make a batch.
    let disabler = w.staff("1104", &["codes.disable"]).await;
    let r = w.gql(&disabler, disable, json!({ "id": id })).await;
    assert_eq!(r["data"]["disableCodeBatch"]["status"], "DISABLED", "{r}");
    let create =
        json!({ "input": { "name": "Nope", "prefix": "fp", "count": 1, "badgeIds": [badge] } });
    assert_eq!(code(&w.gql(&disabler, CREATE, create).await), "forbidden");
    w.db.close().await;
}

#[tokio::test]
async fn codes_reveal_shows_codes_made_with_a_key() {
    let Some(w) = World::with_key(false, Some([0x42; 32])).await else {
        return;
    };
    let maker = w.staff("1201", &["codes.manage"]).await;
    let badge = w.badge("Reveal").await;
    let (id, made, _) = w
        .batch(
            &maker,
            json!({ "name": "Reveal", "prefix": "", "count": 3, "badgeIds": [badge] }),
        )
        .await;
    let r = w
        .gql(
            &maker,
            CREATE,
            json!({ "input": { "name": "Flag", "prefix": "", "count": 1, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(r["data"]["createCodeBatch"]["revealable"], true, "{r}");
    // Listed as revealable; the code itself is still not in the list.
    let listed = w.gql(&maker, CODES, json!({ "b": id })).await;
    let items = listed["data"]["redeemCodes"]["items"].as_array().unwrap();
    assert!(items.iter().all(|c| c["revealable"] == true), "{listed}");
    assert!(!listed.to_string().contains(&made[0]));

    // codes.manage alone doesn't reveal.
    assert_eq!(
        code(&w.gql(&maker, REVEAL, json!({ "b": id })).await),
        "forbidden"
    );

    // codes.reveal alone: sees the batch and every code in full, in the list's order.
    let revealer = w.staff("1202", &["codes.reveal"]).await;
    let r = w.gql(&revealer, BATCH, json!({ "id": id })).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&revealer, REVEAL, json!({ "b": id })).await;
    assert!(r["errors"].is_null(), "{r}");
    let page = &r["data"]["revealRedeemCodes"];
    assert_eq!(page["total"], 3);
    let shown: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["code"].as_str().expect("a code"))
        .collect();
    let mut sorted_made: Vec<&str> = made.iter().map(String::as_str).collect();
    let mut sorted_shown = shown.clone();
    sorted_made.sort_unstable();
    sorted_shown.sort_unstable();
    assert_eq!(sorted_shown, sorted_made);
    for (c, listed) in page["items"].as_array().unwrap().iter().zip(items) {
        assert_eq!(c["id"], listed["id"]);
        assert!(
            listed["hint"]
                .as_str()
                .unwrap()
                .ends_with(&c["code"].as_str().unwrap()[6..])
        );
    }
    // Audited, without the codes.
    let mut conn = w.db.conn().await;
    let after: Value = sqlx::query_scalar(
        "SELECT after_json FROM audit_log WHERE action = 'code_batch.codes_revealed' AND target_id = $1",
    )
    .bind(&id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(after["shown"], 3);
    assert!(!after.to_string().contains(&made[0]));
    drop(conn);

    // A custom code isn't sealed: its hint is the code.
    let (cid, _, _) = w
        .batch(
            &maker,
            json!({ "name": "Own", "prefix": "", "code": "reveal42", "count": 1, "badgeIds": [badge] }),
        )
        .await;
    let r = w.gql(&revealer, REVEAL, json!({ "b": cid })).await;
    assert!(
        r["data"]["revealRedeemCodes"]["items"][0]["code"].is_null(),
        "{r}"
    );
    assert_eq!(
        r["data"]["revealRedeemCodes"]["items"][0]["hint"],
        "REVEAL42"
    );

    // A code sealed before is still redeemed by its hash.
    let fan = w.user("1203").await;
    assert!(w.redeem(&fan, &made[0].to_lowercase()).await["errors"].is_null());

    // An unknown batch.
    let none = ids::to_text(ids::new_id());
    assert_eq!(
        code(&w.gql(&revealer, REVEAL, json!({ "b": none })).await),
        "not_found"
    );
    w.db.close().await;
}

#[tokio::test]
async fn without_a_key_codes_stay_hash_only() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let maker = w.staff("1301", &["codes.manage"]).await;
    let badge = w.badge("NoKey").await;
    let (id, _, _) = w
        .batch(
            &maker,
            json!({ "name": "No key", "prefix": "", "count": 2, "badgeIds": [badge] }),
        )
        .await;
    let r = w
        .gql(
            &maker,
            CREATE,
            json!({ "input": { "name": "Flag", "prefix": "", "count": 1, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(r["data"]["createCodeBatch"]["revealable"], false, "{r}");
    let listed = w.gql(&maker, CODES, json!({ "b": id })).await;
    let items = listed["data"]["redeemCodes"]["items"].as_array().unwrap();
    assert!(items.iter().all(|c| c["revealable"] == false), "{listed}");
    let revealer = w.staff("1302", &["codes.reveal"]).await;
    assert_eq!(
        code(&w.gql(&revealer, REVEAL, json!({ "b": id })).await),
        "reveal_unavailable"
    );
    // Still forbidden first for someone without the permission.
    assert_eq!(
        code(&w.gql(&maker, REVEAL, json!({ "b": id })).await),
        "forbidden"
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_batch_makes_codes_that_clash_with_existing_ones_again() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let maker = w.staff("1301", &["codes.manage"]).await;
    let badge = w.badge("Clash").await;
    // A code there is already.
    w.batch(
        &maker,
        json!({ "name": "Old", "prefix": "", "code": "CLASH777", "count": 1, "badgeIds": [badge] }),
    )
    .await;
    let mut conn = w.db.conn().await;
    // The generator draws the taken code first (in any spelling), then fresh ones: only the clash is made again.
    let mut drawn = vec!["clash777", "NEWONE22", "NEWONE33", "NEWONE44"].into_iter();
    let made = cyex_tv_api::codes::fresh_codes_with(&mut conn, 3, || {
        drawn.next().unwrap_or("NEWONE99").to_owned()
    })
    .await
    .expect("fresh codes");
    assert_eq!(made, ["NEWONE22", "NEWONE33", "NEWONE44"]);
    // A generator that only clashes gives up after its rounds, as code_taken.
    let err = cyex_tv_api::codes::fresh_codes_with(&mut conn, 2, || "CLASH777".to_owned())
        .await
        .unwrap_err();
    assert_eq!(err.code, "code_taken");
    drop(conn);
    // A custom code that clashes still says so.
    let r = w
        .gql(
            &maker,
            CREATE,
            json!({ "input": { "name": "Again", "prefix": "", "code": "clash777", "count": 1, "badgeIds": [badge] } }),
        )
        .await;
    assert_eq!(code(&r), "code_taken");
    assert!(r.to_string().contains("That code exists already"), "{r}");
}

#[tokio::test]
async fn a_revoked_batch_can_be_deleted_and_what_it_gave_stays() {
    let Some(w) = World::with_key(false, None).await else {
        return;
    };
    let maker = w.staff("1401", &["codes.manage"]).await;
    let cleaner = w.staff("1402", &["codes.delete"]).await;
    let fan = w.staff("1403", &[]).await;
    let badge = w.badge("Kept").await;
    let (id, codes, _) = w
        .batch(
            &maker,
            json!({ "name": "Old", "prefix": "", "count": 3, "badgeIds": [badge] }),
        )
        .await;
    let r = w.redeem(&fan, &codes[0]).await;
    assert!(r["errors"].is_null(), "{r}");

    let delete = "mutation($id: String!) { deleteCodeBatch(id: $id) }";
    let disable = "mutation($id: String!) { disableCodeBatch(id: $id) { status } }";
    // Its own permission: codes.manage isn't enough. And only once it is revoked.
    let r = w.gql(&maker, delete, json!({ "id": id })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(&cleaner, delete, json!({ "id": id })).await;
    assert_eq!(code(&r), "codes_active", "{r}");
    let r = w.gql(&maker, disable, json!({ "id": id })).await;
    assert!(r["errors"].is_null(), "{r}");

    // A checkout that holds a code blocks it, also just after it ran out.
    w.sql(
        "INSERT INTO code_redemptions (code_id, account_id, status, held_until)
         SELECT max(c.id::text)::uuid, (SELECT id FROM accounts LIMIT 1), 'pending', now() - interval '1 hour'
           FROM redeem_codes c WHERE c.batch_id = $1 AND c.uses = 0",
        &id,
    )
    .await;
    let r = w.gql(&cleaner, delete, json!({ "id": id })).await;
    assert_eq!(code(&r), "codes_in_checkout", "{r}");
    w.sql(
        "UPDATE code_redemptions SET status = 'canceled', held_until = NULL
          WHERE status = 'pending' AND code_id IN (SELECT id FROM redeem_codes WHERE batch_id = $1)",
        &id,
    )
    .await;

    // The badge as if it had been bought first: the redeemed use still keeps it after the delete.
    w.sql(
        "UPDATE badge_entitlements SET source = 'purchase' WHERE badge_id = $1",
        &badge,
    )
    .await;
    let r = w.gql(&cleaner, delete, json!({ "id": id })).await;
    assert_eq!(r["data"]["deleteCodeBatch"], true, "{r}");
    let r = w.gql(&cleaner, delete, json!({ "id": id })).await;
    assert_eq!(code(&r), "not_found", "{r}");
    assert_eq!(code(&w.redeem(&fan, &codes[1]).await), "bad_code");
    let mut conn = w.db.conn().await;
    let (codes, uses, kept, audited): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM redeem_codes), (SELECT count(*) FROM code_redemptions),
                (SELECT count(*) FROM badge_entitlements WHERE account_id = $1 AND source = 'code'),
                (SELECT count(*) FROM audit_log WHERE action = 'code_batch.deleted')",
    )
    .bind(fan.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!((codes, uses, kept, audited), (0, 0, 1, 1));
    drop(conn);
    w.db.close().await;
}
