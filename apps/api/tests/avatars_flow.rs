//! Custom profile pictures (ADR 0051) end to end through the real router against a real
//! Postgres: upload → ready → current, the 6th upload dropping the oldest (and queueing its
//! files' deletion), switching back and off, lapse hiding the picture and resubscribing bringing
//! it back, staff removal (reverts, deletes the content everywhere, notifies, audits, needs the
//! permission), restrictions for good and until a time (upload refused with the right message)
//! and their lift, the public lookup's shape and cache headers, and erase; and (ADR 0054)
//! reporting a picture, resolving those reports, and the block list of removed files. Runs when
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
use cyex_tv_db::{avatars, ids, public_ids, subscriptions};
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

const REPORT_PICTURE: &str =
    "mutation($a: String!, $r: String!) { reportPicture(accountId: $a, reason: $r) {
    id kind state reason emote { id }
    picture { sha256 current blocked account { id } picture { id state } } } }";
const QUEUE: &str = "{ reportQueue { total items { id kind state reason emote { id }
    picture { sha256 current blocked account { id } picture { id } } } } }";
const RESOLVE: &str = "mutation($id: String!, $a: ReportAction!, $n: String) {
    resolveReport(id: $id, action: $a, note: $n) { id kind state resolution picture { sha256 } } }";
const BLOCKED: &str = "{ blockedPictures { total items { sha256 createdAt createdBy { id } } } }";
const LIFT_BLOCK: &str = "mutation($h: String!) { liftPictureBlock(sha256: $h) }";

impl World {
    /// An account's ID as the API writes it (a Snowflake).
    async fn public(&self, user: &User) -> String {
        let mut conn = self.db.conn().await;
        public_ids::public_text(&mut conn, user.id)
            .await
            .unwrap()
            .unwrap()
    }

    /// A subscriber with a ready picture of these bytes, the picture's hash, and its row ID.
    async fn with_picture(&self, twitch_id: &str, file: &[u8]) -> (User, Vec<u8>) {
        let user = self.subscriber(twitch_id).await;
        let (status, body) = self.upload(&user, file).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        self.finish(&user).await;
        let mut conn = self.db.conn().await;
        let sha = avatars::list(&mut conn, user.id).await.unwrap()[0]
            .sha256
            .clone();
        (user, sha)
    }

    /// Runs one statement that takes an account's ID.
    async fn exec(&self, sql: &str, id: Uuid) {
        let mut conn = self.db.conn().await;
        sqlx::query(sql).bind(id).execute(&mut *conn).await.unwrap();
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }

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
async fn an_animated_avif_becomes_an_animated_picture() {
    let w = world!();
    let ann = w.subscriber("8100").await;
    let file = include_bytes!("../../../crates/media/tests/avif/square-anim-72.avif");
    let (status, body) = w.upload(&ann, file).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["pictures"][0]["animated"], true);
    w.db.close().await;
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
    // Reverted for both, the files' deletion queued, both told, audited.
    for u in [&ann, &twin] {
        assert_eq!(w.profile_avatar(u).await["avatarCustom"], Value::Null);
    }
    assert_eq!(w.jobs(avatars::DELETE_JOB).await, 1);
    let mut conn = w.db.conn().await;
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
async fn whoever_may_not_upload_pictures_any_more_is_told() {
    let w = world!();
    let ann = w.user("8461").await;
    let mod_ = w.staff("8462", &["avatars.restrict"]).await;
    let until = (chrono::Utc::now() + Duration::days(3)).to_rfc3339();
    let r = w
        .gql(
            Some(&mod_),
            RESTRICT,
            json!({ "a": ann.tid(), "r": "spam", "u": until }),
        )
        .await;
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
    assert_eq!(told["what"], "avatar");
    assert_eq!(told["reason"], "spam");
    assert!(told["until"].is_string(), "{told}");
    drop(conn);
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

#[tokio::test]
async fn a_picture_can_be_reported_and_the_report_stays_with_it() {
    let w = world!();
    let (ann, _) = w.with_picture("9201", &png(64, 64, 41)).await;
    let bob = w.user("9202").await;
    let plain = w.user("9203").await;

    // Signed out; a reason is needed; the platform picture and your own can't be reported.
    let r = w
        .gql(None, REPORT_PICTURE, json!({ "a": ann.tid(), "r": "x" }))
        .await;
    assert_eq!(code(&r), "signed_out", "{r}");
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "  " }),
        )
        .await;
    assert_eq!(code(&r), "bad_reason", "{r}");
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": plain.tid(), "r": "x" }),
        )
        .await;
    assert_eq!(code(&r), "not_found", "no custom picture shows: {r}");
    let r = w
        .gql(
            Some(&ann),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "x" }),
        )
        .await;
    assert_eq!(code(&r), "own_account", "{r}");
    assert_eq!(w.count("SELECT count(*) FROM reports").await, 0);

    // Reported: it names the picture shown, who uploaded it, and no emote.
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "  not them  " }),
        )
        .await;
    let report = &r["data"]["reportPicture"];
    assert_eq!(report["kind"], "PICTURE", "{r}");
    assert_eq!(report["state"], "OPEN");
    assert_eq!(report["reason"], "not them");
    assert_eq!(report["emote"], Value::Null);
    assert_eq!(report["picture"]["current"], true);
    assert_eq!(report["picture"]["blocked"], false);
    assert_eq!(report["picture"]["picture"]["state"], "READY");
    assert_eq!(report["picture"]["account"]["id"], w.public(&ann).await);
    let first = report["picture"]["picture"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // One open report per picture and reporter.
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "again" }),
        )
        .await;
    assert_eq!(code(&r), "already_reported", "{r}");

    // The account switches to a newer picture: the report still names the one reported.
    let (status, _) = w.upload(&ann, &png(64, 64, 42)).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    w.finish(&ann).await;
    let reviewer = w.staff("9204", &["reports.manage"]).await;
    let q = w.gql(Some(&reviewer), QUEUE, json!({})).await;
    assert_eq!(q["data"]["reportQueue"]["total"], 1, "{q}");
    let item = &q["data"]["reportQueue"]["items"][0];
    assert_eq!(item["kind"], "PICTURE");
    assert_eq!(item["picture"]["current"], false, "{q}");
    assert_eq!(item["picture"]["picture"]["id"], first);
    // Someone else can report the new one, while the first stays reported.
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "new one too" }),
        )
        .await;
    assert_ne!(
        r["data"]["reportPicture"]["picture"]["picture"]["id"], first,
        "{r}"
    );
    assert_eq!(
        w.count("SELECT count(*) FROM reports WHERE state = 'open'")
            .await,
        2
    );
    w.db.close().await;
}

