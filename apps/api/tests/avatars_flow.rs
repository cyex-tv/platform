//! Custom profile pictures (ADR 0051) end to end through the real router against a real
//! Postgres: upload → ready → current, the 6th upload dropping the oldest (and queueing its
//! files' deletion), switching back and off, lapse hiding the picture and resubscribing bringing
//! it back, staff removal (reverts, deletes the content everywhere, notifies, audits, needs the
//! permission), restrictions for good and until a time (upload refused with the right message)
//! and their lift, the public lookup's shape and cache headers, and erase. Runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::io::Cursor;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::roles::{self, NewRole};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{avatars, ids, subscriptions};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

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
}

fn png(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x % 256) as u8, (y % 256) as u8, seed, 255])
    })
    .write_to(&mut out, ImageFormat::Png)
    .unwrap();
    out.into_inner()
}

const BOUNDARY: &str = "cyextvavatarboundary7";

fn form(file: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"me.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const MINE: &str = "{ myAvatars { subscribed currentId animated fallbackPlatform fallbackAvatar
    blocked { until } limits { history maxBytes }
    pictures { id state animated files { staticUrl animatedUrl sizes { size staticUrl } } } } }";
const SET: &str = "mutation($id: String) { setAvatar(id: $id) { currentId } }";
const ANIMATED: &str = "mutation($a: Boolean!) { setAvatarAnimated(animated: $a) { animated } }";
const DELETE: &str =
    "mutation($id: String!) { deleteAvatar(id: $id) { pictures { id } currentId } }";
const REMOVE: &str =
    "mutation($a: String!, $r: String!) { removeAccountAvatar(accountId: $a, reason: $r) }";
const RESTRICT: &str = "mutation($a: String!, $r: String!, $u: String, $x: Boolean) {
    restrictAvatarUploads(accountId: $a, reason: $r, until: $u, removeCurrent: $x) {
        shown pictures restriction { until reason active createdBy { id } } } }";
const LIFT: &str =
    "mutation($a: String!) { liftAvatarRestriction(accountId: $a) { restriction { id } } }";
