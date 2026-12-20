//! Private planner permissions and stale edits through the API with a test database.
mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::roles;
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
}

struct World {
    db: TestDb,
    app: Router,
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
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth);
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

    async fn grant(&self, user: &User, perm: &str, position: i32) {
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: perm,
                description: None,
                position,
                permissions: &[perm],
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, user.id, role.id, None)
            .await
            .unwrap();
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv");
        if let Some(user) = user {
            request = request.header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            );
        }
        let request = request
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }
}
#[tokio::test]
async fn planner_permissions_and_revisions() {
    let Some(w) = World::new().await else { return };
    let reader = w.user("9701").await;
    let manager = w.user("9702").await;
    let query = "{plannerTasks{id title}}";
    assert_eq!(
        code(&w.gql(Some(&reader), query, json!({})).await),
        "forbidden"
    );
    w.grant(&reader, "planner.view", 12).await;
    w.grant(&manager, "planner.manage", 13).await;
    ok(&w.gql(Some(&reader), query, json!({})).await);
    let save = "mutation($input:PlannerTaskInput!,$id:String,$rev:Int){savePlannerTask(input:$input,id:$id,revision:$rev){id revision assigneeName}}";
    let mut vars = json!({"input":{"title":"Launch","notes":"","status":"doing","milestone":"Spring","assigneeId":cyex_tv_db::ids::to_text(reader.id),"assigneeName":""}});
    assert_eq!(
        code(&w.gql(Some(&reader), save, vars.clone()).await),
        "forbidden"
    );
    let made = w.gql(Some(&manager), save, vars.clone()).await;
    ok(&made);
    let task = &made["data"]["savePlannerTask"][0];
    assert_eq!(task["assigneeName"], "user9701");
    vars["id"] = task["id"].clone();
    vars["rev"] = task["revision"].clone();
    vars["input"]["assigneeId"] = Value::Null;
    vars["input"]["assigneeName"] = json!("Sam");
    let changed = w.gql(Some(&manager), save, vars.clone()).await;
    ok(&changed);
    assert_eq!(changed["data"]["savePlannerTask"][0]["assigneeName"], "Sam");
    assert_eq!(
        code(&w.gql(Some(&manager), save, vars).await),
        "invalid_input"
    );
    let del = "mutation($id:String!){deletePlannerTask(id:$id,revision:2){id}}";
    let deleted = w.gql(Some(&manager), del, json!({"id":task["id"]})).await;
    ok(&deleted);
    assert_eq!(deleted["data"]["deletePlannerTask"], json!([]));
    w.db.close().await;
}