#[tokio::test]
async fn blocks_and_stops_apply_to_picture_reports_as_to_emote_reports() {
    let w = world!();
    let (ann, _) = w.with_picture("9211", &png(64, 64, 43)).await;
    let (cat, _) = w.with_picture("9212", &png(64, 64, 44)).await;
    let bob = w.user("9213").await;

    // A reporter stopped from filing reports is refused, as for emotes.
    w.exec(
        "UPDATE accounts SET tickets_blocked_at = now() WHERE id = $1",
        bob.id,
    )
    .await;
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "x" }),
        )
        .await;
    assert_eq!(code(&r), "tickets_blocked", "{r}");
    w.exec(
        "UPDATE accounts SET tickets_blocked_at = NULL WHERE id = $1",
        bob.id,
    )
    .await;

    // The picture of a blocked account isn't shown anywhere, so there is nothing to report.
    w.exec(
        "UPDATE accounts SET blocked_at = now() WHERE id = $1",
        ann.id,
    )
    .await;
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "x" }),
        )
        .await;
    assert_eq!(code(&r), "not_found", "{r}");

    // Nor one that stopped showing because the subscription ended.
    w.lapse(&cat).await;
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": cat.tid(), "r": "x" }),
        )
        .await;
    assert_eq!(code(&r), "not_found", "{r}");
    w.subscribe(&cat).await;
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": cat.tid(), "r": "x" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn staff_resolve_picture_reports_and_the_file_stays_out() {
    let w = world!();
    let same = png(64, 64, 51);
    let (ann, sha) = w.with_picture("9301", &same).await;
    // Another account with the same bytes (its files are ready at once).
    let twin = w.subscriber("9302").await;
    let (_, body) = w.upload(&twin, &same).await;
    assert_eq!(body["pictures"][0]["state"], "ready", "{body}");
    let bob = w.user("9303").await;
    let rae = w.user("9304").await;
    let mut ids_of = Vec::new();
    for (by, about) in [(&bob, &ann), (&rae, &ann), (&rae, &twin)] {
        let r = w
            .gql(
                Some(by),
                REPORT_PICTURE,
                json!({ "a": about.tid(), "r": "stolen" }),
            )
            .await;
        ids_of.push(
            r["data"]["reportPicture"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let manager = w.staff("9305", &["reports.manage"]).await;
    let remover = w.staff("9306", &["reports.manage", "avatars.remove"]).await;

    // Actions fit their kind; removing needs avatars.remove; the queue shows all three.
    let r = w
        .gql(
            Some(&manager),
            RESOLVE,
            json!({ "id": ids_of[0], "a": "TAKE_DOWN" }),
        )
        .await;
    assert_eq!(code(&r), "bad_report_action", "{r}");
    let r = w
        .gql(
            Some(&manager),
            RESOLVE,
            json!({ "id": ids_of[0], "a": "REMOVE_PICTURE" }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let q = w.gql(Some(&remover), QUEUE, json!({})).await;
    assert_eq!(q["data"]["reportQueue"]["total"], 3, "{q}");
    assert_eq!(
        w.count("SELECT count(*) FROM avatar_blocked_hashes").await,
        0
    );

    // Remove from the first report: every report on the file closes, both owners are told.
    let r = w
        .gql(
            Some(&remover),
            RESOLVE,
            json!({ "id": ids_of[0], "a": "REMOVE_PICTURE", "n": "nsfw" }),
        )
        .await;
    let done = &r["data"]["resolveReport"];
    assert_eq!(done["state"], "ACTIONED", "{r}");
    assert_eq!(done["resolution"], "nsfw");
    let q = w.gql(Some(&remover), QUEUE, json!({})).await;
    assert_eq!(q["data"]["reportQueue"]["total"], 0, "{q}");
    assert_eq!(
        w.count("SELECT count(*) FROM reports WHERE state = 'actioned' AND avatar_id IS NULL")
            .await,
        3
    );
    assert_eq!(
        w.count(
            "SELECT count(*) FROM notifications WHERE kind = 'account.avatar_removed'
              AND payload->>'reason' = 'nsfw'"
        )
        .await,
        2
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'avatar.removed'")
            .await,
        1
    );
    assert_eq!(w.profile_avatar(&ann).await["avatarCustom"], Value::Null);
    // A second resolve says so.
    let r = w
        .gql(
            Some(&remover),
            RESOLVE,
            json!({ "id": ids_of[0], "a": "DISMISS" }),
        )
        .await;
    assert_eq!(code(&r), "not_open", "{r}");

    // The hash is on the block list, with who blocked it and nothing about the uploaders.
    let r = w.gql(Some(&remover), BLOCKED, json!({})).await;
    let list = &r["data"]["blockedPictures"];
    assert_eq!(list["total"], 1, "{r}");
    assert_eq!(list["items"][0]["sha256"], avatars::hex(&sha));
    assert_eq!(
        list["items"][0]["createdBy"]["id"],
        w.public(&remover).await
    );
    assert_eq!(
        code(&w.gql(Some(&manager), BLOCKED, json!({})).await),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(Some(&bob), BLOCKED, json!({})).await),
        "forbidden"
    );
    assert_eq!(code(&w.gql(None, BLOCKED, json!({})).await), "signed_out");

    // The same bytes are refused, whoever sends them; other files are not.
    for who in [&ann, &twin] {
        let (status, body) = w.upload(who, &same).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["error"], "avatar_blocked");
        assert_eq!(
            body["message"],
            "That picture was removed by staff and can't be uploaded again."
        );
    }
    let stranger = w.subscriber("9307").await;
    let (status, body) = w.upload(&stranger, &same).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        w.upload(&ann, &png(64, 64, 52)).await.0,
        StatusCode::ACCEPTED
    );

    // Lifting needs avatars.remove, says whether it did anything, and the file is accepted again.
    let hash = avatars::hex(&sha);
    assert_eq!(
        code(
            &w.gql(Some(&manager), LIFT_BLOCK, json!({ "h": hash }))
                .await
        ),
        "forbidden"
    );
    let r = w
        .gql(Some(&remover), LIFT_BLOCK, json!({ "h": "nope" }))
        .await;
    assert_eq!(code(&r), "bad_hash", "{r}");
    let r = w
        .gql(Some(&remover), LIFT_BLOCK, json!({ "h": hash }))
        .await;
    assert_eq!(r["data"]["liftPictureBlock"], true, "{r}");
    let r = w
        .gql(Some(&remover), LIFT_BLOCK, json!({ "h": hash }))
        .await;
    assert_eq!(r["data"]["liftPictureBlock"], false, "{r}");
    assert_eq!(w.upload(&stranger, &same).await.0, StatusCode::ACCEPTED);
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'avatar.block_lifted'")
            .await,
        1
    );
    w.db.close().await;
}

