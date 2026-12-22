//! The user graph (ADR 0087): `user(id)` by Snowflake and by ULID, `userByConnection` by Twitch,
//! Kick and Discord IDs, `me { user }`; deleted and blocked accounts are null; public fields
//! answer anyone, fields kept to the account, its editors or staff answer them only (the rest of
//! the user still answers); the fields equal what the old queries give for the same account;
//! many users in one request answer each right; IDs come out as Snowflakes. Through the real
//! router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and
//! skips otherwise.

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
use cyex_tv_db::{channels, ids, roles, sets};
use cyex_tv_shared::model::Platform;
use cyex_tv_shared::permissions;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct World {
    db: TestDb,
    app: Router,
}

/// An account with Twitch, Kick and Discord linked, a Twitch channel showing a set, and a
/// session.
struct Fan {
    id: Uuid,
    twitch: String,
    kick: String,
    discord: String,
    set: Uuid,
    token: String,
}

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

    async fn fan(&self, n: u64) -> Fan {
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
        let set = sets::create_default(&mut conn, id, "Main").await.unwrap();
        channels::set_active_set(&mut conn, channel.id, Some(set.id))
            .await
            .unwrap();
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        Fan {
            id,
            twitch,
            kick,
            discord,
            set: set.id,
            token,
        }
    }

    async fn staff(&self, holder: &Fan, perms: &[&str]) {
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: "Graph staff",
                description: None,
                position: 50,
                permissions: perms,
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, holder.id, role.id, None)
            .await
            .unwrap();
    }

    /// The whole answer of `query`, as `who` (signed out with `None`).
    async fn gql(&self, who: Option<&Fan>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql").header("content-type", "application/json");
        if let Some(who) = who {
            request = request
                .header(
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, who.token),
                )
                .header("origin", "https://cyex.tv");
        }
        let body = json!({ "query": query, "variables": variables }).to_string();
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }
}

