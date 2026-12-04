//! Event gift goals (ADR 0053) through the real router against a real Postgres: who may manage
//! goals, unlocking at the threshold (anonymous gifts count, a year is 12), a refund taking back
//! only what `gift_goal` gave, a goal made after the gifts, the public and own reads, and
//! recounts side by side. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it).

mod common;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, NewImage, PaintFields};
use cyex_tv_db::ids;
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::subscription_gifts::{self as gifts, Kind, NewGift, Paid};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40002,
);

struct World {
    db: TestDb,
    app: Router,
}

struct User {
    id: Uuid,
    token: String,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const GOALS: &str = "query($e: String!) { eventGiftGoals(eventId: $e) { id giftsNeeded reached note items { kind id name } } }";
const CREATE: &str = "mutation($e: String!, $i: EventGiftGoalInput!) {
    createEventGiftGoal(eventId: $e, input: $i) { id giftsNeeded reached items { id } } }";
const UPDATE: &str = "mutation($id: String!, $i: EventGiftGoalInput!) {
    updateEventGiftGoal(id: $id, input: $i) { id giftsNeeded reached } }";
const DELETE: &str = "mutation($id: String!) { deleteEventGiftGoal(id: $id) }";
const PROGRESS: &str = "query($e: String!) { myEventGiftProgress(eventId: $e) { gifts goals { goalId giftsNeeded gifts reached } } }";
const PUBLIC: &str = "query($s: String!) { event(slug: $s) { giftGoals { giftsNeeded countsFrom countsUntil cosmetics { kind name } } } }";

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_cdn_url("https://cdn.example.test");
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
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

    async fn get(&self, path: &str) -> Value {
        let mut request = Request::get(path).body(Body::empty()).unwrap();
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn sql(&self, query: &str, id: Uuid) {
        let mut conn = self.db.conn().await;
        sqlx::query(query)
            .bind(id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }

    async fn badge(&self, name: &str) -> String {
        let mut conn = self.db.conn().await;
        let mut sha = [0u8; 32];
        sha[..16].copy_from_slice(ids::new_id().as_bytes());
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

impl World {
    async fn event(&self, slug: &str) -> String {
        let mut conn = self.db.conn().await;
        let row = cyex_tv_db::events::create(
            &mut conn,
            &cyex_tv_db::events::NewEvent {
                slug,
                title: slug,
                description: "",
                banner_image_id: None,
                claim_from: None,
                claim_until: None,
                claim_role_id: None,
                capacity: 10,
                created_by: None,
            },
            &[],
        )
        .await
        .unwrap();
        sqlx::query("UPDATE events SET state = 'live' WHERE id = $1")
            .bind(row.id)
            .execute(&mut *conn)
            .await
            .unwrap();
        ids::to_text(row.id)
    }

    /// A paid gift (anonymous), paid `days_ago` days ago. Returns its ID.
    async fn paid_gift(&self, buyer: Uuid, to: Uuid, kind: Kind, days_ago: i32) -> Uuid {
        let mut conn = self.db.conn().await;
        let id = ids::new_id();
        gifts::insert(
            &mut conn,
            NewGift {
                id,
                buyer,
                recipient: to,
                kind,
                anonymous: true,
                product_id: "prod_test_gift",
                checkout_id: &format!("checkout_goal_{id}"),
                checkout_url: None,
                checkout_expires_at: None,
                currency: Some("USD"),
            },
        )
        .await
        .unwrap();
        gifts::settle(
            &mut conn,
            id,
            "paid",
            Paid {
                polar_order_id: &format!("order_goal_{id}"),
                amount_cents: Some(399),
                currency: Some("USD"),
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE subscription_gifts SET paid_at = now() - make_interval(days => $2) WHERE id = $1")
            .bind(id)
            .bind(days_ago)
            .execute(&mut *conn)
            .await
            .unwrap();
        id
    }

    /// What the payment code does after a gift changes, in its own transaction.
    async fn recount(&self, buyer: Uuid) {
        let mut tx = self.db.pool.begin().await.unwrap();
        cyex_tv_api::event_gift_goals::recount(&mut tx, buyer)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    async fn source(&self, account: Uuid, badge: &str) -> Option<String> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(
            "SELECT source FROM badge_entitlements WHERE account_id = $1 AND badge_id = $2",
        )
        .bind(account)
        .bind(ids::from_text(badge).unwrap())
        .fetch_optional(&mut *conn)
        .await
        .unwrap()
    }
}

fn input(needed: u32, items: &[&str]) -> Value {
    let items: Vec<Value> = items
        .iter()
        .map(|id| json!({ "kind": "BADGE", "id": id }))
        .collect();
    let from = chrono::Utc::now() - Duration::days(10);
    json!({
        "giftsNeeded": needed,
        "countsFrom": from.to_rfc3339(),
        "countsUntil": (from + Duration::days(30)).to_rfc3339(),
        "note": "test",
        "items": items,
    })
}

#[tokio::test]
async fn only_event_managers_manage_goals_and_input_is_checked() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w.staff("901", &["events.manage"]).await;
    let plain = w.user("902").await;
    let event = w.event("checks").await;
    let (a, b) = (w.badge("Goal A").await, w.badge("Goal B").await);

    assert_eq!(
        code(&w.gql(&plain, GOALS, json!({ "e": event })).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&plain, CREATE, json!({ "e": event, "i": input(3, &[&a]) }))
                .await
        ),
        "forbidden"
    );
    let r = w
        .gql(&staff, CREATE, json!({ "e": event, "i": input(3, &[&a]) }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let goal = r["data"]["createEventGiftGoal"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Out of range, a backwards window, the same number again, a cosmetic in another goal.
    for bad in [0, 1001] {
        let r = w
            .gql(&staff, CREATE, json!({ "e": event, "i": input(bad, &[]) }))
            .await;
        assert_eq!(code(&r), "bad_goal", "{r}");
    }
    let mut backwards = input(5, &[]);
    backwards["countsUntil"] = backwards["countsFrom"].clone();
    assert_eq!(
        code(
            &w.gql(&staff, CREATE, json!({ "e": event, "i": backwards }))
                .await
        ),
        "bad_goal"
    );
    assert_eq!(
        code(
            &w.gql(&staff, CREATE, json!({ "e": event, "i": input(3, &[&b]) }))
                .await
        ),
        "goal_taken"
    );
    assert_eq!(
        code(
            &w.gql(&staff, CREATE, json!({ "e": event, "i": input(6, &[&a]) }))
                .await
        ),
        "cosmetic_in_goal"
    );
    let r = w.gql(&staff, GOALS, json!({ "e": event })).await;
    assert_eq!(
        r["data"]["eventGiftGoals"].as_array().unwrap().len(),
        1,
        "{r}"
    );
    // Update and delete need the permission too.
    assert_eq!(
        code(
            &w.gql(&plain, UPDATE, json!({ "id": goal, "i": input(4, &[&a]) }))
                .await
        ),
        "forbidden"
    );
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "id": goal, "i": input(4, &[&a, &b]) }),
        )
        .await;
    assert_eq!(r["data"]["updateEventGiftGoal"]["giftsNeeded"], 4, "{r}");
    assert_eq!(
        code(&w.gql(&plain, DELETE, json!({ "id": goal })).await),
        "forbidden"
    );
    let r = w.gql(&staff, DELETE, json!({ "id": goal })).await;
    assert_eq!(r["data"]["deleteEventGiftGoal"], true, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn unlocks_at_the_threshold_and_a_refund_takes_back_only_gift_goal() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w.staff("911", &["events.manage"]).await;
    let buyer = w.user("912").await;
    let to = w.user("913").await;
    let event = w.event("unlock").await;
    let (mine, held) = (w.badge("Mine").await, w.badge("Held").await);
    let r = w
        .gql(
            &staff,
            CREATE,
            json!({ "e": event, "i": input(12, &[&mine, &held]) }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    // A staff grant of one of them beforehand: the goal leaves it alone.
    {
        let mut conn = w.db.conn().await;
        cosmetics::grant(
            &mut conn,
            CosmeticKind::Badge,
            buyer.id,
            ids::from_text(&held).unwrap(),
            "grant",
            None,
            None,
        )
        .await
        .unwrap();
    }
    // 11 months: not yet. Anonymous gifts count (every test gift is anonymous).
    for _ in 0..11 {
        w.paid_gift(buyer.id, to.id, Kind::Month, 1).await;
    }
    w.recount(buyer.id).await;
    assert_eq!(w.source(buyer.id, &mine).await, None);
    let r = w.gql(&buyer, PROGRESS, json!({ "e": event })).await;
    assert_eq!(r["data"]["myEventGiftProgress"]["gifts"], 11, "{r}");
    assert_eq!(
        r["data"]["myEventGiftProgress"]["goals"][0]["reached"],
        false
    );
    // One more month reaches it.
    w.paid_gift(buyer.id, to.id, Kind::Month, 1).await;
    w.recount(buyer.id).await;
    assert_eq!(
        w.source(buyer.id, &mine).await.as_deref(),
        Some("gift_goal")
    );
    assert_eq!(w.source(buyer.id, &held).await.as_deref(), Some("grant"));
    let r = w.gql(&staff, GOALS, json!({ "e": event })).await;
    assert_eq!(r["data"]["eventGiftGoals"][0]["reached"], 1, "{r}");
    // A year gift later, then the year is refunded and the months before still reach it.
    let year = w.paid_gift(buyer.id, to.id, Kind::Year, 1).await;
    w.recount(buyer.id).await;
    {
        let mut conn = w.db.conn().await;
        gifts::mark_refunded(&mut conn, year).await.unwrap();
    }
    w.recount(buyer.id).await;
    assert_eq!(
        w.source(buyer.id, &mine).await.as_deref(),
        Some("gift_goal")
    );
    // Refund one more month: 11 left, below the goal. Only the gift_goal row goes.
    {
        let mut conn = w.db.conn().await;
        let one: Uuid = sqlx::query_scalar(
            "SELECT id FROM subscription_gifts WHERE buyer_id = $1 AND status = 'paid' LIMIT 1",
        )
        .bind(buyer.id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        gifts::mark_refunded(&mut conn, one).await.unwrap();
    }
    w.recount(buyer.id).await;
    assert_eq!(w.source(buyer.id, &mine).await, None);
    assert_eq!(w.source(buyer.id, &held).await.as_deref(), Some("grant"));
    let r = w.gql(&staff, GOALS, json!({ "e": event })).await;
    assert_eq!(r["data"]["eventGiftGoals"][0]["reached"], 0, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_goal_made_after_the_gifts_gives_at_once_and_the_public_page_shows_no_counts() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w.staff("921", &["events.manage"]).await;
    let buyer = w.user("922").await;
    let to = w.user("923").await;
    let event = w.event("late").await;
    let badge = w.badge("Late").await;
    w.paid_gift(buyer.id, to.id, Kind::Year, 2).await;
    // The goal is made after the gift: creating it recounts the buyers.
    let r = w
        .gql(
            &staff,
            CREATE,
            json!({ "e": event, "i": input(12, &[&badge]) }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["createEventGiftGoal"]["reached"], 1, "{r}");
    assert_eq!(
        w.source(buyer.id, &badge).await.as_deref(),
        Some("gift_goal")
    );
    // Anyone reads the goals: what they unlock, never counts or names.
    let r = w.gql(&to, PUBLIC, json!({ "s": "late" })).await;
    let goals = &r["data"]["event"]["giftGoals"];
    assert_eq!(goals.as_array().unwrap().len(), 1, "{r}");
    assert_eq!(goals[0]["giftsNeeded"], 12);
    assert_eq!(goals[0]["cosmetics"][0]["name"], "Late");
    let asked = w
        .gql(
            &to,
            "{ event(slug: \"late\") { giftGoals { reached } } }",
            json!({}),
        )
        .await;
    assert!(!asked["errors"].is_null(), "reached is staff only: {asked}");
    // Nobody else sees the buyer's progress as theirs.
    let r = w.gql(&to, PROGRESS, json!({ "e": event })).await;
    assert_eq!(r["data"]["myEventGiftProgress"]["gifts"], 0, "{r}");
    // Making it harder than the buyer reached takes it back.
    let goal = r_id(&w.gql(&staff, GOALS, json!({ "e": event })).await);
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "id": goal, "i": input(13, &[&badge]) }),
        )
        .await;
    assert_eq!(r["data"]["updateEventGiftGoal"]["reached"], 0, "{r}");
    assert_eq!(w.source(buyer.id, &badge).await, None);
    w.db.close().await;
}

fn r_id(r: &Value) -> String {
    r["data"]["eventGiftGoals"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn recounts_side_by_side_give_once() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w.staff("931", &["events.manage"]).await;
    let buyer = w.user("932").await;
    let to = w.user("933").await;
    let event = w.event("race").await;
    let badge = w.badge("Race").await;
    let r = w
        .gql(
            &staff,
            CREATE,
            json!({ "e": event, "i": input(1, &[&badge]) }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    w.paid_gift(buyer.id, to.id, Kind::Month, 1).await;
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let pool = w.db.pool.clone();
        let id = buyer.id;
        tasks.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            cyex_tv_api::event_gift_goals::recount(&mut tx, id)
                .await
                .unwrap();
            tx.commit().await.unwrap();
        }));
    }
    for t in tasks {
        t.await.unwrap();
    }
    assert_eq!(
        w.source(buyer.id, &badge).await.as_deref(),
        Some("gift_goal")
    );
    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE account_id = $1 AND kind = 'cosmetic.granted'",
    )
    .bind(buyer.id)
    .fetch_one(&mut *w.db.conn().await)
    .await
    .unwrap();
    assert_eq!(told, 1, "told once");
    w.db.close().await;
}
