//! Developer apps and device sign-in (ADR 0083): registering apps, the device authorization grant
//! (RFC 8628) from the first poll to the tokens, the activate page's lookup and answer, scopes
//! narrowed by the device or by the app, and every way an app's sign-ins end. Through the real
//! router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and
//! skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::limits::{Limits, Rates};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, app, cookies, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use cyex_tv_shared::ratelimit::Rate;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

struct User {
    id: Uuid,
    site: String,
}

struct World {
    db: TestDb,
    app: Router,
}

struct Answer {
    status: StatusCode,
    body: Value,
}

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn ok(r: &Value) {
    assert!(r["errors"].is_null(), "{r}");
}

fn form(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

const ME: &str = "{ me { id } }";
const MY_APPS: &str = "{ myApps { id clientId name scopes deviceSignIn redirectPath } }";
const CREATE_APP: &str = "mutation($i: DeveloperAppInput!) {
    createApp(input: $i) { id clientId name scopes deviceSignIn redirectPath redirectUris }
}";
const UPDATE_APP: &str = "mutation($id: String!, $i: DeveloperAppInput!) {
    updateApp(id: $id, input: $i) { id scopes deviceSignIn }
}";
const DELETE_APP: &str = "mutation($id: String!) { deleteApp(id: $id) }";
const SESSIONS: &str = "{ mySessions { id kind device appClientId } }";
const SELECT: &str = "mutation { selectCosmetics(paintId: null) { paintId } }";
const REMOVE: &str =
    "mutation($s: String!, $e: String!) { removeSetEmote(setId: $s, emoteId: $e) }";

const CREATE_SET: &str =
    "mutation($n: String!) { createSet(input: { name: $n, kind: CHANNEL }) { id } }";
const SET_ACTIVE: &str = "mutation($c: String!, $s: String) {
    setActiveSet(platform: TWITCH, id: $c, setId: $s) { activeSetId }
}";
const SETTINGS: &str = "mutation($c: String!, $s: String) {
    updateChannelSettings(platform: TWITCH, id: $c, input: { activeSetId: $s }) { activeSetId }
}";
const ACTIVATABLE: &str =
    "query($c: String!) { channelActivatableSets(platform: TWITCH, id: $c) { sets { id } } }";

const EDIT_ACCESS: &str = "query($c: String!, $u: String!) {
    channelEditAccess(platform: TWITCH, id: $c, userId: $u) { role canEditActiveSet setIds }
}";
const ADD_EDITOR: &str = "mutation($a: String!, $p: [EditorPermission!]!) {
    addAccountEditor(input: { accountId: $a, permissions: $p }) { permissions }
}";

fn app_input(name: &str, scopes: &[&str], device: bool, redirect: Option<&str>) -> Value {
    json!({
        "name": name,
        "description": "Shows your emotes on a stream deck.",
        "homepage": "https://example.com/tool",
        "scopes": scopes,
        "deviceSignIn": device,
        "redirectPath": redirect,
    })
}

impl World {
    async fn new() -> Option<Self> {
        Self::with_rates(Rates::default()).await
    }

