//! Signing in end to end against fake Twitch, Kick and Discord servers that answer with the fixtures in
//! `tests/fixtures`. Each test gets its own database; they run when `CYEX_TV_TEST_DATABASE_URL`
//! is set (CI sets it) and skip otherwise.
//!
//! The fake platforms take the user ID as the authorization `code`, so a test chooses who signs
//! in by the code it sends back. The code `bad` makes the token exchange fail.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Form, Query, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::config::{ClientCreds, ProviderConfig};
use cyex_tv_auth::providers::Endpoints;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use url::Url;

// The fake platforms

#[derive(Default)]
struct Recorded {
    token_forms: Vec<(Platform, HashMap<String, String>)>,
    revoked: Vec<(Platform, String)>,
    /// Logins that changed since: by Twitch ID, `None` for an account that is gone.
    renamed: HashMap<String, Option<String>>,
    /// Twitch answers nothing but errors.
    twitch_down: bool,
}

type Shared = Arc<Mutex<Recorded>>;

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn token_answer(platform: Platform, code: &str) -> Value {
    let mut token = fixture(&format!("{platform}_token.json"));
    token["access_token"] = json!(format!("{platform}-token-{code}"));
    token
}

/// The user ID a fake access token was issued for.
fn user_of(headers: &HeaderMap, platform: Platform) -> Option<String> {
    let auth = headers.get("authorization")?.to_str().ok()?;
    auth.strip_prefix(&format!("Bearer {platform}-token-"))
        .map(str::to_owned)
}

fn exchange(shared: &Shared, platform: Platform, form: HashMap<String, String>) -> Response {
    shared
        .lock()
        .unwrap()
        .token_forms
        .push((platform, form.clone()));
    let secret_ok = form.get("client_secret").map(String::as_str)
        == Some(match platform {
            Platform::Twitch => "twitch-secret",
            Platform::Kick => "kick-secret",
            Platform::Discord => "discord-secret",
        });
    // The app's own token, for looking people up.
    if secret_ok && form.get("grant_type").map(String::as_str) == Some("client_credentials") {
        return Json(token_answer(platform, "app")).into_response();
    }
    let code = form.get("code").cloned().unwrap_or_default();
    if !secret_ok
        || code == "bad"
        || form.get("grant_type").map(String::as_str) != Some("authorization_code")
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "status": 400, "message": "Invalid authorization code" })),
        )
            .into_response();
    }
    if platform != Platform::Twitch && !form.contains_key("code_verifier") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_request", "error_description": "code_verifier required" })),
        )
            .into_response();
    }
    Json(token_answer(platform, &code)).into_response()
}