/// The code of the error at `path` (a field name), if any.
fn error_at(r: &Value, field: &str) -> Option<String> {
    r["errors"].as_array()?.iter().find_map(|e| {
        let on = e["path"]
            .as_array()
            .is_some_and(|p| p.iter().any(|s| s == field));
        on.then(|| {
            e["extensions"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
    })
}

const BASIC: &str = "query($id: String!) {
    user(id: $id) {
        id createdAt displayName avatar
        account { id displayName }
        connections { platform login platformUserId }
        roles { id name } roleColor
        activeSets { platform setId }
        sets { twitchSetId kickSetId personalSetId }
        badgeId paintId nameColor
    }
}";

#[tokio::test]
async fn user_by_snowflake_and_by_ulid() {
    let Some(w) = World::new().await else { return };
    let fan = w.fan(8_700_000).await;
    let public = w.db.public(fan.id).await;
    for asked in [public.clone(), ids::to_text(fan.id)] {
        let r = w.gql(None, BASIC, json!({ "id": asked })).await;
        assert!(r["errors"].is_null(), "{r}");
        let u = &r["data"]["user"];
        // Snowflakes out, whatever came in (ADR 0027).
        assert_eq!(u["id"], public, "{r}");
        assert_eq!(u["account"]["id"], public);
        assert_eq!(u["displayName"], "tw8700000");
        assert_eq!(u["activeSets"][0]["setId"], w.db.public(fan.set).await);
        assert_eq!(u["sets"]["twitchSetId"], w.db.public(fan.set).await);
        assert!(u["sets"]["kickSetId"].is_null());
        // Only Discord's platform ID shows without a connection asked.
        for c in u["connections"].as_array().unwrap() {
            assert_eq!(
                c["platformUserId"].is_string(),
                c["platform"] == "DISCORD",
                "{c}"
            );
        }
        assert!(u["badgeId"].is_null() && u["paintId"].is_null());
    }
    // Nobody and garbage are null, not errors.
    for asked in ["1", "not-an-id", ""] {
        let r = w.gql(None, BASIC, json!({ "id": asked })).await;
        assert!(r["errors"].is_null(), "{r}");
        assert!(r["data"]["user"].is_null(), "{asked}: {r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn user_by_connection_on_twitch_kick_and_discord() {
    let Some(w) = World::new().await else { return };
    let fan = w.fan(8_710_000).await;
    let public = w.db.public(fan.id).await;
    const BY: &str = "query($p: Platform!, $i: String!) {
        userByConnection(platform: $p, id: $i) { id connections { platform platformUserId } }
    }";
    for (platform, asked) in [
        ("TWITCH", &fan.twitch),
        ("KICK", &fan.kick),
        ("DISCORD", &fan.discord),
    ] {
        let r = w.gql(None, BY, json!({ "p": platform, "i": asked })).await;
        assert!(r["errors"].is_null(), "{platform}: {r}");
        let u = &r["data"]["userByConnection"];
        assert_eq!(u["id"], public, "{platform}");
        // As the REST lookup: the platform asked first, its ID and Discord's shown.
        let connections = u["connections"].as_array().unwrap();
        assert_eq!(connections.len(), 3);
        assert_eq!(connections[0]["platform"], platform);
        for c in connections {
            let shown = c["platform"] == platform || c["platform"] == "DISCORD";
            assert_eq!(c["platformUserId"].is_string(), shown, "{platform}: {c}");
        }
    }
    for (platform, asked) in [
        ("TWITCH", "1"),
        ("KICK", fan.twitch.as_str()),
        ("DISCORD", ""),
    ] {
        let r = w.gql(None, BY, json!({ "p": platform, "i": asked })).await;
        assert!(r["errors"].is_null(), "{r}");
        assert!(r["data"]["userByConnection"].is_null(), "{r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn deleted_and_blocked_users_are_null() {
    let Some(w) = World::new().await else { return };
    let deleted = w.fan(8_720_000).await;
    let blocked = w.fan(8_730_000).await;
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
    }
    for hidden in [&deleted, &blocked] {
        let r = w
            .gql(None, BASIC, json!({ "id": w.db.public(hidden.id).await }))
            .await;
        assert!(r["data"]["user"].is_null(), "{r}");
        let r = w
            .gql(
                None,
                "query($i: String!) { userByConnection(platform: TWITCH, id: $i) { id } }",
                json!({ "i": hidden.twitch }),
            )
            .await;
        assert!(r["data"]["userByConnection"].is_null(), "{r}");
    }
    w.db.close().await;
}

const PRIVATE: &str = "query($id: String!) {
    user(id: $id) {
        id displayName
        cosmetics { badges { id } }
        allRoles { id }
        editorGrants { account { id } }
    }
}";

#[tokio::test]
async fn private_fields_answer_the_account_and_staff_only() {
    let Some(w) = World::new().await else { return };
    let owner = w.fan(8_740_000).await;
    let other = w.fan(8_750_000).await;
    let staff = w.fan(8_760_000).await;
    w.staff(
        &staff,
        &[
            permissions::USERS_VIEW,
            permissions::COSMETICS_GRANT,
            permissions::ROLES_MANAGE,
            permissions::ACCOUNTS_VIEW_PRIVATE,
        ],
    )
    .await;
    let id = w.db.public(owner.id).await;

    // Signed out: the public fields answer, each private one is null with `signed_out`.
    let r = w.gql(None, PRIVATE, json!({ "id": id })).await;
    assert_eq!(r["data"]["user"]["id"], id, "{r}");
    for field in ["cosmetics", "allRoles", "editorGrants"] {
        assert!(r["data"]["user"][field].is_null(), "{field}: {r}");
        assert_eq!(
            error_at(&r, field).as_deref(),
            Some("signed_out"),
            "{field}: {r}"
        );
    }
    // Another account: refused like the old queries refuse it.
    let r = w.gql(Some(&other), PRIVATE, json!({ "id": id })).await;
    assert_eq!(r["data"]["user"]["displayName"], "tw8740000", "{r}");
    for field in ["cosmetics", "allRoles", "editorGrants"] {
        assert!(r["data"]["user"][field].is_null(), "{field}: {r}");
        assert_eq!(
            error_at(&r, field).as_deref(),
            Some("forbidden"),
            "{field}: {r}"
        );
    }
    // Itself, through `me { user }`, and staff: everything answers.
    let mine = w
        .gql(
            Some(&owner),
            "{ me { id user { id cosmetics { badges { id } } allRoles { id } editorGrants { account { id } } } } }",
            json!({}),
        )
        .await;
    assert!(mine["errors"].is_null(), "{mine}");
    assert_eq!(mine["data"]["me"]["user"]["id"], id);
    assert_eq!(mine["data"]["me"]["id"], id);
    let r = w.gql(Some(&staff), PRIVATE, json!({ "id": id })).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        r["data"]["user"]["allRoles"],
        mine["data"]["me"]["user"]["allRoles"]
    );
    w.db.close().await;
}

#[tokio::test]
async fn fields_equal_the_old_queries() {
    let Some(w) = World::new().await else { return };
    let fan = w.fan(8_770_000).await;
    let id = w.db.public(fan.id).await;
    let new = w
        .gql(
            Some(&fan),
            "query($id: String!) { user(id: $id) {
                subscription { subscribed since streakDays totalDays }
                activity(limit: 10) { entries { id kind } next }
                allRoles { id name }
                roles { id name color }
                editors { id }
                listedSets(preview: 2) { id name }
                eventSets { set { id } }
                karma { points }
                cosmeticCollection { badges { id } paints { id } }
            } }",
            json!({ "id": id }),
        )
        .await;
    assert!(new["errors"].is_null(), "{new}");
    let old = w
        .gql(
            Some(&fan),
            "query($id: String!) {
                subscriptionAge(accountId: $id) { subscribed since streakDays totalDays }
                accountActivityPage(accountId: $id, limit: 10) { entries { id kind } next }
                accountRoles(accountId: $id) { id name }
                accountProfile(accountId: $id) { roles { id name color } editors { id } }
                accountSets(accountId: $id, preview: 2) { id name }
                accountEventSets(accountId: $id) { set { id } }
                accountKarma(accountId: $id) { points }
                cosmeticCollection(accountId: $id) { badges { id } paints { id } }
            }",
            json!({ "id": id }),
        )
        .await;
    assert!(old["errors"].is_null(), "{old}");
    // The old per-account queries say they are deprecated (ADR 0087).
    assert!(
        old["extensions"]["deprecations"]
            .as_array()
            .is_some_and(|d| d.iter().any(|x| x == "per_account_queries")),
        "{old}"
    );
    assert!(new["extensions"]["deprecations"].is_null(), "{new}");
    let (u, o) = (&new["data"]["user"], &old["data"]);
    assert_eq!(u["subscription"], o["subscriptionAge"]);
    assert_eq!(u["activity"], o["accountActivityPage"]);
    assert_eq!(u["allRoles"], o["accountRoles"]);
    assert_eq!(u["roles"], o["accountProfile"]["roles"]);
    assert_eq!(u["editors"], o["accountProfile"]["editors"]);
    assert_eq!(u["listedSets"], o["accountSets"]);
    assert_eq!(u["eventSets"], o["accountEventSets"]);
    assert_eq!(u["karma"], o["accountKarma"]);
    assert_eq!(u["cosmeticCollection"], o["cosmeticCollection"]);
    w.db.close().await;
}

