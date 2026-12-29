//! Unlocked emote slots (ADR 0057) through the real router against a real Postgres: subscribing
//! unlocks 1.050 slots and every subscribed month 50 more, up to 2.500; channel sets at the old
//! number move up, a set its owner lowered keeps its number and may be raised to what is
//! unlocked; a new set starts there; the twice-daily run raises as time passes; a lapse or a
//! refund never lowers it. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips
//! otherwise.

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
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ids, set_slots, subscriber_rewards};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40003,
);

const ME: &str = "{ me { setSlots { unlocked max step next nextAt } } }";
const CREATE_SET: &str = "mutation($n: String!) {
    createSet(input: { name: $n, kind: CHANNEL }) { id capacity } }";
const CAPACITY: &str = "mutation($id: String!, $c: Int!) {
    updateSet(id: $id, input: { capacity: $c }) { capacity } }";
const RANGE: &str =
    "query($id: String!) { setCapacityRange(id: $id) { max ownerMax staff unlocked } }";
const SET: &str = "query($id: String!) { set(id: $id) { capacity } }";
const GRANT: &str = "mutation($a: String!) {
    grantSubscription(accountId: $a, days: 60, reason: \"Slots test\") { id } }";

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

fn ok(response: &Value) {
    assert!(response["errors"].is_null(), "{response}");
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    async fn user(&self, twitch_id: &str, perms: &[&str]) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("slots{twitch_id}");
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
        if !perms.is_empty() {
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
            roles::assign(&mut conn, signed.account.id, role.id, None)
                .await
                .unwrap();
        }
        User {
            id: signed.account.id,
            token,
        }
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

    async fn sql(&self, query: &str, id: Uuid) {
        let mut conn = self.db.conn().await;
        sqlx::query(query)
            .bind(id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }

    async fn slots(&self, user: &User) -> Value {
        let r = self.gql(user, ME, json!({})).await;
        ok(&r);
        r["data"]["me"]["setSlots"].clone()
    }

    async fn capacity(&self, user: &User, set: &str) -> i64 {
        let r = self.gql(user, SET, json!({ "id": set })).await;
        ok(&r);
        r["data"]["set"]["capacity"].as_i64().unwrap()
    }

    async fn new_set(&self, user: &User, name: &str) -> (String, i64) {
        let r = self.gql(user, CREATE_SET, json!({ "n": name })).await;
        ok(&r);
        (
            r["data"]["createSet"]["id"].as_str().unwrap().to_owned(),
            r["data"]["createSet"]["capacity"].as_i64().unwrap(),
        )
    }

    /// A manual subscriber run, finished as the worker would.
    async fn run(&self) {
        let mut conn = self.db.conn().await;
        let run = subscriber_rewards::request_run(&mut conn, "manual", None, None, None)
            .await
            .unwrap()
            .expect("no other run open");
        drop(conn);
        subscriber_rewards::execute(&self.db.pool, run.id, true)
            .await
            .unwrap()
            .expect("it ran");
    }

    async fn stored(&self, account: Uuid) -> i32 {
        let mut conn = self.db.conn().await;
        set_slots::standing(&mut conn, account)
            .await
            .unwrap()
            .stored
    }
}

#[tokio::test]
async fn subscribed_time_unlocks_slots_for_good() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w.user("9701", &["subscriptions.grant"]).await;
    let fan = w.user("9702", &[]).await;

    // Before any subscription: 1.000, the next step 1.050, no date.
    let s = w.slots(&fan).await;
    assert_eq!(
        s,
        json!({ "unlocked": 1000, "max": 2500, "step": 50, "next": 1050, "nextAt": null })
    );
    let (full, cap) = w.new_set(&fan, "Main").await;
    assert_eq!(cap, 1000);
    let (low, _) = w.new_set(&fan, "Small").await;
    ok(&w.gql(&fan, CAPACITY, json!({ "id": low, "c": 500 })).await);
    let r = w.gql(&fan, CAPACITY, json!({ "id": low, "c": 1001 })).await;
    assert_eq!(code(&r), "capacity_over_limit");

    // Subscribing: 1.050 at once; the set at 1.000 follows, the one at 500 stays.
    ok(&w
        .gql(&staff, GRANT, json!({ "a": ids::to_text(fan.id) }))
        .await);
    let s = w.slots(&fan).await;
    assert_eq!(s["unlocked"], 1050, "{s}");
    assert_eq!(s["next"], 1100, "{s}");
    assert!(
        s["nextAt"].is_string(),
        "a running subscription dates the next step: {s}"
    );
    assert_eq!(w.stored(fan.id).await, 1050);
    assert_eq!(w.capacity(&fan, &full).await, 1050);
    assert_eq!(w.capacity(&fan, &low).await, 500);
    // The lowered set may go up to what is unlocked, not past it.
    let r = w.gql(&fan, RANGE, json!({ "id": low })).await;
    ok(&r);
    assert_eq!(r["data"]["setCapacityRange"]["max"], 1050, "{r}");
    assert_eq!(r["data"]["setCapacityRange"]["unlocked"], 1050, "{r}");
    let r = w.gql(&fan, CAPACITY, json!({ "id": low, "c": 1051 })).await;
    assert_eq!(code(&r), "capacity_over_limit");
    let r = w.gql(&fan, CAPACITY, json!({ "id": low, "c": 1050 })).await;
    assert_eq!(r["data"]["updateSet"]["capacity"], 1050, "{r}");
    ok(&w.gql(&fan, CAPACITY, json!({ "id": low, "c": 500 })).await);
    // A new set starts at the unlocked slots.
    let (fresh, cap) = w.new_set(&fan, "Fresh").await;
    assert_eq!(cap, 1050);
    // The raise is audited, not as a billing action.
    let mut conn = w.db.conn().await;
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'account.set_slots_unlocked' AND target_id = $1",
    )
    .bind(ids::to_text(fan.id))
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(audited, 1);

    // 30 days of subscribed time and a run: 1.100, and the sets at 1.050 follow.
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '31 days', ends_at = now() + interval '29 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    assert_eq!(w.slots(&fan).await["unlocked"], 1100);
    assert_eq!(w.capacity(&fan, &full).await, 1100);
    assert_eq!(w.capacity(&fan, &fresh).await, 1100);
    assert_eq!(w.capacity(&fan, &low).await, 500);

    // A lapse keeps them, and nothing is dated any more.
    w.sql(
        "UPDATE account_subscriptions SET ends_at = now() - interval '1 minute' WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    let s = w.slots(&fan).await;
    assert_eq!(s["unlocked"], 1100, "{s}");
    assert!(s["nextAt"].is_null(), "{s}");
    // A refund keeps them too.
    w.sql(
        "UPDATE account_subscriptions SET revoked_at = now() WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    assert_eq!(w.stored(fan.id).await, 1100);
    assert_eq!(w.slots(&fan).await["unlocked"], 1100);
    assert_eq!(w.capacity(&fan, &full).await, 1100);

    // Years of time: the most, 2.500, and never above.
    w.sql(
        "UPDATE account_subscriptions SET revoked_at = NULL, starts_at = now() - interval '1000 days', ends_at = now() + interval '10 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    let s = w.slots(&fan).await;
    assert_eq!(s["unlocked"], 2500, "{s}");
    assert!(s["next"].is_null(), "{s}");
    assert!(s["nextAt"].is_null(), "{s}");
    assert_eq!(w.capacity(&fan, &full).await, 2500);
    assert_eq!(w.capacity(&fan, &low).await, 500);
    let r = w.gql(&fan, CAPACITY, json!({ "id": low, "c": 2501 })).await;
    assert_eq!(code(&r), "capacity_over_limit");
    w.db.close().await;
}

const SETTINGS: &str = "mutation($i: EmoteSlotSettingsInput!) {
    setEmoteSlotSettings(input: $i) { settings { base step max updatedBy { displayName } } accounts sets } }";
const PREVIEW: &str = "query($i: EmoteSlotSettingsInput!) {
    emoteSlotPreview(input: $i) { accounts sets kept } }";

#[tokio::test]
async fn new_settings_raise_everyone_but_sets_with_their_own_number() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .user("900", &["slots.manage", "subscriptions.grant"])
        .await;
    let viewer = w.user("901", &["slots.view"]).await;
    let plain = w.user("902", &[]).await;
    let fan = w.user("903", &[]).await;
    ok(&w
        .gql(&staff, GRANT, json!({ "a": ids::to_text(fan.id) }))
        .await);
    let mut made = Vec::new();
    for (user, name, capacity) in [
        (&plain, "base", None),
        (&plain, "own", Some(700)),
        (&fan, "sub", None),
        (&fan, "low", Some(1000)),
    ] {
        let r = w.gql(user, CREATE_SET, json!({ "n": name })).await;
        ok(&r);
        let id = r["data"]["createSet"]["id"].as_str().unwrap().to_owned();
        if let Some(c) = capacity {
            ok(&w.gql(user, CAPACITY, json!({ "id": id, "c": c })).await);
        }
        made.push(id);
    }
    assert_eq!(w.capacity(&plain, &made[0]).await, 1000);
    assert_eq!(w.capacity(&fan, &made[2]).await, 1050);

    // Seeing and changing are apart, and the ranges are checked.
    let more = json!({ "i": { "base": 1500, "step": 100, "max": 3000 } });
    for user in [&viewer, &plain] {
        let r = w.gql(user, SETTINGS, more.clone()).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    let r = w.gql(&plain, PREVIEW, more.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let bad = json!({ "i": { "base": 1500, "step": 100, "max": 1499 } });
    let r = w.gql(&staff, SETTINGS, bad).await;
    assert_eq!(code(&r), "bad_emote_slot_settings", "{r}");

    // The preview counts what the save then does.
    let r = w.gql(&viewer, PREVIEW, more.clone()).await;
    ok(&r);
    let p = r["data"]["emoteSlotPreview"].clone();
    assert!(p["kept"].as_i64().unwrap() >= 2, "{p}");
    let r = w.gql(&staff, SETTINGS, more.clone()).await;
    ok(&r);
    let done = &r["data"]["setEmoteSlotSettings"];
    assert_eq!(done["accounts"], p["accounts"], "{done}");
    assert_eq!(done["sets"], p["sets"], "{done}");
    assert_eq!(done["settings"]["updatedBy"]["displayName"], "slots900");
    assert_eq!(w.capacity(&plain, &made[0]).await, 1500);
    assert_eq!(w.capacity(&plain, &made[1]).await, 700);
    assert_eq!(w.capacity(&fan, &made[2]).await, 1600);
    assert_eq!(w.capacity(&fan, &made[3]).await, 1000);
    let s = w.slots(&fan).await;
    assert_eq!(
        (s["unlocked"].clone(), s["next"].clone()),
        (json!(1600), json!(1700))
    );
    assert_eq!(
        (s["step"].clone(), s["max"].clone()),
        (json!(100), json!(3000))
    );

    // A new account and its set start there; the most is the live one.
    let fresh = w.user("904", &[]).await;
    assert_eq!(w.stored(fresh.id).await, 1500);
    let r = w.gql(&fresh, CREATE_SET, json!({ "n": "new" })).await;
    assert_eq!(r["data"]["createSet"]["capacity"], 1500, "{r}");
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '1000 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    assert_eq!(w.capacity(&fan, &made[2]).await, 3000);

    // Lower numbers take nothing from anyone, and count for whoever comes next.
    let less = json!({ "i": { "base": 800, "step": 50, "max": 2000 } });
    let r = w.gql(&staff, SETTINGS, less).await;
    ok(&r);
    assert_eq!(r["data"]["setEmoteSlotSettings"]["sets"], 0, "{r}");
    assert_eq!(w.capacity(&plain, &made[0]).await, 1500);
    assert_eq!(w.slots(&fan).await["unlocked"], 3000);
    let late = w.user("905", &[]).await;
    let r = w.gql(&late, CREATE_SET, json!({ "n": "late" })).await;
    let id = r["data"]["createSet"]["id"].as_str().unwrap();
    assert_eq!(r["data"]["createSet"]["capacity"], 800, "{r}");
    let r = w.gql(&late, CAPACITY, json!({ "id": id, "c": 801 })).await;
    assert_eq!(code(&r), "capacity_over_limit", "{r}");

    // One audit entry per change, naming both sets of numbers.
    let mut conn = w.db.conn().await;
    let entries: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'emote_slots.settings_changed'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(entries, 2);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn sets_put_back_at_the_most_follow_and_odd_ones_stay() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .user("920", &["subscriptions.grant", "sets.capacity"])
        .await;
    let fan = w.user("921", &[]).await;
    ok(&w
        .gql(&staff, GRANT, json!({ "a": ids::to_text(fan.id) }))
        .await);
    let (back, cap) = w.new_set(&fan, "Back").await;
    assert_eq!(cap, 1050);
    let (own, _) = w.new_set(&fan, "Own").await;
    let (large, _) = w.new_set(&fan, "Large").await;

    // Lowered and put back at the most; lowered and left; raised past the most by staff.
    ok(&w.gql(&fan, CAPACITY, json!({ "id": back, "c": 700 })).await);
    ok(&w
        .gql(&fan, CAPACITY, json!({ "id": back, "c": 1050 }))
        .await);
    ok(&w.gql(&fan, CAPACITY, json!({ "id": own, "c": 700 })).await);
    ok(&w
        .gql(&staff, CAPACITY, json!({ "id": large, "c": 5000 }))
        .await);
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '31 days', ends_at = now() + interval '90 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    assert_eq!(w.capacity(&fan, &back).await, 1100);
    assert_eq!(w.capacity(&fan, &own).await, 700);
    assert_eq!(w.capacity(&fan, &large).await, 5000);

    // A step reached since the last run: picking its number stores the step, so the set moves
    // with the next one, and so does the one that sat at the most.
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '61 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    ok(&w.gql(&fan, CAPACITY, json!({ "id": own, "c": 1150 })).await);
    assert_eq!(w.stored(fan.id).await, 1150);
    assert_eq!(w.capacity(&fan, &back).await, 1150);
    w.sql(
        "UPDATE account_subscriptions SET starts_at = now() - interval '91 days' WHERE account_id = $1",
        fan.id,
    )
    .await;
    w.run().await;
    assert_eq!(w.capacity(&fan, &own).await, 1200);
    assert_eq!(w.capacity(&fan, &back).await, 1200);
    assert_eq!(w.capacity(&fan, &large).await, 5000);
    w.db.close().await;
}