fn fake_platforms(shared: Shared) -> Router {
    Router::new()
        .route(
            "/twitch/oauth2/token",
            post(
                |State(s): State<Shared>, Form(f): Form<HashMap<String, String>>| async move {
                    exchange(&s, Platform::Twitch, f)
                },
            ),
        )
        .route(
            "/twitch/helix/users",
            get(
                |State(s): State<Shared>,
                 Query(q): Query<HashMap<String, String>>,
                 headers: HeaderMap| async move {
                    let client_ok = headers.get("client-id").is_some_and(|v| v == "twitch-id");
                    let Some(user) = user_of(&headers, Platform::Twitch).filter(|_| client_ok)
                    else {
                        return StatusCode::UNAUTHORIZED.into_response();
                    };
                    let (down, renamed) = {
                        let s = s.lock().unwrap();
                        (s.twitch_down, s.renamed.clone())
                    };
                    if down {
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                    // Someone's token reads them; the app's own reads whom it asks for.
                    let id = match user.as_str() {
                        "app" => q["id"].clone(),
                        _ => user,
                    };
                    let login = match renamed.get(&id) {
                        Some(None) => return Json(json!({ "data": [] })).into_response(),
                        Some(Some(login)) => login.clone(),
                        None => format!("twitch{id}"),
                    };
                    let mut body = fixture("twitch_users.json");
                    body["data"][0]["id"] = json!(id);
                    body["data"][0]["login"] = json!(login);
                    body["data"][0]["display_name"] = json!(format!("Twitch{id}"));
                    Json(body).into_response()
                },
            ),
        )
        .route(
            "/twitch/oauth2/revoke",
            post(
                |State(s): State<Shared>, Form(f): Form<HashMap<String, String>>| async move {
                    let token = f.get("token").cloned().unwrap_or_default();
                    s.lock().unwrap().revoked.push((Platform::Twitch, token));
                    StatusCode::OK
                },
            ),
        )
        .route(
            "/kick/oauth/token",
            post(
                |State(s): State<Shared>, Form(f): Form<HashMap<String, String>>| async move {
                    exchange(&s, Platform::Kick, f)
                },
            ),
        )
        .route(
            "/kick/public/v1/users",
            get(|headers: HeaderMap| async move {
                let Some(id) = user_of(&headers, Platform::Kick) else {
                    return StatusCode::UNAUTHORIZED.into_response();
                };
                let mut body = fixture("kick_users.json");
                body["data"][0]["user_id"] = json!(id.parse::<i64>().unwrap());
                body["data"][0]["name"] = json!(format!("Kick{id}"));
                Json(body).into_response()
            }),
        )
        .route(
            "/kick/oauth/revoke",
            post(
                |State(s): State<Shared>, Query(q): Query<HashMap<String, String>>| async move {
                    let token = q.get("token").cloned().unwrap_or_default();
                    s.lock().unwrap().revoked.push((Platform::Kick, token));
                    StatusCode::OK
                },
            ),
        )
        .route(
            "/discord/api/oauth2/token",
            post(
                |State(s): State<Shared>, Form(f): Form<HashMap<String, String>>| async move {
                    exchange(&s, Platform::Discord, f)
                },
            ),
        )
        .route(
            "/discord/api/users/@me",
            get(|headers: HeaderMap| async move {
                let Some(id) = user_of(&headers, Platform::Discord) else {
                    return StatusCode::UNAUTHORIZED.into_response();
                };
                let mut body = fixture("discord_users.json");
                body["id"] = json!(id);
                body["username"] = json!(format!("discord{id}"));
                body["global_name"] = json!(format!("Discord {id}"));
                Json(body).into_response()
            }),
        )
        .route(
            "/discord/api/oauth2/token/revoke",
            post(
                |State(s): State<Shared>, Form(f): Form<HashMap<String, String>>| async move {
                    let token = f.get("token").cloned().unwrap_or_default();
                    s.lock().unwrap().revoked.push((Platform::Discord, token));
                    StatusCode::OK
                },
            ),
        )
        .with_state(shared)
}

// The harness

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Reply {
    fn code(&self) -> &str {
        self.body["error"].as_str().unwrap_or_default()
    }

    fn set_cookies(&self) -> Vec<String> {
        self.headers
            .get_all("set-cookie")
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .collect()
    }

    /// The value a `Set-Cookie` gives cookie `name`, if one does.
    fn cookie(&self, name: &str) -> Option<String> {
        self.set_cookies().iter().find_map(|line| {
            let first = line.split(';').next()?;
            let (key, value) = first.split_once('=')?;
            (key == name).then(|| value.to_owned())
        })
    }

    fn location(&self) -> Url {
        Url::parse(self.headers["location"].to_str().unwrap()).unwrap()
    }
}

fn query_param(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

struct Harness {
    db: TestDb,
    /// The fake Twitch, for a test that builds its own app.
    twitch: Option<ProviderConfig>,
    app: Router,
    recorded: Shared,
}

/// The cookies a browser would send: the pre-login state and the session.
fn cookie_header(state: Option<&str>, session: Option<&str>) -> Option<String> {
    let parts: Vec<String> = [("cyex_tv_oauth", state), ("cyex_tv_session", session)]
        .into_iter()
        .filter_map(|(name, value)| value.map(|v| format!("{name}={v}")))
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

impl Harness {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let recorded = Shared::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let platforms = fake_platforms(recorded.clone());
        tokio::spawn(async move { axum::serve(listener, platforms).await });

        let mut cfg = AuthConfig::from_source(|_| None).unwrap();
        let client = |id: &str, secret: &str, platform| ProviderConfig {
            creds: ClientCreds {
                client_id: id.to_owned(),
                client_secret: secret.to_owned(),
            },
            endpoints: Endpoints::at(&base, platform),
        };
        cfg.twitch = Some(client("twitch-id", "twitch-secret", Platform::Twitch));
        cfg.kick = Some(client("kick-id", "kick-secret", Platform::Kick));
        cfg.discord = Some(client("discord-id", "discord-secret", Platform::Discord));
        let twitch = cfg.twitch.clone();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        Some(Self {
            twitch,
            app: cyex_tv_api::app(state),
            db,
            recorded,
        })
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status,
            headers,
            body,
        }
    }

    async fn get(&self, uri: &str, cookies: Option<String>) -> Reply {
        let mut request = Request::get(uri);
        if let Some(cookies) = cookies {
            request = request.header("cookie", cookies);
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }

    /// `GET /login`: returns the platform URL the browser is sent to and the state cookie.
    async fn start(&self, platform: Platform, query: &str, session: Option<&str>) -> (Url, String) {
        let reply = self
            .get(
                &format!("/v1/auth/{platform}/login?{query}"),
                cookie_header(None, session),
            )
            .await;
        assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
        let state_cookie = reply.cookie("cyex_tv_oauth").expect("state cookie");
        (reply.location(), state_cookie)
    }

    async fn callback(
        &self,
        platform: Platform,
        query: &str,
        state_cookie: Option<&str>,
        session: Option<&str>,
    ) -> Reply {
        self.get(
            &format!("/v1/auth/{platform}/callback?{query}"),
            cookie_header(state_cookie, session),
        )
        .await
    }

    /// A whole sign-in (or link, with `link`) as `user_id`. Returns the reply to the callback.
    async fn sign_in_reply(
        &self,
        platform: Platform,
        user_id: &str,
        session: Option<&str>,
        link: bool,
    ) -> Reply {
        let query = if link { "link=true" } else { "" };
        let (authorize, state_cookie) = self.start(platform, query, session).await;
        let state = query_param(&authorize, "state").unwrap();
        self.callback(
            platform,
            &format!("code={user_id}&state={state}"),
            Some(&state_cookie),
            session,
        )
        .await
    }

    /// A whole sign-in that must succeed. Returns the new session token.
    async fn sign_in(
        &self,
        platform: Platform,
        user_id: &str,
        session: Option<&str>,
        link: bool,
    ) -> String {
        let reply = self.sign_in_reply(platform, user_id, session, link).await;
        assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
        reply.cookie("cyex_tv_session").expect("session cookie")
    }

    /// A GraphQL request from the site, with the session cookie if given.
    async fn gql(&self, query: &str, session: Option<&str>) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv");
        if let Some(session) = session {
            request = request.header("cookie", format!("cyex_tv_session={session}"));
        }
        let request = request
            .body(Body::from(json!({ "query": query }).to_string()))
            .unwrap();
        let reply = self.send(request).await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);
        reply.body
    }

    async fn me(&self, session: &str) -> Value {
        self.gql(
            "{ me { id identities { platform platformUserId login displayName avatar } permissions createdAt } }",
            Some(session),
        )
        .await
    }

    async fn sql(&self, statement: &str) {
        let mut conn = self.db.conn().await;
        sqlx::query(statement).execute(&mut *conn).await.unwrap();
    }

    /// Waits for the spawned token revoke to reach the fake platform.
    async fn wait_for_revoke(&self, platform: Platform, token: &str) {
        for _ in 0..100 {
            if self
                .recorded
                .lock()
                .unwrap()
                .revoked
                .iter()
                .any(|(p, t)| *p == platform && t == token)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{platform} token {token} was never revoked");
    }
}

fn gql_code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

// The tests

#[tokio::test]
async fn twitch_sign_in_end_to_end() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let (authorize, state_cookie) = h
        .start(Platform::Twitch, "return_to=%2Fsettings", None)
        .await;
    assert!(authorize.path().ends_with("/twitch/oauth2/authorize"));
    assert_eq!(
        query_param(&authorize, "client_id").as_deref(),
        Some("twitch-id")
    );
    assert_eq!(
        query_param(&authorize, "redirect_uri").as_deref(),
        Some("https://api.cyex.tv/v1/auth/twitch/callback")
    );
    assert_eq!(query_param(&authorize, "scope").as_deref(), Some(""));
    assert_eq!(query_param(&authorize, "code_challenge"), None);
    let state = query_param(&authorize, "state").unwrap();
    assert_eq!(state, state_cookie);

    let reply = h
        .callback(
            Platform::Twitch,
            &format!("code=141981764&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
    assert_eq!(reply.location().as_str(), "https://cyex.tv/settings");
    assert_eq!(reply.headers["cache-control"], "no-store");
    let cookies = reply.set_cookies();
    let session_line = cookies
        .iter()
        .find(|c| c.starts_with("cyex_tv_session="))
        .unwrap();
    for part in [
        "Path=/",
        "Domain=cyex.tv",
        "Secure",
        "HttpOnly",
        "SameSite=Lax",
        "Max-Age=2592000",
    ] {
        assert!(session_line.contains(part), "{session_line} lacks {part}");
    }
    assert!(
        cookies
            .iter()
            .any(|c| c.starts_with("cyex_tv_oauth=;") && c.contains("Max-Age=0"))
    );
    let session = reply.cookie("cyex_tv_session").unwrap();
    assert!(tokens::is_well_formed(&session));

    // The token exchange sent the secret and the registered redirect URI, and no PKCE.
    {
        let recorded = h.recorded.lock().unwrap();
        let (platform, form) = recorded.token_forms.last().unwrap();
        assert_eq!(*platform, Platform::Twitch);
        assert_eq!(form["code"], "141981764");
        assert_eq!(
            form["redirect_uri"],
            "https://api.cyex.tv/v1/auth/twitch/callback"
        );
        assert!(!form.contains_key("code_verifier"));
    }
    h.wait_for_revoke(Platform::Twitch, "twitch-token-141981764")
        .await;

    let me = h.me(&session).await;
    let identities = me["data"]["me"]["identities"].as_array().unwrap();
    assert_eq!(identities.len(), 1);
    assert_eq!(identities[0]["platform"], "TWITCH");
    assert_eq!(identities[0]["platformUserId"], "141981764");
    assert_eq!(identities[0]["login"], "twitch141981764");
    assert_eq!(identities[0]["displayName"], "Twitch141981764");
    assert!(
        identities[0]["avatar"]
            .as_str()
            .unwrap()
            .starts_with("https://")
    );
    assert_eq!(
        me["data"]["me"]["permissions"],
        json!(["apps.register", "emotes.upload", "reports.file"])
    );

    // Only the hash of the session token is stored.
    let mut conn = h.db.conn().await;
    let stored = sessions::find_active(&mut conn, &tokens::hash(&session))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.kind, SessionKind::Site);
    let raw: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT id_hash FROM sessions WHERE id_hash = $1")
            .bind(session.as_bytes())
            .fetch_optional(&mut *conn)
            .await
            .unwrap();
    assert_eq!(raw, None);
    drop(conn);

    // Signing in made the user's channel.
    let channels = h
        .gql(
            "{ myChannels { platform platformChannelId login } }",
            Some(&session),
        )
        .await;
    assert_eq!(
        channels["data"]["myChannels"],
        json!([{ "platform": "TWITCH", "platformChannelId": "141981764", "login": "twitch141981764" }])
    );

    // A new account starts with a listed channel set named after it, and a personal set (ADR 0038).
    let sets = h
        .gql(
            "{ mySets { name kind visibility capacity } }",
            Some(&session),
        )
        .await;
    assert_eq!(
        sets["data"]["mySets"],
        json!([
            { "name": "Twitch141981764", "kind": "CHANNEL", "visibility": "LISTED", "capacity": 1000 },
            { "name": "Personal", "kind": "PERSONAL", "visibility": "LISTED", "capacity": 3 },
        ]),
        "{sets}"
    );

    // The default set shows in the channel's chat from the start (ADR 0121).
    let active = |v: &Value| v["data"]["myChannels"][0]["activeSetId"].clone();
    const ACTIVE: &str = "{ myChannels { activeSetId } mySets { id isDefault } }";
    let shown = h.gql(ACTIVE, Some(&session)).await;
    assert_eq!(shown["data"]["mySets"][0]["isDefault"], true, "{shown}");
    assert_eq!(active(&shown), shown["data"]["mySets"][0]["id"], "{shown}");
    // Someone who clears it keeps that: the next sign-in doesn't put it back.
    let cleared = h
        .gql(
            "mutation { setActiveSet(platform: TWITCH, id: \"141981764\", setId: null) { activeSetId } }",
            Some(&session),
        )
        .await;
    assert!(cleared["errors"].is_null(), "{cleared}");
    assert!(
        cleared["data"]["setActiveSet"]["activeSetId"].is_null(),
        "{cleared}"
    );

    // Signing in again reuses the account, and makes no second default or personal set.
    let again = h.sign_in(Platform::Twitch, "141981764", None, false).await;
    assert_eq!(
        h.me(&again).await["data"]["me"]["id"],
        me["data"]["me"]["id"]
    );
    let still = h.gql(ACTIVE, Some(&again)).await;
    assert_eq!(active(&still), Value::Null, "{still}");
    let sets = h.gql("{ mySets { name } }", Some(&again)).await;
    assert_eq!(
        sets["data"]["mySets"].as_array().map(Vec::len),
        Some(2),
        "{sets}"
    );
    h.db.close().await;
}

#[tokio::test]
async fn kick_sign_in_uses_pkce_and_never_stores_email() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let (authorize, state_cookie) = h.start(Platform::Kick, "", None).await;
    assert!(authorize.path().ends_with("/kick/oauth/authorize"));
    assert_eq!(
        query_param(&authorize, "scope").as_deref(),
        Some("user:read")
    );
    assert_eq!(
        query_param(&authorize, "code_challenge_method").as_deref(),
        Some("S256")
    );
    let challenge = query_param(&authorize, "code_challenge").unwrap();
    let state = query_param(&authorize, "state").unwrap();

    let reply = h
        .callback(
            Platform::Kick,
            &format!("code=4377088&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
    assert_eq!(reply.location().as_str(), "https://cyex.tv/");

    let verifier = {
        let recorded = h.recorded.lock().unwrap();
        let (platform, form) = recorded.token_forms.last().unwrap();
        assert_eq!(*platform, Platform::Kick);
        assert_eq!(form["client_secret"], "kick-secret");
        form["code_verifier"].clone()
    };
    assert_eq!(tokens::pkce_challenge(&verifier), challenge);
    // The verifier was never in the browser's hands.
    assert!(!authorize.as_str().contains(&verifier));
    assert_ne!(verifier, state_cookie);
    h.wait_for_revoke(Platform::Kick, "kick-token-4377088")
        .await;

    let session = reply.cookie("cyex_tv_session").unwrap();
    let me = h.me(&session).await;
    let identity = &me["data"]["me"]["identities"][0];
    assert_eq!(identity["platform"], "KICK");
    assert_eq!(identity["platformUserId"], "4377088");
    assert_eq!(identity["login"], "Kick4377088");

    let mut conn = h.db.conn().await;
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM identities WHERE row_to_json(identities)::text LIKE '%example.com%'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(leaked, 0);
    drop(conn);
    h.db.close().await;
}

#[tokio::test]
async fn discord_sign_in_is_identity_only_and_never_a_channel() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let (authorize, state_cookie) = h.start(Platform::Discord, "", None).await;
    assert!(authorize.path().ends_with("/discord/oauth2/authorize"));
    assert_eq!(
        query_param(&authorize, "scope").as_deref(),
        Some("identify")
    );
    assert_eq!(
        query_param(&authorize, "code_challenge_method").as_deref(),
        Some("S256")
    );
    let challenge = query_param(&authorize, "code_challenge").unwrap();
    let state = query_param(&authorize, "state").unwrap();

    let reply = h
        .callback(
            Platform::Discord,
            &format!("code=80351110224678912&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
    let verifier = {
        let recorded = h.recorded.lock().unwrap();
        let (platform, form) = recorded.token_forms.last().unwrap();
        assert_eq!(*platform, Platform::Discord);
        form["code_verifier"].clone()
    };
    assert_eq!(tokens::pkce_challenge(&verifier), challenge);
    h.wait_for_revoke(Platform::Discord, "discord-token-80351110224678912")
        .await;

    let session = reply.cookie("cyex_tv_session").unwrap();
    let me = h.me(&session).await;
    let identity = &me["data"]["me"]["identities"][0];
    assert_eq!(identity["platform"], "DISCORD");
    assert_eq!(identity["platformUserId"], "80351110224678912");
    assert_eq!(identity["login"], "discord80351110224678912");
    assert_eq!(identity["displayName"], "Discord 80351110224678912");
    assert_eq!(
        identity["avatar"],
        "https://cdn.discordapp.com/avatars/80351110224678912/8342729096ea3675442027381ff50dfe.png"
    );

    // No channel, and the account still has its sets.
    let channels = h.gql("{ myChannels { platform } }", Some(&session)).await;
    assert_eq!(channels["data"]["myChannels"], json!([]));
    let sets = h.gql("{ mySets { name } }", Some(&session)).await;
    assert_eq!(sets["data"]["mySets"].as_array().map(Vec::len), Some(2));
    let mut conn = h.db.conn().await;
    let channel_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM channels")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(channel_rows, 0);
    // And the email Discord sent along is not stored.
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM identities WHERE row_to_json(identities)::text LIKE '%example.com%'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(leaked, 0);
    drop(conn);

    // The site offers the three, in order, as configured.
    let offered = h.gql("{ signInPlatforms }", None).await;
    assert_eq!(
        offered["data"]["signInPlatforms"],
        json!(["TWITCH", "KICK", "DISCORD"])
    );
    h.db.close().await;
}

#[tokio::test]
async fn discord_links_and_unlinks_by_the_same_rules() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9301", None, false).await;
    let s = h.sign_in(Platform::Discord, "9302", Some(&s), true).await;
    let me = h.me(&s).await;
    let platforms: Vec<&str> = me["data"]["me"]["identities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["platform"].as_str().unwrap())
        .collect();
    assert_eq!(platforms, ["TWITCH", "DISCORD"]);

    // The public profile lists every connection, Discord's with its login and name only.
    let me_id = h.me(&s).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let profile = h
        .gql(
            &format!(
                r#"{{ accountProfile(accountId: "{me_id}") {{ identities {{ platform login displayName }} }} }}"#
            ),
            None,
        )
        .await;
    let shown = profile["data"]["accountProfile"]["identities"]
        .as_array()
        .unwrap();
    let platforms: Vec<&str> = shown
        .iter()
        .map(|i| i["platform"].as_str().unwrap())
        .collect();
    assert_eq!(platforms, ["TWITCH", "DISCORD"], "{profile}");
    assert!(!profile.to_string().contains("platformUserId"));

    // Discord adds no channel; one Discord per account; someone else's Discord is refused.
    let channels = h.gql("{ myChannels { platform } }", Some(&s)).await;
    assert_eq!(
        channels["data"]["myChannels"],
        json!([{ "platform": "TWITCH" }])
    );
    let reply = h
        .sign_in_reply(Platform::Discord, "9303", Some(&s), true)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "platform_already_linked");
    let other = h.sign_in(Platform::Kick, "9304", None, false).await;
    let reply = h
        .sign_in_reply(Platform::Discord, "9302", Some(&other), true)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "identity_taken");

    // Unlink Discord; then Twitch is the last one and stays.
    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: DISCORD) { identities { platform } } }",
            Some(&s),
        )
        .await;
    assert_eq!(
        reply["data"]["unlinkIdentity"]["identities"],
        json!([{ "platform": "TWITCH" }])
    );
    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: TWITCH) { id } }",
            Some(&s),
        )
        .await;
    assert_eq!(gql_code(&reply), "last_identity");

    // A Discord-only account can't drop its Discord either, and signing in with it works.
    let d = h.sign_in(Platform::Discord, "9305", None, false).await;
    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: DISCORD) { id } }",
            Some(&d),
        )
        .await;
    assert_eq!(gql_code(&reply), "last_identity");
    h.db.close().await;
}

