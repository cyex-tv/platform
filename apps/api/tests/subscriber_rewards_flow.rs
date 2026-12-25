//! Subscriber rewards (ADR 0050) through the real router against a real Postgres: who may define
//! and who may run, a code's days giving at once, and the public reads (GraphQL `userCosmetics`
//! and REST `/v1/cosmetics/users`) not showing a worn reward cosmetic while the account has no
//! running subscription, and showing it again on resubscribe. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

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

const CREATE: &str = "mutation($input: SubscriberRewardInput!) {
    createSubscriberReward(input: $input) { id minMonths state launchedAt items { kind id name } } }";
const BOARD: &str = "{ subscriberRewards { subscribers waiting nextRunAt openRun { id state } rewards { id minMonths state holders waiting } runs { id } } }";
const RUN: &str = "mutation { runSubscriberRewards { id trigger state } }";
const PUSH: &str =
    "mutation($id: String!) { pushSubscriberReward(id: $id) { id trigger state rewardId } }";
const MINE: &str = "{ myCosmetics { badgeId paintId subscribed lockedBadgeIds lockedPaintIds rewardBadgeIds rewardPaintIds } }";
const REDEEM: &str = "mutation($code: String!) { redeemCode(code: $code) { subscriptionDays } }";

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

    /// Finishes the queued run as the worker would.
    async fn work(&self) {
        let mut conn = self.db.conn().await;
        let run = cyex_tv_db::subscriber_rewards::open_run(&mut conn)
            .await
            .unwrap()
            .expect("a queued run");
        drop(conn);
        cyex_tv_db::subscriber_rewards::execute(&self.db.pool, run.id, true)
            .await
            .unwrap()
            .expect("it ran");
    }
}

