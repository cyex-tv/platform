//! Finding a cyex.tv account from a platform user ID (ADR 0084): `GET /v1/users/{platform}/{id}`,
//! `POST /v1/users/lookup` and the GraphQL `accountByConnection`. By Twitch, Kick and Discord
//! IDs; unknown, deleted and blocked accounts answer 404 (null in GraphQL), a block that has run
//! out doesn't hide; the batch leaves out what it can't show and enforces its limit; accounts
//! are shown by their Snowflake. Through the real router against a real Postgres; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::cosmetics::{self, NewImage};
use cyex_tv_db::{channels, ids, sets};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct World {
    db: TestDb,
    app: Router,
}

/// An account with the three connections, a channel on Twitch and Kick, and a Twitch active set.
struct Fan {
    id: Uuid,
    twitch: String,
    kick: String,
    discord: String,
    set: Uuid,
    personal: Uuid,
    badge: Option<Uuid>,
}

const PROFILE: &str = "query($p: Platform!, $i: String!) {
    accountByConnection(platform: $p, platformId: $i) {
        account { id displayName }
        identities { platform login platformUserId }
        activeSets { platform setId }
        createdAt
    }
}";

fn profile<'a>(platform: Platform, id: &'a str, login: &'a str) -> Profile<'a> {
    Profile {
        platform,
        platform_user_id: id,
        login,
        display_name: login,
        avatar: None,
    }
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

    /// Signs in on Twitch with `n` and links Kick (`n + 1`) and Discord (`n + 2`); `with_badge`
    /// also grants and selects a badge.
    async fn fan(&self, n: u64, with_badge: bool) -> Fan {
        let mut conn = self.db.conn().await;
        let twitch = n.to_string();
        let kick = (n + 1).to_string();
        let discord = (n + 2).to_string();
        let signed = accounts::sign_in(
            &mut conn,
            profile(Platform::Twitch, &twitch, &format!("tw{n}")),
        )
        .await
        .unwrap();
        let id = signed.account.id;
        accounts::link(
            &mut conn,
            id,
            profile(Platform::Kick, &kick, &format!("ki{n}")),
        )
        .await
        .unwrap();
        accounts::link(
            &mut conn,
            id,
            profile(Platform::Discord, &discord, &format!("di{n}")),
        )
        .await
        .unwrap();
        let channel = channels::upsert(&mut conn, id, Platform::Twitch, &twitch, &format!("tw{n}"))
            .await
            .unwrap();
        channels::upsert(&mut conn, id, Platform::Kick, &kick, &format!("ki{n}"))
            .await
            .unwrap();
        let set = sets::create_default(&mut conn, id, "Main").await.unwrap();
        channels::set_active_set(&mut conn, channel.id, Some(set.id))
            .await
            .unwrap();
        let personal = sets::ensure_personal(&mut conn, id).await.unwrap();
        let badge = if with_badge {
            let mut sha = [0u8; 32];
            sha[..8].copy_from_slice(&n.to_be_bytes());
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
            let badge = cosmetics::create_badge(&mut conn, "Early", "tip", image.id, None)
                .await
                .unwrap();
            cosmetics::grant(
                &mut conn,
                CosmeticKind::Badge,
                id,
                badge.id,
                "grant",
                None,
                None,
            )
            .await
            .unwrap();
            cosmetics::select(&mut conn, id, Some(badge.id), None)
                .await
                .unwrap();
            Some(badge.id)
        } else {
            None
        };
        Fan {
            id,
            twitch,
            kick,
            discord,
            set: set.id,
            personal: personal.id,
            badge,
        }
    }

    async fn get(&self, path: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
        let request = Request::get(path).body(Body::empty()).unwrap();
        self.send(request).await
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, axum::http::HeaderMap, Value) {
        let request = Request::post(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        self.send(request).await
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, headers, body)
    }

    async fn gql(&self, platform: &str, id: &str) -> Value {
        let (status, _, body) = self
            .post(
                "/v1/gql",
                json!({ "query": PROFILE, "variables": { "p": platform, "i": id } }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        body
    }
}

#[tokio::test]
async fn found_by_twitch_kick_and_discord_ids() {
    let Some(w) = World::new().await else { return };
    let fan = w.fan(7_000_000, true).await;
    let public = w.db.public(fan.id).await;

    for (platform, asked) in [
        ("twitch", &fan.twitch),
        ("kick", &fan.kick),
        ("discord", &fan.discord),
    ] {
        let (status, headers, user) = w.get(&format!("/v1/users/{platform}/{asked}")).await;
        assert_eq!(status, StatusCode::OK, "{platform}: {user}");
        assert!(headers.contains_key("etag"), "{platform}");
        // The Snowflake, as everywhere else in the API (ADR 0027), not the row's ULID.
        assert_eq!(user["account"]["id"], public, "{platform}");
        assert_ne!(user["account"]["id"], ids::to_text(fan.id));
        assert!(user["created_at"].is_string());
        assert_eq!(user["roles"], json!([]));
        assert_eq!(user["badge_id"], ids::to_text(fan.badge.unwrap()));
        assert!(user["paint_id"].is_null());
        assert_eq!(user["sets"]["twitch_set_id"], w.db.public(fan.set).await);
        assert!(user["sets"]["kick_set_id"].is_null());
        assert_eq!(
            user["sets"]["personal_set_id"],
            w.db.public(fan.personal).await
        );

        // The platform asked comes first; its ID shows, and so does Discord's (the profile
        // shows it); a Twitch or Kick ID nobody asked for stays private.
        let connections = user["connections"].as_array().unwrap();
        assert_eq!(connections.len(), 3, "{platform}");
        assert_eq!(connections[0]["platform"], platform);
        for c in connections {
            let own = c["platform"] == platform;
            let shown = own || c["platform"] == "discord";
            assert_eq!(c["platform_user_id"].is_string(), shown, "{platform}: {c}");
        }
        let raw = user.to_string();
        for private in [&fan.twitch, &fan.kick] {
            let asked_here = asked == private;
            assert_eq!(
                raw.contains(&format!("\"{private}\"")),
                asked_here,
                "{platform}"
            );
        }
    }

    // A second read with the tag answers 304.
    let (_, headers, _) = w.get(&format!("/v1/users/twitch/{}", fan.twitch)).await;
    let etag = headers.get("etag").unwrap().to_str().unwrap().to_owned();
    let request = Request::get(format!("/v1/users/twitch/{}", fan.twitch))
        .header("if-none-match", etag)
        .body(Body::empty())
        .unwrap();
    let (status, _, _) = w.send(request).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);

    // An account showing nothing has null cosmetics.
    let plain = w.fan(7_100_000, false).await;
    let (_, _, user) = w.get(&format!("/v1/users/twitch/{}", plain.twitch)).await;
    assert!(
        user["badge_id"].is_null() && user["paint_id"].is_null(),
        "{user}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn unknown_ids_and_platforms_answer_not_found() {
    let Some(w) = World::new().await else { return };
    let fan = w.fan(7_200_000, false).await;
    // Right ID, wrong platform: IDs are per platform.
    for path in [
        "/v1/users/twitch/999".to_owned(),
        format!("/v1/users/kick/{}", fan.twitch),
        format!("/v1/users/discord/{}", fan.kick),
        format!("/v1/users/twitch/{}", "9".repeat(200)),
    ] {
        let (status, _, body) = w.get(&path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(body["error"], "not_found", "{path}");
    }
    let (status, _, _) = w.get("/v1/users/myspace/1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    w.db.close().await;
}

#[tokio::test]
async fn deleted_and_blocked_accounts_are_hidden() {
    let Some(w) = World::new().await else { return };
    let deleted = w.fan(7_300_000, false).await;
    let blocked = w.fan(7_400_000, false).await;
    let lapsed = w.fan(7_500_000, false).await;
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
            .bind(deleted.id)
            .execute(&mut *conn)
            .await
            .unwrap();
        accounts::set_blocked(&mut conn, blocked.id, true)
            .await
            .unwrap();
        // A block that has run out counts as none, as on the profile.
        sqlx::query(
            "UPDATE accounts SET blocked_at = now() - interval '2 days',
                    blocked_until = now() - interval '1 day' WHERE id = $1",
        )
        .bind(lapsed.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    for hidden in [&deleted, &blocked] {
        for (platform, asked) in [
            ("twitch", &hidden.twitch),
            ("kick", &hidden.kick),
            ("discord", &hidden.discord),
        ] {
            let (status, _, body) = w.get(&format!("/v1/users/{platform}/{asked}")).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{platform}: {body}");
            assert_eq!(body["error"], "not_found");
        }
        let r = w.gql("TWITCH", &hidden.twitch).await;
        assert!(r["errors"].is_null(), "{r}");
        assert!(r["data"]["accountByConnection"].is_null(), "{r}");
    }
    let (status, _, _) = w.get(&format!("/v1/users/twitch/{}", lapsed.twitch)).await;
    assert_eq!(status, StatusCode::OK);
    let r = w.gql("TWITCH", &lapsed.twitch).await;
    assert!(!r["data"]["accountByConnection"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn the_batch_leaves_out_the_unknown_and_enforces_its_limit() {
    let Some(w) = World::new().await else { return };
    let a = w.fan(7_600_000, false).await;
    let b = w.fan(7_700_000, false).await;
    let gone = w.fan(7_800_000, false).await;
    {
        let mut conn = w.db.conn().await;
        accounts::set_blocked(&mut conn, gone.id, true)
            .await
            .unwrap();
    }
    let (status, _, body) = w
        .post(
            "/v1/users/lookup",
            json!({ "users": [
                { "platform": "discord", "id": b.discord },
                { "platform": "twitch", "id": "1" },
                { "platform": "twitch", "id": a.twitch },
                { "platform": "kick", "id": gone.kick },
                { "platform": "discord", "id": b.discord },
                { "platform": "kick", "id": "  " },
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let users = body["users"].as_array().unwrap();
    // In the order asked, each pair once; unknown, blocked and empty ones are gone.
    assert_eq!(users.len(), 2, "{body}");
    assert_eq!(users[0]["account"]["id"], w.db.public(b.id).await);
    assert_eq!(users[1]["account"]["id"], w.db.public(a.id).await);

    let (status, _, body) = w.post("/v1/users/lookup", json!({ "users": [] })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["users"], json!([]));

    let many: Vec<Value> = (0..101)
        .map(|i| json!({ "platform": "twitch", "id": i.to_string() }))
        .collect();
    let (status, _, body) = w.post("/v1/users/lookup", json!({ "users": many })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"], "too_many");
    w.db.close().await;
}

#[tokio::test]
async fn graphql_finds_the_profile_and_is_null_for_nobody() {
    let Some(w) = World::new().await else { return };
    let fan = w.fan(7_900_000, false).await;
    let public = w.db.public(fan.id).await;
    for (platform, asked) in [
        ("TWITCH", &fan.twitch),
        ("KICK", &fan.kick),
        ("DISCORD", &fan.discord),
    ] {
        let r = w.gql(platform, asked).await;
        assert!(r["errors"].is_null(), "{platform}: {r}");
        let p = &r["data"]["accountByConnection"];
        assert_eq!(p["account"]["id"], public, "{platform}");
        // As `accountProfile`: only Discord's ID shows.
        for i in p["identities"].as_array().unwrap() {
            assert_eq!(
                i["platformUserId"].is_string(),
                i["platform"] == "DISCORD",
                "{platform}: {i}"
            );
        }
        assert_eq!(p["activeSets"][0]["setId"], w.db.public(fan.set).await);
    }
    for (platform, asked) in [("TWITCH", "1"), ("KICK", &fan.twitch), ("DISCORD", "")] {
        let r = w.gql(platform, asked).await;
        assert!(r["errors"].is_null(), "{r}");
        assert!(r["data"]["accountByConnection"].is_null(), "{r}");
    }
    w.db.close().await;
}
