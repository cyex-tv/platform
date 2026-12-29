//! Animated offline screens (ADR 0093) end to end through the real router against a real Postgres
//! and the in-memory store: the feature off; opening, sending and finalizing an upload and every
//! refusal; one at a time and 5 a day; picking, switching platforms off and deleting; the public
//! lookup in every case it answers null; staff removal of shared bytes, the block list, stops that
//! cancel an upload; reports; the staff queue and its paging; erase and the data export. The media
//! worker's part is done here in SQL ([`World::convert`]). Runs when `CYEX_TV_TEST_DATABASE_URL`
//! is set (CI sets it) and skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use bytes::Bytes;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::offline_screens::Media;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{ids, offline_screens as db, public_ids, subscriptions};
use cyex_tv_shared::model::Platform;
use cyex_tv_shared::offline_screens::{JOB_CONVERT, JOB_DELETE, JOB_FORGET_UPLOAD};
use cyex_tv_storage::{Put, Store, upload_key};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const MEDIA: &str = "https://media.example.test";
const REMOVE_PERMS: &[&str] = &["offline_screens.remove", "offline_screens.restrict"];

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
    store: Store,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const SCREEN: &str = "id state progress errorCode error animated width height durationMs flashing
    createdAt posterUrl files { height url bytes }";

fn mine_fields() -> String {
    format!(
        "enabled subscribed twitch kick uploadsLeft blocked {{ until }}
         current {{ {SCREEN} }} history {{ {SCREEN} }}
         limits {{ maxBytes minDurationMs maxDurationMs minWidth minHeight maxWidth maxHeight
                   maxFps history uploadsPerDay formats }}"
    )
}

const ADMIN: &str = "current { id } shown screens restriction { id until reason active
    createdBy { id } }";
const QUEUE: &str = "query($t: OfflineScreenTab!, $a: String, $n: Int) {
    offlineScreenQueue(tab: $t, after: $a, perPage: $n) { next items {
        id at account { id } screen { id posterUrl } framesUrl shown openReports reasons
        removedBy { id } sha256 blocked } } }";

impl World {
    async fn new(on: bool) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let store = Store::memory();
        let mut state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        if on {
            state = state.with_media(Media::new(store.clone(), &format!("{MEDIA}/")));
        }
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
            store,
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

    async fn subscribe(&self, user: &User) {
        let mut conn = self.db.conn().await;
        subscriptions::grant(
            &mut conn,
            user.id,
            30,
            subscriptions::Source {
                kind: "staff",
                code_id: None,
                batch_id: None,
            },
        )
        .await
        .unwrap();
    }

    async fn subscriber(&self, twitch_id: &str) -> User {
        let user = self.user(twitch_id).await;
        self.subscribe(&user).await;
        user
    }