const ADMIN: &str = "query($a: String!) { accountAvatar(accountId: $a) { shown pictures current { id } restriction { id } } }";
const PROFILE_AVATAR: &str = "query($id: String!) { accountProfile(accountId: $id) { account { avatar avatarPlatform avatarCustom { staticUrl animated } } } }";

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_store(Store::memory())
            .with_cdn_url("https://cdn.example.test");
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    async fn user(&self, twitch_id: &str) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let avatar = format!("https://twitch.example.test/{twitch_id}.png");
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: twitch_id,
                login: &login,
                display_name: &login,
                avatar: Some(&avatar),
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

    async fn subscriber(&self, twitch_id: &str) -> User {
        let user = self.user(twitch_id).await;
        self.subscribe(&user).await;
        user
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

    async fn lapse(&self, user: &User) {
        let mut conn = self.db.conn().await;
        sqlx::query(
            "UPDATE account_subscriptions SET starts_at = now() - interval '2 days',
                    ends_at = now() - interval '1 second' WHERE account_id = $1",
        )
        .bind(user.id)
        .execute(&mut *conn)
        .await
        .unwrap();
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
        let request = request
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn upload(&self, user: &User, file: &[u8]) -> (StatusCode, Value) {
        let request = Request::post("/v1/me/avatar")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(form(file)))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// What the worker does once a picture's files are made.
    async fn finish(&self, user: &User) {
        let mut conn = self.db.conn().await;
        for a in avatars::list(&mut conn, user.id).await.unwrap() {
            if a.state != "ready" {
                avatars::set_ready_content(&mut conn, &a.sha256, &json!([{ "name": "4x.webp" }]))
                    .await
                    .unwrap();
            }
        }
    }

    async fn jobs(&self, kind: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = $1")
            .bind(kind)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn profile_avatar(&self, user: &User) -> Value {
        self.gql(None, PROFILE_AVATAR, json!({ "id": user.tid() }))
            .await["data"]["accountProfile"]["account"]
            .clone()
    }
}

macro_rules! world {
    () => {
        match World::new().await {
            Some(w) => w,
            None => return,
        }
    };
}

#[tokio::test]
async fn upload_ready_current_and_the_history_cap() {
    let w = world!();
    let ann = w.subscriber("8101").await;
    let (status, body) = w.upload(&ann, &png(300, 200, 1)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["pictures"][0]["state"], "processing");
    let first = body["pictures"][0]["id"].as_str().unwrap().to_owned();
    // It becomes the picture once its files are made; the old one shows meanwhile.
    assert_eq!(body["current_id"], Value::Null);
    assert_eq!(w.jobs(avatars::TRANSCODE_JOB).await, 1);
    // Processing: the connection's picture still shows.
    let shown = w.profile_avatar(&ann).await;
    assert_eq!(shown["avatar"], "https://twitch.example.test/8101.png");
    assert_eq!(shown["avatarCustom"], Value::Null);

    w.finish(&ann).await;
    let r = w.gql(Some(&ann), MINE, json!({})).await;
    assert_eq!(r["data"]["myAvatars"]["currentId"], first.as_str(), "{r}");
    let shown = w.profile_avatar(&ann).await;
    let url = shown["avatar"].as_str().unwrap();
    assert!(
        url.starts_with("https://cdn.example.test/avatars/") && url.ends_with("/4x.webp"),
        "{url}"
    );
    assert_eq!(
        shown["avatarPlatform"],
        "https://twitch.example.test/8101.png"
    );
    assert_eq!(shown["avatarCustom"]["animated"], false);

    // Four more: five kept. The sixth drops the oldest and queues its files' deletion.
    for seed in 2..=5 {
        assert_eq!(
            w.upload(&ann, &png(64, 64, seed)).await.0,
            StatusCode::ACCEPTED
        );
        w.finish(&ann).await;
    }
    let (_, body) = w.upload(&ann, &png(64, 64, 6)).await;
    let ids: Vec<&str> = body["pictures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 5);
    assert!(!ids.contains(&first.as_str()), "the oldest went");
    assert_eq!(w.jobs(avatars::DELETE_JOB).await, 1);
    // The same bytes again take no new slot.
    let (_, again) = w.upload(&ann, &png(64, 64, 6)).await;
    assert_eq!(again["pictures"].as_array().unwrap().len(), 5);

    // Switch back to an older one, then off; the history stays.
    w.finish(&ann).await;
    let older = ids[3];
    let r = w.gql(Some(&ann), SET, json!({ "id": older })).await;
    assert_eq!(r["data"]["setAvatar"]["currentId"], older, "{r}");
    let r = w.gql(Some(&ann), SET, json!({ "id": null })).await;
    assert_eq!(r["data"]["setAvatar"]["currentId"], Value::Null);
    assert_eq!(
        w.profile_avatar(&ann).await["avatar"],
        "https://twitch.example.test/8101.png"
    );
    let r = w.gql(Some(&ann), MINE, json!({})).await;
    assert_eq!(
        r["data"]["myAvatars"]["pictures"].as_array().unwrap().len(),
        5
    );
    assert_eq!(r["data"]["myAvatars"]["fallbackPlatform"], "TWITCH");
    // Another account's picture can't be picked.
    let bob = w.subscriber("8102").await;
    let r = w.gql(Some(&bob), SET, json!({ "id": older })).await;
    assert_eq!(code(&r), "not_found");
    // Delete one from the history.
    let r = w.gql(Some(&ann), DELETE, json!({ "id": older })).await;
    assert_eq!(
        r["data"]["deleteAvatar"]["pictures"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    w.db.close().await;
}

#[tokio::test]
async fn lapse_hides_and_resubscribing_brings_it_back() {
    let w = world!();
    let ann = w.subscriber("8201").await;
    w.upload(&ann, &png(80, 80, 1)).await;
    w.finish(&ann).await;
    assert!(w.profile_avatar(&ann).await["avatarCustom"].is_object());
    w.gql(Some(&ann), ANIMATED, json!({ "a": false })).await;

    w.lapse(&ann).await;
    let shown = w.profile_avatar(&ann).await;
    assert_eq!(shown["avatar"], "https://twitch.example.test/8201.png");
    assert_eq!(shown["avatarCustom"], Value::Null);
    // Not a subscriber: no upload, the history is kept.
    let (status, body) = w.upload(&ann, &png(80, 80, 2)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "subscription_required");
    let r = w.gql(Some(&ann), MINE, json!({})).await;
    assert_eq!(r["data"]["myAvatars"]["subscribed"], false);
    assert_eq!(
        r["data"]["myAvatars"]["pictures"].as_array().unwrap().len(),
        1
    );

    w.subscribe(&ann).await;
    assert!(w.profile_avatar(&ann).await["avatarCustom"].is_object());
    w.db.close().await;
}

#[tokio::test]
async fn staff_remove_and_restrict() {
    let w = world!();
    let ann = w.subscriber("8301").await;
    let twin = w.subscriber("8302").await;
    let same = png(90, 90, 7);
    w.upload(&ann, &same).await;
    w.finish(&ann).await;
    // The same bytes from another account reuse the made files at once.
    let (_, body) = w.upload(&twin, &same).await;
    assert_eq!(body["pictures"][0]["state"], "ready", "{body}");

    let nobody = w.user("8303").await;
    let r = w
        .gql(
            Some(&nobody),
            REMOVE,
            json!({ "a": ann.tid(), "r": "nsfw" }),
        )
        .await;
    assert_eq!(code(&r), "forbidden");
    let mod_ = w
        .staff("8304", &["avatars.remove", "avatars.restrict"])
        .await;
    let r = w
        .gql(Some(&mod_), REMOVE, json!({ "a": ann.tid(), "r": " " }))
        .await;
    assert_eq!(code(&r), "bad_reason");
    let r = w
        .gql(Some(&mod_), REMOVE, json!({ "a": ann.tid(), "r": "nsfw" }))
        .await;
    assert_eq!(r["data"]["removeAccountAvatar"], true, "{r}");
    // Reverted for both, the files queued with force, both told, audited.
    for u in [&ann, &twin] {
        assert_eq!(w.profile_avatar(u).await["avatarCustom"], Value::Null);
    }
    let mut conn = w.db.conn().await;
    let forced: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM jobs WHERE kind = 'avatar.delete' AND payload->>'force' = 'true'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(forced, 1);
    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE kind = 'account.avatar_removed' AND account_id = ANY($1)",
    )
    .bind(vec![ann.id, twin.id])
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(told, 2);
    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'avatar.removed'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(audited, 1);
    drop(conn);

    // For a while: the upload says until when; for good: "anymore"; lifted: uploads again.
    let until = (chrono::Utc::now() + Duration::days(3)).to_rfc3339();
    let r = w
        .gql(
            Some(&mod_),
            RESTRICT,
            json!({ "a": ann.tid(), "r": "spam", "u": until }),
        )
        .await;
    assert_eq!(
        r["data"]["restrictAvatarUploads"]["restriction"]["active"], true,
        "{r}"
    );
    let (status, body) = w.upload(&ann, &png(90, 90, 8)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "avatar_restricted");
    assert!(
        body["message"].as_str().unwrap().contains("until 20"),
        "{body}"
    );
    w.gql(
        Some(&mod_),
        RESTRICT,
        json!({ "a": ann.tid(), "r": "again" }),
    )
    .await;
    let (_, body) = w.upload(&ann, &png(90, 90, 8)).await;
    assert_eq!(
        body["message"],
        "You can't upload profile pictures anymore."
    );
    let r = w.gql(Some(&ann), MINE, json!({})).await;
    assert_eq!(r["data"]["myAvatars"]["blocked"]["until"], Value::Null);
    assert!(r["data"]["myAvatars"]["blocked"].is_object());
    let r = w.gql(Some(&mod_), LIFT, json!({ "a": ann.tid() })).await;
    assert_eq!(
        r["data"]["liftAvatarRestriction"]["restriction"],
        Value::Null,
        "{r}"
    );
    assert_eq!(
        w.upload(&ann, &png(90, 90, 8)).await.0,
        StatusCode::ACCEPTED
    );
    let r = w.gql(Some(&mod_), ADMIN, json!({ "a": ann.tid() })).await;
    assert_eq!(r["data"]["accountAvatar"]["pictures"], 1, "{r}");
    // Nobody acts on their own account.
    let r = w
        .gql(Some(&mod_), RESTRICT, json!({ "a": mod_.tid(), "r": "x" }))
        .await;
    assert_eq!(code(&r), "own_account");
    w.db.close().await;
}

#[tokio::test]
async fn the_public_lookup_and_its_cache_headers() {
    let w = world!();
    let ann = w.subscriber("8401").await;
    w.user("8402").await;
    w.upload(&ann, &png(64, 64, 3)).await;
    w.finish(&ann).await;
    let response = w
        .app
        .clone()
        .oneshot(
            Request::get("/v1/avatars/users?platform=twitch&ids=8401,8402,9999")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cache = response.headers()["cache-control"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(cache.starts_with("public, max-age=30"), "{cache}");
    assert!(response.headers().contains_key("etag"));
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let users = body["users"].as_array().unwrap();
    assert_eq!(users.len(), 2, "{body}");
    assert_eq!(users[0]["platform_user_id"], "8401");
    assert_eq!(users[0]["custom"]["sizes"].as_array().unwrap().len(), 4);
    assert_eq!(users[0]["custom"]["animated_preferred"], true);
    assert_eq!(users[1]["custom"], Value::Null);
    assert_eq!(
        users[1]["platform_url"],
        "https://twitch.example.test/8402.png"
    );
    w.db.close().await;
}

#[tokio::test]
async fn erase_removes_the_pictures_and_queues_their_files() {
    let w = world!();
    let ann = w.subscriber("8501").await;
    w.upload(&ann, &png(64, 64, 4)).await;
    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, ann.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(avatars::list(&mut conn, ann.id).await.unwrap().is_empty());
    drop(conn);
    assert_eq!(w.jobs(avatars::DELETE_JOB).await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn a_removal_spares_holders_the_caller_may_not_act_on() {
    let w = world!();
    let ann = w.subscriber("8601").await;
    let same = png(80, 80, 11);
    w.upload(&ann, &same).await;
    w.finish(&ann).await;
    // Staff of the same rank as the moderator (position 10) has the same bytes.
    let peer = w.staff("8602", &["users.view"]).await;
    w.subscribe(&peer).await;
    let (_, body) = w.upload(&peer, &same).await;
    assert_eq!(body["pictures"][0]["state"], "ready", "{body}");
    let mod_ = w.staff("8603", &["avatars.remove"]).await;
    let r = w
        .gql(Some(&mod_), REMOVE, json!({ "a": ann.tid(), "r": "nsfw" }))
        .await;
    assert_eq!(r["data"]["removeAccountAvatar"], true, "{r}");
    // Ann's goes; the peer keeps theirs, and so the files stay.
    assert_eq!(w.profile_avatar(&ann).await["avatarCustom"], Value::Null);
    assert!(w.profile_avatar(&peer).await["avatarCustom"].is_object());
    assert_eq!(w.jobs(avatars::DELETE_JOB).await, 0);
    let mut conn = w.db.conn().await;
    let kept: Value = sqlx::query_scalar(
        "SELECT after_json->'files_kept' FROM audit_log WHERE action = 'avatar.removed'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(kept, true);
    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE kind = 'account.avatar_removed' AND account_id = $1",
    )
    .bind(peer.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(told, 0);
    w.db.close().await;
}

#[tokio::test]
async fn a_removal_or_stop_cancels_an_upload_waiting_for_its_files() {
    let w = world!();
    let ann = w.subscriber("8701").await;
    w.upload(&ann, &png(70, 70, 1)).await;
    w.finish(&ann).await;
    // A second upload waits for its files; staff remove the current one meanwhile.
    w.upload(&ann, &png(70, 70, 2)).await;
    let mod_ = w
        .staff("8702", &["avatars.remove", "avatars.restrict"])
        .await;
    let r = w
        .gql(Some(&mod_), REMOVE, json!({ "a": ann.tid(), "r": "nsfw" }))
        .await;
    assert_eq!(r["data"]["removeAccountAvatar"], true, "{r}");
    w.finish(&ann).await;
    let r = w.gql(Some(&ann), MINE, json!({})).await;
    assert_eq!(r["data"]["myAvatars"]["currentId"], Value::Null, "{r}");

    // A stop does the same.
    let bob = w.subscriber("8703").await;
    w.upload(&bob, &png(70, 70, 3)).await;
    let r = w
        .gql(
            Some(&mod_),
            RESTRICT,
            json!({ "a": bob.tid(), "r": "spam" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    w.finish(&bob).await;
    let r = w.gql(Some(&bob), MINE, json!({})).await;
    assert_eq!(r["data"]["myAvatars"]["currentId"], Value::Null, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn refused_files_use_the_hourly_allowance() {
    let w = world!();
    let ann = w.subscriber("8801").await;
    for _ in 0..10 {
        let (status, _) = w.upload(&ann, b"not a picture").await;
        assert_ne!(status, StatusCode::ACCEPTED);
    }
    let (status, body) = w.upload(&ann, &png(64, 64, 5)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    w.db.close().await;
}

#[tokio::test]
async fn a_stopped_account_is_refused_before_the_body_is_read() {
    let w = world!();
    let ann = w.subscriber("8901").await;
    let mod_ = w.staff("8902", &["avatars.restrict"]).await;
    w.gql(
        Some(&mod_),
        RESTRICT,
        json!({ "a": ann.tid(), "r": "spam" }),
    )
    .await;
    // Over the size cap: refused for the stop, not for the size.
    let (status, body) = w.upload(&ann, &vec![0u8; 9 * 1024 * 1024]).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "avatar_restricted");
    // No attempt was counted for it.
    let mut conn = w.db.conn().await;
    assert_eq!(
        avatars::recent_attempts(&mut conn, ann.id).await.unwrap(),
        0
    );
    drop(conn);
    // Not a subscriber: the same.
    let bob = w.user("8903").await;
    let (status, body) = w.upload(&bob, &vec![0u8; 9 * 1024 * 1024]).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "subscription_required");
    w.db.close().await;
}

#[tokio::test]
async fn the_data_export_lists_pictures_and_stops() {
    let w = world!();
    let ann = w.subscriber("9001").await;
    w.upload(&ann, &png(64, 64, 6)).await;
    w.finish(&ann).await;
    let mod_ = w.staff("9002", &["avatars.restrict"]).await;
    w.gql(
        Some(&mod_),
        RESTRICT,
        json!({ "a": ann.tid(), "r": "spam" }),
    )
    .await;
    let r = w
        .gql(Some(&ann), "mutation { exportMyData }", json!({}))
        .await;
    let doc: Value = serde_json::from_str(
        r["data"]["exportMyData"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}")),
    )
    .unwrap();
    let pics = &doc["profile_pictures"];
    assert_eq!(pics["show_animated"], true, "{doc}");
    assert_eq!(pics["pictures"].as_array().unwrap().len(), 1);
    assert_eq!(pics["pictures"][0]["current"], true);
    assert_eq!(pics["pictures"][0]["state"], "ready");
    assert_eq!(pics["pictures"][0]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(doc["avatar_restrictions"][0]["reason"], "spam");
    // Who placed it isn't in the export.
    assert!(!doc.to_string().contains(&mod_.tid()));
    w.db.close().await;
}

#[tokio::test]
async fn a_blocked_account_shows_its_connection_picture() {
    let w = world!();
    let ann = w.subscriber("9101").await;
    w.upload(&ann, &png(64, 64, 9)).await;
    w.finish(&ann).await;
    let mut conn = w.db.conn().await;
    let before = cyex_tv_db::reads::summaries(&mut conn, &[ann.id])
        .await
        .unwrap();
    assert!(before[&ann.id].custom_sha256.is_some());
    sqlx::query("UPDATE accounts SET blocked_at = now() WHERE id = $1")
        .bind(ann.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    let after = cyex_tv_db::reads::summaries(&mut conn, &[ann.id])
        .await
        .unwrap();
    assert_eq!(after[&ann.id].custom_sha256, None);
    assert_eq!(
        after[&ann.id].avatar.as_deref(),
        Some("https://twitch.example.test/9101.png")
    );
    drop(conn);
    w.db.close().await;
}
