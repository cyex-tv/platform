//! Upload standing settings (ADR 0070): anyone reads them, only `standing.settings` changes them,
//! every number is checked, a change is audited and applies at once (a lower threshold grants
//! instant approval), and stored points are never rewritten.
//! Through the real router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set
//! (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::roles;
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const FIELDS: &str = "threshold floor decayFloor deniedPenalty removedPenalty decayPoints decayDays importedPoints step1Points step1UpTo step2Points step2UpTo step3Points seasonalMinPoints updatedAt updatedBy { id displayName }";
const SET: &str = "mutation($input: StandingSettingsInput!) { setStandingSettings(input: $input) { threshold floor updatedBy { displayName } } }";
const KARMA: &str = "{ myKarma { points threshold floor instantApproval } }";

struct User {
    id: Uuid,
    token: String,
}

struct World {
    db: TestDb,
    app: Router,
}

/// Today's numbers, as an input.
fn defaults() -> Value {
    json!({
        "threshold": 100, "floor": -50, "decayFloor": 0, "deniedPenalty": 3,
        "removedPenalty": 10, "decayPoints": 10, "decayDays": 30, "importedPoints": 1,
        "step1Points": 1, "step1UpTo": 10, "step2Points": 2, "step2UpTo": 20, "step3Points": 3,
        "seasonalMinPoints": 0,
    })
}

fn with(changes: Value) -> Value {
    let mut input = defaults();
    for (k, v) in changes.as_object().unwrap() {
        input[k] = v.clone();
    }
    input
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test")
            .with_store(Store::memory());
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user with a site session and the given permissions (one role).
    async fn user(&self, twitch_id: &str, permissions: &[&str]) -> User {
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
        if !permissions.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("staff {twitch_id}"),
                    description: None,
                    position: 1,
                    permissions,
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::assign(&mut conn, signed.account.id, role.id, None)
                .await
                .unwrap();
        }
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

    /// A GraphQL request, signed in as `user` or signed out.
    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv");
        if let Some(u) = user {
            request = request.header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, u.token),
            );
        }
        let request = request
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    async fn ok(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let body = self.gql(user, query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }

    async fn set_points(&self, user: &User, points: i32) {
        let mut conn = self.db.conn().await;
        sqlx::query(
            "INSERT INTO uploader_karma (account_id, points, streak, decay_from)
             VALUES ($1, $2, 0, now())
             ON CONFLICT (account_id) DO UPDATE SET points = $2, decay_from = now()",
        )
        .bind(user.id)
        .bind(points)
        .execute(&mut *conn)
        .await
        .unwrap();
    }

    async fn stored_points(&self, user: &User) -> i32 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT points FROM uploader_karma WHERE account_id = $1")
            .bind(user.id)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }
}