    async fn staff(&self, twitch_id: &str, position: i32, perms: &[&str]) -> User {
        let user = self.user(twitch_id).await;
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &NewRole {
                name: &format!("role{twitch_id}"),
                description: None,
                position,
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

    /// Runs one statement that takes a row's ID.
    async fn exec(&self, sql: &str, id: Uuid) {
        let mut conn = self.db.conn().await;
        sqlx::query(sql).bind(id).execute(&mut *conn).await.unwrap();
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }

    async fn jobs(&self, kind: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = $1")
            .bind(kind)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn post(&self, user: Option<&User>, path: &str, body: Value) -> (StatusCode, Value) {
        let mut request = Request::post(path).header("content-type", "application/json");
        if let Some(user) = user {
            request = request
                .header(
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
                )
                .header("origin", "https://cyex.tv");
        }
        self.send(request.body(Body::from(body.to_string())).unwrap())
            .await
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        self.post(
            user,
            "/v1/gql",
            json!({ "query": query, "variables": variables }),
        )
        .await
        .1
    }

    async fn mine(&self, user: &User) -> Value {
        let query = format!("{{ myOfflineScreens {{ {} }} }}", mine_fields());
        let r = self.gql(Some(user), &query, json!({})).await;
        assert!(r["errors"].is_null(), "{r}");
        r["data"]["myOfflineScreens"].clone()
    }

    async fn open(&self, user: &User, size: u64, content_type: &str) -> (StatusCode, Value) {
        self.post(
            Some(user),
            "/v1/me/offline-screen/uploads",
            json!({ "size": size, "content_type": content_type }),
        )
        .await
    }

    async fn finalize(&self, user: &User, id: &str) -> (StatusCode, Value) {
        self.post(
            Some(user),
            &format!("/v1/me/offline-screen/uploads/{id}/finalize"),
            json!({}),
        )
        .await
    }

    /// The browser's `PUT` to the presigned address.
    async fn put(&self, id: &str, bytes: &'static [u8]) {
        self.store
            .put(
                &upload_key(id),
                Bytes::from_static(bytes),
                Put {
                    content_type: "video/mp4",
                    cache_control: None,
                },
            )
            .await
            .unwrap();
    }

    /// An upload sent and finalized. Its ID.
    async fn upload(&self, user: &User) -> String {
        let (status, body) = self.open(user, 4, "video/mp4").await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["id"].as_str().unwrap().to_owned();
        self.put(&id, b"clip").await;
        let (status, body) = self.finalize(user, &id).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        id
    }

    /// What the media worker does with an upload whose bytes hash to 32 times `sha`: ready, and
    /// current when it still should be. Nothing for one stopped or deleted meanwhile.
    async fn convert(&self, id: &str, sha: u8, animated: bool) {
        let mut conn = self.db.conn().await;
        let files = if animated {
            json!([{ "height": 1080, "bytes": 2000 }, { "height": 720, "bytes": 1000 }])
        } else {
            json!([])
        };
        sqlx::query(
            "WITH r AS (
                 UPDATE offline_screens
                    SET state = 'ready', progress = 100, sha256 = $2, animated = $3, width = 1920,
                        height = 1080, duration_ms = CASE WHEN $3 THEN 5000 END, files = $4,
                        ready_at = clock_timestamp()
                  WHERE id = $1 AND state IN ('checking', 'converting')
                  RETURNING id, account_id, use_when_ready)
             UPDATE accounts SET current_offline_screen_id = r.id FROM r
              WHERE accounts.id = r.account_id AND r.use_when_ready",
        )
        .bind(ids::from_text(id).unwrap())
        .bind(vec![sha; 32])
        .bind(animated)
        .bind(files)
        .execute(&mut *conn)
        .await
        .unwrap();
        drop(conn);
        self.store.delete(&upload_key(id)).await.unwrap();
    }

    /// A subscriber showing a finished screen of these bytes, and the screen's ID.
    async fn showing(&self, twitch_id: &str, sha: u8) -> (User, String) {
        let user = self.subscriber(twitch_id).await;
        let id = self.upload(&user).await;
        self.convert(&id, sha, true).await;
        (user, id)
    }

    async fn lookup(&self, path: &str) -> Value {
        let request = Request::get(format!("/v1/offline-screens/{path}"))
            .body(Body::empty())
            .unwrap();
        let (status, body) = self.send(request).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.as_object().unwrap().contains_key("screen"), "{body}");
        body["screen"].clone()
    }

    async fn queue(&self, who: &User, tab: &str, after: Option<&str>, n: u32) -> Value {
        let r = self
            .gql(Some(who), QUEUE, json!({ "t": tab, "a": after, "n": n }))
            .await;
        assert!(r["errors"].is_null(), "{r}");
        r["data"]["offlineScreenQueue"].clone()
    }

    async fn restrict(&self, by: &User, who: &User, extra: Value) -> Value {
        let query = format!(
            "mutation($a: String!, $r: String!, $u: String, $x: Boolean) {{
                restrictOfflineScreenUploads(accountId: $a, reason: $r, until: $u,
                    removeCurrent: $x) {{ {ADMIN} }} }}"
        );
        let mut variables = json!({ "a": who.tid(), "r": "spam" });
        for (k, v) in extra.as_object().unwrap() {
            variables[k] = v.clone();
        }
        self.gql(Some(by), &query, variables).await
    }

    async fn remove(&self, by: &User, who: &User, id: Option<&str>) -> Value {
        self.gql(
            Some(by),
            "mutation($a: String!, $i: String, $r: String!) {
                removeAccountOfflineScreen(accountId: $a, id: $i, reason: $r) }",
            json!({ "a": who.tid(), "i": id, "r": "nsfw" }),
        )
        .await
    }

    async fn report(&self, by: &User, id: &str, why: &str) -> Value {
        self.gql(
            Some(by),
            "mutation($i: String!, $r: String!) { reportOfflineScreen(id: $i, reason: $r) }",
            json!({ "i": id, "r": why }),
        )
        .await
    }

    async fn set(&self, user: &User, id: Option<&str>) -> Value {
        self.gql(
            Some(user),
            "mutation($i: String) { setOfflineScreen(id: $i) { current { id } } }",
            json!({ "i": id }),
        )
        .await
    }

    async fn delete(&self, user: &User, id: &str) -> Value {
        self.gql(
            Some(user),
            "mutation($i: String!) { deleteOfflineScreen(id: $i) {
                current { id } history { id } } }",
            json!({ "i": id }),
        )
        .await
    }
}

macro_rules! world {
    () => {
        world!(true)
    };
    ($on:expr) => {
        match World::new($on).await {
            Some(w) => w,
            None => return,
        }
    };
}

#[tokio::test]
async fn without_a_media_store_the_feature_is_off() {
    let w = world!(false);
    let ann = w.subscriber("101").await;
    let mine = w.mine(&ann).await;
    assert_eq!(mine["enabled"], false);
    assert_eq!(mine["history"], json!([]));
    let (status, body) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED, "{body}");
    assert_eq!(body["error"], "offline_screens_off");
    let (status, _) = w.finalize(&ann, &ann.tid()).await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(w.lookup("twitch/101").await, Value::Null);
    w.db.close().await;
}