#[tokio::test]
async fn many_users_in_one_request_each_answer_right() {
    let Some(w) = World::new().await else { return };
    let mut fans = Vec::new();
    for n in 0..8u64 {
        fans.push(w.fan(8_800_000 + n * 10).await);
    }
    let mut query = String::from("{");
    for (i, fan) in fans.iter().enumerate() {
        let public = w.db.public(fan.id).await;
        query.push_str(&format!(
            " u{i}: user(id: \"{public}\") {{ id displayName connections {{ login }} badge {{ id }} nameColor }}"
        ));
    }
    // The same account twice and by connection: the loads are shared, the answers the same.
    query.push_str(&format!(
        " again: user(id: \"{}\") {{ id }} byTwitch: userByConnection(platform: TWITCH, id: \"{}\") {{ id }} }}",
        w.db.public(fans[0].id).await,
        fans[0].twitch
    ));
    let r = w.gql(None, &query, json!({})).await;
    assert!(r["errors"].is_null(), "{r}");
    for (i, fan) in fans.iter().enumerate() {
        let u = &r["data"][format!("u{i}")];
        assert_eq!(u["id"], w.db.public(fan.id).await, "{u}");
        assert_eq!(u["displayName"], format!("tw{}", 8_800_000 + i as u64 * 10));
        assert_eq!(u["connections"].as_array().unwrap().len(), 3, "{u}");
    }
    assert_eq!(r["data"]["again"]["id"], r["data"]["u0"]["id"]);
    assert_eq!(r["data"]["byTwitch"]["id"], r["data"]["u0"]["id"]);
    w.db.close().await;
}