#[tokio::test]
async fn discord_without_a_client_answers_503_and_isnt_offered() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let mut cfg = AuthConfig::from_source(|_| None).unwrap();
    cfg.discord = None;
    let state = AppState::new(h.db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
    let app = cyex_tv_api::app(state);
    let reply = app
        .clone()
        .oneshot(
            Request::get("/v1/auth/discord/login")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::SERVICE_UNAVAILABLE);
    let request = Request::post("/v1/gql")
        .header("content-type", "application/json")
        .header("origin", "https://cyex.tv")
        .body(Body::from(
            json!({ "query": "{ signInPlatforms }" }).to_string(),
        ))
        .unwrap();
    let bytes = app
        .oneshot(request)
        .await
        .unwrap()
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["data"]["signInPlatforms"], json!([]));
    h.db.close().await;
}

#[tokio::test]
async fn linking_both_platforms_to_one_account() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let twitch_session = h.sign_in(Platform::Twitch, "1001", None, false).await;
    let account = h.me(&twitch_session).await["data"]["me"]["id"].clone();

    let linked_session = h
        .sign_in(Platform::Kick, "2002", Some(&twitch_session), true)
        .await;
    let me = h.me(&linked_session).await;
    assert_eq!(me["data"]["me"]["id"], account);
    let platforms: Vec<&str> = me["data"]["me"]["identities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["platform"].as_str().unwrap())
        .collect();
    assert_eq!(platforms, ["TWITCH", "KICK"]);

    // Linking rotated the session: the old token is dead.
    assert_eq!(gql_code(&h.me(&twitch_session).await), "signed_out");

    // Signing in with Kick now lands on the same account.
    let via_kick = h.sign_in(Platform::Kick, "2002", None, false).await;
    assert_eq!(h.me(&via_kick).await["data"]["me"]["id"], account);

    // Linking adds no second default or personal set.
    let sets = h.gql("{ mySets { name } }", Some(&via_kick)).await;
    assert_eq!(
        sets["data"]["mySets"].as_array().map(Vec::len),
        Some(2),
        "{sets}"
    );

    // The linked channel shows the set the first one shows (ADR 0121).
    let channels = h
        .gql(
            "{ myChannels { activeSetId } mySets { id isDefault } }",
            Some(&via_kick),
        )
        .await;
    for at in 0..2 {
        assert_eq!(
            channels["data"]["myChannels"][at]["activeSetId"], channels["data"]["mySets"][0]["id"],
            "{channels}"
        );
    }

    // Linking Kick again with a different Kick user: one Kick per account.
    let reply = h
        .sign_in_reply(Platform::Kick, "2003", Some(&via_kick), true)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "platform_already_linked");
    h.db.close().await;
}

#[tokio::test]
async fn linking_and_unlinking_are_told_and_unlinking_signs_the_others_out() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9011", None, false).await;
    let s = h.sign_in(Platform::Kick, "9012", Some(&s), true).await;
    // Someone else in the account, by the login about to go.
    let other = h.sign_in(Platform::Kick, "9012", None, false).await;
    let id = h.me(&s).await["data"]["me"]["id"].clone();
    assert_eq!(h.me(&other).await["data"]["me"]["id"], id);
    let kinds = |r: Value| -> Vec<String> {
        r["data"]["myNotifications"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|n| n["kind"].as_str().unwrap().to_owned())
            .collect()
    };
    let notes = "{ myNotifications { kind } }";
    assert!(kinds(h.gql(notes, Some(&s)).await).contains(&"account.identity_linked".to_owned()));

    assert!(h.gql(UNLINK_KICK, Some(&s)).await["errors"].is_null());
    assert_eq!(gql_code(&h.me(&other).await), "signed_out");
    // The session that asked goes on.
    assert_eq!(h.me(&s).await["data"]["me"]["id"], id);
    assert!(kinds(h.gql(notes, Some(&s)).await).contains(&"account.identity_unlinked".to_owned()));
    let mut conn = h.db.conn().await;
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE action LIKE 'account.identity_%' ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(
        actions,
        ["account.identity_linked", "account.identity_unlinked"]
    );
    h.db.close().await;
}

/// A login disconnects itself and later ones: one that was added later never removes the ones
/// before it.
#[tokio::test]
async fn an_earlier_login_is_disconnected_from_its_own_session_only() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let unlink = "mutation { unlinkIdentity(platform: TWITCH) { id } }";
    let s = h.sign_in(Platform::Twitch, "9871", None, false).await;
    let s = h.sign_in(Platform::Kick, "9872", Some(&s), true).await;
    let later = h.sign_in(Platform::Kick, "9872", None, false).await;
    // Linking another login there doesn't make the session an earlier one.
    let later = h
        .sign_in(Platform::Discord, "9873", Some(&later), true)
        .await;

    let r = h.gql(unlink, Some(&later)).await;
    assert_eq!(gql_code(&r), "forbidden", "{r}");
    assert_eq!(
        r["errors"][0]["message"],
        "Sign in with Twitch first to disconnect it."
    );
    // Nothing went, and nobody was signed out.
    let me = h.me(&s).await;
    assert_eq!(
        me["data"]["me"]["identities"].as_array().map(Vec::len),
        Some(3),
        "{me}"
    );
    let r = h
        .gql(
            "mutation { unlinkIdentity(platform: DISCORD) { id } }",
            Some(&later),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    // A session from before this was noted keeps the rule it had.
    h.sql("UPDATE sessions SET login_linked_at = NULL").await;
    let r = h.gql(unlink, Some(&later)).await;
    assert!(r["errors"].is_null(), "{r}");
    h.db.close().await;
}

/// A login that is disconnected while someone signs in with it lets nobody in any more.
#[tokio::test]
async fn a_login_disconnected_during_a_sign_in_gets_no_session() {
    use cyex_tv_db::{accounts, channels};
    use sqlx::Connection;

    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9861", None, false).await;
    let s = h.sign_in(Platform::Kick, "9862", Some(&s), true).await;
    let mut conn = h.db.conn().await;
    let account: uuid::Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    // `unlinkIdentity` has the account locked when the sign-in, which found the login, needs it.
    let mut tx = conn.begin().await.unwrap();
    assert!(sessions::lock_account(&mut tx, account).await.unwrap());
    let unlinking = async {
        common::wait_until("the sign-in to wait for the account", || async {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM pg_stat_activity
                  WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&h.db.pool)
            .await
            .unwrap()
                > 0
        })
        .await;
        accounts::unlink(&mut tx, account, Platform::Kick)
            .await
            .unwrap();
        channels::delete_for(&mut tx, account, Platform::Kick)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    };
    let (reply, ()) = tokio::join!(
        h.sign_in_reply(Platform::Kick, "9862", None, false),
        unlinking
    );
    assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{:?}", reply.body);
    assert_eq!(reply.code(), "bad_state");
    assert_eq!(reply.cookie("cyex_tv_session"), None);

    // Nothing is left of it: the one session there was, and no channel for the login.
    let left: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM sessions WHERE expires_at > now()),
                (SELECT count(*) FROM channels WHERE platform = 'kick')",
    )
    .fetch_one(&h.db.pool)
    .await
    .unwrap();
    assert_eq!(left, (1, 0));
    assert!(h.me(&s).await["data"]["me"]["id"].is_string());
    drop(conn);
    h.db.close().await;
}