#[tokio::test]
async fn an_upload_is_opened_sent_finalized_and_shown() {
    let w = world!();
    let ann = w.subscriber("201").await;
    let mine = w.mine(&ann).await;
    assert_eq!(mine["enabled"], true);
    assert_eq!(mine["subscribed"], true);
    assert_eq!(
        (&mine["twitch"], &mine["kick"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(mine["uploadsLeft"], 5);
    assert_eq!(mine["limits"]["maxBytes"], 104_857_600);
    assert_eq!(mine["limits"]["formats"].as_array().unwrap().len(), 7);

    let (status, up) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::CREATED, "{up}");
    assert_eq!(up["method"], "PUT");
    assert_eq!(up["headers"]["content-type"], "video/mp4");
    assert_eq!(up["headers"]["content-length"], "4");
    let id = up["id"].as_str().unwrap();
    assert!(up["url"].as_str().unwrap().contains(id));
    let mine = w.mine(&ann).await;
    assert_eq!(mine["history"][0]["state"], "UPLOADING");
    assert_eq!(mine["uploadsLeft"], 4);

    // Nothing sent yet; someone else's reads as missing.
    let (status, body) = w.finalize(&ann, id).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "upload_missing");
    let bob = w.subscriber("202").await;
    assert_eq!(w.finalize(&bob, id).await.0, StatusCode::NOT_FOUND);

    w.put(id, b"clip").await;
    let (status, body) = w.finalize(&ann, id).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["history"][0]["state"], "checking");
    assert_eq!(body["current"], Value::Null);
    let mut conn = w.db.conn().await;
    let payload: Value = sqlx::query_scalar("SELECT payload FROM jobs WHERE kind = $1")
        .bind(JOB_CONVERT)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(payload, json!({ "id": id }));
    // What the URL takes until its end goes once the slowest has arrived, whatever became of the
    // upload.
    let (forgets, after): (Value, bool) = sqlx::query_as(
        "SELECT j.payload, j.run_after > s.expires_at + interval '89 minutes'
           FROM jobs j, offline_screens s WHERE j.kind = $1",
    )
    .bind(JOB_FORGET_UPLOAD)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!((forgets, after), (json!({ "id": id }), true));
    drop(conn);
    let (status, body) = w.finalize(&ann, id).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "already_finalized");
    assert_eq!(w.jobs(JOB_CONVERT).await, 1);
    assert_eq!(w.lookup("twitch/201").await, Value::Null, "not ready yet");

    w.convert(id, 0xab, true).await;
    let mine = w.mine(&ann).await;
    assert_eq!(mine["current"]["id"], id);
    assert_eq!(mine["current"]["state"], "READY");
    let base = format!("{MEDIA}/offline-screens/{}", "ab".repeat(32));
    assert_eq!(mine["current"]["posterUrl"], format!("{base}/poster.webp"));
    let shown = w.lookup("twitch/201").await;
    assert_eq!(
        shown,
        json!({
            "id": id, "animated": true, "width": 1920, "height": 1080, "duration_ms": 5000,
            "flashing": false, "poster_url": format!("{base}/poster.webp"),
            "files": [
                { "height": 1080, "url": format!("{base}/1080.mp4"), "bytes": 2000 },
                { "height": 720, "url": format!("{base}/720.mp4"), "bytes": 1000 },
            ],
        })
    );
    w.db.close().await;
}

