//! Switchable global sets (ADR 0045): staff keep several global sets, pick the active one now or
//! by a schedule (and back), and every read of the global set answers the active one. The active
//! and scheduled sets can't be deleted.
//! Through the real router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set
//! (CI sets it) and skips otherwise.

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
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{roles, sets};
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
    state: AppState,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn ok(response: &Value) {
    assert!(response["errors"].is_null(), "{response}");
}

const OVERVIEW: &str = "{ globalSets { activeId sets { id name active emoteCount } schedule { setId startsAt endsAt revertSetId } } }";
const CREATE: &str = "mutation($n: String!, $c: String) { createGlobalSet(name: $n, copyFrom: $c) { id kind emotes { name } } }";
const ACTIVATE: &str = "mutation($id: String!) { setActiveGlobalSet(id: $id) { activeId } }";
const SCHEDULE: &str = "mutation($id: String!, $s: String!, $e: String) {
    scheduleGlobalSet(id: $id, startsAt: $s, endsAt: $e) { activeId schedule { setId revertSetId } }
}";

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth);
        Some(Self {
            app: cyex_tv_api::app(state.clone()),
            state,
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

    async fn staff(&self, user: &User) {
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: "Global editors",
                description: None,
                position: 10,
                permissions: &["global_set.edit", "global_set.switch"],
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

    async fn rest_global(&self) -> Value {
        let request = Request::get("/v1/sets/global").body(Body::empty()).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn active_id(&self) -> String {
        let r = self.gql(None, "{ globalSet { id kind } }", json!({})).await;
        assert_eq!(r["data"]["globalSet"]["kind"], "GLOBAL", "{r}");
        r["data"]["globalSet"]["id"].as_str().unwrap().to_owned()
    }
}

#[tokio::test]
async fn staff_switch_the_active_global_set_and_every_read_follows() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("9101").await;
    let alice = w.user("9102").await;
    w.staff(&staff).await;
    let first = w.active_id().await;

    // Not for everyone.
    let r = w.gql(Some(&alice), OVERVIEW, json!({})).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&alice), CREATE, json!({ "n": "Winter" })).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // A copy of the active set, made inactive.
    {
        let mut conn = w.db.conn().await;
        let e = cyex_tv_db::emotes::create(
            &mut conn,
            &cyex_tv_db::emotes::NewEmote {
                owner_account_id: staff.id,
                name: "gPog",
                ..Default::default()
            },
        )
        .await
        .unwrap();
        cyex_tv_db::emotes::set_state(&mut conn, e.id, cyex_tv_shared::model::EmoteState::Approved)
            .await
            .unwrap();
        let global = sets::ensure_global(&mut conn).await.unwrap();
        sets::add_member(
            &mut conn,
            global.id,
            sets::NewMember {
                emote_id: e.id,
                name: None,
                added_by: None,
            },
        )
        .await
        .unwrap();
    }
    let r = w
        .gql(
            Some(&staff),
            CREATE,
            json!({ "n": "Global – Winter", "c": first }),
        )
        .await;
    ok(&r);
    let winter = r["data"]["createGlobalSet"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(r["data"]["createGlobalSet"]["kind"], "GLOBAL");
    assert_eq!(
        r["data"]["createGlobalSet"]["emotes"][0]["name"], "gPog",
        "{r}"
    );
    assert_eq!(w.active_id().await, first, "a new set isn't active");

    let r = w.gql(Some(&staff), OVERVIEW, json!({})).await;
    ok(&r);
    assert_eq!(r["data"]["globalSets"]["activeId"], first.as_str());
    assert_eq!(r["data"]["globalSets"]["sets"].as_array().unwrap().len(), 2);

    // Switch now: GraphQL and REST answer the new one, clients are told.
    let r = w.gql(Some(&staff), ACTIVATE, json!({ "id": winter })).await;
    ok(&r);
    assert_eq!(w.active_id().await, winter);
    assert_eq!(w.rest_global().await["id"], winter.as_str());
    {
        let mut conn = w.db.conn().await;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events_outbox WHERE type = 'global.set_changed' AND 'global' = ANY(topics)",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(n, 1);
    }

    // The active set can't be deleted; the other one can, once it's not scheduled.
    let del = "mutation($id: String!) { deleteSet(id: $id) }";
    let r = w.gql(Some(&staff), del, json!({ "id": winter })).await;
    assert_eq!(code(&r), "set_in_use", "{r}");
    ok(&w.gql(Some(&staff), ACTIVATE, json!({ "id": first })).await);
    let r = w.gql(Some(&staff), del, json!({ "id": winter })).await;
    assert_eq!(r["data"]["deleteSet"], true, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_scheduled_switch_happens_on_time_and_goes_back() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("9201").await;
    w.staff(&staff).await;
    let first = w.active_id().await;
    let r = w
        .gql(Some(&staff), CREATE, json!({ "n": "Halloween" }))
        .await;
    ok(&r);
    let halloween = r["data"]["createGlobalSet"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // In the past: refused.
    let past = (chrono::Utc::now() - Duration::hours(1)).to_rfc3339();
    let r = w
        .gql(
            Some(&staff),
            SCHEDULE,
            json!({ "id": halloween, "s": past }),
        )
        .await;
    assert_eq!(code(&r), "bad_time", "{r}");

    let starts = (chrono::Utc::now() + Duration::hours(1)).to_rfc3339();
    let ends = (chrono::Utc::now() + Duration::hours(2)).to_rfc3339();
    let r = w
        .gql(
            Some(&staff),
            SCHEDULE,
            json!({ "id": halloween, "s": starts, "e": ends }),
        )
        .await;
    ok(&r);
    let sched = &r["data"]["scheduleGlobalSet"]["schedule"];
    assert_eq!(sched["setId"], halloween.as_str());
    assert_eq!(sched["revertSetId"], first.as_str());
    assert_eq!(w.active_id().await, first, "not yet");
    // A scheduled set can't be deleted.
    let r = w
        .gql(
            Some(&staff),
            "mutation($id: String!) { deleteSet(id: $id) }",
            json!({ "id": halloween }),
        )
        .await;
    assert_eq!(code(&r), "set_in_use", "{r}");

    // Time passes: reads follow at once, the loop writes it down and tells clients.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE global_set_state SET scheduled_at = now() - interval '1 minute',
                                         revert_at = now() + interval '1 hour'",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    assert_eq!(w.active_id().await, halloween);
    assert!(cyex_tv_api::global_sets::apply_due(&w.state).await.unwrap());
    assert!(!cyex_tv_api::global_sets::apply_due(&w.state).await.unwrap());
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE global_set_state SET revert_at = now() - interval '1 second'")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    assert_eq!(w.active_id().await, first, "back again");
    assert!(cyex_tv_api::global_sets::apply_due(&w.state).await.unwrap());
    let r = w.gql(Some(&staff), OVERVIEW, json!({})).await;
    assert_eq!(r["data"]["globalSets"]["schedule"], Value::Null, "{r}");
    assert_eq!(r["data"]["globalSets"]["activeId"], first.as_str());
    {
        let mut conn = w.db.conn().await;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events_outbox WHERE type = 'global.set_changed'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(n, 2);
        let active = sets::ensure_global(&mut conn).await.unwrap();
        assert_eq!(active.id, w.db.row(&first).await);
    }

    // Cancelling a schedule.
    let starts = (chrono::Utc::now() + Duration::hours(1)).to_rfc3339();
    ok(&w
        .gql(
            Some(&staff),
            SCHEDULE,
            json!({ "id": halloween, "s": starts }),
        )
        .await);
    let r = w
        .gql(
            Some(&staff),
            "mutation { cancelGlobalSetSchedule { schedule { setId } } }",
            json!({}),
        )
        .await;
    assert_eq!(
        r["data"]["cancelGlobalSetSchedule"]["schedule"],
        Value::Null,
        "{r}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn early_switch_keeps_the_return_and_staff_can_end_it_now() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("9311").await;
    w.staff(&staff).await;
    let normal = w.active_id().await;
    let r = w.gql(Some(&staff), CREATE, json!({"n":"Winter"})).await;
    ok(&r);
    let winter = &r["data"]["createGlobalSet"]["id"];
    let starts = (chrono::Utc::now() + Duration::hours(1)).to_rfc3339();
    let ends = (chrono::Utc::now() + Duration::hours(3)).to_rfc3339();
    ok(&w
        .gql(
            Some(&staff),
            SCHEDULE,
            json!({"id":winter,"s":starts,"e":ends}),
        )
        .await);
    let pick = "mutation($id:String!){setActiveGlobalSet(id:$id,keepSchedule:true){activeId returnSetId returnAt schedule{setId}}}";
    let r = w.gql(Some(&staff), pick, json!({"id":winter})).await;
    ok(&r);
    let data = &r["data"]["setActiveGlobalSet"];
    assert_eq!(&data["activeId"], winter);
    assert_eq!(data["returnSetId"], normal);
    assert!(data["returnAt"].is_string());
    assert!(data["schedule"].is_null());
    let r = w.gql(Some(&staff), pick, json!({"id":normal})).await;
    ok(&r);
    assert!(r["data"]["setActiveGlobalSet"]["returnAt"].is_null());
    assert_eq!(w.active_id().await, normal);
    w.db.close().await;
}

#[tokio::test]
async fn switching_the_active_set_is_its_own_permission() {
    let Some(w) = World::new().await else { return };
    let editor = w.user("9301").await;
    {
        let mut conn = w.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: "Global editors only",
                description: None,
                position: 10,
                permissions: &["global_set.edit"],
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, editor.id, role.id, None)
            .await
            .unwrap();
    }
    let r = w.gql(Some(&editor), CREATE, json!({ "n": "Spring" })).await;
    ok(&r);
    let spring = r["data"]["createGlobalSet"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&w.gql(Some(&editor), OVERVIEW, json!({})).await);
    let r = w
        .gql(Some(&editor), ACTIVATE, json!({ "id": spring }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let starts = (chrono::Utc::now() + Duration::hours(1)).to_rfc3339();
    let r = w
        .gql(
            Some(&editor),
            SCHEDULE,
            json!({ "id": spring, "s": starts }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    w.db.close().await;
}