/// The website allows cyex deck for `session`: the code the app gets, and its verifier.
async fn allow_deck(h: &Harness, session: &str) -> (String, String) {
    let verifier = tokens::random_token();
    let body = json!({
        "clientId": "cyex-deck",
        "redirectUri": DECK_REDIRECT,
        "codeChallenge": tokens::pkce_challenge(&verifier),
        "codeChallengeMethod": "S256",
        "state": "st-1",
        "allow": true
    });
    let request = Request::post("/v1/auth/app/consent")
        .header("content-type", "application/json")
        .header("origin", "https://cyex.tv")
        .header("cookie", format!("cyex_tv_session={session}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let reply = h.send(request).await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);
    let location = Url::parse(reply.body["location"].as_str().unwrap()).unwrap();
    (query_param(&location, "code").unwrap(), verifier)
}

const DECK_REDIRECT: &str = "http://127.0.0.1:53682/callback";

/// cyex deck trades its code for tokens.
async fn trade_code(h: &Harness, code: &str, verifier: &str) -> Reply {
    let form = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs([
            ("grant_type", "authorization_code"),
            ("client_id", "cyex-deck"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", DECK_REDIRECT),
        ])
        .finish();
    let request = Request::post("/v1/auth/app/token")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(form))
        .unwrap();
    h.send(request).await
}

/// Signing in again in the same browser, or linking a login there, replaces its session. The app
/// it allowed a moment ago still gets its tokens: nobody signed out.
#[tokio::test]
async fn an_allowed_app_gets_its_tokens_after_the_browsers_session_changed() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9881", None, false).await;
    let (code, verifier) = allow_deck(&h, &s).await;
    let s = h.sign_in(Platform::Twitch, "9881", Some(&s), false).await;
    let s = h.sign_in(Platform::Kick, "9882", Some(&s), true).await;
    let reply = trade_code(&h, &code, &verifier).await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);

    // Someone else signing in there is another matter: the session that allowed it is over.
    let (code, verifier) = allow_deck(&h, &s).await;
    h.sign_in(Platform::Twitch, "9883", Some(&s), false).await;
    let reply = trade_code(&h, &code, &verifier).await;
    assert_eq!(reply.body["error"], "invalid_grant", "{:?}", reply.body);
    h.db.close().await;
}

#[tokio::test]
async fn linking_the_login_the_account_has_already_is_only_a_refresh() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9751", None, false).await;
    let s = h.sign_in(Platform::Twitch, "9751", Some(&s), true).await;
    // No link, so no days for one (ADR 0082), and no notice.
    assert!(link_claim_keys(&h, "twitch", "9751").await.is_empty());
    assert_eq!(link_gifts(&h, "twitch", "9751").await, (0, false));
    let notes = h.gql("{ myNotifications { kind } }", Some(&s)).await;
    assert_eq!(notes["data"]["myNotifications"], json!([]), "{notes}");
    h.db.close().await;
}

/// The seeded campaign for linking another platform (ADR 0082).
const LINK_CAMPAIGN: &str = "0193f6a4-5c2e-7d10-9a41-2f0b6c8e1d01";

/// How many accounts the link campaign gave its days to, and whether the account on
/// `platform`/`user` is one of them.
async fn link_gifts(h: &Harness, platform: &str, user: &str) -> (i64, bool) {
    let mut conn = h.db.conn().await;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM campaign_claims
          WHERE campaign_id = $1::uuid AND claimed_at IS NOT NULL AND claimed_via = 'gift'",
    )
    .bind(LINK_CAMPAIGN)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    let mine: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM campaign_claims c JOIN identities i ON i.account_id = c.account_id
                         WHERE c.campaign_id = $1::uuid AND c.claimed_at IS NOT NULL
                           AND i.platform = $2 AND i.platform_user_id = $3)",
    )
    .bind(LINK_CAMPAIGN)
    .bind(platform)
    .bind(user)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    (total, mine)
}

const UNLINK_KICK: &str = "mutation { unlinkIdentity(platform: KICK) { id } }";

#[tokio::test]
async fn linking_another_platform_gives_14_days_once() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9701", None, false).await;
    assert_eq!(link_gifts(&h, "twitch", "9701").await, (0, false));
    let s = h.sign_in(Platform::Kick, "9702", Some(&s), true).await;
    assert_eq!(link_gifts(&h, "twitch", "9701").await, (1, true));
    let offers = h
        .gql(
            "{ myCampaignOffers { campaignId state reward trialDays claimedAt } }",
            Some(&s),
        )
        .await;
    let offer = offers["data"]["myCampaignOffers"]
        .as_array()
        .unwrap_or_else(|| panic!("{offers}"))
        .iter()
        .find(|o| o["campaignId"].as_str().is_some())
        .cloned()
        .unwrap_or_else(|| panic!("{offers}"));
    assert_eq!(offer["state"], "CLAIMED", "{offers}");
    assert_eq!(offer["reward"], "SUBSCRIPTION_DAYS");
    assert_eq!(offer["trialDays"], 14);
    assert!(offer["claimedAt"].is_string(), "{offers}");

    // Unlinking and linking the same login again, or another Kick login, gives nothing more.
    assert!(h.gql(UNLINK_KICK, Some(&s)).await["errors"].is_null());
    let s = h.sign_in(Platform::Kick, "9702", Some(&s), true).await;
    assert!(h.gql(UNLINK_KICK, Some(&s)).await["errors"].is_null());
    let _ = h.sign_in(Platform::Kick, "9703", Some(&s), true).await;
    assert_eq!(link_gifts(&h, "twitch", "9701").await, (1, true));
    h.db.close().await;
}

/// The link campaign's claims of the account on `platform`/`user`: their keys, oldest first.
async fn link_claim_keys(h: &Harness, platform: &str, user: &str) -> Vec<String> {
    let mut conn = h.db.conn().await;
    sqlx::query_scalar(
        "SELECT c.claim_key FROM campaign_claims c
           JOIN identities i ON i.account_id = c.account_id
          WHERE c.campaign_id = $1::uuid AND c.claimed_at IS NOT NULL
            AND i.platform = $2 AND i.platform_user_id = $3
          ORDER BY c.claimed_at, c.claim_key",
    )
    .bind(LINK_CAMPAIGN)
    .bind(platform)
    .bind(user)
    .fetch_all(&mut *conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn the_link_campaign_gives_its_days_once_per_platform_linked() {
    let Some(h) = Harness::new().await else {
        return;
    };
    // Signed up with Twitch: that platform doesn't count.
    let s = h.sign_in(Platform::Twitch, "9741", None, false).await;
    assert!(link_claim_keys(&h, "twitch", "9741").await.is_empty());

    // Kick linked: claimed for Kick.
    let s = h.sign_in(Platform::Kick, "9742", Some(&s), true).await;
    assert_eq!(link_claim_keys(&h, "twitch", "9741").await, ["kick"]);

    // Discord linked later: claimable again, and given at once, for Discord.
    let s = h.sign_in(Platform::Discord, "9743", Some(&s), true).await;
    assert_eq!(
        link_claim_keys(&h, "twitch", "9741").await,
        ["kick", "discord"]
    );
    let offers = h
        .gql(
            "{ myCampaignOffers { campaignId state claimedAt dismissed } }",
            Some(&s),
        )
        .await;
    let offer = &offers["data"]["myCampaignOffers"][0];
    assert_eq!(offer["state"], "CLAIMED", "{offers}");
    assert_eq!(
        offer["dismissed"], false,
        "the Discord thank-you is still to show"
    );

    // Relinking Kick (the same login, or a new one) gives nothing more.
    assert!(h.gql(UNLINK_KICK, Some(&s)).await["errors"].is_null());
    let s = h.sign_in(Platform::Kick, "9742", Some(&s), true).await;
    assert!(h.gql(UNLINK_KICK, Some(&s)).await["errors"].is_null());
    let _ = h.sign_in(Platform::Kick, "9744", Some(&s), true).await;
    assert_eq!(
        link_claim_keys(&h, "twitch", "9741").await,
        ["kick", "discord"]
    );
    h.db.close().await;
}

#[tokio::test]
async fn a_login_linked_before_gives_nothing_on_another_account() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let a = h.sign_in(Platform::Twitch, "9711", None, false).await;
    let a = h.sign_in(Platform::Kick, "9712", Some(&a), true).await;
    assert!(h.gql(UNLINK_KICK, Some(&a)).await["errors"].is_null());

    // The Kick login moves to another account: no days for it there.
    let b = h.sign_in(Platform::Twitch, "9713", None, false).await;
    let b = h.sign_in(Platform::Kick, "9712", Some(&b), true).await;
    assert_eq!(link_gifts(&h, "twitch", "9713").await, (1, false));

    // A login that is new to cyex.tv still gives that account its days.
    assert!(h.gql(UNLINK_KICK, Some(&b)).await["errors"].is_null());
    let _ = h.sign_in(Platform::Kick, "9714", Some(&b), true).await;
    assert_eq!(link_gifts(&h, "twitch", "9713").await, (2, true));
    h.db.close().await;
}

#[tokio::test]
async fn an_account_made_again_from_an_old_login_gets_nothing() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let c = h.sign_in(Platform::Twitch, "9721", None, false).await;
    let c = h.sign_in(Platform::Kick, "9722", Some(&c), true).await;
    assert_eq!(link_gifts(&h, "kick", "9722").await, (1, true));
    // The Twitch login leaves (as when an account is erased) and signs in as a new account.
    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: TWITCH) { id } }",
            Some(&c),
        )
        .await;
    assert!(reply["errors"].is_null(), "{reply}");
    let d = h.sign_in(Platform::Twitch, "9721", None, false).await;
    // Linking a login never seen before doesn't give that account the days either.
    let _ = h.sign_in(Platform::Kick, "9723", Some(&d), true).await;
    assert_eq!(link_gifts(&h, "twitch", "9721").await, (1, false));
    h.db.close().await;
}

