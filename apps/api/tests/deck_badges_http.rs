//! cyex deck badges (ADR 0101) through the real router, with a stand-in for cyex-api's public badge
//! API. No database: REST and GraphQL answer the same from the copy, `503` before the first
//! reading, `304` on both sides, and the last copy while the stand-in is down.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use cyex_tv_api::deck_badges::Reader;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig};
use cyex_tv_shared::config::Config;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const TAG: &str = "\"one\"";

/// The stand-in: its own address, whether it is down, and how often `/users` said "unchanged".
#[derive(Clone, Default)]
struct Deck {
    base: Arc<OnceLock<String>>,
    down: Arc<AtomicBool>,
    unchanged: Arc<AtomicUsize>,
}

impl Deck {
    fn picture(&self, path: &str) -> String {
        format!("{}/img/{path}", self.base.get().unwrap())
    }
}

async fn catalog(State(deck): State<Deck>) -> Response {
    if deck.down.load(Ordering::Relaxed) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    axum::Json(json!({ "badges": [
        { "id": "founder", "title": "cyex founder", "animated": true,
          "sizes": { "18": deck.picture("founder/1x.png?v=1a") },
          "animatedSizes": { "18": deck.picture("founder/1x.webp?v=1a") } },
        { "id": "custom", "title": "cyex Plus", "animated": false, "sizes": null },
    ] }))
    .into_response()
}

async fn users(State(deck): State<Deck>, headers: HeaderMap) -> Response {
    if deck.down.load(Ordering::Relaxed) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    if headers.get("if-none-match").is_some_and(|v| v == TAG) {
        deck.unchanged.fetch_add(1, Ordering::Relaxed);
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let body = json!({ "users": {
        "71": [
            { "id": "founder", "number": 37 },
            { "id": "custom", "sizes": { "18": deck.picture("u/71/9f/1x.png") } },
        ],
        "72": [ { "id": "founder" } ],
    } });
    ([("etag", TAG)], axum::Json(body)).into_response()
}

async fn stand_in() -> (Deck, Reader) {
    let deck = Deck::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let base = format!("http://{addr}/badges/v1");
    deck.base.set(base.clone()).unwrap();
    let app = Router::new()
        .route("/badges/v1/badges", get(catalog))
        .route("/badges/v1/users", get(users))
        .with_state(deck.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (deck, Reader::new(&base).unwrap())
}

/// The API with a database nothing listens on: these reads never touch it.
fn state() -> AppState {
    let cfg = Config::from_source(
        |name| match name {
            "CYEX_TV_DATABASE_URL" => Some("postgres://nobody:nothing@127.0.0.1:1/none".to_owned()),
            "CYEX_TV_DB_ACQUIRE_TIMEOUT_MS" => Some("300".to_owned()),
            _ => None,
        },
        "127.0.0.1:0".parse().unwrap(),
    )
    .unwrap();
    let auth = Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap();
    AppState::new(cyex_tv_db::connect_lazy(&cfg).unwrap(), Arc::new(auth))
}

async fn send(state: &AppState, request: Request<Body>) -> (StatusCode, HeaderMap, Value) {
    let response = cyex_tv_api::app(state.clone())
        .oneshot(request)
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, headers, json)
}

async fn read(state: &AppState, uri: &str) -> (StatusCode, HeaderMap, Value) {
    send(state, Request::get(uri).body(Body::empty()).unwrap()).await
}

async fn gql(state: &AppState, query: &str) -> Value {
    let request = Request::post("/v1/gql")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "query": query }).to_string()))
        .unwrap();
    send(state, request).await.2
}

#[tokio::test]
async fn unavailable_until_read_once() {
    let state = state();
    for uri in [
        "/v1/deck/badges",
        "/v1/deck/badges/users?platform=twitch",
        "/v1/deck/badges/users?platform=twitch&ids=71",
    ] {
        let (status, headers, body) = read(&state, uri).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
        assert_eq!(body["error"], "unavailable", "{uri}");
        assert_eq!(headers["retry-after"], "60", "{uri}");
    }
    let answer = gql(&state, "{ deckBadges { badges { id } } }").await;
    assert_eq!(answer["errors"][0]["extensions"]["code"], "unavailable");
}

