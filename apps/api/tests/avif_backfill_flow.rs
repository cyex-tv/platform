//! `startAvifBackfill` through the real router against a real Postgres. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise. The owner is `twitch:900`.

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const OWNER: &str = "900";
const START: &str = "mutation { startAvifBackfill }";

struct World {
    db: TestDb,
    app: axum::Router,
}

struct User {
    token: String,
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|name| {
            (name == "CYEX_TV_OWNER_IDS").then(|| format!("twitch:{OWNER}"))
        })
        .unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_store(Store::memory());
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A user holding exactly `perms` through a role (none: a plain account).
    async fn user(&self, twitch_id: &str, perms: &[&str]) -> User {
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
        User { token }
    }

    async fn start(&self, user: &User) -> Value {
        let request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(json!({ "query": START }).to_string()))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn jobs(&self, states: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(&format!(
            "SELECT count(*) FROM jobs WHERE kind = 'emotes.avif_backfill' AND state IN ({states})"
        ))
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    }
}

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

#[tokio::test]
async fn only_role_managers_start_it_and_only_one_run_at_a_time() {
    let Some(w) = World::new().await else {
        return;
    };
    // Not enough: a plain account and a cosmetics manager (a weaker staff permission).
    let plain = w.user("11", &[]).await;
    let cosmetics = w.user("12", &["cosmetics.manage"]).await;
    for user in [&plain, &cosmetics] {
        let r = w.start(user).await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    assert_eq!(w.jobs("'queued', 'running', 'done'").await, 0);

    // `roles.manage` starts it: a queued job, audited.
    let manager = w.user("13", &["roles.manage"]).await;
    let r = w.start(&manager).await;
    assert!(r["errors"].is_null(), "{r}");
    let job = r["data"]["startAvifBackfill"].as_str().unwrap().to_owned();
    assert_eq!(w.jobs("'queued'").await, 1);
    let mut conn = w.db.conn().await;
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'emotes.avif_backfill_started' AND target_id = $1",
    )
    .bind(&job)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    // Already queued: refused, for the owner too, and no second job.
    let owner = w.user(OWNER, &[]).await;
    for user in [&manager, &owner] {
        let r = w.start(user).await;
        assert_eq!(code(&r), "avif_backfill_running", "{r}");
    }
    assert_eq!(w.jobs("'queued', 'running'").await, 1);

    // Running: still refused.
    sqlx::query("UPDATE jobs SET state = 'running' WHERE kind = 'emotes.avif_backfill'")
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(code(&w.start(&owner).await), "avif_backfill_running");

    // Finished (or failed for good): it can be started again.
    sqlx::query("UPDATE jobs SET state = 'failed' WHERE kind = 'emotes.avif_backfill'")
        .execute(&mut *conn)
        .await
        .unwrap();
    let r = w.start(&owner).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.jobs("'queued'").await, 1);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn site_backfill_starts_it_and_roles_limits_does_not() {
    let Some(w) = World::new().await else {
        return;
    };
    let limiter = w.user("21", &["roles.limits"]).await;
    let r = w.start(&limiter).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    assert_eq!(w.jobs("'queued', 'running', 'done'").await, 0);

    let backfiller = w.user("22", &["site.backfill"]).await;
    let r = w.start(&backfiller).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.jobs("'queued'").await, 1);
    w.db.close().await;
}