#[tokio::test]
async fn linking_someone_elses_identity_is_refused() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let _a = h.sign_in(Platform::Twitch, "3001", None, false).await;
    let b = h.sign_in(Platform::Kick, "3002", None, false).await;

    let reply = h
        .sign_in_reply(Platform::Twitch, "3001", Some(&b), true)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "identity_taken");
    // B keeps one identity and stays signed in.
    let me = h.me(&b).await;
    assert_eq!(me["data"]["me"]["identities"].as_array().unwrap().len(), 1);
    h.db.close().await;
}

#[tokio::test]
async fn link_needs_a_session() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let reply = h.get("/v1/auth/kick/login?link=true", None).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "signed_out");

    // Nor from a link on another site, even with one.
    let s = h.sign_in(Platform::Twitch, "4003", None, false).await;
    let start = |site: &str| {
        Request::get("/v1/auth/twitch/login?link=true")
            .header("cookie", cookie_header(None, Some(&s)).unwrap())
            .header("sec-fetch-site", site)
            .body(Body::empty())
            .unwrap()
    };
    let reply = h.send(start("cross-site")).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "bad_origin");
    // From cyex.tv it goes on, and Twitch asks which account it is.
    let reply = h.send(start("same-site")).await;
    assert_eq!(reply.status, StatusCode::FOUND);
    assert_eq!(
        query_param(&reply.location(), "force_verify").as_deref(),
        Some("true")
    );

    // Without `link`, another site can't start a sign-in over a session either.
    let plain = |cookie: Option<&str>| {
        let request = Request::get("/v1/auth/twitch/login").header("sec-fetch-site", "cross-site");
        match cookie_header(None, cookie) {
            Some(value) => request.header("cookie", value),
            None => request,
        }
        .body(Body::empty())
        .unwrap()
    };
    let reply = h.send(plain(Some(&s))).await;
    assert_eq!(reply.status, StatusCode::FOUND);
    assert_eq!(query_param(&reply.location(), "state"), None);
    let reply = h.send(plain(None)).await;
    assert!(query_param(&reply.location(), "state").is_some());

    // A link started by one session can't be finished by another.
    let a = h.sign_in(Platform::Twitch, "4001", None, false).await;
    let b = h.sign_in(Platform::Twitch, "4002", None, false).await;
    let (authorize, state_cookie) = h.start(Platform::Kick, "link=true", Some(&a)).await;
    let state = query_param(&authorize, "state").unwrap();
    let reply = h
        .callback(
            Platform::Kick,
            &format!("code=4003&state={state}"),
            Some(&state_cookie),
            Some(&b),
        )
        .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.code(), "bad_state");
    h.db.close().await;
}

#[tokio::test]
async fn state_must_match_the_cookie_and_is_single_use() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let (authorize, state_cookie) = h.start(Platform::Twitch, "", None).await;
    let state = query_param(&authorize, "state").unwrap();
    let query = format!("code=5001&state={state}");

    // No cookie (a callback link opened in another browser), or someone else's cookie.
    let other = tokens::random_token();
    for cookie in [None, Some(other.as_str())] {
        let reply = h.callback(Platform::Twitch, &query, cookie, None).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{cookie:?}");
        assert_eq!(reply.code(), "bad_state");
    }
    // Those failed attempts used the state up; the real browser can't finish either.
    let reply = h
        .callback(Platform::Twitch, &query, Some(&state_cookie), None)
        .await;
    assert_eq!(reply.code(), "bad_state");

    // A state from Twitch can't finish a Kick sign-in.
    let (authorize, state_cookie) = h.start(Platform::Twitch, "", None).await;
    let state = query_param(&authorize, "state").unwrap();
    let reply = h
        .callback(
            Platform::Kick,
            &format!("code=5002&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.code(), "bad_state");

    // Replaying a finished callback finds nothing.
    let (authorize, state_cookie) = h.start(Platform::Twitch, "", None).await;
    let state = query_param(&authorize, "state").unwrap();
    let query = format!("code=5003&state={state}");
    let first = h
        .callback(Platform::Twitch, &query, Some(&state_cookie), None)
        .await;
    assert_eq!(first.status, StatusCode::FOUND);
    let replay = h
        .callback(Platform::Twitch, &query, Some(&state_cookie), None)
        .await;
    assert_eq!(replay.code(), "bad_state");

    // Missing pieces.
    for query in [
        "",
        "code=1",
        "state=x",
        &format!("code=1&state={}", "x".repeat(43)),
    ] {
        let reply = h
            .callback(Platform::Twitch, query, Some(&state_cookie), None)
            .await;
        assert_eq!(reply.code(), "bad_state", "{query:?}");
    }

    // An expired state.
    let (authorize, state_cookie) = h.start(Platform::Twitch, "", None).await;
    let state = query_param(&authorize, "state").unwrap();
    let mut conn = h.db.conn().await;
    sqlx::query("UPDATE oauth_states SET created_at = now() - interval '1 hour', expires_at = now() - interval '1 minute'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let reply = h
        .callback(
            Platform::Twitch,
            &format!("code=5004&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.code(), "bad_state");
    h.db.close().await;
}

#[tokio::test]
async fn declined_and_platform_errors() {
    let Some(h) = Harness::new().await else {
        return;
    };

    let (authorize, state_cookie) = h.start(Platform::Kick, "", None).await;
    let state = query_param(&authorize, "state").unwrap();
    let reply = h
        .callback(
            Platform::Kick,
            &format!("error=access_denied&error_description=The+user+denied&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.code(), "declined");
    // Declining used the state up.
    let reply = h
        .callback(
            Platform::Kick,
            &format!("code=6001&state={state}"),
            Some(&state_cookie),
            None,
        )
        .await;
    assert_eq!(reply.code(), "bad_state");

    let reply = h.sign_in_reply(Platform::Twitch, "bad", None, false).await;
    assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
    assert_eq!(reply.code(), "platform_error");
    // What the platform said stays in the logs, not in the answer.
    assert!(!reply.body["message"].as_str().unwrap().contains("Invalid"));
    h.db.close().await;
}

#[tokio::test]
async fn return_to_must_be_the_site() {
    let Some(h) = Harness::new().await else {
        return;
    };
    for bad in [
        "https%3A%2F%2Fevil.example%2F",
        "%2F%2Fevil.example",
        "https%3A%2F%2Fapi.cyex.tv%2F",
    ] {
        let reply = h
            .get(&format!("/v1/auth/twitch/login?return_to={bad}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(reply.code(), "bad_return_to");
    }
    h.db.close().await;
}

#[tokio::test]
async fn sign_out_ends_only_that_session() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let first = h.sign_in(Platform::Twitch, "7001", None, false).await;
    let second = h.sign_in(Platform::Twitch, "7001", None, false).await;

    let logout = |session: String, origin: Option<&'static str>| {
        let mut request =
            Request::post("/v1/auth/logout").header("cookie", format!("cyex_tv_session={session}"));
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        request.body(Body::empty()).unwrap()
    };

    // From another site: refused, and the session lives on.
    let reply = h
        .send(logout(first.clone(), Some("https://evil.example")))
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "bad_origin");
    assert!(h.me(&first).await["data"]["me"]["id"].is_string());

    let reply = h.send(logout(first.clone(), Some("https://cyex.tv"))).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert!(reply.set_cookies()[0].starts_with("cyex_tv_session=;"));
    assert_eq!(gql_code(&h.me(&first).await), "signed_out");
    assert!(h.me(&second).await["data"]["me"]["id"].is_string());
    h.db.close().await;
}

#[tokio::test]
async fn app_sessions_use_bearer_only() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let site = h.sign_in(Platform::Twitch, "8001", None, false).await;
    let account = h.me(&site).await["data"]["me"]["id"].clone();
    let account_id = h.db.row(account.as_str().unwrap()).await;

    // Make an app session directly, as an app sign-in does: it names its client.
    let app_token = tokens::random_token();
    let mut conn = h.db.conn().await;
    cyex_tv_db::app_auth::create_session(
        &mut conn,
        &tokens::hash(&app_token),
        account_id,
        "cyex-deck",
        chrono::Duration::days(1),
        chrono::Duration::days(90),
        None,
    )
    .await
    .unwrap();
    drop(conn);

    let bearer = |token: &str| {
        Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {token}"))
            // No Origin: Bearer callers don't need one.
            .body(Body::from(json!({ "query": "{ me { id } }" }).to_string()))
            .unwrap()
    };
    let reply = h.send(bearer(&app_token)).await;
    assert_eq!(reply.body["data"]["me"]["id"], account);

    // A site token isn't a Bearer token, and an app token isn't a cookie.
    let reply = h.send(bearer(&site)).await;
    assert_eq!(gql_code(&reply.body), "signed_out");
    assert_eq!(gql_code(&h.me(&app_token).await), "signed_out");
    h.db.close().await;
}

#[tokio::test]
async fn unlinking_keeps_the_last_identity() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9001", None, false).await;
    let s = h.sign_in(Platform::Kick, "9002", Some(&s), true).await;

    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: KICK) { identities { platform } } }",
            Some(&s),
        )
        .await;
    assert_eq!(
        reply["data"]["unlinkIdentity"]["identities"],
        json!([{ "platform": "TWITCH" }])
    );
    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: KICK) { id } }",
            Some(&s),
        )
        .await;
    assert_eq!(gql_code(&reply), "not_found");
    // The Kick channel went with the Kick identity.
    let channels = h.gql("{ myChannels { platform } }", Some(&s)).await;
    assert_eq!(
        channels["data"]["myChannels"],
        json!([{ "platform": "TWITCH" }])
    );
    let reply = h
        .gql(
            "mutation { unlinkIdentity(platform: TWITCH) { id } }",
            Some(&s),
        )
        .await;
    assert_eq!(gql_code(&reply), "last_identity");

    // The unlinked Kick user can sign in again, as a new account.
    let kick = h.sign_in(Platform::Kick, "9002", None, false).await;
    assert_ne!(
        h.me(&kick).await["data"]["me"]["id"],
        h.me(&s).await["data"]["me"]["id"]
    );
    h.db.close().await;
}