#[tokio::test]
async fn the_catalog_and_the_wearers() {
    let state = state();
    let (deck, mut reader) = stand_in().await;
    reader.refresh(&state.deck_badges).await.unwrap();

    let (status, headers, body) = read(&state, "/v1/deck/badges").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["access-control-allow-origin"], "*");
    assert!(
        headers["cache-control"]
            .to_str()
            .unwrap()
            .starts_with("public, max-age=60")
    );
    let file = |name: &str, format: &str, is_static: bool, path: &str| {
        json!({ "name": name, "format": format, "width": 18, "height": 18, "is_static": is_static,
                "url": deck.picture(path), "mime": format!("image/{format}") })
    };
    assert_eq!(
        body,
        json!({ "badges": [
            { "id": "founder", "name": "cyex founder", "tooltip": "cyex founder", "image": {
                "files": [
                    file("1x.webp", "webp", false, "founder/1x.webp?v=1a"),
                    file("1x.png", "png", true, "founder/1x.png?v=1a"),
                ],
                "animated": true, "width": 18, "height": 18 } },
            { "id": "custom", "name": "cyex Plus", "tooltip": "cyex Plus", "image": null },
        ] })
    );
    // The answer's own tag gives a 304.
    let request = Request::get("/v1/deck/badges")
        .header("if-none-match", headers["etag"].clone())
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&state, request).await.0, StatusCode::NOT_MODIFIED);

    let (_, _, all) = read(&state, "/v1/deck/badges/users?platform=twitch").await;
    let fox = json!({ "platform_user_id": "71", "badges": [
        { "badge_id": "founder", "number": 37, "image": null },
        { "badge_id": "custom", "number": null, "image": {
            "files": [file("1x.png", "png", false, "u/71/9f/1x.png")],
            "animated": false, "width": 18, "height": 18 } },
    ] });
    let oak = json!({ "platform_user_id": "72", "badges": [
        { "badge_id": "founder", "number": null, "image": null } ] });
    assert_eq!(all, json!({ "users": [fox, oak] }));

    // Asked for: in that order, each once, nobody without a badge.
    let uri = "/v1/deck/badges/users?platform=twitch&ids=72,9,71,72";
    let (_, _, some) = read(&state, uri).await;
    assert_eq!(some, json!({ "users": [oak, fox] }));
    for uri in [
        "/v1/deck/badges/users?platform=twitch&ids=",
        "/v1/deck/badges/users?platform=kick",
        "/v1/deck/badges/users?platform=kick&ids=71",
    ] {
        assert_eq!(read(&state, uri).await.2, json!({ "users": [] }), "{uri}");
    }
    let many = vec!["1"; 101].join(",");
    let uri = format!("/v1/deck/badges/users?platform=twitch&ids={many}");
    let (status, _, body) = read(&state, &uri).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "too_many");

    // GraphQL answers the same.
    let picture =
        "image { animated width height files { name format width height isStatic url mime } }";
    let answer = gql(
        &state,
        &format!(
            "{{ deckBadges {{ badges {{ id name tooltip {picture} }} }}
                userDeckBadges(platform: TWITCH, userIds: [\"72\", \"71\"]) {{
                    platformUserId badges {{ badgeId number {picture} }} }} }}"
        ),
    )
    .await;
    assert!(answer["errors"].is_null(), "{answer}");
    let data = &answer["data"];
    assert_eq!(
        data["deckBadges"]["badges"][0]["image"]["files"][1]["isStatic"],
        true
    );
    assert_eq!(
        data["deckBadges"]["badges"][0]["image"]["files"][1]["format"],
        "PNG"
    );
    assert_eq!(data["userDeckBadges"][0]["platformUserId"], "72");
    assert_eq!(data["userDeckBadges"][1]["badges"][0]["number"], 37);
}

#[tokio::test]
async fn an_outage_keeps_the_last_copy() {
    let state = state();
    let (deck, mut reader) = stand_in().await;
    reader.refresh(&state.deck_badges).await.unwrap();
    let uri = "/v1/deck/badges/users?platform=twitch";
    let before = read(&state, uri).await.2;

    // Unchanged there: not sent again, and nothing changes here.
    reader.refresh(&state.deck_badges).await.unwrap();
    assert_eq!(deck.unchanged.load(Ordering::Relaxed), 1);
    assert_eq!(read(&state, uri).await.2, before);

    deck.down.store(true, Ordering::Relaxed);
    assert!(reader.refresh(&state.deck_badges).await.is_err());
    assert_eq!(read(&state, uri).await.2, before);
}