#[tokio::test]
async fn defining_and_running_are_separate_permissions() {
    let Some(w) = World::new().await else {
        return;
    };
    let definer = w.staff("801", &["cosmetics.subscriber_rewards"]).await;
    let runner = w.staff("802", &["cosmetics.subscriber_run"]).await;
    let plain = w.user("803").await;
    let badge = w.badge("Month one").await;
    let input =
        json!({ "minMonths": 1, "items": [{ "kind": "BADGE", "id": badge }], "launch": "DRAFT" });

    // Plain accounts see and do nothing.
    assert_eq!(code(&w.gql(&plain, BOARD, json!({})).await), "forbidden");
    assert_eq!(
        code(&w.gql(&plain, CREATE, json!({ "input": input })).await),
        "forbidden"
    );
    // The runner sees the board but can't define.
    let r = w.gql(&runner, BOARD, json!({})).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        code(&w.gql(&runner, CREATE, json!({ "input": input })).await),
        "forbidden"
    );
    // The definer defines but can't run.
    let r = w.gql(&definer, CREATE, json!({ "input": input })).await;
    assert!(r["errors"].is_null(), "{r}");
    let step = r["data"]["createSubscriberReward"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(r["data"]["createSubscriberReward"]["state"], "DRAFT");
    assert_eq!(code(&w.gql(&definer, RUN, json!({})).await), "forbidden");
    // Pushing a draft launches it, which the runner alone may not do.
    assert_eq!(
        code(&w.gql(&runner, PUSH, json!({ "id": step })).await),
        "forbidden"
    );
    // Same step twice, the same badge twice: refused with their own codes.
    let r = w.gql(&definer, CREATE, json!({ "input": input })).await;
    assert_eq!(code(&r), "months_taken");
    let other = json!({ "minMonths": 3, "items": [{ "kind": "BADGE", "id": badge }] });
    assert_eq!(
        code(&w.gql(&definer, CREATE, json!({ "input": other })).await),
        "cosmetic_in_reward"
    );
    // A launch time in the past is refused.
    let past =
        json!({ "minMonths": 6, "items": [], "launch": "AT", "launchAt": "2020-01-01T00:00:00Z" });
    assert_eq!(
        code(&w.gql(&definer, CREATE, json!({ "input": past })).await),
        "bad_time"
    );

    // The runner runs; a second request while it is open is refused.
    let r = w.gql(&runner, RUN, json!({})).await;
    assert_eq!(r["data"]["runSubscriberRewards"]["state"], "QUEUED", "{r}");
    assert_eq!(
        code(&w.gql(&runner, RUN, json!({})).await),
        "reward_run_busy"
    );
    let r = w.gql(&runner, BOARD, json!({})).await;
    assert_eq!(r["data"]["subscriberRewards"]["openRun"]["state"], "QUEUED");
    w.work().await;
    let r = w.gql(&runner, BOARD, json!({})).await;
    assert!(r["data"]["subscriberRewards"]["openRun"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_code_gives_at_once_and_public_reads_hide_a_locked_pick() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .staff(
            "901",
            &[
                "cosmetics.subscriber_rewards",
                "cosmetics.subscriber_run",
                "codes.manage",
                "subscriptions.grant",
            ],
        )
        .await;
    let fan = w.user("902").await;
    let badge = w.badge("Welcome").await;
    let r = w
        .gql(
            &staff,
            CREATE,
            json!({ "input": { "minMonths": 0, "items": [{ "kind": "BADGE", "id": badge }], "launch": "NOW" } }),
        )
        .await;
    assert_eq!(r["data"]["createSubscriberReward"]["state"], "LIVE", "{r}");

    // A code with days: the reward comes with the redeem, no run needed.
    let r = w
        .gql(
            &staff,
            "mutation($input: CodeBatchInput!) { createCodeBatch(input: $input) { codes } }",
            json!({ "input": { "name": "Days", "prefix": "", "count": 1, "subscriptionDays": 30, "skipCheckout": true } }),
        )
        .await;
    let c = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w.gql(&fan, REDEEM, json!({ "code": c })).await;
    assert!(r["errors"].is_null(), "{r}");
    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(
        mine["data"]["myCosmetics"]["rewardBadgeIds"][0],
        badge.as_str(),
        "{mine}"
    );
    assert_eq!(
        mine["data"]["myCosmetics"]["lockedBadgeIds"],
        json!([]),
        "{mine}"
    );
    let r = w
        .gql(
            &fan,
            "mutation($b: String) { selectCosmetics(badgeId: $b) { badgeId } }",
            json!({ "b": badge }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let shown = w.get("/v1/cosmetics/users?platform=twitch&ids=902").await;
    assert_eq!(shown["users"][0]["badge_id"], badge.as_str(), "{shown}");

    // The period ends: kept, locked, not shown anywhere public, not pickable.
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '40 days', ends_at = now() - interval '1 minute' WHERE account_id = $1",
        fan.id,
    )
    .await;
    let mine = w.gql(&fan, MINE, json!({})).await;
    let owned = &mine["data"]["myCosmetics"];
    assert_eq!(owned["lockedBadgeIds"][0], badge.as_str(), "{mine}");
    assert!(owned["badgeId"].is_null(), "{mine}");
    let gql_users = w
        .gql(
            &fan,
            "{ userCosmetics(platform: TWITCH, userIds: [\"902\"]) { platformUserId badgeId } }",
            json!({}),
        )
        .await;
    assert_eq!(gql_users["data"]["userCosmetics"], json!([]), "{gql_users}");
    // A fresh URL, so no cached answer is read.
    let shown = w
        .get("/v1/cosmetics/users?platform=twitch&ids=902,903")
        .await;
    assert_eq!(shown["users"], json!([]), "{shown}");
    let r = w
        .gql(
            &fan,
            "mutation($b: String) { selectCosmetics(badgeId: $b) { badgeId } }",
            json!({ "b": badge }),
        )
        .await;
    assert_eq!(code(&r), "subscription_required");

    // Subscribing again shows the stored pick at once.
    w.sql(
        "UPDATE account_subscriptions SET ends_at = now() + interval '10 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    let shown = w
        .get("/v1/cosmetics/users?platform=twitch&ids=902,904")
        .await;
    assert_eq!(shown["users"][0]["badge_id"], badge.as_str(), "{shown}");
    w.db.close().await;
}

#[tokio::test]
async fn a_lapsed_pick_never_reaches_the_event_or_the_public_audit() {
    let Some(w) = World::new().await else {
        return;
    };
    let fan = w.user("950").await;
    let badge = w.badge("Kept").await;
    let paint = w.paint("Bought").await;
    {
        let mut conn = w.db.conn().await;
        let b = ids::from_text(&badge).unwrap();
        let p = ids::from_text(&paint).unwrap();
        cosmetics::grant(
            &mut conn,
            CosmeticKind::Badge,
            fan.id,
            b,
            "subscriber",
            None,
            None,
        )
        .await
        .unwrap();
        cosmetics::grant(
            &mut conn,
            CosmeticKind::Paint,
            fan.id,
            p,
            "grant",
            None,
            None,
        )
        .await
        .unwrap();
        // The badge was picked while subscribed; there is no running period now.
        cosmetics::select(&mut conn, fan.id, Some(b), None)
            .await
            .unwrap();
    }
    // Changing only the paint: the locked badge must not go out with it.
    let r = w
        .gql(
            &fan,
            "mutation($p: String) { selectCosmetics(paintId: $p) { badgeId paintId } }",
            json!({ "p": paint }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let mut conn = w.db.conn().await;
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events_outbox WHERE type = 'user.cosmetics_updated' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(payload["badge_id"].is_null(), "{payload}");
    assert_eq!(payload["paint_id"], paint.as_str(), "{payload}");
    let after: Value = sqlx::query_scalar(
        "SELECT after_json FROM audit_log WHERE action = 'cosmetics.selected' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(after["badge_id"].is_null(), "{after}");
    assert_eq!(after["paint_id"], paint.as_str(), "{after}");
    drop(conn);
    w.db.close().await;
}

const TIMED: &str = "mutation($input: SubscriberRewardInput!) {
    createSubscriberReward(input: $input) { id minMonths state endsAt } }";
const END: &str = "mutation($id: String!) { endSubscriberReward(id: $id) { id state endsAt } }";

#[tokio::test]
async fn a_step_gives_only_inside_its_window_and_can_be_replaced() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .staff(
            "951",
            &[
                "cosmetics.subscriber_rewards",
                "cosmetics.subscriber_run",
                "codes.manage",
                "subscriptions.grant",
            ],
        )
        .await;
    let fan = w.user("952").await;
    let november = w.badge("November").await;
    let december = w.badge("December").await;
    let january = w.badge("January").await;
    let soon = (chrono::Utc::now() + Duration::days(20)).to_rfc3339();

    // An end in the past, or a draft replacing a step, is refused.
    let past = json!({ "minMonths": 0, "items": [], "launch": "NOW",
        "end": "AT", "endsAt": "2020-01-01T00:00:00Z" });
    assert_eq!(
        code(&w.gql(&staff, TIMED, json!({ "input": past })).await),
        "bad_end_time"
    );

    // A timed step, ended now: listed as ended, never pushed, gives nothing.
    let r = w
        .gql(
            &staff,
            TIMED,
            json!({ "input": { "minMonths": 0, "items": [{ "kind": "BADGE", "id": november }],
                "launch": "NOW", "end": "AT", "endsAt": soon } }),
        )
        .await;
    assert_eq!(r["data"]["createSubscriberReward"]["state"], "LIVE", "{r}");
    assert!(r["data"]["createSubscriberReward"]["endsAt"].is_string());
    let old = r["data"]["createSubscriberReward"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w.gql(&staff, END, json!({ "id": old })).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&staff, BOARD, json!({})).await;
    let rewards = r["data"]["subscriberRewards"]["rewards"]
        .as_array()
        .unwrap();
    assert!(
        rewards
            .iter()
            .any(|s| s["id"] == old.as_str() && s["state"] == "ENDED"),
        "{r}"
    );
    assert_eq!(
        code(&w.gql(&staff, PUSH, json!({ "id": old })).await),
        "reward_ended"
    );

    // An open step, then one that replaces it from now on.
    let r = w
        .gql(
            &staff,
            TIMED,
            json!({ "input": { "minMonths": 0, "items": [{ "kind": "BADGE", "id": december }],
                "launch": "NOW" } }),
        )
        .await;
    let running = r["data"]["createSubscriberReward"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let draft = json!({ "minMonths": 0, "items": [], "launch": "DRAFT", "replacesId": running });
    assert_eq!(
        code(&w.gql(&staff, TIMED, json!({ "input": draft })).await),
        "bad_replaces"
    );
    let r = w
        .gql(
            &staff,
            TIMED,
            json!({ "input": { "minMonths": 0, "items": [{ "kind": "BADGE", "id": january }],
                "launch": "NOW", "replacesId": running } }),
        )
        .await;
    assert_eq!(r["data"]["createSubscriberReward"]["state"], "LIVE", "{r}");
    let r = w.gql(&staff, BOARD, json!({})).await;
    let rewards = r["data"]["subscriberRewards"]["rewards"]
        .as_array()
        .unwrap();
    assert!(
        rewards
            .iter()
            .any(|s| s["id"] == running.as_str() && s["state"] == "ENDED"),
        "{r}"
    );

    // Days from a code: only the step still giving gives.
    let r = w
        .gql(
            &staff,
            "mutation($input: CodeBatchInput!) { createCodeBatch(input: $input) { codes } }",
            json!({ "input": { "name": "Days", "prefix": "", "count": 1, "subscriptionDays": 30, "skipCheckout": true } }),
        )
        .await;
    let c = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w.gql(&fan, REDEEM, json!({ "code": c })).await;
    assert!(r["errors"].is_null(), "{r}");
    let mine = w.gql(&fan, MINE, json!({})).await;
    assert_eq!(
        mine["data"]["myCosmetics"]["rewardBadgeIds"],
        json!([january]),
        "{mine}"
    );
    w.db.close().await;
}

const UPDATE: &str = "mutation($id: String!, $input: SubscriberRewardInput!) {
    updateSubscriberReward(id: $id, input: $input) { id state endsAt } }";

impl World {
    async fn ended_audits(&self) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(
            "SELECT count(*) FROM audit_log WHERE action = 'subscriber_reward.ended'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn only_a_running_step_of_the_same_months_is_replaced() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .staff(
            "961",
            &["cosmetics.subscriber_rewards", "cosmetics.subscriber_run"],
        )
        .await;
    let soon = (chrono::Utc::now() + Duration::days(5)).to_rfc3339();
    let later = (chrono::Utc::now() + Duration::days(10)).to_rfc3339();
    let make = |input: Value| {
        let w = &w;
        let staff = &staff;
        async move { w.gql(staff, TIMED, json!({ "input": input })).await }
    };
    let id = |r: &Value| {
        r["data"]["createSubscriberReward"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    };

    // A running step of one month.
    let running = id(&make(json!({ "minMonths": 1, "items": [], "launch": "NOW" })).await);
    // Another audience can't replace it.
    let r =
        make(json!({ "minMonths": 2, "items": [], "launch": "NOW", "replacesId": running })).await;
    assert_eq!(code(&r), "bad_replaces", "{r}");
    // A draft and a step scheduled after the new one's start are not running.
    let draft = id(&make(json!({ "minMonths": 3, "items": [], "launch": "DRAFT" })).await);
    let r =
        make(json!({ "minMonths": 3, "items": [], "launch": "NOW", "replacesId": draft })).await;
    assert_eq!(code(&r), "bad_replaces", "{r}");
    let scheduled = id(&make(json!({ "minMonths": 4, "items": [],
        "launch": "AT", "launchAt": later }))
    .await);
    let r = make(json!({ "minMonths": 4, "items": [], "launch": "NOW", "replacesId": scheduled }))
        .await;
    assert_eq!(code(&r), "bad_replaces", "{r}");
    // An ended one isn't either.
    let ended = id(&make(json!({ "minMonths": 5, "items": [], "launch": "NOW" })).await);
    let r = w.gql(&staff, END, json!({ "id": ended })).await;
    assert!(r["errors"].is_null(), "{r}");
    let before = w.ended_audits().await;
    let r =
        make(json!({ "minMonths": 5, "items": [], "launch": "NOW", "replacesId": ended })).await;
    assert_eq!(code(&r), "bad_replaces", "{r}");

    // A step that already ends before the new one starts keeps its end, and no end is audited.
    let timed = id(&make(json!({ "minMonths": 6, "items": [], "launch": "NOW",
        "end": "AT", "endsAt": soon }))
    .await);
    let r = make(json!({ "minMonths": 6, "items": [], "launch": "AT",
        "launchAt": later, "replacesId": timed }))
    .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.ended_audits().await, before, "the end didn't change");

    // The same audience, running: replaced and audited.
    let r =
        make(json!({ "minMonths": 1, "items": [], "launch": "NOW", "replacesId": running })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.ended_audits().await, before + 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_kept_end_must_still_come_after_a_moved_start() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w.staff("962", &["cosmetics.subscriber_rewards"]).await;
    let start = (chrono::Utc::now() + Duration::days(2)).to_rfc3339();
    let end = (chrono::Utc::now() + Duration::days(5)).to_rfc3339();
    let late = (chrono::Utc::now() + Duration::days(9)).to_rfc3339();
    let r = w
        .gql(
            &staff,
            TIMED,
            json!({ "input": { "minMonths": 1, "items": [], "launch": "AT",
                "launchAt": start, "end": "AT", "endsAt": end } }),
        )
        .await;
    let id = r["data"]["createSubscriberReward"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    // Moving the launch past the end, the end left out: refused.
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "id": id, "input": { "minMonths": 1, "items": [],
                "launch": "AT", "launchAt": late } }),
        )
        .await;
    assert_eq!(code(&r), "bad_end_time", "{r}");
    // With a new end after it, fine.
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "id": id, "input": { "minMonths": 1, "items": [],
                "launch": "AT", "launchAt": late, "end": "NONE" } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

const HIDE: &str = "mutation($r: String!, $k: CosmeticKind!, $c: String!, $h: Boolean!) {
    setSubscriberRewardItemHidden(rewardId: $r, kind: $k, cosmeticId: $c, hidden: $h) {
        id items { kind id hiddenInHub } } }";
const PROGRESS: &str = "{ mySubscriberProgress { months steps nextStep reachedStep
    currentCosmetics { id hiddenInHub } reachedCosmetics { id } nextCosmetics { id } } }";

fn ids_of(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn hidden_items_stay_out_of_the_hub_lists_and_the_ladder_shows_two_steps() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .staff(
            "961",
            &[
                "cosmetics.subscriber_rewards",
                "codes.manage",
                "subscriptions.grant",
            ],
        )
        .await;
    let fan = w.user("962").await;
    let founder = w.badge("Founder").await;
    let welcome = w.badge("Welcome").await;
    let first = w.badge("First month").await;
    let third = w.badge("Third month").await;
    let third_secret = w.badge("Third secret").await;
    let create = |months: u32, items: &[&String]| {
        let list: Vec<Value> = items
            .iter()
            .map(|id| json!({ "kind": "BADGE", "id": id }))
            .collect();
        json!({ "input": { "minMonths": months, "items": list, "launch": "NOW" } })
    };
    let mut rewards = Vec::new();
    for (months, items) in [
        (0, vec![&founder, &welcome]),
        (1, vec![&first]),
        (3, vec![&third, &third_secret]),
    ] {
        let r = w.gql(&staff, CREATE, create(months, &items)).await;
        assert!(r["errors"].is_null(), "{r}");
        rewards.push(
            r["data"]["createSubscriberReward"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }

    // Only staff with the permission hide an item; one the reward doesn't hold isn't found.
    let hide = |r: &str, c: &String, h: bool| json!({ "r": r, "k": "BADGE", "c": c, "h": h });
    let denied = w.gql(&fan, HIDE, hide(&rewards[0], &founder, true)).await;
    assert_eq!(code(&denied), "forbidden", "{denied}");
    let missing = w.gql(&staff, HIDE, hide(&rewards[1], &founder, true)).await;
    assert_eq!(code(&missing), "not_found", "{missing}");
    for (reward, badge) in [(&rewards[0], &founder), (&rewards[2], &third_secret)] {
        let r = w.gql(&staff, HIDE, hide(reward, badge, true)).await;
        assert!(r["errors"].is_null(), "{r}");
        let items = r["data"]["setSubscriberRewardItemHidden"]["items"]
            .as_array()
            .unwrap();
        assert!(
            items
                .iter()
                .any(|i| i["id"] == badge.as_str() && i["hiddenInHub"] == true),
            "{r}"
        );
    }
    // Hiding it again changes nothing and writes no second audit row.
    let again = w.gql(&staff, HIDE, hide(&rewards[0], &founder, true)).await;
    assert!(again["errors"].is_null(), "{again}");
    let mut conn = w.db.conn().await;
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'subscriber_reward.item_hidden'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(audits, 2);

    // A subscriber 40 days in: month 2 by the steps' count (ADR 0061).
    let r = w
        .gql(
            &staff,
            "mutation($input: CodeBatchInput!) { createCodeBatch(input: $input) { codes } }",
            json!({ "input": { "name": "Days", "prefix": "", "count": 1, "subscriptionDays": 60, "skipCheckout": true } }),
        )
        .await;
    let c = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let r = w.gql(&fan, REDEEM, json!({ "code": c })).await;
    assert!(r["errors"].is_null(), "{r}");
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '40 days', ends_at = now() + interval '20 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    let p = w.gql(&fan, PROGRESS, json!({})).await;
    let p = &p["data"]["mySubscriberProgress"];
    assert_eq!(p["months"], 2, "{p}");
    assert_eq!(p["reachedStep"], 1, "{p}");
    assert_eq!(p["nextStep"], 3, "{p}");
    // This month: the every-subscriber reward without the hidden founder badge, and step 1.
    assert_eq!(
        ids_of(&p["currentCosmetics"]),
        vec![welcome.as_str(), first.as_str()],
        "{p}"
    );
    assert_eq!(ids_of(&p["reachedCosmetics"]), vec![first.as_str()], "{p}");
    assert_eq!(ids_of(&p["nextCosmetics"]), vec![third.as_str()], "{p}");

    // The reward itself still gives the hidden badge, and the board lists it, marked.
    let board = w
        .gql(
            &staff,
            "{ subscriberRewards { rewards { minMonths items { id hiddenInHub } } } }",
            json!({}),
        )
        .await;
    let step0 = board["data"]["subscriberRewards"]["rewards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["minMonths"] == 0)
        .unwrap();
    assert!(
        step0["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == founder.as_str() && i["hiddenInHub"] == true),
        "{board}"
    );

    // Showing it again brings it back, and a hidden item survives a save of the list.
    let r = w
        .gql(&staff, HIDE, hide(&rewards[0], &founder, false))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let p = w.gql(&fan, PROGRESS, json!({})).await;
    assert_eq!(
        ids_of(&p["data"]["mySubscriberProgress"]["currentCosmetics"]),
        vec![founder.as_str(), welcome.as_str(), first.as_str()],
        "{p}"
    );
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "id": rewards[2], "input": { "minMonths": 3,
                "items": [{ "kind": "BADGE", "id": third }, { "kind": "BADGE", "id": third_secret }] } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let p = w.gql(&fan, PROGRESS, json!({})).await;
    assert_eq!(
        ids_of(&p["data"]["mySubscriberProgress"]["nextCosmetics"]),
        vec![third.as_str()],
        "{p}"
    );
    w.db.close().await;
}

const PICK_FONT: &str =
    "mutation($f: String) { selectCosmetics(fontId: $f) { badgeId fontId canUseFonts } }";

#[tokio::test]
async fn subscribers_show_their_name_in_a_font() {
    let Some(w) = World::new().await else {
        return;
    };
    let fan = w.user("960").await;
    let badge = w.badge("Plain").await;
    w.sql(
        "INSERT INTO badge_entitlements (account_id, badge_id, source)
         SELECT $1, id, 'grant' FROM badges",
        fan.id,
    )
    .await;

    // The catalog lists the fonts for everyone, with their files.
    let fonts = w.get("/v1/cosmetics").await["fonts"].clone();
    let url = fonts[0]["url"].as_str().unwrap();
    assert!(
        url.starts_with("https://cdn.example.test/cosmetics/fonts/"),
        "{fonts}"
    );
    let font = fonts[1]["id"].as_str().unwrap().to_owned();

    // Without a subscription it can't be picked, and an unknown one never.
    let r = w.gql(&fan, PICK_FONT, json!({ "f": font })).await;
    assert_eq!(code(&r), "subscription_required", "{r}");
    w.sql(
        "INSERT INTO account_subscriptions (id, account_id, source, starts_at, ends_at)
         VALUES (gen_random_uuid(), $1, 'staff', now() - interval '1 day', now() + interval '10 days')",
        fan.id,
    )
    .await;
    let r = w.gql(&fan, PICK_FONT, json!({ "f": "comic" })).await;
    assert_eq!(code(&r), "not_found", "{r}");

    // Picked: chat clients see it, and hear of it.
    let r = w.gql(&fan, PICK_FONT, json!({ "f": font })).await;
    let mine = &r["data"]["selectCosmetics"];
    assert_eq!(mine["fontId"], font.as_str(), "{r}");
    assert_eq!(mine["canUseFonts"], true, "{r}");
    const USERS: &str = "/v1/cosmetics/users?platform=twitch&ids=960";
    let shown = w.get(USERS).await;
    assert_eq!(shown["users"][0]["font_id"], font.as_str(), "{shown}");
    let user = w.get("/v1/users/twitch/960").await;
    assert_eq!(user["font_id"], font.as_str(), "{user}");
    const EVENT: &str = "SELECT payload FROM events_outbox WHERE type = 'user.cosmetics_updated' ORDER BY id DESC LIMIT 1";
    let mut conn = w.db.conn().await;
    let payload: Value = sqlx::query_scalar(EVENT)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(payload["font_id"], font.as_str(), "{payload}");
    drop(conn);

    // Picking a badge leaves the font alone.
    let r = w
        .gql(
            &fan,
            "mutation($b: String) { selectCosmetics(badgeId: $b) { badgeId fontId } }",
            json!({ "b": badge }),
        )
        .await;
    let mine = &r["data"]["selectCosmetics"];
    assert_eq!(mine["badgeId"], badge.as_str(), "{r}");
    assert_eq!(mine["fontId"], font.as_str(), "{r}");

    // The subscription runs out: the name goes back to normal and the pick waits.
    w.sql(
        "UPDATE account_subscriptions SET ends_at = now() - interval '1 hour' WHERE account_id = $1",
        fan.id,
    )
    .await;
    let mut conn = w.db.conn().await;
    assert_eq!(
        cosmetics::font(&mut conn, fan.id).await.unwrap(),
        (Some(font.clone()), None)
    );
    let by_account = cosmetics::selections_for_accounts(&mut conn, &[fan.id])
        .await
        .unwrap();
    assert_eq!(by_account[0].3, None);
    // "All cosmetics" shows it without a subscription.
    drop(conn);
    w.sql(
        "UPDATE accounts SET all_cosmetics_at = now() WHERE id = $1",
        fan.id,
    )
    .await;
    let r = w.gql(&fan, PICK_FONT, json!({ "f": "" })).await;
    assert!(r["data"]["selectCosmetics"]["fontId"].is_null(), "{r}");
    let r = w.gql(&fan, PICK_FONT, json!({ "f": font })).await;
    assert_eq!(r["data"]["selectCosmetics"]["fontId"], font.as_str(), "{r}");
    w.db.close().await;
}