#[tokio::test]
async fn restricted_accounts_cant_unlink() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9201", None, false).await;
    let s = h.sign_in(Platform::Kick, "9202", Some(&s), true).await;
    for column in ["restricted_at", "blocked_at"] {
        h.sql(&format!("UPDATE accounts SET {column} = now()"))
            .await;
        let reply = h
            .gql(
                "mutation { unlinkIdentity(platform: KICK) { id } }",
                Some(&s),
            )
            .await;
        if column == "blocked_at" {
            // A block ends the session too; either way nothing is unlinked.
            assert!(
                matches!(gql_code(&reply), "restricted" | "signed_out"),
                "{reply}"
            );
        } else {
            assert_eq!(gql_code(&reply), "restricted", "{reply}");
            assert_eq!(
                reply["errors"][0]["message"],
                "A restricted account can't unlink a platform. Write to us if you need it changed."
            );
        }
        h.sql(&format!("UPDATE accounts SET {column} = NULL")).await;
    }
    let mut conn = h.db.conn().await;
    let kick: i64 = sqlx::query_scalar("SELECT count(*) FROM identities WHERE platform = 'kick'")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(kick, 1);
    h.db.close().await;
}

#[tokio::test]
async fn a_dropped_identity_brings_its_restriction_to_a_new_account() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9301", None, false).await;
    let _ = h.sign_in(Platform::Kick, "9302", Some(&s), true).await;
    // The identity leaves the restricted account by any path (here straight in SQL): a hold is
    // kept.
    h.sql("UPDATE accounts SET restricted_at = now()").await;
    h.sql("DELETE FROM identities WHERE platform = 'kick'")
        .await;
    let mut conn = h.db.conn().await;
    let holds: i64 = sqlx::query_scalar("SELECT count(*) FROM identity_holds")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(holds, 1);
    drop(conn);

    // Signing in with it makes a new account that is restricted too.
    let fresh = h.sign_in(Platform::Kick, "9302", None, false).await;
    let fresh_id = h.me(&fresh).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut conn = h.db.conn().await;
    let restricted: bool = sqlx::query_scalar(
        "SELECT a.restricted_at IS NOT NULL FROM accounts a
           JOIN identities i ON i.account_id = a.id
          WHERE i.platform = 'kick' AND i.platform_user_id = '9302'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(restricted, "{fresh_id}");
    let holds: i64 = sqlx::query_scalar("SELECT count(*) FROM identity_holds")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(holds, 0, "the hold is used up");
    drop(conn);

    // A blocked account's identity: the next sign-in with it is refused.
    let b = h.sign_in(Platform::Twitch, "9401", None, false).await;
    let _ = h.sign_in(Platform::Kick, "9402", Some(&b), true).await;
    h.sql(
        "UPDATE accounts SET blocked_at = now() WHERE id = (SELECT account_id FROM identities
          WHERE platform = 'twitch' AND platform_user_id = '9401')",
    )
    .await;
    h.sql("DELETE FROM identities WHERE platform = 'kick' AND platform_user_id = '9402'")
        .await;
    let reply = h.sign_in_reply(Platform::Kick, "9402", None, false).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_blocked");

    // Linking a held identity onto a clean account copies the restriction there.
    let c = h.sign_in(Platform::Twitch, "9501", None, false).await;
    h.sql(
        "INSERT INTO identity_holds (platform, platform_user_id, account_id, restricted_at)
         VALUES ('kick', '9502', gen_random_uuid(), now())",
    )
    .await;
    let c = h.sign_in(Platform::Kick, "9502", Some(&c), true).await;
    let id = h.me(&c).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut conn = h.db.conn().await;
    let restricted: bool = sqlx::query_scalar(
        "SELECT restricted_at IS NOT NULL FROM accounts a
           JOIN identities i ON i.account_id = a.id
          WHERE i.platform = 'twitch' AND i.platform_user_id = '9501'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(restricted, "{id}");
    drop(conn);
    h.db.close().await;
}

#[tokio::test]
async fn deleted_accounts_cant_sign_in() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9101", None, false).await;
    let mut conn = h.db.conn().await;
    sqlx::query("UPDATE accounts SET deleted_at = now()")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(gql_code(&h.me(&s).await), "signed_out");
    let reply = h.sign_in_reply(Platform::Twitch, "9101", None, false).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_deleted");
    h.db.close().await;
}

#[tokio::test]
async fn permissions_come_from_roles() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9201", None, false).await;
    let id = h.me(&s).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Without a role, a moderation field is forbidden rather than signed out.
    let reply = h.gql("{ reviewQueue { total } }", Some(&s)).await;
    assert_eq!(gql_code(&reply), "forbidden");

    let mut conn = h.db.conn().await;
    let role = cyex_tv_db::roles::create(
        &mut conn,
        &cyex_tv_db::roles::NewRole {
            name: "reviewers",
            description: None,
            position: 10,
            permissions: &["emotes.review"],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::assign(&mut conn, h.db.row(&id).await, role.id, None)
        .await
        .unwrap();
    drop(conn);

    assert_eq!(
        h.me(&s).await["data"]["me"]["permissions"],
        json!([
            "apps.register",
            "emotes.review",
            "emotes.upload",
            "reports.file"
        ])
    );
    // The permission passes, and the (empty) queue comes back.
    let reply = h.gql("{ reviewQueue { total } }", Some(&s)).await;
    assert_eq!(reply["data"]["reviewQueue"]["total"], 0, "{reply}");
    h.db.close().await;
}

// The 30-day undo window (ADR 0019)

const DELETE_ME: &str = r#"mutation { deleteAccount(confirm: "twitch9601") }"#;
const PENDING: &str = "{ pendingDeletion { requestedAt eraseAfter displayName } }";

#[tokio::test]
async fn a_deleted_account_can_be_restored_within_30_days() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9601", None, false).await;
    let id = h.me(&s).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // A normal session has nothing pending.
    assert!(h.gql(PENDING, Some(&s)).await["data"]["pendingDeletion"].is_null());
    let r = h.gql(DELETE_ME, Some(&s)).await;
    assert_eq!(r["data"]["deleteAccount"], true, "{r}");
    // Signed out at once, and hidden.
    assert_eq!(gql_code(&h.me(&s).await), "signed_out");
    assert!(h.gql(PENDING, Some(&s)).await["data"]["pendingDeletion"].is_null());
    let r = h
        .gql(
            &format!(r#"{{ accountProfile(accountId: "{id}") {{ account {{ id }} }} }}"#),
            None,
        )
        .await;
    assert!(r["data"]["accountProfile"].is_null(), "{r}");

    // Signing in again lands on the restore page, with a session that can only restore.
    let reply = h.sign_in_reply(Platform::Twitch, "9601", None, false).await;
    assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
    assert_eq!(reply.location().path(), "/restore");
    let r_cookie = reply.cookie("cyex_tv_session").expect("session cookie");
    assert_eq!(gql_code(&h.me(&r_cookie).await), "signed_out");
    let r = h.gql("mutation { exportMyData }", Some(&r_cookie)).await;
    assert_eq!(gql_code(&r), "signed_out", "{r}");
    let r = h.gql(DELETE_ME, Some(&r_cookie)).await;
    assert_eq!(gql_code(&r), "signed_out", "{r}");
    let r = h.gql(PENDING, Some(&r_cookie)).await;
    let pending = &r["data"]["pendingDeletion"];
    assert_eq!(pending["displayName"], "Twitch9601", "{r}");
    assert!(pending["eraseAfter"].as_str().unwrap() > pending["requestedAt"].as_str().unwrap());
    // Without that cookie nothing restores.
    let r = h.gql("mutation { restoreAccount }", None).await;
    assert_eq!(gql_code(&r), "signed_out", "{r}");

    let r = h.gql("mutation { restoreAccount }", Some(&r_cookie)).await;
    assert_eq!(r["data"]["restoreAccount"], true, "{r}");
    assert_eq!(h.me(&r_cookie).await["data"]["me"]["id"], id.as_str());
    let r = h
        .gql(
            &format!(r#"{{ accountProfile(accountId: "{id}") {{ account {{ id }} }} }}"#),
            None,
        )
        .await;
    assert_eq!(
        r["data"]["accountProfile"]["account"]["id"],
        id.as_str(),
        "{r}"
    );
    let mut conn = h.db.conn().await;
    let (deleted, erase): (
        Option<chrono::DateTime<chrono::Utc>>,
        Option<chrono::DateTime<chrono::Utc>>,
    ) = sqlx::query_as("SELECT deleted_at, erase_after FROM accounts")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert!(deleted.is_none() && erase.is_none());
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_log ORDER BY created_at, id")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert!(
        actions.contains(&"account.deletion_scheduled".to_owned()),
        "{actions:?}"
    );
    assert!(
        actions.contains(&"account.restored".to_owned()),
        "{actions:?}"
    );
    drop(conn);
    // Restoring twice: the session is a normal one now, with nothing to restore.
    let r = h.gql("mutation { restoreAccount }", Some(&r_cookie)).await;
    assert_eq!(gql_code(&r), "signed_out", "{r}");
    h.db.close().await;
}

#[tokio::test]
async fn past_the_window_or_blocked_there_is_nothing_to_restore() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9601", None, false).await;
    let r = h.gql(DELETE_ME, Some(&s)).await;
    assert_eq!(r["data"]["deleteAccount"], true, "{r}");

    // Blocked while pending: signing in is refused, as for any blocked account.
    h.sql("UPDATE accounts SET blocked_at = now()").await;
    let reply = h.sign_in_reply(Platform::Twitch, "9601", None, false).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_blocked");
    h.sql("UPDATE accounts SET blocked_at = NULL").await;

    // A session made inside the window stops restoring once it has passed.
    let r_cookie = h.sign_in(Platform::Twitch, "9601", None, false).await;
    h.sql("UPDATE accounts SET erase_after = now() - interval '1 minute'")
        .await;
    assert!(h.gql(PENDING, Some(&r_cookie)).await["data"]["pendingDeletion"].is_null());
    let r = h.gql("mutation { restoreAccount }", Some(&r_cookie)).await;
    assert_eq!(gql_code(&r), "signed_out", "{r}");
    // And signing in again is refused like a deleted account.
    let reply = h.sign_in_reply(Platform::Twitch, "9601", None, false).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_deleted");
    h.db.close().await;
}