#[tokio::test]
async fn an_upload_is_refused_before_its_bytes() {
    let w = world!();
    let ann = w.subscriber("301").await;
    let (status, body) = w
        .post(
            None,
            "/v1/me/offline-screen/uploads",
            json!({ "size": 4, "content_type": "video/mp4" }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    for (size, kind, expected, error) in [
        (
            104_857_601,
            "video/mp4",
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
        ),
        (
            4,
            "video/x-matroska",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
        ),
        (0, "video/mp4", StatusCode::BAD_REQUEST, "bad_form"),
    ] {
        let (status, body) = w.open(&ann, size, kind).await;
        assert_eq!(status, expected, "{body}");
        assert_eq!(body["error"], error);
    }
    let bob = w.user("302").await;
    let (status, body) = w.open(&bob, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "subscription_required");
    // None of those counted.
    assert_eq!(w.mine(&ann).await["uploadsLeft"], 5);

    // Other bytes than declared: given up, and the next one may start.
    let (_, up) = w.open(&ann, 9, "image/gif").await;
    let id = up["id"].as_str().unwrap();
    w.put(id, b"clip").await;
    let (status, body) = w.finalize(&ann, id).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "size_mismatch");
    assert!(w.store.keys().is_empty());
    assert_eq!(w.mine(&ann).await["history"], json!([]));

    // Run out: 410, and it takes no place.
    let (_, up) = w.open(&ann, 4, "image/gif").await;
    let id = up["id"].as_str().unwrap();
    w.put(id, b"clip").await;
    w.exec(
        "UPDATE offline_screens SET expires_at = now() - interval '1 second' WHERE id = $1",
        ids::from_text(id).unwrap(),
    )
    .await;
    let (status, body) = w.finalize(&ann, id).await;
    assert_eq!(status, StatusCode::GONE, "{body}");
    assert_eq!(body["error"], "upload_expired");

    // Lapsed between opening and finalizing.
    let (status, up) = w.open(&ann, 4, "image/gif").await;
    assert_eq!(status, StatusCode::CREATED, "{up}");
    let id = up["id"].as_str().unwrap();
    w.put(id, b"clip").await;
    w.exec(
        "UPDATE account_subscriptions SET starts_at = now() - interval '2 days',
                ends_at = now() - interval '1 second' WHERE account_id = $1",
        ann.id,
    )
    .await;
    let (status, body) = w.finalize(&ann, id).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "subscription_required");
    assert_eq!(w.jobs(JOB_CONVERT).await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn one_upload_at_a_time_and_five_a_day() {
    let w = world!();
    let ann = w.subscriber("401").await;
    // Two at once: one gets through.
    let (a, b) = tokio::join!(w.open(&ann, 4, "video/mp4"), w.open(&ann, 4, "video/mp4"));
    let (won, lost) = if a.0 == StatusCode::CREATED {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(won.0, StatusCode::CREATED, "{}", won.1);
    assert_eq!(lost.0, StatusCode::CONFLICT, "{}", lost.1);
    assert_eq!(lost.1["error"], "upload_in_progress");

    // Cancelled: the staging object goes, and the next may start.
    let id = won.1["id"].as_str().unwrap();
    w.put(id, b"clip").await;
    let r = w.delete(&ann, id).await;
    assert_eq!(
        r["data"]["deleteOfflineScreen"]["history"],
        json!([]),
        "{r}"
    );
    assert!(w.store.keys().is_empty());
    assert_eq!(code(&w.delete(&ann, id).await), "not_found");
    assert_eq!(w.finalize(&ann, id).await.0, StatusCode::GONE);

    // Cancelled while converting: the row goes, so the worker stops.
    let id = w.upload(&ann).await;
    let (status, _) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::CONFLICT);
    w.delete(&ann, &id).await;
    assert_eq!(w.finalize(&ann, &id).await.0, StatusCode::NOT_FOUND);

    for _ in 0..3 {
        let id = w.upload(&ann).await;
        w.delete(&ann, &id).await;
    }
    assert_eq!(w.mine(&ann).await["uploadsLeft"], 0);
    let (status, body) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["error"], "rate_limited");
    w.exec(
        "UPDATE offline_screen_upload_attempts SET at = at - interval '24 hours'
          WHERE account_id = $1",
        ann.id,
    )
    .await;
    assert_eq!(
        w.open(&ann, 4, "video/mp4").await.0,
        StatusCode::CREATED,
        "a day later"
    );
    w.db.close().await;
}

#[tokio::test]
async fn picking_deleting_and_a_failed_upload() {
    let w = world!();
    let (ann, first) = w.showing("501", 1).await;
    let second = w.upload(&ann).await;
    // Your pick wins over the upload in progress.
    let r = w.set(&ann, Some(&first)).await;
    assert_eq!(
        r["data"]["setOfflineScreen"]["current"]["id"], *first,
        "{r}"
    );
    w.convert(&second, 2, true).await;
    let mine = w.mine(&ann).await;
    assert_eq!(mine["current"]["id"], *first);
    assert_eq!(mine["history"][0]["id"], *second, "newest first");
    let r = w.set(&ann, None).await;
    assert_eq!(r["data"]["setOfflineScreen"]["current"], Value::Null);
    assert_eq!(w.lookup("twitch/501").await, Value::Null);

    // One still converting can be picked: it shows once ready, the old one until then.
    w.set(&ann, Some(&first)).await;
    let third = w.upload(&ann).await;
    w.set(&ann, Some(&first)).await;
    let r = w.set(&ann, Some(&third)).await;
    assert_eq!(
        r["data"]["setOfflineScreen"]["current"]["id"], *first,
        "{r}"
    );
    w.convert(&third, 3, false).await;
    let shown = w.lookup("twitch/501").await;
    assert_eq!(shown["id"], *third);
    assert_eq!(shown["animated"], false);
    assert_eq!(
        (&shown["files"], &shown["duration_ms"]),
        (&json!([]), &Value::Null)
    );

    // Someone else's can't be picked or deleted.
    let bob = w.subscriber("502").await;
    assert_eq!(code(&w.set(&bob, Some(&first)).await), "not_found");
    assert_eq!(code(&w.delete(&bob, &first).await), "not_found");

    // Deleting the current one leaves none, and queues its files.
    let r = w.delete(&ann, &third).await;
    assert_eq!(
        r["data"]["deleteOfflineScreen"]["current"],
        Value::Null,
        "{r}"
    );
    assert_eq!(w.jobs(JOB_DELETE).await, 1);

    // A failed one says why, can't be picked, and goes with the next upload.
    let fourth = w.upload(&ann).await;
    w.exec(
        "UPDATE offline_screens SET state = 'failed', error_code = 'too_long', error = 'Too long.'
          WHERE id = $1",
        ids::from_text(&fourth).unwrap(),
    )
    .await;
    let mine = w.mine(&ann).await;
    assert_eq!(mine["history"][0]["errorCode"], "too_long");
    assert_eq!(code(&w.set(&ann, Some(&fourth)).await), "not_found");
    let fifth = w.upload(&ann).await;
    let ids: Vec<Value> = w.mine(&ann).await["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    assert_eq!(ids, [json!(fifth), json!(second), json!(first)]);
    w.db.close().await;
}

#[tokio::test]
async fn the_lookup_answers_null_in_every_other_case() {
    let w = world!();
    let (ann, _) = w.showing("601", 1).await;
    let bob = w.subscriber("602").await;
    let response = w
        .app
        .clone()
        .oneshot(
            Request::get("/v1/offline-screens/twitch/601")
                .header("origin", "https://www.twitch.tv")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let cache = response.headers()["cache-control"].to_str().unwrap();
    assert!(
        cache.starts_with("public, max-age=30, stale-while-revalidate=60"),
        "{cache}"
    );
    assert_eq!(response.headers()["access-control-allow-origin"], "*");
    assert!(response.headers().contains_key("etag"));

    for path in ["twitch/999", "kick/601", "twitch/602", "twitch/not-an-id"] {
        assert_eq!(w.lookup(path).await, Value::Null, "{path}");
    }
    let (status, body) = w
        .send(
            Request::get("/v1/offline-screens/youtube/1")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // The same account on Kick, and each platform switched off on its own.
    w.exec(
        "INSERT INTO identities (platform, platform_user_id, account_id, login, display_name)
         VALUES ('kick', '777', $1, 'ann', 'ann')",
        ann.id,
    )
    .await;
    assert!(w.lookup("kick/777").await.is_object());
    let platforms = "mutation($t: Boolean, $k: Boolean) {
        setOfflineScreenPlatforms(twitch: $t, kick: $k) { twitch kick } }";
    let r = w.gql(Some(&ann), platforms, json!({ "t": false })).await;
    assert_eq!(
        r["data"]["setOfflineScreenPlatforms"],
        json!({ "twitch": false, "kick": true }),
        "{r}"
    );
    assert_eq!(w.lookup("twitch/601").await, Value::Null);
    assert!(w.lookup("kick/777").await.is_object());
    let r = w
        .gql(Some(&ann), platforms, json!({ "t": true, "k": false }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert!(w.lookup("twitch/601").await.is_object());
    assert_eq!(w.lookup("kick/777").await, Value::Null);

    // Blocked, deleted, lapsed; and back.
    for (off, on) in [
        ("blocked_at = now()", "blocked_at = NULL"),
        ("deleted_at = now()", "deleted_at = NULL"),
    ] {
        w.exec(&format!("UPDATE accounts SET {off} WHERE id = $1"), ann.id)
            .await;
        assert_eq!(w.lookup("twitch/601").await, Value::Null, "{off}");
        w.exec(&format!("UPDATE accounts SET {on} WHERE id = $1"), ann.id)
            .await;
        assert!(w.lookup("twitch/601").await.is_object());
    }
    w.exec(
        "UPDATE account_subscriptions SET starts_at = now() - interval '2 days',
                ends_at = now() - interval '1 second' WHERE account_id = $1",
        ann.id,
    )
    .await;
    assert_eq!(w.lookup("twitch/601").await, Value::Null, "lapsed");
    let mine = w.mine(&ann).await;
    assert_eq!(mine["subscribed"], false);
    assert!(mine["current"].is_object(), "kept");
    let current = mine["current"]["id"].as_str().unwrap();
    assert_eq!(
        code(&w.set(&ann, Some(current)).await),
        "subscription_required"
    );
    w.subscribe(&ann).await;
    assert!(w.lookup("twitch/601").await.is_object(), "resubscribed");
    drop(bob);
    w.db.close().await;
}

#[tokio::test]
async fn a_removal_takes_shared_bytes_from_everyone_the_caller_may_act_on() {
    let w = world!();
    let (ann, screen) = w.showing("701", 7).await;
    let (_twin, _) = w.showing("702", 7).await;
    let (_other, _) = w.showing("703", 8).await;
    let mod_ = w.staff("704", 10, REMOVE_PERMS).await;
    let plain = w.user("705").await;

    assert_eq!(code(&w.remove(&plain, &ann, None).await), "forbidden");
    let only_stop = w.staff("706", 10, &["offline_screens.restrict"]).await;
    assert_eq!(code(&w.remove(&only_stop, &ann, None).await), "forbidden");
    w.subscribe(&mod_).await;
    let own = w.upload(&mod_).await;
    w.convert(&own, 9, true).await;
    assert_eq!(code(&w.remove(&mod_, &mod_, None).await), "own_account");

    // Another account's screen under this account's name isn't found.
    let r = w.remove(&mod_, &ann, Some(&own)).await;
    assert_eq!(code(&r), "not_found", "{r}");
    let r = w.remove(&mod_, &ann, Some(&screen)).await;
    assert_eq!(r["data"]["removeAccountOfflineScreen"], true, "{r}");
    for path in ["twitch/701", "twitch/702"] {
        assert_eq!(w.lookup(path).await, Value::Null, "{path}");
    }
    assert!(w.lookup("twitch/703").await.is_object(), "other bytes stay");
    assert_eq!(w.jobs(JOB_DELETE).await, 1);
    assert_eq!(
        w.count(
            "SELECT count(*) FROM notifications WHERE kind = 'account.offline_screen_removed'
                AND payload->>'reason' = 'nsfw'"
        )
        .await,
        2
    );
    let r = w.remove(&mod_, &ann, None).await;
    assert_eq!(r["data"]["removeAccountOfflineScreen"], false, "none left");

    // The block list, and lifting it.
    let blocked = "{ blockedOfflineScreens { total items { sha256 createdBy { id } } } }";
    assert_eq!(
        code(&w.gql(Some(&only_stop), blocked, json!({})).await),
        "forbidden"
    );
    let r = w.gql(Some(&mod_), blocked, json!({})).await;
    let sha = "07".repeat(32);
    assert_eq!(r["data"]["blockedOfflineScreens"]["total"], 1, "{r}");
    assert_eq!(
        r["data"]["blockedOfflineScreens"]["items"][0]["sha256"],
        *sha
    );
    let lift = "mutation($h: String!) { liftOfflineScreenBlock(sha256: $h) }";
    assert_eq!(
        code(&w.gql(Some(&mod_), lift, json!({ "h": "abc" })).await),
        "bad_hash"
    );
    for expected in [true, false] {
        let r = w.gql(Some(&mod_), lift, json!({ "h": sha })).await;
        assert_eq!(r["data"]["liftOfflineScreenBlock"], expected, "{r}");
    }

    // Staff of the same rank keep theirs, and so the files stay.
    let peer = w.staff("707", 10, &["users.view"]).await;
    w.subscribe(&peer).await;
    let id = w.upload(&peer).await;
    w.convert(&id, 8, true).await;
    let other = w.showing("708", 8).await.0;
    let r = w.remove(&mod_, &other, None).await;
    assert_eq!(r["data"]["removeAccountOfflineScreen"], true, "{r}");
    assert_eq!(w.lookup("twitch/703").await, Value::Null);
    assert!(w.lookup("twitch/707").await.is_object());
    assert_eq!(w.jobs(JOB_DELETE).await, 1, "no second one");
    assert_eq!(
        w.count(
            "SELECT count(*) FROM audit_log WHERE action = 'offline_screen.removed'
                AND after_json->>'files_kept' = 'true'"
        )
        .await,
        1
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_stop_refuses_uploads_and_cancels_the_one_in_progress() {
    let w = world!();
    let (ann, shown) = w.showing("801", 1).await;
    let mod_ = w.staff("802", 10, REMOVE_PERMS).await;
    let converting = w.upload(&ann).await;

    let until = (chrono::Utc::now() + Duration::days(3)).to_rfc3339();
    let r = w.restrict(&mod_, &ann, json!({ "u": until })).await;
    let admin = &r["data"]["restrictOfflineScreenUploads"];
    assert_eq!(admin["restriction"]["active"], true, "{r}");
    assert_eq!(admin["restriction"]["reason"], "spam");
    assert_eq!(admin["shown"], true, "the current one stays");
    assert_eq!(admin["screens"], 1);
    let mine = w.mine(&ann).await;
    assert_eq!(mine["history"][0]["state"], "FAILED");
    assert_eq!(mine["history"][0]["errorCode"], "restricted");
    assert!(mine["blocked"]["until"].is_string());
    // The worker finishing now changes nothing.
    w.convert(&converting, 2, true).await;
    assert_eq!(w.mine(&ann).await["current"]["id"], *shown);
    let (status, body) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "offline_screen_restricted");
    assert!(
        body["message"].as_str().unwrap().contains("until 20"),
        "{body}"
    );

    // For good, with the current one removed. That needs the other permission too.
    let only_stop = w.staff("803", 10, &["offline_screens.restrict"]).await;
    let r = w.restrict(&only_stop, &ann, json!({ "x": true })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.restrict(&mod_, &ann, json!({ "x": true })).await;
    assert_eq!(
        r["data"]["restrictOfflineScreenUploads"]["current"],
        Value::Null,
        "{r}"
    );
    let (_, body) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(body["message"], "You can't upload offline screens anymore.");

    // Between opening and finalizing: the stop is what it says.
    let bob = w.subscriber("804").await;
    let (_, up) = w.open(&bob, 4, "video/mp4").await;
    let id = up["id"].as_str().unwrap();
    w.put(id, b"clip").await;
    w.restrict(&mod_, &bob, json!({})).await;
    let (status, body) = w.finalize(&bob, id).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "offline_screen_restricted");

    let lift = format!(
        "mutation($a: String!) {{ liftOfflineScreenRestriction(accountId: $a) {{ {ADMIN} }} }}"
    );
    let r = w.gql(Some(&mod_), &lift, json!({ "a": bob.tid() })).await;
    assert_eq!(
        r["data"]["liftOfflineScreenRestriction"]["restriction"],
        Value::Null,
        "{r}"
    );
    assert_eq!(w.open(&bob, 4, "video/mp4").await.0, StatusCode::CREATED);
    for action in ["restricted", "restriction_lifted"] {
        assert!(
            w.count(&format!(
                "SELECT count(*) FROM audit_log WHERE action = 'offline_screen.{action}'"
            ))
            .await
                > 0,
            "{action}"
        );
    }
    let admin =
        format!("query($a: String!) {{ accountOfflineScreen(accountId: $a) {{ {ADMIN} }} }}");
    assert_eq!(
        code(&w.gql(Some(&bob), &admin, json!({ "a": ann.tid() })).await),
        "forbidden"
    );
    let viewer = w.staff("805", 5, &["users.view"]).await;
    let r = w
        .gql(Some(&viewer), &admin, json!({ "a": ann.tid() }))
        .await;
    assert_eq!(r["data"]["accountOfflineScreen"]["shown"], false, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn whoever_may_not_upload_offline_screens_any_more_is_told() {
    let w = world!();
    let ann = w.user("811").await;
    let mod_ = w.staff("812", 10, REMOVE_PERMS).await;
    let r = w.restrict(&mod_, &ann, json!({})).await;
    assert!(r["errors"].is_null(), "{r}");

    let mut conn = w.db.conn().await;
    let told: Value = sqlx::query_scalar(
        "SELECT payload FROM notifications
          WHERE account_id = $1 AND kind = 'account.uploads_stopped'",
    )
    .bind(ann.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(
        told,
        json!({ "what": "offline_screen", "until": null, "reason": "spam" })
    );
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn reports_are_filed_dismissed_and_actioned() {
    let w = world!();
    let (ann, screen) = w.showing("901", 1).await;
    let bob = w.user("902").await;
    let cat = w.user("903").await;
    assert_eq!(code(&w.report(&ann, &screen, "x").await), "own_account");
    assert_eq!(code(&w.report(&bob, &screen, " ").await), "bad_reason");
    assert_eq!(code(&w.report(&bob, &bob.tid(), "x").await), "not_found");
    let r = w.report(&bob, &screen, "flashing").await;
    assert_eq!(r["data"]["reportOfflineScreen"], true, "{r}");
    assert_eq!(
        code(&w.report(&bob, &screen, "x").await),
        "already_reported"
    );
    w.report(&cat, &screen, "nsfw").await;

    let mod_ = w
        .staff("904", 10, &["reports.manage", "offline_screens.remove"])
        .await;
    let queue = "{ reportQueue { total items { id kind emote { id } picture { sha256 }
        offlineScreen { id state } } } }";
    let r = w.gql(Some(&mod_), queue, json!({})).await;
    let items = &r["data"]["reportQueue"]["items"];
    assert_eq!(r["data"]["reportQueue"]["total"], 2, "{r}");
    assert_eq!(items[0]["kind"], "OFFLINE_SCREEN");
    assert_eq!(items[0]["offlineScreen"]["id"], *screen);
    assert_eq!(items[0]["picture"], Value::Null);
    let page = w.queue(&mod_, "REPORTED", None, 50).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(page["items"][0]["openReports"], 2);
    assert_eq!(page["items"][0]["reasons"], json!(["nsfw", "flashing"]));
    // The admin menu's number counts screens, not reports.
    let waiting = "{ reportedOfflineScreens }";
    let r = w.gql(Some(&mod_), waiting, json!({})).await;
    assert_eq!(r["data"]["reportedOfflineScreens"], 1, "{r}");
    let r = w.gql(Some(&bob), waiting, json!({})).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    let resolve = "mutation($id: String!, $a: ReportAction!) {
        resolveReport(id: $id, action: $a) { state offlineScreen { id } } }";
    let (first, second) = (items[0]["id"].clone(), items[1]["id"].clone());
    let r = w
        .gql(
            Some(&mod_),
            resolve,
            json!({ "id": first, "a": "TAKE_DOWN" }),
        )
        .await;
    assert_eq!(code(&r), "bad_report_action", "{r}");
    let r = w
        .gql(Some(&mod_), resolve, json!({ "id": first, "a": "DISMISS" }))
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "DISMISSED", "{r}");
    let reviewer = w.staff("905", 10, &["reports.manage"]).await;
    let remove = json!({ "id": second, "a": "REMOVE_PICTURE" });
    assert_eq!(
        code(&w.gql(Some(&reviewer), resolve, remove.clone()).await),
        "forbidden"
    );
    let r = w.gql(Some(&mod_), resolve, remove).await;
    assert_eq!(r["data"]["resolveReport"]["state"], "ACTIONED", "{r}");
    assert_eq!(r["data"]["resolveReport"]["offlineScreen"], Value::Null);
    assert_eq!(w.lookup("twitch/901").await, Value::Null);

    // Deleted by its owner: the open report closes with it.
    let (dan, screen) = w.showing("906", 2).await;
    w.report(&bob, &screen, "x").await;
    w.delete(&dan, &screen).await;
    assert_eq!(
        w.count("SELECT count(*) FROM reports WHERE state = 'open'")
            .await,
        0
    );
    w.db.close().await;
}

#[tokio::test]
async fn the_staff_queue_pages_through_every_tab() {
    let w = world!();
    let mod_ = w.staff("1000", 10, REMOVE_PERMS).await;
    let bob = w.user("1001").await;
    let r = w.gql(Some(&bob), QUEUE, json!({ "t": "RECENT" })).await;
    assert_eq!(code(&r), "forbidden");
    let mut screens = Vec::new();
    for n in 1..=3u8 {
        let (user, id) = w.showing(&format!("101{n}"), n).await;
        w.report(&bob, &id, "look").await;
        screens.push((user, id));
    }
    let id = |n: usize| json!(screens[n].1);

    // Newest first, no line twice, `next` only while more follow.
    let page = w.queue(&mod_, "RECENT", None, 2).await;
    let items = page["items"].as_array().unwrap();
    assert_eq!((&items[0]["id"], &items[1]["id"]), (&id(2), &id(1)));
    assert_eq!(items[0]["shown"], true);
    assert_eq!(items[0]["openReports"], 1);
    assert!(
        items[0]["framesUrl"]
            .as_str()
            .unwrap()
            .ends_with("/frames.webp")
    );
    assert_eq!(items[0]["blocked"], false);
    let next = page["next"].as_str().unwrap();
    let last = w.queue(&mod_, "RECENT", Some(next), 2).await;
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert_eq!(last["items"][0]["id"], id(0));
    assert_eq!(last["next"], Value::Null);

    // The longest waiting first; a cursor of another tab is refused.
    let page = w.queue(&mod_, "REPORTED", None, 2).await;
    assert_eq!(page["items"][0]["id"], id(0));
    let after = page["next"].as_str().unwrap();
    let last = w.queue(&mod_, "REPORTED", Some(after), 2).await;
    assert_eq!(last["items"][0]["id"], id(2));
    assert_eq!(last["next"], Value::Null);
    let r = w
        .gql(Some(&mod_), QUEUE, json!({ "t": "RECENT", "a": after }))
        .await;
    assert_eq!(code(&r), "bad_cursor", "{r}");

    for (user, _) in &screens {
        w.remove(&mod_, user, None).await;
    }
    assert_eq!(w.queue(&mod_, "RECENT", None, 2).await["items"], json!([]));
    let page = w.queue(&mod_, "REMOVED", None, 2).await;
    let line = &page["items"][0];
    let mut conn = w.db.conn().await;
    let public = public_ids::public_text(&mut conn, screens[2].0.id)
        .await
        .unwrap()
        .unwrap();
    drop(conn);
    assert_eq!(line["account"]["id"], public, "{page}");
    assert_eq!(line["screen"], Value::Null);
    assert_eq!(line["reasons"], json!(["nsfw"]));
    assert!(line["removedBy"].is_object());
    assert_eq!(line["sha256"], "03".repeat(32));
    assert_eq!(line["blocked"], true);
    let next = page["next"].as_str().unwrap();
    let last = w.queue(&mod_, "REMOVED", Some(next), 2).await;
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert_eq!(last["next"], Value::Null);
    w.db.close().await;
}

#[tokio::test]
async fn erase_and_the_data_export() {
    let w = world!();
    let (ann, _) = w.showing("1101", 1).await;
    let mod_ = w.staff("1102", 10, REMOVE_PERMS).await;
    let (status, up) = w.open(&ann, 4, "video/mp4").await;
    assert_eq!(status, StatusCode::CREATED, "{up}");
    w.restrict(&mod_, &ann, json!({})).await;
    let r = w
        .gql(Some(&ann), "mutation { exportMyData }", json!({}))
        .await;
    let doc: Value = serde_json::from_str(
        r["data"]["exportMyData"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}")),
    )
    .unwrap();
    let screens = &doc["offline_screens"];
    assert_eq!(screens["show_on_twitch"], true, "{doc}");
    assert_eq!(screens["screens"].as_array().unwrap().len(), 1);
    assert_eq!(screens["screens"][0]["current"], true);
    assert_eq!(doc["offline_screen_restrictions"][0]["reason"], "spam");
    assert!(!doc.to_string().contains(&mod_.tid()), "not who placed it");

    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, ann.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(db::list(&mut conn, ann.id).await.unwrap().is_empty());
    // The one never sent is left to the clean-up, already run out.
    let left: Vec<(String, bool)> = sqlx::query_as(
        "SELECT state, expires_at <= now() FROM offline_screens WHERE account_id = $1",
    )
    .bind(ann.id)
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(left, [("uploading".to_owned(), true)]);
    drop(conn);
    assert_eq!(w.jobs(JOB_DELETE).await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM offline_screen_restrictions")
            .await,
        0
    );
    w.db.close().await;
}
