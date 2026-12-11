//! cyex deck cosmetics on cyex.tv (ADR 0064) through the real router against a real Postgres, with
//! a stand-in for cyex-api's partner endpoints that checks every request's signature: off without
//! the secret; only Twitch identities linked to the signed-in account (a secondary one included);
//! a refused pick passes cyex-api's message through; cyex-api down is `unavailable`.
//! Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, Method, Request, StatusCode, Uri};
use axum::response::IntoResponse;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::deck::{DeckConfig, DeckPartner, sign};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const PEER: SocketAddr = SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 0, 0, 1)),
    40064,
);
/// A made-up shared value for this test only.
const SECRET: &str = "deck-flow-test-only";

const FIELDS: &str = "available twitchId picked shown badges { id title number images { size url } } plus { active status shown }";

fn read() -> String {
    format!("query($t: String) {{ myDeckCosmetics(twitchId: $t) {{ {FIELDS} }} }}")
}
fn pick() -> String {
    format!(
        "mutation($t: String!, $b: String) {{ pickDeckBadge(twitchId: $t, badge: $b) {{ {FIELDS} }} }}"
    )
}

/// What the stand-in saw: method, path, and whether the signature matched.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<(String, String, bool)>>>);

async fn partner(
    State(seen): State<Seen>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let h = |k: &str| {
        headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned()
    };
    let path = uri
        .path_and_query()
        .map_or(uri.path().to_owned(), |p| p.as_str().to_owned());
    let ok = h("x-cyex-partner") == "cyextv"
        && h("x-cyex-signature")
            == sign(
                SECRET,
                method.as_str(),
                &path,
                &h("x-cyex-timestamp"),
                &h("x-cyex-nonce"),
                &body,
            );
    seen.0
        .lock()
        .unwrap()
        .push((method.to_string(), path.clone(), ok));
    if !ok {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({ "error": "bad_signature", "message": "no" })),
        )
            .into_response();
    }
    let user = json!({
        "badges": [{ "animated": false, "id": "founder", "number": 37, "title": "cyex founder",
                     "sizes": { "18": "https://img.example.test/f/1x.png", "36": "https://img.example.test/f/2x.png" } }],
        "equipped": { "custom": true, "main": "founder", "shown": ["founder"] },
        "plus": { "active": false, "badge": { "status": "none" }, "live": null, "liveSizes": null }
    });
    if method == Method::PUT {
        let asked: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        if asked["badge"] == "spark" {
            return (
                StatusCode::CONFLICT,
                axum::Json(
                    json!({ "error": "not_owned", "message": "You don't have that badge." }),
                ),
            )
                .into_response();
        }
    }
    axum::Json(user).into_response()
}

async fn stand_in() -> (String, Seen) {
    let seen = Seen::default();
    let app = Router::new().fallback(partner).with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/badges/v1"), seen)
}

struct World {
    db: TestDb,
    app: Router,
}

struct User {
    id: Uuid,
    token: String,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

impl World {
    async fn new(deck_url: Option<&str>) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|_| None).unwrap();
        let mut state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        if let Some(url) = deck_url {
            state =
                state.with_deck(DeckPartner::new(DeckConfig::new(url, SECRET).unwrap()).unwrap());
        }
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    async fn user(&self, platform: Platform, id: &str) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("deck{id}");
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform,
                platform_user_id: id,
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

    async fn link_twitch(&self, user: &User, id: &str) {
        let mut conn = self.db.conn().await;
        let login = format!("deck{id}");
        accounts::link(
            &mut conn,
            user.id,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: id,
                login: &login,
                display_name: &login,
                avatar: None,
            },
        )
        .await
        .unwrap();
    }

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(PEER));
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }
}

#[tokio::test]
async fn off_without_the_secret() {
    let Some(w) = World::new(None).await else {
        return;
    };
    let me = w.user(Platform::Twitch, "640001").await;
    let r = w.gql(&me, &read(), json!({ "t": "640001" })).await;
    assert_eq!(r["data"]["myDeckCosmetics"]["available"], false, "{r}");
    let r = w
        .gql(&me, &pick(), json!({ "t": "640001", "b": "founder" }))
        .await;
    assert_eq!(code(&r), "unavailable");
    w.db.close().await;
}

#[tokio::test]
async fn only_linked_twitch_identities_and_signed_calls() {
    let (url, seen) = stand_in().await;
    let Some(w) = World::new(Some(&url)).await else {
        return;
    };
    // Kick first, Twitch linked as a second connection.
    let me = w.user(Platform::Kick, "640101").await;
    w.link_twitch(&me, "640102").await;
    let other = w.user(Platform::Twitch, "640103").await;

    let r = w.gql(&me, &read(), json!({})).await;
    assert_eq!(r["data"]["myDeckCosmetics"]["available"], true, "{r}");
    assert!(
        seen.0.lock().unwrap().is_empty(),
        "no call without a Twitch ID"
    );

    let r = w.gql(&me, &read(), json!({ "t": "640102" })).await;
    let d = &r["data"]["myDeckCosmetics"];
    assert_eq!(d["picked"], "founder", "{r}");
    assert_eq!(d["badges"][0]["number"], 37);
    assert_eq!(d["badges"][0]["images"][0]["size"], 18);

    // Someone else's Twitch ID, the account's own Kick ID, and junk: refused here, never sent.
    let calls = seen.0.lock().unwrap().len();
    for t in ["640103", "640101", "../x"] {
        let r = w.gql(&me, &read(), json!({ "t": t })).await;
        assert!(matches!(code(&r), "forbidden" | "bad_request"), "{t}: {r}");
        let r = w.gql(&me, &pick(), json!({ "t": t, "b": "founder" })).await;
        assert!(matches!(code(&r), "forbidden" | "bad_request"), "{t}: {r}");
    }
    assert_eq!(seen.0.lock().unwrap().len(), calls);
    let r = w.gql(&other, &read(), json!({ "t": "640102" })).await;
    assert_eq!(code(&r), "forbidden");

    let r = w
        .gql(&me, &pick(), json!({ "t": "640102", "b": "founder" }))
        .await;
    assert_eq!(r["data"]["pickDeckBadge"]["picked"], "founder", "{r}");
    let r = w
        .gql(&me, &pick(), json!({ "t": "640102", "b": "spark" }))
        .await;
    assert_eq!(code(&r), "deck_refused");
    assert_eq!(r["errors"][0]["message"], "You don't have that badge.");

    let log = seen.0.lock().unwrap().clone();
    assert!(log.iter().all(|(_, _, ok)| *ok), "{log:?}");
    assert!(
        log.iter()
            .any(|(m, p, _)| m == "PUT" && p == "/badges/v1/partner/users/640102/pick")
    );
    assert!(
        log.iter()
            .any(|(m, p, _)| m == "GET" && p == "/badges/v1/partner/users/640102")
    );
    w.db.close().await;
}

#[tokio::test]
async fn deck_down_is_unavailable() {
    // Nothing listens there.
    let Some(w) = World::new(Some("http://127.0.0.1:9/badges/v1")).await else {
        return;
    };
    let me = w.user(Platform::Twitch, "640201").await;
    let r = w.gql(&me, &read(), json!({ "t": "640201" })).await;
    assert_eq!(code(&r), "unavailable");
    assert_eq!(
        r["errors"][0]["message"],
        "cyex deck can't be reached right now."
    );
    w.db.close().await;
}