#[tokio::test]
async fn a_blocked_person_in_a_browser_reads_until_when() {
    let Some(h) = Harness::new().await else {
        return;
    };
    h.sign_in(Platform::Twitch, "9651", None, false).await;
    for (sql, until) in [
        (
            "UPDATE accounts SET blocked_at = now(), blocked_until = '2099-05-06T07:08:09Z'",
            "2099-05-06T07:08:09Z",
        ),
        ("UPDATE accounts SET blocked_until = NULL", "indefinite"),
    ] {
        h.sql(sql).await;
        let (authorize, state_cookie) = h.start(Platform::Twitch, "", None).await;
        let state = query_param(&authorize, "state").unwrap();
        let request = Request::get(format!("/v1/auth/twitch/callback?code=9651&state={state}"))
            .header("accept", "text/html,application/xhtml+xml")
            .header("cookie", cookie_header(Some(&state_cookie), None).unwrap())
            .body(Body::empty())
            .unwrap();
        let reply = h.send(request).await;
        assert_eq!(reply.status, StatusCode::FOUND, "{:?}", reply.body);
        assert_eq!(
            reply.location().as_str(),
            format!("https://cyex.tv/signin?restricted={until}")
        );
        // Nobody is signed in by it.
        assert!(reply.cookie("cyex_tv_session").is_none());
        // Anything else gets the plain error, as before.
        let reply = h.sign_in_reply(Platform::Twitch, "9651", None, false).await;
        assert_eq!(reply.code(), "account_blocked");
    }
    h.db.close().await;
}

#[tokio::test]
async fn a_restriction_survives_the_window_and_the_erase() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9601", None, false).await;
    let r = h.gql(DELETE_ME, Some(&s)).await;
    assert_eq!(r["data"]["deleteAccount"], true, "{r}");
    // Staff restrict it while it is pending: restoring keeps the restriction.
    h.sql("UPDATE accounts SET restricted_at = now()").await;
    let r_cookie = h.sign_in(Platform::Twitch, "9601", None, false).await;
    let r = h.gql("mutation { restoreAccount }", Some(&r_cookie)).await;
    assert_eq!(r["data"]["restoreAccount"], true, "{r}");
    let mut conn = h.db.conn().await;
    let restricted: bool = sqlx::query_scalar("SELECT restricted_at IS NOT NULL FROM accounts")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert!(restricted);
    drop(conn);
    // A restricted account can't delete itself.
    let r = h.gql(DELETE_ME, Some(&r_cookie)).await;
    assert_eq!(gql_code(&r), "restricted", "{r}");

    // Restricted after the deletion and then erased: the identity keeps a hold, and the next
    // account made with it is restricted too.
    h.sql("UPDATE accounts SET restricted_at = NULL").await;
    let r = h.gql(DELETE_ME, Some(&r_cookie)).await;
    assert_eq!(r["data"]["deleteAccount"], true, "{r}");
    h.sql("UPDATE accounts SET restricted_at = now()").await;
    let mut conn = h.db.conn().await;
    let old: uuid::Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, old)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    drop(conn);
    let fresh = h.sign_in(Platform::Twitch, "9601", None, false).await;
    let fresh_id = h.me(&fresh).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(fresh_id, cyex_tv_db::ids::to_text(old));
    let mut conn = h.db.conn().await;
    let restricted: bool = sqlx::query_scalar(
        "SELECT a.restricted_at IS NOT NULL FROM accounts a
           JOIN identities i ON i.account_id = a.id
          WHERE i.platform = 'twitch' AND i.platform_user_id = '9601'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(restricted, "the hold applied");
    drop(conn);
    h.db.close().await;
}

/// Restrictions on an IP address at sign-in, and where an account is seen (ADR 0097).
#[tokio::test]
async fn sign_in_notes_the_browser_and_respects_address_restrictions() {
    const HOME: &str = "203.0.113.7";
    let Some(h) = Harness::new().await else {
        return;
    };
    let app = {
        let mut cfg = AuthConfig::from_source(|_| None).unwrap();
        cfg.owners = cyex_tv_auth::rbac::Owners::parse("twitch:9000").unwrap();
        cfg.twitch = h.twitch.clone();
        let limits = cyex_tv_api::limits::Limits::new(cyex_tv_api::limits::Rates::default(), true);
        cyex_tv_api::app(
            AppState::new(h.db.pool.clone(), Arc::new(Auth::new(cfg).unwrap())).with_limits(limits),
        )
    };
    let h = Harness { app, ..h };
    let sign_in = async |id: &str, browser: Option<&str>| {
        let (authorize, cookie) = h.start(Platform::Twitch, "", None).await;
        let state = query_param(&authorize, "state").unwrap();
        let mut cookies = cookie_header(Some(&cookie), None).unwrap();
        if let Some(browser) = browser {
            cookies += &format!("; cyex_tv_browser={browser}");
        }
        let request = Request::get(format!("/v1/auth/twitch/callback?code={id}&state={state}"))
            .header("cf-connecting-ip", HOME)
            .header("cookie", cookies)
            .body(Body::empty())
            .unwrap();
        h.send(request).await
    };
    let mut conn = h.db.conn().await;

    // The first sign-in marks the browser; the next one from it keeps the mark.
    let first = sign_in("501", None).await;
    assert_eq!(first.status, StatusCode::FOUND, "{:?}", first.body);
    let browser = first.cookie("cyex_tv_browser").expect("a browser cookie");
    let line = first
        .set_cookies()
        .into_iter()
        .find(|c| c.starts_with("cyex_tv_browser="))
        .unwrap();
    for part in ["Path=/v1/auth", "Secure", "HttpOnly", "SameSite=Lax"] {
        assert!(line.contains(part), "{line} lacks {part}");
    }
    assert!(!line.contains("Domain="), "{line}");
    let second = sign_in("502", Some(&browser)).await;
    assert_eq!(second.cookie("cyex_tv_browser"), Some(browser.clone()));
    // A made-up value isn't taken over.
    let third = sign_in("503", Some("short")).await;
    assert_ne!(third.cookie("cyex_tv_browser").as_deref(), Some("short"));
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT kind, count(*) FROM account_seen GROUP BY kind, value ORDER BY 1, 2 DESC",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    let want = [("browser", 2), ("browser", 1), ("ip", 3)];
    assert_eq!(rows, want.map(|(k, n)| (k.to_owned(), n)));
    let raw: i64 = sqlx::query_scalar("SELECT count(*) FROM account_seen WHERE value = $1")
        .bind(&browser)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(raw, 0, "only the cookie's hash is stored");

    let restrict = async |conn: &mut sqlx::PgConnection, kind: &str| {
        sqlx::query("DELETE FROM ip_restrictions")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO ip_restrictions (id, network, kind, reason) VALUES (gen_random_uuid(), $1, $2, 'x')",
        )
        .bind(HOME)
        .bind(kind)
        .execute(conn)
        .await
        .unwrap();
    };
    // No new accounts: a login with an account still signs in, a new one doesn't make one.
    restrict(&mut conn, "new_accounts").await;
    assert_eq!(sign_in("501", None).await.status, StatusCode::FOUND);
    let refused = sign_in("504", None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(refused.code(), "ip_restricted");
    assert_eq!(refused.cookie("cyex_tv_session"), None);
    // No sign-in: nobody, except an owner with an account.
    restrict(&mut conn, "uploads").await;
    assert_eq!(sign_in("9000", None).await.status, StatusCode::FOUND);
    restrict(&mut conn, "sign_in").await;
    assert_eq!(sign_in("501", None).await.code(), "ip_restricted");
    assert_eq!(sign_in("505", None).await.code(), "ip_restricted");
    assert_eq!(sign_in("9000", None).await.status, StatusCode::FOUND);
    let made: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM identities WHERE platform_user_id IN ('504', '505')",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(made, 0);
}

/// Logins change hands. One we stored a while ago is given nothing before the platform says who has
/// it now, asked by the account's ID.
#[tokio::test]
async fn an_editor_is_added_by_who_has_the_login_now() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let owner = h.sign_in(Platform::Twitch, "9811", None, false).await;
    let _ = h.sign_in(Platform::Twitch, "9812", None, false).await;
    let add = async |login: &str| {
        let query = format!(
            "mutation {{ addAccountEditor(input: {{ platform: TWITCH, login: \"{login}\", permissions: [EMOTES] }}) {{ account {{ displayName }} }} }}"
        );
        h.gql(&query, Some(&owner)).await
    };
    let a_while_ago = "UPDATE identities SET refreshed_at = now() - interval '2 days'";
    let asked = || {
        let recorded = h.recorded.lock().unwrap();
        recorded
            .token_forms
            .iter()
            .filter(|(_, form)| form["grant_type"] == "client_credentials")
            .count()
    };

    // The platform can't be asked: nobody is added on a guess.
    h.sql(a_while_ago).await;
    h.recorded.lock().unwrap().twitch_down = true;
    assert_eq!(gql_code(&add("twitch9812").await), "unavailable");
    h.recorded.lock().unwrap().twitch_down = false;

    // They go by another name now, and whoever has the old one never signed in here.
    let renamed = Some("newname9812".to_owned());
    h.recorded
        .lock()
        .unwrap()
        .renamed
        .insert("9812".to_owned(), renamed);
    assert_eq!(gql_code(&add("twitch9812").await), "not_found");
    let r = add("NewName9812").await;
    assert_eq!(
        r["data"]["addAccountEditor"]["account"]["displayName"], "Twitch9812",
        "{r}"
    );
    // The app's token is kept, not asked for each time.
    assert_eq!(asked(), 1);

    // Gone from the platform.
    h.sql("DELETE FROM account_editors").await;
    h.sql(a_while_ago).await;
    h.recorded
        .lock()
        .unwrap()
        .renamed
        .insert("9812".to_owned(), None);
    assert_eq!(gql_code(&add("newname9812").await), "not_found");
    h.db.close().await;
}