#[tokio::test]
async fn deleting_your_own_picture_blocks_nothing_and_closes_its_reports() {
    let w = world!();
    let (ann, _) = w.with_picture("9401", &png(64, 64, 61)).await;
    let bob = w.user("9402").await;
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "x" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let mine = w.gql(Some(&ann), MINE, json!({})).await;
    let id = mine["data"]["myAvatars"]["pictures"][0]["id"]
        .as_str()
        .unwrap();
    let r = w.gql(Some(&ann), DELETE, json!({ "id": id })).await;
    assert!(r["errors"].is_null(), "{r}");
    // The report closed with the picture: dismissed, not linked to anything, only the hash kept.
    let mut conn = w.db.conn().await;
    let (state, resolution, linked, hash): (String, Option<String>, bool, bool) = sqlx::query_as(
        "SELECT state, resolution, avatar_id IS NOT NULL, avatar_sha256 IS NOT NULL FROM reports",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(state, "dismissed");
    assert_eq!(resolution.as_deref(), Some("The picture was deleted."));
    assert!(!linked && hash);
    drop(conn);
    assert_eq!(
        w.count("SELECT count(*) FROM avatar_blocked_hashes").await,
        0
    );
    // The same file can be uploaded again.
    assert_eq!(
        w.upload(&ann, &png(64, 64, 61)).await.0,
        StatusCode::ACCEPTED
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_report_on_a_picture_that_is_gone_can_only_be_dismissed() {
    let w = world!();
    let bob = w.user("9501").await;
    let remover = w.staff("9502", &["reports.manage", "avatars.remove"]).await;
    // An open report whose picture row is gone (nothing in the API makes one, a leftover would).
    let mut conn = w.db.conn().await;
    let id = ids::new_id();
    sqlx::query(
        "INSERT INTO reports (id, kind, avatar_sha256, reporter_id, reason)
         VALUES ($1, 'avatar', $2, $3, 'old report')",
    )
    .bind(id)
    .bind(vec![7u8; 32])
    .bind(bob.id)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    let q = w.gql(Some(&remover), QUEUE, json!({})).await;
    assert_eq!(
        q["data"]["reportQueue"]["items"][0]["kind"], "PICTURE",
        "{q}"
    );
    assert_eq!(q["data"]["reportQueue"]["items"][0]["picture"], Value::Null);
    let report = ids::to_text(id);
    let r = w
        .gql(
            Some(&remover),
            RESOLVE,
            json!({ "id": report, "a": "REMOVE_PICTURE" }),
        )
        .await;
    assert_eq!(code(&r), "picture_gone", "{r}");
    let r = w
        .gql(
            Some(&remover),
            RESOLVE,
            json!({ "id": report, "a": "DISMISS" }),
        )
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "DISMISSED", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_stop_that_removes_the_picture_blocks_it_and_erasing_leaves_only_the_hash() {
    let w = world!();
    let (ann, sha) = w.with_picture("9601", &png(64, 64, 71)).await;
    let bob = w.user("9602").await;
    let mod_ = w
        .staff("9603", &["avatars.remove", "avatars.restrict"])
        .await;
    let r = w
        .gql(
            Some(&bob),
            REPORT_PICTURE,
            json!({ "a": ann.tid(), "r": "x" }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(
            Some(&mod_),
            RESTRICT,
            json!({ "a": ann.tid(), "r": "spam", "x": true }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        w.count("SELECT count(*) FROM avatar_blocked_hashes").await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM reports WHERE state = 'actioned'")
            .await,
        1
    );
    // Erasing the uploader changes nothing in the list; erasing the moderator forgets who.
    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, ann.id)
        .await
        .unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, mod_.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (kept, by): (Vec<u8>, Option<Uuid>) =
        sqlx::query_as("SELECT sha256, created_by FROM avatar_blocked_hashes")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(kept, sha);
    assert_eq!(by, None);
    // The report keeps the hash, not the account.
    let reported: Vec<u8> = sqlx::query_scalar("SELECT avatar_sha256 FROM reports")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(reported, sha);
    drop(conn);
    w.db.close().await;
}

/// A picture staff took down as an emote is no profile picture either.
/// By its bytes alone: emotes are also refused by their look, profile pictures aren't.
#[tokio::test]
async fn a_picture_taken_down_as_an_emote_is_refused() {
    use sha2::{Digest, Sha256};
    let w = world!();
    let ann = w.subscriber("8190").await;
    // Darker to the right, so its perceptual hash says something.
    let picture = |seed: u8| {
        let mut out = Cursor::new(Vec::new());
        RgbaImage::from_fn(300, 300, |x, _| Rgba([255 - (x / 2) as u8, 0, seed, 255]))
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    };
    let (file, alike) = (picture(9), picture(10));
    let probe = |bytes: &[u8]| {
        cyex_tv_media::probe(bytes, &cyex_tv_media::AvatarRules::limits())
            .unwrap()
            .frame_hashes[0]
    };
    assert_eq!(probe(&file), probe(&alike));
    let mut conn = w.db.conn().await;
    cyex_tv_db::blocklist::add(
        &mut conn,
        Some(&Sha256::digest(&file).into()),
        Some(i64::from_ne_bytes(probe(&file).to_ne_bytes())),
        "taken down",
        None,
    )
    .await
    .unwrap();
    drop(conn);
    let (status, body) = w.upload(&ann, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "blocked");
    let (status, body) = w.upload(&ann, &alike).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    w.db.close().await;
}