    async fn with_rates(rates: Rates) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_limits(Limits::new(rates, false));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user `user<id>` with a website session.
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
        let site = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&site),
            signed.account.id,
            SessionKind::Site,
            Duration::days(30),
        )
        .await
        .unwrap();
        User {
            id: signed.account.id,
            site,
        }
    }

    /// A user whose Twitch channel is known here.
    async fn streamer(&self, twitch_id: &str) -> User {
        let user = self.user(twitch_id).await;
        let mut conn = self.db.conn().await;
        cyex_tv_db::channels::upsert(
            &mut conn,
            user.id,
            Platform::Twitch,
            twitch_id,
            &format!("user{twitch_id}"),
        )
        .await
        .unwrap();
        user
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Answer { status, body }
    }

    async fn gql(&self, bearer: &str, query: &str, variables: Value) -> Value {
        let a = self
            .send(
                Request::post("/v1/gql")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {bearer}"))
                    .body(Body::from(
                        json!({ "query": query, "variables": variables }).to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(a.status, StatusCode::OK, "{}", a.body);
        a.body
    }

    /// As the website: the cookie session and the site's `Origin`.
    async fn site(&self, user: &User, query: &str, variables: Value) -> Value {
        let a = self
            .send(
                Request::post("/v1/gql")
                    .header("content-type", "application/json")
                    .header("origin", SITE)
                    .header("cookie", format!("{}={}", cookies::SESSION, user.site))
                    .body(Body::from(
                        json!({ "query": query, "variables": variables }).to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(a.status, StatusCode::OK, "{}", a.body);
        a.body
    }

    async fn create_app(&self, user: &User, input: Value) -> Value {
        let r = self.site(user, CREATE_APP, json!({ "i": input })).await;
        ok(&r);
        r["data"]["createApp"].clone()
    }

    async fn device(&self, pairs: &[(&str, &str)]) -> Answer {
        self.send(
            Request::post("/v1/auth/app/device")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form(pairs)))
                .unwrap(),
        )
        .await
    }

    async fn poll(&self, client: &str, device_code: &str) -> Answer {
        self.send(
            Request::post("/v1/auth/app/token")
                .header("content-type", "application/x-www-form-urlencoded")
                .header("user-agent", "streamdeck-plugin/1.0")
                .body(Body::from(form(&[
                    ("grant_type", DEVICE_GRANT),
                    ("client_id", client),
                    ("device_code", device_code),
                ])))
                .unwrap(),
        )
        .await
    }

    /// The activate page's lookup, with the cookie and (when `origin`) the site's `Origin`.
    async fn lookup(&self, user: &User, user_code: &str, origin: bool) -> Answer {
        let mut request = Request::get(format!(
            "/v1/auth/app/device/lookup?{}",
            form(&[("user_code", user_code)])
        ))
        .header("cookie", format!("{}={}", cookies::SESSION, user.site));
        if origin {
            request = request.header("origin", SITE);
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }

    /// The activate page's answer, with every scope there is as shown.
    async fn approve(&self, user: &User, user_code: &str, allow: bool) -> Answer {
        let all: Vec<&str> = app::SCOPES.iter().map(|s| s.id).collect();
        self.approve_shown(user, user_code, &json!(all), allow)
            .await
    }

    async fn approve_shown(
        &self,
        user: &User,
        user_code: &str,
        shown: &Value,
        allow: bool,
    ) -> Answer {
        self.send(
            Request::post("/v1/auth/app/device/approve")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, user.site))
                .body(Body::from(
                    json!({ "userCode": user_code, "scopes": shown, "allow": allow }).to_string(),
                ))
                .unwrap(),
        )
        .await
    }

    /// A device sign-in for `client`, allowed by `user`: the access token.
    async fn device_sign_in(&self, client: &str, scope: Option<&str>, user: &User) -> Answer {
        let mut pairs = vec![("client_id", client)];
        if let Some(scope) = scope {
            pairs.push(("scope", scope));
        }
        let d = self.device(&pairs).await;
        assert_eq!(d.status, StatusCode::OK, "{}", d.body);
        let user_code = d.body["user_code"].as_str().unwrap().to_owned();
        let a = self.approve(user, &user_code, true).await;
        assert_eq!(a.status, StatusCode::OK, "{}", a.body);
        let t = self
            .poll(client, d.body["device_code"].as_str().unwrap())
            .await;
        assert_eq!(t.status, StatusCode::OK, "{}", t.body);
        t
    }

    async fn signed_in(&self, access: &str) -> bool {
        let r = self.gql(access, ME, json!({})).await;
        match code(&r) {
            "" => true,
            "signed_out" => false,
            other => panic!("unexpected {other}: {r}"),
        }
    }
}

#[tokio::test]
async fn apps_are_registered_on_the_website_only_and_up_to_five() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2001").await;

    let made = w
        .create_app(
            &dev,
            app_input(
                "  Deck tool ",
                &["cosmetics.select", "sets.emotes"],
                true,
                None,
            ),
        )
        .await;
    let client = made["clientId"].as_str().unwrap();
    assert!(cyex_tv_auth::app::is_registered_id(client), "{client}");
    assert_eq!(made["name"], "Deck tool");
    assert_eq!(made["scopes"], json!(["sets.emotes", "cosmetics.select"]));

    // The consent and activate pages read who made it.
    let a = w
        .send(
            Request::get(format!("/v1/auth/app/clients/{client}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert_eq!(a.body["name"], "Deck tool");
    assert_eq!(a.body["builtIn"], false);
    assert_eq!(a.body["ownerName"], "user2001");
    assert_eq!(a.body["homepage"], "https://example.com/tool");
    let a = w
        .send(
            Request::get("/v1/auth/app/clients/cyex-deck")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(a.body["builtIn"], true);
    assert!(a.body["ownerName"].is_null());

    // Bad settings each have their code.
    for (input, expected) in [
        (app_input("x", &["sets.emotes"], true, None), "bad_app_name"),
        (app_input("Fine", &[], true, None), "bad_scopes"),
        (
            app_input("Fine", &["sets.edit_any"], true, None),
            "bad_scopes",
        ),
        (
            app_input("Fine", &["sets.emotes"], false, None),
            "no_sign_in_method",
        ),
        (
            app_input("Fine", &["sets.emotes"], true, Some("/a/../b")),
            "bad_redirect_path",
        ),
    ] {
        let r = w.site(&dev, CREATE_APP, json!({ "i": input })).await;
        assert_eq!(code(&r), expected, "{r}");
    }
    let mut http = app_input("Fine", &["sets.emotes"], true, None);
    http["homepage"] = json!("http://example.com");
    let r = w.site(&dev, CREATE_APP, json!({ "i": http })).await;
    assert_eq!(code(&r), "bad_homepage");

    for n in 2..=5 {
        w.create_app(
            &dev,
            app_input(&format!("App {n}"), &["sets.emotes"], true, None),
        )
        .await;
    }
    let r = w
        .site(
            &dev,
            CREATE_APP,
            json!({ "i": app_input("App 6", &["sets.emotes"], true, None) }),
        )
        .await;
    assert_eq!(code(&r), "too_many_apps");
    let r = w.site(&dev, MY_APPS, json!({})).await;
    assert_eq!(r["data"]["myApps"].as_array().unwrap().len(), 5);

    // Someone else's app can't be changed or deleted, and isn't listed.
    let other = w.user("2002").await;
    let id = made["id"].as_str().unwrap();
    let r = w
        .site(
            &other,
            UPDATE_APP,
            json!({ "id": id, "i": app_input("Mine now", &["sets.emotes"], true, None) }),
        )
        .await;
    assert_eq!(code(&r), "not_found");
    let r = w.site(&other, DELETE_APP, json!({ "id": id })).await;
    assert_eq!(r["data"]["deleteApp"], false);
    let r = w.site(&other, MY_APPS, json!({})).await;
    assert_eq!(r["data"]["myApps"], json!([]));

    // An app token can't manage apps (no scope reads or writes them).
    let t = w.device_sign_in(client, None, &other).await;
    let access = t.body["access_token"].as_str().unwrap();
    for q in [MY_APPS, DELETE_APP] {
        let r = w.gql(access, q, json!({ "id": id })).await;
        assert_eq!(code(&r), "insufficient_scope", "{r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn a_device_signs_in_once_after_the_person_allows_it() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2101").await;
    let alice = w.user("2102").await;
    let app = w
        .create_app(
            &dev,
            app_input(
                "Chat overlay",
                &["sets.emotes", "cosmetics.select"],
                true,
                None,
            ),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();

    let d = w.device(&[("client_id", client)]).await;
    assert_eq!(d.status, StatusCode::OK, "{}", d.body);
    let device_code = d.body["device_code"].as_str().unwrap().to_owned();
    let user_code = d.body["user_code"].as_str().unwrap().to_owned();
    assert_eq!(user_code.len(), 9);
    assert_eq!(&user_code[4..5], "-");
    assert_eq!(d.body["verification_uri"], "https://cyex.tv/activate");
    assert_eq!(
        d.body["verification_uri_complete"],
        format!("https://cyex.tv/activate?code={user_code}")
    );
    assert_eq!(d.body["expires_in"], 600);
    assert_eq!(d.body["interval"], 5);

    // Nobody has answered: pending, then slow_down for polling too soon.
    let p = w.poll(client, &device_code).await;
    assert_eq!(p.status, StatusCode::BAD_REQUEST);
    assert_eq!(p.body["error"], "authorization_pending");
    let p = w.poll(client, &device_code).await;
    assert_eq!(p.body["error"], "slow_down");
    let interval: i32 =
        sqlx::query_scalar("SELECT interval_secs FROM app_device_grants WHERE client_id = $1")
            .bind(client)
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(interval, 10, "slow_down adds 5 seconds");
    // Another app can't poll with it.
    let p = w.poll("cyex-deck", &device_code).await;
    assert_eq!(p.body["error"], "unauthorized_client");

    // The activate page: cookie and Origin, any case, with or without the dash.
    let a = w.lookup(&alice, &user_code, false).await;
    assert_eq!(a.status, StatusCode::FORBIDDEN, "{}", a.body);
    let typed = user_code.replace('-', "").to_lowercase();
    let a = w.lookup(&alice, &typed, true).await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert_eq!(a.body["userCode"], user_code);
    assert_eq!(a.body["client"]["name"], "Chat overlay");
    assert_eq!(a.body["client"]["ownerName"], "user2101");
    assert_eq!(a.body["scopes"][1]["id"], "cosmetics.select");
    // An app token can't answer for the person.
    let a = w
        .send(
            Request::post("/v1/auth/app/device/approve")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("authorization", "Bearer x")
                .body(Body::from(
                    json!({ "userCode": user_code, "allow": true }).to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::UNAUTHORIZED, "{}", a.body);

    let a = w.approve(&alice, &typed, true).await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert_eq!(a.body["clientName"], "Chat overlay");
    // Answered once: the code is spent.
    let a = w.approve(&alice, &user_code, false).await;
    assert_eq!(a.status, StatusCode::NOT_FOUND);
    assert_eq!(a.body["error"], "device_code_invalid");

    let t = w.poll(client, &device_code).await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.body);
    assert_eq!(t.body["token_type"], "Bearer");
    assert_eq!(t.body["expires_in"], 3600);
    assert_eq!(t.body["scope"], "sets.emotes cosmetics.select");
    let access = t.body["access_token"].as_str().unwrap().to_owned();
    let refresh = t.body["refresh_token"].as_str().unwrap().to_owned();
    let r = w.gql(&access, ME, json!({})).await;
    ok(&r);
    // The API names accounts by their Snowflake (ADR 0027).
    assert_eq!(r["data"]["me"]["id"], w.db.public(alice.id).await);

    // `mySessions` names it after the app.
    let r = w.site(&alice, SESSIONS, json!({})).await;
    let app_session = r["data"]["mySessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["appClientId"] == client)
        .cloned()
        .unwrap();
    assert_eq!(app_session["device"], "Chat overlay");
    assert_eq!(app_session["kind"], "APP");

    // Refresh works as for any app session.
    let a = w
        .send(
            Request::post("/v1/auth/app/token")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form(&[
                    ("grant_type", "refresh_token"),
                    ("client_id", client),
                    ("refresh_token", &refresh),
                ])))
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    let access = a.body["access_token"].as_str().unwrap().to_owned();
    assert!(w.signed_in(&access).await);

    // The grant is single use: presented again, it signs out the session it gave.
    let p = w.poll(client, &device_code).await;
    assert_eq!(p.body["error"], "invalid_grant");
    assert!(!w.signed_in(&access).await);
    w.db.close().await;
}

#[tokio::test]
async fn deny_expiry_and_switched_off_device_sign_in() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2201").await;
    let bob = w.user("2202").await;
    let app = w
        .create_app(
            &dev,
            app_input("Overlay", &["cosmetics.select"], true, None),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();

    // Denied: access_denied once, then the grant is spent.
    let d = w.device(&[("client_id", client)]).await;
    let device_code = d.body["device_code"].as_str().unwrap().to_owned();
    let a = w
        .approve(&bob, d.body["user_code"].as_str().unwrap(), false)
        .await;
    assert_eq!(a.status, StatusCode::OK);
    assert_eq!(a.body["allowed"], false);
    assert_eq!(
        w.poll(client, &device_code).await.body["error"],
        "access_denied"
    );
    assert_eq!(
        w.poll(client, &device_code).await.body["error"],
        "invalid_grant"
    );

    // Expired: expired_token to the device, one plain message on the page.
    let d = w.device(&[("client_id", client)]).await;
    let device_code = d.body["device_code"].as_str().unwrap().to_owned();
    let user_code = d.body["user_code"].as_str().unwrap().to_owned();
    sqlx::query("UPDATE app_device_grants SET expires_at = now() - interval '1 second'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(
        w.poll(client, &device_code).await.body["error"],
        "expired_token"
    );
    let a = w.lookup(&bob, &user_code, true).await;
    assert_eq!(a.status, StatusCode::NOT_FOUND);
    assert_eq!(a.body["error"], "device_code_invalid");

    // Scopes: a subset is fine, one the app lacks is not.
    let d = w
        .device(&[("client_id", client), ("scope", "sets.emotes")])
        .await;
    assert_eq!(d.status, StatusCode::BAD_REQUEST);
    assert_eq!(d.body["error"], "invalid_scope");
    // Unknown clients and the deck (loopback only) can't start one.
    let d = w
        .device(&[("client_id", "cyex_app_aaaaaaaaaaaaaaaaaaaa")])
        .await;
    assert_eq!(d.status, StatusCode::UNAUTHORIZED);
    assert_eq!(d.body["error"], "invalid_client");
    let d = w.device(&[("client_id", "cyex-deck")]).await;
    assert_eq!(d.body["error"], "unauthorized_client");

    // Device sign-in switched off: no new grants, and pending ones can't be answered.
    let pending = w.device(&[("client_id", client)]).await;
    let r = w
        .site(
            &dev,
            UPDATE_APP,
            json!({ "id": app["id"], "i": app_input("Overlay", &["cosmetics.select"], false, Some("/callback")) }),
        )
        .await;
    ok(&r);
    let d = w.device(&[("client_id", client)]).await;
    assert_eq!(d.body["error"], "unauthorized_client");
    let a = w
        .lookup(&bob, pending.body["user_code"].as_str().unwrap(), true)
        .await;
    assert_eq!(a.status, StatusCode::NOT_FOUND);
    w.db.close().await;
}

#[tokio::test]
async fn wrong_codes_are_capped_per_account() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2301").await;
    let carol = w.user("2302").await;
    let app = w
        .create_app(&dev, app_input("Bot", &["cosmetics.select"], true, None))
        .await;
    let d = w
        .device(&[("client_id", app["clientId"].as_str().unwrap())])
        .await;
    let right = d.body["user_code"].as_str().unwrap().to_owned();

    let a = w.lookup(&carol, "not a code", true).await;
    assert_eq!(a.status, StatusCode::BAD_REQUEST);
    for _ in 0..10 {
        let a = w.lookup(&carol, "BBBB-BBBB", true).await;
        assert_eq!(a.body["error"], "device_code_invalid", "{}", a.body);
    }
    // Even the right code now waits out the 10 minutes.
    let a = w.lookup(&carol, &right, true).await;
    assert_eq!(a.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(a.body["error"], "too_many_code_attempts");
    let a = w.approve(&carol, &right, true).await;
    assert_eq!(a.body["error"], "too_many_code_attempts");
    // Someone else is not held back by it.
    let a = w.lookup(&dev, &right, true).await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    w.db.close().await;
}

#[tokio::test]
async fn scopes_follow_what_was_allowed_and_the_app() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2401").await;
    let dave = w.user("2402").await;
    let app = w
        .create_app(
            &dev,
            app_input("Picker", &["sets.emotes", "cosmetics.select"], true, None),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();

    // Asked for cosmetics only: emote writes are out of scope.
    let t = w
        .device_sign_in(client, Some("cosmetics.select"), &dave)
        .await;
    assert_eq!(t.body["scope"], "cosmetics.select");
    let narrow = t.body["access_token"].as_str().unwrap().to_owned();
    let r = w.gql(&narrow, SELECT, json!({})).await;
    ok(&r);
    let r = w.gql(&narrow, REMOVE, json!({ "s": "x", "e": "y" })).await;
    assert_eq!(code(&r), "insufficient_scope");

    // All of them, then the app drops cosmetics: the session loses it at once.
    let t = w.device_sign_in(client, None, &dave).await;
    let wide = t.body["access_token"].as_str().unwrap().to_owned();
    ok(&w.gql(&wide, SELECT, json!({})).await);
    let r = w
        .site(
            &dev,
            UPDATE_APP,
            json!({ "id": app["id"], "i": app_input("Picker", &["sets.emotes"], true, None) }),
        )
        .await;
    ok(&r);
    for token in [&wide, &narrow] {
        let r = w.gql(token, SELECT, json!({})).await;
        assert_eq!(code(&r), "insufficient_scope", "{r}");
    }

    // A scope the app gains later isn't one the person allowed.
    let t = w.device_sign_in(client, None, &dave).await;
    let kept = t.body["access_token"].as_str().unwrap().to_owned();
    let r = w
        .site(
            &dev,
            UPDATE_APP,
            json!({ "id": app["id"], "i": app_input("Picker", &["sets.emotes", "cosmetics.select"], true, None) }),
        )
        .await;
    ok(&r);
    let r = w.gql(&kept, SELECT, json!({})).await;
    assert_eq!(code(&r), "insufficient_scope", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn an_app_gets_only_the_scopes_the_page_showed() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2421").await;
    let dana = w.user("2422").await;
    let app = w
        .create_app(
            &dev,
            app_input("Picker", &["sets.emotes", "cosmetics.select"], true, None),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();
    let d = w.device(&[("client_id", client)]).await;
    let user_code = d.body["user_code"].as_str().unwrap();
    // The page showed one scope; the developer put the other back before Allow.
    let a = w
        .approve_shown(&dana, user_code, &json!(["cosmetics.select"]), true)
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    let t = w
        .poll(client, d.body["device_code"].as_str().unwrap())
        .await;
    assert_eq!(t.body["scope"], "cosmetics.select", "{}", t.body);

    // It picks the person's own cosmetics, not those of an account they edit.
    ok(&w
        .site(
            &dev,
            ADD_EDITOR,
            json!({ "a": cyex_tv_db::ids::to_text(dana.id), "p": ["PROFILE"] }),
        )
        .await);
    let access = t.body["access_token"].as_str().unwrap();
    ok(&w.gql(access, SELECT, json!({})).await);
    let r = w
        .gql(
            access,
            "mutation($o: String!) { selectCosmetics(ownerId: $o, paintId: null) { paintId } }",
            json!({ "o": cyex_tv_db::ids::to_text(dev.id) }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // The page has to say what it showed. Deny needs nothing.
    let d = w.device(&[("client_id", client)]).await;
    let user_code = d.body["user_code"].as_str().unwrap();
    let a = w.approve_shown(&dana, user_code, &Value::Null, true).await;
    assert_eq!(a.status, StatusCode::BAD_REQUEST, "{}", a.body);
    let a = w.approve_shown(&dana, user_code, &Value::Null, false).await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    w.db.close().await;
}

#[tokio::test]
async fn the_active_set_scope_switches_the_set_and_nothing_else() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2411").await;
    let streamer = w.streamer("2412").await;
    w.streamer("2413").await;
    let app = w
        .create_app(
            &dev,
            app_input(
                "Switcher",
                &["cosmetics.select", "channels.active_set"],
                true,
                None,
            ),
        )
        .await;
    assert_eq!(
        app["scopes"],
        json!(["channels.active_set", "cosmetics.select"])
    );
    let client = app["clientId"].as_str().unwrap();
    let r = w.site(&streamer, CREATE_SET, json!({ "n": "event" })).await;
    ok(&r);
    let set = r["data"]["createSet"]["id"].as_str().unwrap().to_owned();

    // Without the scope, no switching.
    let t = w
        .device_sign_in(client, Some("cosmetics.select"), &streamer)
        .await;
    let other = t.body["access_token"].as_str().unwrap();
    let r = w
        .gql(other, SET_ACTIVE, json!({ "c": "2412", "s": set }))
        .await;
    assert_eq!(code(&r), "insufficient_scope", "{r}");

    let t = w
        .device_sign_in(client, Some("channels.active_set"), &streamer)
        .await;
    let token = t.body["access_token"].as_str().unwrap();
    // The app can list what it may pick, pick it, and clear it.
    let r = w.gql(token, ACTIVATABLE, json!({ "c": "2412" })).await;
    ok(&r);
    let listed = &r["data"]["channelActivatableSets"][0]["sets"];
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == json!(set)),
        "{r}"
    );
    let r = w
        .gql(token, SET_ACTIVE, json!({ "c": "2412", "s": set }))
        .await;
    ok(&r);
    assert_eq!(r["data"]["setActiveSet"]["activeSetId"], json!(set), "{r}");
    let r = w
        .gql(token, SET_ACTIVE, json!({ "c": "2412", "s": null }))
        .await;
    ok(&r);
    assert!(r["data"]["setActiveSet"]["activeSetId"].is_null(), "{r}");

    // Not through the settings mutation, not the emotes, and not someone else's channel.
    let r = w
        .gql(token, SETTINGS, json!({ "c": "2412", "s": set }))
        .await;
    assert_eq!(code(&r), "insufficient_scope", "{r}");
    let r = w.gql(token, REMOVE, json!({ "s": set, "e": "y" })).await;
    assert_eq!(code(&r), "insufficient_scope", "{r}");
    let r = w
        .gql(token, SET_ACTIVE, json!({ "c": "2413", "s": set }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_bot_can_ask_whether_an_editor_may_change_emotes() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2421").await;
    let streamer = w.streamer("2422").await;
    let editor = w.user("2423").await;
    let other = w.user("2424").await;
    let bot = w.user("2425").await;
    let app = w
        .create_app(
            &dev,
            app_input("Chat bot", &["sets.emotes", "editors.read"], true, None),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();
    let r = w.site(&streamer, CREATE_SET, json!({ "n": "main" })).await;
    ok(&r);
    let set = r["data"]["createSet"]["id"].as_str().unwrap().to_owned();
    ok(&w
        .site(&streamer, SET_ACTIVE, json!({ "c": "2422", "s": set }))
        .await);
    // One editor with emotes, one without.
    for (user, permissions) in [
        (&editor, json!(["EMOTES"])),
        (&other, json!(["PROFILE"])),
        (&bot, json!(["EMOTES"])),
    ] {
        ok(&w
            .site(
                &streamer,
                ADD_EDITOR,
                json!({ "a": cyex_tv_db::ids::to_text(user.id), "p": permissions }),
            )
            .await);
    }

    // Without the scope, no answer.
    let t = w
        .device_sign_in(client, Some("sets.emotes"), &streamer)
        .await;
    let narrow = t.body["access_token"].as_str().unwrap();
    let r = w
        .gql(narrow, EDIT_ACCESS, json!({ "c": "2422", "u": "2423" }))
        .await;
    assert_eq!(code(&r), "insufficient_scope", "{r}");

    // The streamer's token and the bot's own, an editor with emotes, both may ask.
    for who in [&streamer, &bot] {
        let t = w.device_sign_in(client, None, who).await;
        let token = t.body["access_token"].as_str().unwrap();
        for (user, role, may) in [
            ("2422", json!("OWNER"), true),
            ("2423", json!("ACCOUNT_EDITOR"), true),
            ("2424", json!("ACCOUNT_EDITOR"), false),
            ("2421", Value::Null, false),
            // No cyex.tv account.
            ("999999", Value::Null, false),
        ] {
            let r = w
                .gql(token, EDIT_ACCESS, json!({ "c": "2422", "u": user }))
                .await;
            ok(&r);
            let sets = if may { json!([set]) } else { json!([]) };
            assert_eq!(
                r["data"]["channelEditAccess"],
                json!({ "role": role, "canEditActiveSet": may, "setIds": sets }),
                "{user}: {r}"
            );
        }
        let r = w
            .gql(token, EDIT_ACCESS, json!({ "c": "0", "u": "2423" }))
            .await;
        ok(&r);
        assert!(r["data"]["channelEditAccess"].is_null(), "{r}");
        // The full list stays closed to apps.
        let r = w
            .gql(token, "{ accountEditors { permissions } }", json!({}))
            .await;
        assert_eq!(code(&r), "insufficient_scope", "{r}");
    }

    // Not for a stranger to the channel, nor for an editor who can't change its emotes.
    for who in [&dev, &other] {
        let t = w.device_sign_in(client, None, who).await;
        let token = t.body["access_token"].as_str().unwrap();
        let r = w
            .gql(token, EDIT_ACCESS, json!({ "c": "2422", "u": "2423" }))
            .await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }

    // A blocked editor counts for nothing.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE accounts SET blocked_at = now() WHERE id = $1")
        .bind(editor.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let r = w
        .site(&streamer, EDIT_ACCESS, json!({ "c": "2422", "u": "2423" }))
        .await;
    ok(&r);
    assert_eq!(
        r["data"]["channelEditAccess"]["canEditActiveSet"], false,
        "{r}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_registered_app_uses_the_loopback_flow_with_its_own_path() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2501").await;
    let erin = w.user("2502").await;
    let app = w
        .create_app(
            &dev,
            app_input("Desktop", &["cosmetics.select"], false, Some("/oauth/done")),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();
    let redirect = "http://127.0.0.1:41000/oauth/done";
    let verifier = tokens::random_token();
    let challenge = tokens::pkce_challenge(&verifier);

    let a = w
        .send(
            Request::get(format!(
                "/v1/auth/app/authorize?{}",
                form(&[
                    ("response_type", "code"),
                    ("client_id", client),
                    ("redirect_uri", redirect),
                    ("code_challenge", &challenge),
                    ("code_challenge_method", "S256"),
                    ("state", "s1"),
                ])
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::SEE_OTHER);
    // Another path is never redirected to.
    let a = w
        .send(
            Request::get(format!(
                "/v1/auth/app/authorize?{}",
                form(&[
                    ("response_type", "code"),
                    ("client_id", client),
                    ("redirect_uri", "http://127.0.0.1:41000/callback"),
                    ("code_challenge", &challenge),
                    ("code_challenge_method", "S256"),
                    ("state", "s1"),
                ])
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::BAD_REQUEST);
    assert_eq!(a.body["error"], "bad_redirect_uri");

    let a = w
        .send(
            Request::post("/v1/auth/app/consent")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, erin.site))
                .body(Body::from(
                    json!({
                        "clientId": client, "redirectUri": redirect, "codeChallenge": challenge,
                        "codeChallengeMethod": "S256", "state": "s1", "allow": true,
                        "scopes": ["sets.emotes", "cosmetics.select"]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    let location = url::Url::parse(a.body["location"].as_str().unwrap()).unwrap();
    let code_value = location
        .query_pairs()
        .find(|(k, _)| k == "code")
        .unwrap()
        .1
        .into_owned();
    let t = w
        .send(
            Request::post("/v1/auth/app/token")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form(&[
                    ("grant_type", "authorization_code"),
                    ("client_id", client),
                    ("code", &code_value),
                    ("code_verifier", &verifier),
                    ("redirect_uri", redirect),
                ])))
                .unwrap(),
        )
        .await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.body);
    assert_eq!(t.body["scope"], "cosmetics.select");
    // Device sign-in is off for this one.
    let d = w.device(&[("client_id", client)]).await;
    assert_eq!(d.body["error"], "unauthorized_client");
    w.db.close().await;
}

#[tokio::test]
async fn deleting_or_blocking_the_owner_ends_the_apps_sign_ins() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2601").await;
    let fay = w.user("2602").await;
    let first = w
        .create_app(&dev, app_input("First", &["cosmetics.select"], true, None))
        .await;
    let second = w
        .create_app(&dev, app_input("Second", &["cosmetics.select"], true, None))
        .await;
    let t1 = w
        .device_sign_in(first["clientId"].as_str().unwrap(), None, &fay)
        .await;
    let t2 = w
        .device_sign_in(second["clientId"].as_str().unwrap(), None, &fay)
        .await;
    let a1 = t1.body["access_token"].as_str().unwrap().to_owned();
    let a2 = t2.body["access_token"].as_str().unwrap().to_owned();
    let r2 = t2.body["refresh_token"].as_str().unwrap().to_owned();
    assert!(w.signed_in(&a1).await && w.signed_in(&a2).await);

    // Deleting an app signs out everyone it signed in, refresh tokens too.
    let r = w.site(&dev, DELETE_APP, json!({ "id": first["id"] })).await;
    assert_eq!(r["data"]["deleteApp"], true);
    assert!(!w.signed_in(&a1).await);
    let live: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE app_client_id = $1 AND expires_at > now()",
    )
    .bind(first["clientId"].as_str().unwrap())
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(live, 0);

    // A blocked owner: the app stops at once (its sessions read as signed out).
    sqlx::query("UPDATE accounts SET blocked_at = now() WHERE id = $1")
        .bind(dev.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert!(!w.signed_in(&a2).await);
    let a = w
        .send(
            Request::post("/v1/auth/app/token")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form(&[
                    ("grant_type", "refresh_token"),
                    ("client_id", second["clientId"].as_str().unwrap()),
                    ("refresh_token", &r2),
                ])))
                .unwrap(),
        )
        .await;
    assert_eq!(a.body["error"], "invalid_client");
    sqlx::query("UPDATE accounts SET blocked_at = NULL WHERE id = $1")
        .bind(dev.id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert!(w.signed_in(&a2).await, "the block was lifted");

    // Deleting the owner's account deletes its apps and their sign-ins.
    let mut conn = w.db.conn().await;
    cyex_tv_db::privacy::schedule_erase(&mut conn, dev.id, chrono::Utc::now() + Duration::days(30))
        .await
        .unwrap();
    drop(conn);
    assert!(!w.signed_in(&a2).await);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM developer_apps WHERE owner_id = $1")
        .bind(dev.id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    w.db.close().await;
}

const SITE_REDIRECT: &str = "https://bot.example.com/cyex/callback";
const OTHER_REDIRECT: &str = "https://bot.example.com/cyex/callback?step=2";

fn authorize_pairs<'a>(
    client: &'a str,
    redirect: &'a str,
    challenge: &'a str,
) -> Vec<(&'a str, &'a str)> {
    vec![
        ("response_type", "code"),
        ("client_id", client),
        ("redirect_uri", redirect),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", "web-1"),
    ]
}

#[tokio::test]
async fn a_website_signs_in_with_a_registered_https_redirect() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2701").await;
    let gus = w.user("2702").await;
    let mut input = app_input("Chat bot", &["sets.emotes"], false, None);
    input["redirectUris"] = json!([SITE_REDIRECT, OTHER_REDIRECT]);
    let app = w.create_app(&dev, input).await;
    assert_eq!(app["redirectUris"], json!([SITE_REDIRECT, OTHER_REDIRECT]));
    let client = app["clientId"].as_str().unwrap().to_owned();
    let mut bad = app_input("Chat bot", &["sets.emotes"], false, None);
    bad["redirectUris"] = json!(["https://127.0.0.1/cb"]);
    let r = w.site(&dev, CREATE_APP, json!({ "i": bad })).await;
    assert_eq!(code(&r), "bad_redirect_uris");

    let verifier = tokens::random_token();
    let challenge = tokens::pkce_challenge(&verifier);
    let authorize = |redirect: &str| {
        format!(
            "/v1/auth/app/authorize?{}",
            form(&authorize_pairs(&client, redirect, &challenge))
        )
    };
    let a = w
        .send(
            Request::get(authorize(SITE_REDIRECT))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::SEE_OTHER);
    // An incomplete request stays here: nobody is sent to the app's site without being asked.
    let a = w
        .send(
            Request::get(format!(
                "/v1/auth/app/authorize?{}",
                form(&[
                    ("response_type", "code"),
                    ("client_id", &client),
                    ("redirect_uri", SITE_REDIRECT),
                ])
            ))
            .body(Body::empty())
            .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::BAD_REQUEST);
    // A near miss is never redirected to.
    for near in [
        "https://bot.example.com/cyex/callback/",
        "https://bot.example.com/cyex/other",
        "https://evil.example.com/cyex/callback",
        "https://www.bot.example.com/cyex/callback",
        "http://bot.example.com/cyex/callback",
    ] {
        let a = w
            .send(Request::get(authorize(near)).body(Body::empty()).unwrap())
            .await;
        assert_eq!(a.status, StatusCode::BAD_REQUEST, "{near}");
        assert_eq!(a.body["error"], "bad_redirect_uri", "{near}");
    }

    let consent = |redirect: &str| {
        Request::post("/v1/auth/app/consent")
            .header("content-type", "application/json")
            .header("origin", SITE)
            .header("cookie", format!("{}={}", cookies::SESSION, gus.site))
            .body(Body::from(
                json!({
                    "clientId": client, "redirectUri": redirect, "codeChallenge": challenge,
                    "codeChallengeMethod": "S256", "state": "web-1", "allow": true,
                    "scopes": ["sets.emotes"]
                })
                .to_string(),
            ))
            .unwrap()
    };
    let a = w.send(consent(SITE_REDIRECT)).await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    let location = a.body["location"].as_str().unwrap().to_owned();
    assert!(
        location.starts_with(&format!("{SITE_REDIRECT}?code=")),
        "{location}"
    );
    let code_value = url::Url::parse(&location)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "code")
        .unwrap()
        .1
        .into_owned();
    let exchange = |code: &str, redirect: &str| {
        Request::post("/v1/auth/app/token")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(form(&[
                ("grant_type", "authorization_code"),
                ("client_id", &client),
                ("code", code),
                ("code_verifier", &verifier),
                ("redirect_uri", redirect),
            ])))
            .unwrap()
    };
    // The code is bound to its redirect: another registered one burns it.
    let t = w.send(exchange(&code_value, OTHER_REDIRECT)).await;
    assert_eq!(t.body["error"], "invalid_grant");
    let t = w.send(exchange(&code_value, SITE_REDIRECT)).await;
    assert_eq!(t.body["error"], "invalid_grant", "a burnt code stays burnt");

    // Again, with the right redirect.
    let a = w.send(consent(SITE_REDIRECT)).await;
    let location = a.body["location"].as_str().unwrap().to_owned();
    let code_value = url::Url::parse(&location)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "code")
        .unwrap()
        .1
        .into_owned();
    let t = w.send(exchange(&code_value, SITE_REDIRECT)).await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.body);
    assert_eq!(t.body["scope"], "sets.emotes");
    let access = t.body["access_token"].as_str().unwrap();
    // The bot acts as this person, within the app's scopes.
    let r = w.gql(access, ME, json!({})).await;
    assert_eq!(r["data"]["me"]["id"], w.db.public(gus.id).await);
    let r = w.gql(access, SELECT, json!({})).await;
    assert_eq!(code(&r), "insufficient_scope");
    w.db.close().await;
}

#[tokio::test]
async fn a_grant_ends_with_the_session_that_allowed_it() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2801").await;
    let alice = w.user("2802").await;
    let app = w
        .create_app(
            &dev,
            app_input("Overlay", &["cosmetics.select"], true, None),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();
    let d = w.device(&[("client_id", client)]).await;
    let a = w
        .approve(&alice, d.body["user_code"].as_str().unwrap(), true)
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    let a = w
        .send(
            Request::post("/v1/auth/logout")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, alice.site))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(a.status, StatusCode::NO_CONTENT, "{}", a.body);
    let t = w
        .poll(client, d.body["device_code"].as_str().unwrap())
        .await;
    assert_eq!(t.status, StatusCode::BAD_REQUEST, "{}", t.body);
    assert_eq!(t.body["error"], "invalid_grant");
    w.db.close().await;
}

/// Choosing someone's cosmetics doesn't show an app the sets of the streamers they edit for.
#[tokio::test]
async fn sets_of_edited_accounts_need_their_scope() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2811").await;
    let streamer = w.streamer("2812").await;
    let editor = w.user("2813").await;
    let app = w
        .create_app(
            &dev,
            app_input(
                "Helper",
                &["sets.emotes", "channels.active_set", "cosmetics.select"],
                true,
                None,
            ),
        )
        .await;
    let client = app["clientId"].as_str().unwrap();
    let r = w.site(&streamer, CREATE_SET, json!({ "n": "main" })).await;
    ok(&r);
    let set = r["data"]["createSet"]["id"].as_str().unwrap().to_owned();
    ok(&w
        .site(
            &streamer,
            ADD_EDITOR,
            json!({ "a": cyex_tv_db::ids::to_text(editor.id), "p": ["EMOTES", "SETS"] }),
        )
        .await);
    let editable = "query($c: String!) {
        channelEditableSets(platform: TWITCH, id: $c) { sets { set { id } } }
    }";
    let mine = "{ editorSets { id } }";
    let c = json!({ "c": "2812" });

    let t = w
        .device_sign_in(client, Some("cosmetics.select"), &editor)
        .await;
    let narrow = t.body["access_token"].as_str().unwrap();
    for query in [mine, editable, ACTIVATABLE] {
        let r = w.gql(narrow, query, c.clone()).await;
        assert_eq!(code(&r), "insufficient_scope", "{query}: {r}");
    }
    for (scope, picks) in [("sets.emotes", false), ("channels.active_set", true)] {
        let t = w.device_sign_in(client, Some(scope), &editor).await;
        let token = t.body["access_token"].as_str().unwrap();
        let r = w.gql(token, mine, json!({})).await;
        assert_eq!(r["data"]["editorSets"], json!([{ "id": set }]), "{r}");
        let r = w.gql(token, editable, c.clone()).await;
        assert_eq!(
            r["data"]["channelEditableSets"]["sets"],
            json!([{ "set": { "id": set } }]),
            "{r}"
        );
        let r = w.gql(token, ACTIVATABLE, c.clone()).await;
        assert_eq!(r["errors"].is_null(), picks, "{scope}: {r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn a_new_app_has_device_sign_in_off_unless_asked_for() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2821").await;
    let on = app_input("Tool", &["sets.emotes"], true, Some("/done"));
    let mut unsaid = on.clone();
    unsaid.as_object_mut().unwrap().remove("deviceSignIn");
    let made = w.create_app(&dev, unsaid.clone()).await;
    assert_eq!(made["deviceSignIn"], false, "{made}");

    // Left out of a change, it stays as it is.
    for input in [on, unsaid] {
        let r = w
            .site(&dev, UPDATE_APP, json!({ "id": made["id"], "i": input }))
            .await;
        assert_eq!(r["data"]["updateApp"]["deviceSignIn"], true, "{r}");
    }
    w.db.close().await;
}

/// `mySets` is for every app. One that may not change sets reads the person's own ones only, and
/// none that staff hid.
#[tokio::test]
async fn an_app_without_a_scope_for_sets_reads_the_persons_own_ones() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2831").await;
    let alice = w.user("2832").await;
    let bob = w.user("2833").await;
    let mut made = Vec::new();
    for (who, name) in [(&alice, "Mine"), (&alice, "Hidden"), (&bob, "Bob's")] {
        let r = w.site(who, CREATE_SET, json!({ "n": name })).await;
        let id = r["data"]["createSet"]["id"].as_str();
        made.push(id.unwrap_or_else(|| panic!("{r}")).to_owned());
    }
    w.db.hide_set(&made[1], "PRIVATE").await;
    let bobs = w.db.row(&made[2]).await;
    let mut conn = w.db.conn().await;
    cyex_tv_db::sets::add_editor(&mut conn, bobs, alice.id, Some(bob.id))
        .await
        .unwrap();
    drop(conn);

    for (tool, scope, names) in [
        ("Badges", "cosmetics.select", &["Mine"][..]),
        ("Slots", "sets.emotes", &["Mine", "Hidden", "Bob's"][..]),
        (
            "Switch",
            "channels.active_set",
            &["Mine", "Hidden", "Bob's"][..],
        ),
    ] {
        let app = w
            .create_app(&dev, app_input(tool, &[scope], true, None))
            .await;
        let t = w
            .device_sign_in(app["clientId"].as_str().unwrap(), None, &alice)
            .await;
        let access = t.body["access_token"].as_str().unwrap();
        let r = w.gql(access, "{ mySets { name } }", json!({})).await;
        let read: Vec<&str> = r["data"]["mySets"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(read, names, "{scope}");
    }
    w.db.close().await;
}

/// An app without a scope for sets isn't told which private sets the person edits for others, and
/// can't open them by ID. That they are limited to some is still said: an empty list, not null.
#[tokio::test]
async fn an_app_without_a_scope_for_sets_sees_no_set_of_an_edited_account() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("2841").await;
    let limiting = w.streamer("2842").await;
    let friend = w.streamer("2843").await;
    let editor = w.user("2844").await;
    let mut made = Vec::new();
    for (who, name) in [(&limiting, "Listed"), (&friend, "Shared")] {
        let r = w.site(who, CREATE_SET, json!({ "n": name })).await;
        let id = r["data"]["createSet"]["id"].as_str();
        made.push(id.unwrap_or_else(|| panic!("{r}")).to_owned());
        w.db.hide_set(&made[made.len() - 1], "PRIVATE").await;
    }
    // One set through a place limited to it, one as its set editor.
    let r = w
        .site(
            &limiting,
            "mutation($a: String!, $s: [String!]) {
                addAccountEditor(input: { accountId: $a, permissions: [EMOTES], setIds: $s }) {
                    allSets
                }
            }",
            json!({ "a": cyex_tv_db::ids::to_text(editor.id), "s": [made[0]] }),
        )
        .await;
    assert_eq!(r["data"]["addAccountEditor"]["allSets"], false, "{r}");
    let shared = w.db.row(&made[1]).await;
    let mut conn = w.db.conn().await;
    cyex_tv_db::sets::add_editor(&mut conn, shared, editor.id, Some(friend.id))
        .await
        .unwrap();
    drop(conn);

    // A public set, whose private emote only its editors see. Its owner has no channel.
    let other = w.user("2845").await;
    let r = w.site(&other, CREATE_SET, json!({ "n": "Open" })).await;
    let public = r["data"]["createSet"]["id"].as_str().unwrap().to_owned();
    w.db.hide_set(&public, "PUBLIC").await;
    let public_id = w.db.row(&public).await;
    let mut conn = w.db.conn().await;
    cyex_tv_db::sets::add_editor(&mut conn, public_id, editor.id, Some(other.id))
        .await
        .unwrap();
    sqlx::query(
        "WITH made AS (
             INSERT INTO emotes (id, owner_account_id, name, state, private)
             VALUES (gen_random_uuid(), $1, 'waiting', 'pending', true) RETURNING id, name
         )
         INSERT INTO emote_set_members (set_id, emote_id, name)
         SELECT $2, made.id, made.name FROM made",
    )
    .bind(other.id)
    .bind(public_id)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    let emotes = "query($id: String!) { set(id: $id) { emotes { name } } }";

    let channels = "{ myEditableChannels { channel { login } onlySets { id name } } }";
    let accounts = "{ editorOf { allSets setIds } }";
    let open = "query($id: String!) { set(id: $id) { name } }";
    for (name, scope, sees) in [
        ("Badges", "cosmetics.select", false),
        ("Slots", "sets.emotes", true),
    ] {
        let app = w
            .create_app(&dev, app_input(name, &[scope], true, None))
            .await;
        let t = w
            .device_sign_in(app["clientId"].as_str().unwrap(), None, &editor)
            .await;
        let access = t.body["access_token"].as_str().unwrap();
        let named = |id: &str, name: &str| {
            if sees {
                json!([{ "id": id, "name": name }])
            } else {
                json!([])
            }
        };
        let r = w.gql(access, channels, json!({})).await;
        assert_eq!(
            r["data"]["myEditableChannels"],
            json!([
                { "channel": { "login": "user2842" }, "onlySets": named(&made[0], "Listed") },
                { "channel": { "login": "user2843" }, "onlySets": named(&made[1], "Shared") },
            ]),
            "{scope}: {r}"
        );
        let r = w.gql(access, accounts, json!({})).await;
        let ids = if sees { json!([made[0]]) } else { json!([]) };
        assert_eq!(
            r["data"]["editorOf"],
            json!([{ "allSets": false, "setIds": ids }]),
            "{scope}: {r}"
        );
        for id in &made {
            let r = w.gql(access, open, json!({ "id": id })).await;
            assert!(r["errors"].is_null(), "{scope}: {r}");
            assert_eq!(r["data"]["set"].is_null(), !sees, "{scope}: {r}");
        }
        let r = w.gql(access, emotes, json!({ "id": public })).await;
        let waiting = if sees {
            json!([{ "name": "waiting" }])
        } else {
            json!([])
        };
        assert_eq!(r["data"]["set"]["emotes"], waiting, "{scope}: {r}");
    }
    // The website shows them as before.
    let r = w.site(&editor, open, json!({ "id": made[0] })).await;
    assert_eq!(r["data"]["set"]["name"], "Listed", "{r}");
    w.db.close().await;
}

/// Apps and tokens have one count between them, apart from the website's. What reaches others or a
/// payment provider keeps one count for the account.
#[tokio::test]
async fn apps_and_tokens_dont_use_up_the_persons_own_limits() {
    let once = Rate::per_hour(1);
    let Some(w) = World::with_rates(Rates {
        set_edits: once,
        cosmetics: once,
        editors: once,
        personal_lists: once,
        heavy_reads: once,
        prefs: once,
        checkout: once,
        ..Rates::default()
    })
    .await
    else {
        return;
    };
    let dev = w.user("2851").await;
    let alice = w.user("2852").await;
    let app = w
        .create_app(
            &dev,
            app_input("Tool", &["sets.emotes", "cosmetics.select"], true, None),
        )
        .await;
    let t = w
        .device_sign_in(app["clientId"].as_str().unwrap(), None, &alice)
        .await;
    let access = t.body["access_token"].as_str().unwrap();
    let made = tokens::random_token();
    let console = made.as_str();
    let mut conn = w.db.conn().await;
    sessions::create(
        &mut conn,
        &tokens::hash(console),
        alice.id,
        SessionKind::Console,
        Duration::days(1),
    )
    .await
    .unwrap();
    drop(conn);

    // Nothing has this ID: only whether the limit let the request through counts.
    let id = json!({ "id": cyex_tv_db::ids::to_text(cyex_tv_db::ids::new_id()) });
    let delete_hook = "mutation($id: String!) { deleteWebhook(id: $id) }";
    for (token, query) in [
        (
            access,
            "mutation($id: String!) { removeSetEmote(setId: $id, emoteId: $id) }",
        ),
        (access, SELECT),
        (
            console,
            "mutation($id: String!) { removeAccountEditor(accountId: $id) }",
        ),
        (console, "mutation($id: String!) { unhideEmote(id: $id) }"),
        (
            console,
            "query($id: String!) {
                cartGiftCheck(lines: [{ itemId: $id, recipientId: $id }]) { owned }
            }",
        ),
        (console, delete_hook),
    ] {
        let vars = if query == SELECT {
            json!({})
        } else {
            id.clone()
        };
        let first = w.gql(token, query, vars.clone()).await;
        assert_ne!(code(&first), "rate_limited", "{query}: {first}");
        let second = w.gql(token, query, vars.clone()).await;
        assert_eq!(code(&second), "rate_limited", "{query}: {second}");
        let site = w.site(&alice, query, vars.clone()).await;
        assert_ne!(code(&site), "rate_limited", "{query}: {site}");
        let site = w.site(&alice, query, vars).await;
        assert_eq!(code(&site), "rate_limited", "{query}: {site}");
    }
    for query in [
        "mutation($id: String!) { testWebhook(id: $id) { id } }",
        "mutation($id: String!) { startCartCheckout(lines: [{ itemId: $id }]) { transactionId } }",
    ] {
        let first = w.gql(console, query, id.clone()).await;
        assert_ne!(code(&first), "rate_limited", "{query}: {first}");
        let site = w.site(&alice, query, id.clone()).await;
        assert_eq!(code(&site), "rate_limited", "{query}: {site}");
    }
    w.db.close().await;
}