/// A page sends the account it showed and the login it showed it under. The place is given only while
/// that login is still that account's, by the same rule as a typed one. An ID alone works as before.
#[tokio::test]
async fn an_editor_picked_by_id_still_has_the_login_that_was_shown() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let owner = h.sign_in(Platform::Twitch, "9815", None, false).await;
    let picked = h.sign_in(Platform::Twitch, "9816", None, false).await;
    let picked = h.sign_in(Platform::Kick, "9817", Some(&picked), true).await;
    let _ = h.sign_in(Platform::Twitch, "9818", None, false).await;
    let id = h.me(&picked).await["data"]["me"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Adds them, and takes them off again when that worked.
    let add = async |shown: &str| {
        let query = format!(
            "mutation {{ addAccountEditor(input: {{ accountId: \"{id}\" {shown} permissions: [EMOTES] }}) {{ account {{ id }} }} }}"
        );
        let r = h.gql(&query, Some(&owner)).await;
        h.sql("DELETE FROM account_editors").await;
        match &r["data"]["addAccountEditor"]["account"]["id"] {
            Value::String(added) => {
                assert_eq!(*added, id, "{r}");
                "added".to_owned()
            }
            _ => gql_code(&r).to_owned(),
        }
    };
    let twitch = "platform: TWITCH, login: \"Twitch9816\",";
    let kick = "platform: KICK, login: \"kick9817\",";

    // Any login of theirs will do; somebody else's, or nobody's, won't.
    assert_eq!(add(twitch).await, "added");
    assert_eq!(add(kick).await, "added");
    let theirs = "platform: TWITCH, login: \"twitch9818\",";
    assert_eq!(add(theirs).await, "not_found");
    let nobodys = "platform: KICK, login: \"twitch9816\",";
    assert_eq!(add(nobodys).await, "not_found");
    assert_eq!(add("").await, "added");

    // We learned the login a while ago and the platform can't be asked. The other one is fresh.
    h.sql(
        "UPDATE identities SET refreshed_at = now() - interval '2 days' WHERE platform = 'twitch'",
    )
    .await;
    h.recorded.lock().unwrap().twitch_down = true;
    assert_eq!(add(twitch).await, "unavailable");
    assert_eq!(add(kick).await, "added");
    assert_eq!(add("").await, "added");
    h.recorded.lock().unwrap().twitch_down = false;

    // They go by another name now.
    h.recorded
        .lock()
        .unwrap()
        .renamed
        .insert("9816".to_owned(), Some("newname9816".to_owned()));
    assert_eq!(add(twitch).await, "not_found");
    assert_eq!(
        add("platform: TWITCH, login: \"newname9816\",").await,
        "added"
    );
    h.db.close().await;
}

/// A block that a linked login brings along is a block like any other: it ends every way in, and
/// staff can see where it came from.
#[tokio::test]
async fn a_block_that_comes_with_a_linked_login_ends_every_access() {
    use cyex_tv_db::{accounts, api_keys, app_auth, channels, developer_apps, issued_tokens};

    let Some(h) = Harness::new().await else {
        return;
    };
    // A login left a blocked account.
    let gone = h.sign_in(Platform::Twitch, "9821", None, false).await;
    let _ = h.sign_in(Platform::Kick, "9822", Some(&gone), true).await;
    h.sql("UPDATE accounts SET blocked_at = now()").await;
    h.sql("DELETE FROM identities WHERE platform = 'kick'")
        .await;

    // This account has everything an account can have: a key, a token, a webhook, and an app
    // someone else is signed in with.
    let session = h.sign_in(Platform::Twitch, "9831", None, false).await;
    let user = h.sign_in(Platform::Twitch, "9832", None, false).await;
    let mut conn = h.db.conn().await;
    let mut ids = Vec::new();
    for twitch in ["9831", "9832"] {
        let found = accounts::find_identity(&mut conn, Platform::Twitch, twitch)
            .await
            .unwrap()
            .unwrap();
        ids.push(found.account_id);
    }
    let (account, someone) = (ids[0], ids[1]);
    api_keys::create(&mut conn, account, "bot", "cyex_abcd", &[1; 32], 10)
        .await
        .unwrap()
        .unwrap();
    issued_tokens::create(&mut conn, account, "bot", None, someone, 20)
        .await
        .unwrap()
        .unwrap();
    let ch = channels::find(&mut conn, Platform::Twitch, "9831")
        .await
        .unwrap()
        .unwrap();
    cyex_tv_db::webhooks::create(
        &mut conn,
        ch.id,
        "channel:twitch:9831",
        "https://hooks.example.com/a",
        &["set.emote_added".to_owned()],
        "cyexhook_test_not_a_real_secret_0001",
        account,
        5,
    )
    .await
    .unwrap()
    .unwrap();
    let app = developer_apps::create(
        &mut conn,
        account,
        "cyex_app_aaaaaaaaaaaaaaaaaaaa",
        &developer_apps::AppFields {
            name: "Tool",
            description: None,
            homepage: None,
            scopes: &["sets.emotes".to_owned()],
            device_sign_in: true,
            redirect_path: None,
            redirect_uris: &[],
        },
        5,
    )
    .await
    .unwrap()
    .unwrap();
    app_auth::create_session(
        &mut conn,
        &[2; 32],
        someone,
        &app.client_id,
        chrono::Duration::hours(1),
        chrono::Duration::days(60),
        None,
    )
    .await
    .unwrap();
    drop(conn);

    let reply = h
        .sign_in_reply(Platform::Kick, "9822", Some(&session), true)
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "account_blocked");

    let mut conn = h.db.conn().await;
    let left: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM sessions WHERE account_id = $1 AND expires_at > now()),
                (SELECT count(*) FROM api_keys WHERE account_id = $1),
                (SELECT count(*) FROM issued_tokens WHERE account_id = $1),
                (SELECT count(*) FROM sessions WHERE app_client_id = $2 AND expires_at > now())",
    )
    .bind(account)
    .bind(&app.client_id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(left, (0, 0, 0, 0));
    let hook: (bool, Option<String>) =
        sqlx::query_as("SELECT enabled, disabled_reason FROM webhooks")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(hook, (false, Some("blocked".to_owned())));
    // Someone else's own session is untouched.
    assert!(h.me(&user).await["data"]["me"]["id"].is_string());
    // On record as a restriction nobody on staff placed.
    let kept = accounts::restrictions(&mut conn, account, 10)
        .await
        .unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].kind, "account");
    let (actor, after): (Option<uuid::Uuid>, Value) = sqlx::query_as(
        "SELECT actor_account_id, after_json FROM audit_log
          WHERE action = 'account.restriction_placed'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(actor, None);
    assert_eq!(after["via"], "identity", "{after}");
    assert_eq!(after["platform"], "kick", "{after}");
    drop(conn);
    h.db.close().await;
}

/// A role that denies something, or an app staff revoked, stays with the person: they can't leave
/// it behind by unlinking a login and starting a fresh account with it.
#[tokio::test]
async fn a_login_stays_while_a_limit_is_on_the_account() {
    let Some(h) = Harness::new().await else {
        return;
    };
    let s = h.sign_in(Platform::Twitch, "9841", None, false).await;
    let s = h.sign_in(Platform::Kick, "9842", Some(&s), true).await;
    let mut conn = h.db.conn().await;
    let account: uuid::Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    let role = cyex_tv_db::roles::create(
        &mut conn,
        &cyex_tv_db::roles::NewRole {
            name: "Muted",
            description: None,
            position: 5,
            permissions: &[],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::set_effects(&mut conn, role.id, &[], &["emotes.upload"])
        .await
        .unwrap();
    cyex_tv_db::roles::assign(&mut conn, account, role.id, None)
        .await
        .unwrap();
    drop(conn);
    let unlink = "mutation { unlinkIdentity(platform: KICK) { id } }";
    assert_eq!(gql_code(&h.gql(unlink, Some(&s)).await), "restricted");

    h.sql("DELETE FROM account_roles").await;
    h.sql(
        "INSERT INTO developer_apps (id, client_id, owner_id, name, scopes, device_sign_in, revoked_at)
         SELECT gen_random_uuid(), 'cyex_app_aaaaaaaaaaaaaaaaaaaa', id, 'Tool',
                ARRAY['sets.emotes'], true, now() FROM accounts",
    )
    .await;
    assert_eq!(gql_code(&h.gql(unlink, Some(&s)).await), "restricted");

    h.sql("UPDATE developer_apps SET revoked_at = NULL").await;
    let r = h.gql(unlink, Some(&s)).await;
    assert!(r["data"]["unlinkIdentity"]["id"].is_string(), "{r}");
    h.db.close().await;
}

/// A pasted list of logins follows the same rule as one login: old ones are checked with the
/// platform, and a row that can't be checked says so without failing the others.
#[tokio::test]
async fn a_list_of_logins_finds_who_has_them_now() {
    use cyex_tv_db::roles;

    let Some(h) = Harness::new().await else {
        return;
    };
    let staff = h.sign_in(Platform::Twitch, "9870", None, false).await;
    let mut conn = h.db.conn().await;
    let role = roles::create(
        &mut conn,
        &roles::NewRole {
            name: "Granters",
            description: None,
            position: 10,
            permissions: &["cosmetics.grant"],
            created_by: None,
        },
    )
    .await
    .unwrap();
    let account: uuid::Uuid = sqlx::query_scalar("SELECT id FROM accounts")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    roles::assign(&mut conn, account, role.id, None)
        .await
        .unwrap();
    drop(conn);
    let _ = h.sign_in(Platform::Twitch, "9871", None, false).await;
    let _ = h.sign_in(Platform::Twitch, "9872", None, false).await;
    let _ = h.sign_in(Platform::Twitch, "9873", None, false).await;
    // Each row's account by name, or its problem.
    let look = async |logins: &[&str]| {
        let query = format!(
            "{{ accountsByLogin(logins: {}) {{ account {{ displayName }} problem }} }}",
            json!(logins)
        );
        let r = h.gql(&query, Some(&staff)).await;
        r["data"]["accountsByLogin"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|row| {
                row["account"]["displayName"]
                    .as_str()
                    .or(row["problem"].as_str())
                    .unwrap()
                    .to_owned()
            })
            .collect::<Vec<_>>()
    };
    let list = ["Twitch9871", "twitch:twitch9872", "twitch9873"];

    h.sql(
        "UPDATE identities SET refreshed_at = now() - interval '2 days'
          WHERE platform_user_id IN ('9871', '9872')",
    )
    .await;
    h.recorded.lock().unwrap().twitch_down = true;
    assert_eq!(
        look(&list).await,
        ["unavailable", "unavailable", "Twitch9873"]
    );
    h.recorded.lock().unwrap().twitch_down = false;

    // One of them goes by another name now.
    h.recorded
        .lock()
        .unwrap()
        .renamed
        .insert("9871".to_owned(), Some("newname9871".to_owned()));
    assert_eq!(look(&list).await, ["not_found", "Twitch9872", "Twitch9873"]);
    assert_eq!(look(&["newname9871"]).await, ["Twitch9871"]);
    h.db.close().await;
}