fn code(body: &Value) -> &str {
    body["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

#[tokio::test]
async fn anyone_reads_the_settings_and_the_defaults() {
    let Some(w) = World::new().await else {
        return;
    };
    let q = format!(
        "{{ standingSettings {{ {FIELDS} }} standingSettingsDefaults {{ threshold floor updatedAt }} }}"
    );
    let data = w.ok(None, &q, json!({})).await;
    let s = &data["standingSettings"];
    assert_eq!(s["threshold"], 100);
    assert_eq!(s["floor"], -50);
    assert_eq!(s["step2UpTo"], 20);
    assert_eq!(s["seasonalMinPoints"], 0);
    assert!(s["updatedAt"].is_string(), "{s}");
    assert!(s["updatedBy"].is_null());
    let d = &data["standingSettingsDefaults"];
    assert_eq!(
        (d["threshold"].clone(), d["floor"].clone()),
        (json!(100), json!(-50))
    );
    assert!(d["updatedAt"].is_null());
    w.db.close().await;
}

#[tokio::test]
async fn only_standing_settings_may_change_them() {
    let Some(w) = World::new().await else {
        return;
    };
    let nobody = w.user("1", &[]).await;
    let karma_staff = w.user("2", &["users.karma", "users.karma_reset"]).await;
    for user in [None, Some(&nobody), Some(&karma_staff)] {
        let r = w
            .gql(
                user,
                SET,
                json!({ "input": with(json!({ "threshold": 80 })) }),
            )
            .await;
        let want = if user.is_none() {
            "signed_out"
        } else {
            "forbidden"
        };
        assert_eq!(code(&r), want, "{r}");
    }
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'standing.settings_changed'")
            .await,
        0
    );
    w.db.close().await;
}

#[tokio::test]
async fn staff_set_them_and_bad_numbers_are_refused() {
    let Some(w) = World::new().await else {
        return;
    };
    let admin = w.user("1", &["standing.settings"]).await;
    let reader = w.user("2", &[]).await;

    for (bad, field) in [
        (json!({ "threshold": 0 }), "Instant approval"),
        (json!({ "floor": 1 }), "Floor"),
        (json!({ "decayFloor": 100 }), "Decay floor"),
        (json!({ "step2UpTo": 10 }), "Step 2 streak"),
        (json!({ "removedPenalty": 2 }), "Removed penalty"),
        (json!({ "decayDays": 366 }), "Decay days"),
        (json!({ "seasonalMinPoints": 101 }), "Seasonal minimum"),
    ] {
        let r = w
            .gql(Some(&admin), SET, json!({ "input": with(bad) }))
            .await;
        assert_eq!(code(&r), "bad_standing_settings", "{r}");
        let message = r["errors"][0]["message"].as_str().unwrap();
        assert!(message.starts_with(field), "{message}");
    }

    let input = with(json!({ "threshold": 60, "floor": -200, "deniedPenalty": 5 }));
    let r = w.ok(Some(&admin), SET, json!({ "input": input })).await;
    assert_eq!(r["setStandingSettings"]["threshold"], 60);
    assert_eq!(
        r["setStandingSettings"]["updatedBy"]["displayName"],
        "user1"
    );
    // Saving the same numbers again changes nothing and writes no second audit row.
    w.ok(Some(&admin), SET, json!({ "input": input })).await;

    let q = format!("{{ standingSettings {{ {FIELDS} }} }}");
    let s = w.ok(Some(&reader), &q, json!({})).await["standingSettings"].clone();
    assert_eq!(
        (s["threshold"].clone(), s["floor"].clone()),
        (json!(60), json!(-200))
    );
    assert_eq!(s["deniedPenalty"], 5);
    // Who saved them shows only to staff who may change them.
    assert!(s["updatedBy"].is_null());
    let s = w.ok(Some(&admin), &q, json!({})).await["standingSettings"].clone();
    assert_eq!(s["updatedBy"]["displayName"], "user1");

    let mut conn = w.db.conn().await;
    let (before, after): (Value, Value) = sqlx::query_as(
        "SELECT before_json, after_json FROM audit_log WHERE action = 'standing.settings_changed'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(
        (before["threshold"].clone(), after["threshold"].clone()),
        (json!(100), json!(60))
    );
    assert_eq!(after["floor"], -200);
    w.db.close().await;
}

#[tokio::test]
async fn a_lower_threshold_grants_instant_approval_and_points_stay() {
    let Some(w) = World::new().await else {
        return;
    };
    let admin = w.user("1", &["standing.settings"]).await;
    let alice = w.user("2", &[]).await;
    w.set_points(&alice, 70).await;

    let k = w.ok(Some(&alice), KARMA, json!({})).await["myKarma"].clone();
    assert_eq!(
        (k["threshold"].clone(), k["instantApproval"].clone()),
        (json!(100), json!(false))
    );

    w.ok(
        Some(&admin),
        SET,
        json!({ "input": with(json!({ "threshold": 70 })) }),
    )
    .await;
    let k = w.ok(Some(&alice), KARMA, json!({})).await["myKarma"].clone();
    assert_eq!(k["threshold"], 70);
    assert_eq!(k["instantApproval"], true);
    assert_eq!(k["points"], 70);

    // A raised floor never rewrites stored points: below it they read as the floor.
    w.set_points(&alice, -40).await;
    w.ok(
        Some(&admin),
        SET,
        json!({ "input": with(json!({ "floor": -20, "decayFloor": 0 })) }),
    )
    .await;
    let k = w.ok(Some(&alice), KARMA, json!({})).await["myKarma"].clone();
    assert_eq!(
        (k["points"].clone(), k["floor"].clone()),
        (json!(-20), json!(-20))
    );
    assert_eq!(w.stored_points(&alice).await, -40);
    w.db.close().await;
}
