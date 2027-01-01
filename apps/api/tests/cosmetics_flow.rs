//! Chat cosmetics (ADR 0015) end to end through the real router against a real Postgres: staff
//! create, change and delete badges and paints; grants and revokes; a selection only of owned
//! cosmetics, cleared by a revoke or a delete; permissions (non-staff, a manage-only role,
//! account editors with and without `profile`); the batch lookups (GraphQL and REST); the events;
//! validation; the picture upload and its badge rules, and making old badges again. Runs when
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
use cyex_tv_db::{cosmetics, editors, ids, outbox, privacy};
use cyex_tv_hub::Hub;
use cyex_tv_hub::feeder::Feeder;
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

/// The owner's Twitch ID in this test (`CYEX_TV_OWNER_IDS`); a made-up number.
const OWNER: &str = "900";

struct User {
    id: Uuid,
    token: String,
    twitch_id: String,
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

struct Reply {
    status: StatusCode,
    body: Value,
    etag: Option<String>,
    headers: axum::http::HeaderMap,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255])
    })
    .write_to(&mut out, ImageFormat::Png)
    .unwrap();
    out.into_inner()
}

const BOUNDARY: &str = "cyextvcosmeticsboundary42";

fn form(kind: &str, file: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{kind}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"art.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

const CREATE_BADGE: &str = "mutation($n: String!, $t: String!, $i: String!) {
    createBadge(input: { name: $n, tooltip: $t, imageId: $i }) { id name tooltip image { id host ready files { name } } }
}";
const UPDATE_BADGE: &str = "mutation($id: String!, $n: String) {
    updateBadge(id: $id, input: { name: $n }) { id name tooltip }
}";
const DELETE_BADGE: &str = "mutation($id: String!) { deleteBadge(id: $id) }";
const CREATE_PAINT: &str = "mutation($p: PaintInput!) {
    createPaint(input: $p) { id name kind angle repeat shape color stops { at color } shadows { x y radius color } image { id } }
}";
const UPDATE_PAINT: &str = "mutation($id: String!, $p: PaintInput!) {
    updatePaint(id: $id, input: $p) { id name kind angle stops { at color } }
}";
const DELETE_PAINT: &str = "mutation($id: String!) { deletePaint(id: $id) }";
const GRANT: &str = "mutation($a: String!, $k: CosmeticKind!, $c: String!, $r: String!) {
    grantCosmetic(input: { accountId: $a, kind: $k, cosmeticId: $c, reason: $r }) {
        account { id } kind cosmeticId source reason grantedBy { id }
    }
}";
const GRANT_PLAIN: &str = "mutation($a: String!, $k: CosmeticKind!, $c: String!, $r: String) {
    grantCosmetic(input: { accountId: $a, kind: $k, cosmeticId: $c, reason: $r }) {
        account { id } kind cosmeticId source reason
    }
}";
const SET_ALL: &str = "mutation($a: String!, $e: Boolean!) {
    setAllCosmetics(accountId: $a, enabled: $e) { accountId enabled since by }
}";
const GRAPH: &str = "query($a: String!) {
    entitlementGraph(accountId: $a) { kind itemId source active }
}";
const REVOKE: &str = "mutation($a: String!, $k: CosmeticKind!, $c: String!) {
    revokeCosmetic(accountId: $a, kind: $k, cosmeticId: $c, reason: \"test\")
}";
const SELECT_BOTH: &str = "mutation($b: String, $p: String, $o: String) {
    selectCosmetics(badgeId: $b, paintId: $p, ownerId: $o) { account { id } badgeId paintId badges { id } paints { id } }
}";
const SELECT_BADGE: &str = "mutation($b: String, $o: String) {
    selectCosmetics(badgeId: $b, ownerId: $o) { badgeId paintId }
}";
const MINE: &str = "query($a: String) {
    myCosmetics(accountId: $a) { account { id } badgeId paintId badges { id } paints { id } }
}";
const LOOKUP: &str = "query($ids: [String!]!) {
    userCosmetics(platform: TWITCH, userIds: $ids) { platformUserId badgeId paintId }
}";
const CATALOG: &str = "{ cosmetics { badges { id name } paints { id name kind } } }";
const ENTITLEMENTS: &str = "query($k: CosmeticKind!, $c: String) {
    cosmeticEntitlements(kind: $k, cosmeticId: $c) { total items { account { id } cosmeticId reason } }
}";
const IMAGE: &str = "query($id: String!) { cosmeticImage(id: $id) { id ready kind } }";

fn gradient(name: &str) -> Value {
    json!({
        "name": name,
        "kind": "LINEAR_GRADIENT",
        "angle": 45,
        "repeat": false,
        "color": "#ff8800",
        "stops": [{ "at": 0.0, "color": "#ff8800" }, { "at": 1.0, "color": "#8800ffcc" }],
        "shadows": [{ "x": 0.0, "y": 1.0, "radius": 2.0, "color": "#00000080" }]
    })
}

impl World {
    async fn new() -> Option<Self> {
        Self::with_state(|state| state).await
    }

    async fn with_state(change: impl FnOnce(AppState) -> AppState) -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|name| {
            (name == "CYEX_TV_OWNER_IDS").then(|| format!("twitch:{OWNER}"))
        })
        .unwrap();
        let store = Store::memory();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_store(store.clone())
            .with_cdn_url("https://cdn.example.test");
        Some(Self {
            app: cyex_tv_api::app(change(state)),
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
            twitch_id: twitch_id.to_owned(),
        }
    }

    /// A user holding exactly `perms` through a role.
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
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn get(&self, uri: &str, if_none_match: Option<&str>) -> Reply {
        self.get_as(uri, if_none_match, None).await
    }

    async fn get_as(&self, uri: &str, if_none_match: Option<&str>, user: Option<&User>) -> Reply {
        let mut request = Request::get(uri);
        if let Some(tag) = if_none_match {
            request = request.header("if-none-match", tag);
        }
        if let Some(user) = user {
            // A site session (unscoped app tokens are retired, ADR 0021).
            request = request.header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            );
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let etag = response
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            etag,
            headers,
        }
    }

    async fn upload(&self, user: &User, kind: &str, file: &[u8]) -> Reply {
        let request = Request::post("/v1/cosmetics/images")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(form(kind, file)))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            etag: None,
            headers,
        }
    }

    /// What the worker does when it finished a picture: its files are recorded.
    async fn finish(&self, image_id: &str) {
        let mut conn = self.db.conn().await;
        cosmetics::set_image_variants(
            &mut conn,
            ids::from_text(image_id).unwrap(),
            &json!([
                { "name": "1x.webp", "format": "webp", "scale": 1, "width": 18, "height": 18, "size": 100, "is_static": false },
                { "name": "2x.webp", "format": "webp", "scale": 2, "width": 36, "height": 36, "size": 200, "is_static": false },
                { "name": "4x.webp", "format": "webp", "scale": 4, "width": 72, "height": 72, "size": 400, "is_static": false }
            ]),
        )
        .await
        .unwrap();
    }

    /// An uploaded, finished picture.
    async fn picture(&self, by: &User, kind: &str, side: u32) -> String {
        let (w, h) = if kind == "badge" {
            (side, side)
        } else {
            (side * 4, side)
        };
        let r = self.upload(by, kind, &png(w, h)).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
        let id = r.body["id"].as_str().unwrap().to_owned();
        self.finish(&id).await;
        id
    }

    async fn badge(&self, by: &User, name: &str) -> String {
        let image = self.picture(by, "badge", 72 + name.len() as u32).await;
        let r = self
            .gql(
                Some(by),
                CREATE_BADGE,
                json!({ "n": name, "t": format!("{name} badge"), "i": image }),
            )
            .await;
        r["data"]["createBadge"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    async fn paint(&self, by: &User, name: &str) -> String {
        let r = self
            .gql(Some(by), CREATE_PAINT, json!({ "p": gradient(name) }))
            .await;
        r["data"]["createPaint"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    async fn grant(&self, by: &User, to: &User, kind: &str, id: &str) -> Value {
        self.gql(
            Some(by),
            GRANT,
            json!({ "a": to.tid(), "k": kind, "c": id, "r": "for testing" }),
        )
        .await
    }

    async fn events(&self) -> Vec<outbox::Event> {
        let mut conn = self.db.conn().await;
        outbox::after(&mut conn, 0, 1000).await.unwrap()
    }

    async fn audit_actions(&self) -> Vec<String> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT action FROM audit_log ORDER BY id")
            .fetch_all(&mut *conn)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn staff_create_change_and_delete_badges_and_paints() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;

    let badge = w.badge(&owner, "Founder").await;
    let paint = w.paint(&owner, "Sunset").await;

    let catalog = w.gql(Some(&owner), CATALOG, json!({})).await;
    assert_eq!(
        catalog["data"]["cosmetics"]["badges"][0]["id"],
        badge.as_str()
    );
    assert_eq!(
        catalog["data"]["cosmetics"]["paints"][0]["kind"],
        "LINEAR_GRADIENT"
    );

    // The REST catalog, with its ETag.
    let rest = w.get_as("/v1/cosmetics", None, Some(&owner)).await;
    assert_eq!(rest.status, StatusCode::OK);
    assert_eq!(rest.body["badges"][0]["name"], "Founder");
    let host = rest.body["badges"][0]["image"]["host"].as_str().unwrap();
    assert!(
        host.starts_with("https://cdn.example.test/cosmetics/badges/"),
        "{host}"
    );
    assert_eq!(rest.body["paints"][0]["stops"][1]["color"], "#8800FFCC");
    assert_eq!(rest.body["paints"][0]["shadows"][0]["radius"], 2.0);
    let tag = rest.etag.clone().unwrap();
    assert_eq!(
        w.get_as("/v1/cosmetics", Some(&tag), Some(&owner))
            .await
            .status,
        StatusCode::NOT_MODIFIED
    );

    // Names are unique per kind, ignoring case.
    let image = w.picture(&owner, "badge", 80).await;
    let dup = w
        .gql(
            Some(&owner),
            CREATE_BADGE,
            json!({ "n": "founder", "t": "x", "i": image }),
        )
        .await;
    assert_eq!(code(&dup), "name_taken");

    let renamed = w
        .gql(
            Some(&owner),
            UPDATE_BADGE,
            json!({ "id": badge, "n": "Pioneer" }),
        )
        .await;
    assert_eq!(renamed["data"]["updateBadge"]["name"], "Pioneer");
    assert_eq!(renamed["data"]["updateBadge"]["tooltip"], "Founder badge");
    assert_ne!(
        w.get_as("/v1/cosmetics", Some(&tag), Some(&owner))
            .await
            .status,
        StatusCode::NOT_MODIFIED
    );

    let mut changed = gradient("Sunrise");
    changed["kind"] = json!("RADIAL_GRADIENT");
    changed["shape"] = json!("ELLIPSE");
    let updated = w
        .gql(
            Some(&owner),
            UPDATE_PAINT,
            json!({ "id": paint, "p": changed }),
        )
        .await;
    assert_eq!(
        updated["data"]["updatePaint"]["kind"], "RADIAL_GRADIENT",
        "{updated}"
    );

    // An image paint takes a ready paint picture.
    let paint_image = w.picture(&owner, "paint", 64).await;
    let image_paint = w
        .gql(
            Some(&owner),
            CREATE_PAINT,
            json!({ "p": { "name": "Galaxy", "kind": "IMAGE", "imageId": paint_image, "repeat": true } }),
        )
        .await;
    assert_eq!(
        image_paint["data"]["createPaint"]["image"]["id"],
        paint_image.as_str(),
        "{image_paint}"
    );
    // A badge picture isn't a paint picture.
    let wrong = w
        .gql(
            Some(&owner),
            CREATE_PAINT,
            json!({ "p": { "name": "Wrong", "kind": "IMAGE", "imageId": image } }),
        )
        .await;
    assert_eq!(code(&wrong), "bad_image");

    assert_eq!(
        w.gql(Some(&owner), DELETE_BADGE, json!({ "id": badge }))
            .await["data"]["deleteBadge"],
        true
    );
    assert_eq!(
        w.gql(Some(&owner), DELETE_BADGE, json!({ "id": badge }))
            .await["data"]["deleteBadge"],
        false
    );
    assert_eq!(
        w.gql(Some(&owner), DELETE_PAINT, json!({ "id": paint }))
            .await["data"]["deletePaint"],
        true
    );
    let after = w.gql(Some(&owner), CATALOG, json!({})).await;
    assert_eq!(after["data"]["cosmetics"]["badges"], json!([]));
    assert_eq!(
        after["data"]["cosmetics"]["paints"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Every staff action is audited.
    let actions = w.audit_actions().await;
    for action in [
        "cosmetic_image.uploaded",
        "badge.created",
        "badge.updated",
        "badge.deleted",
        "paint.created",
        "paint.updated",
        "paint.deleted",
    ] {
        assert!(
            actions.iter().any(|a| a == action),
            "{action} in {actions:?}"
        );
    }

    // The public `cosmetics` topic tells every change, though nobody held these and none was for
    // sale. No `cosmetic.released`: they never were.
    let events = w.events().await;
    let on_topic: Vec<&str> = events
        .iter()
        .filter(|e| e.topics == ["cosmetics"])
        .map(|e| e.event_type.as_str())
        .collect();
    assert_eq!(
        on_topic,
        [
            "cosmetic.created",
            "cosmetic.created",
            "cosmetic.updated",
            "cosmetic.updated",
            "cosmetic.created",
            "cosmetic.deleted",
            "cosmetic.deleted",
        ]
    );
    let w_event = cyex_tv_hub::wire(&events[0], "cosmetics");
    assert_eq!(w_event["cosmetic_id"], badge.as_str());
    w.db.close().await;
}

/// The `name`s in a catalog answer, for GraphQL (`data.cosmetics`) or REST (the body itself).
fn names(catalog: &Value, kind: &str) -> Vec<String> {
    let list = if catalog["data"].is_null() {
        &catalog[kind]
    } else {
        &catalog["data"]["cosmetics"][kind]
    };
    let mut out: Vec<String> = list
        .as_array()
        .unwrap_or_else(|| panic!("{catalog}"))
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_owned())
        .collect();
    out.sort();
    out
}

/// What the website calls a badge (ADR 0109) has a query of its own and shows up in nothing a chat
/// client reads.
#[tokio::test]
async fn the_websites_name_of_a_badge_stays_apart_from_the_badge() {
    const NAMES: &str = "{ badgeSiteNames { badgeId siteName } }";
    const SET: &str = "mutation($b: String!, $n: String) {
        setBadgeSiteName(badgeId: $b, siteName: $n) { badgeId siteName }
    }";
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let maker = w.staff("12", &["cosmetics.badges"]).await;
    let painter = w.staff("13", &["cosmetics.paints"]).await;
    let badge = w.badge(&owner, "cyex.tv Founder").await;
    let before = w.get_as("/v1/cosmetics", None, None).await;
    let names = async || w.gql(None, NAMES, json!({})).await["data"]["badgeSiteNames"].clone();
    assert_eq!(names().await, json!([]));

    // Only who may change badges.
    let set = json!({ "b": badge, "n": " First one " });
    assert_eq!(code(&w.gql(None, SET, set.clone()).await), "signed_out");
    assert_eq!(
        code(&w.gql(Some(&painter), SET, set.clone()).await),
        "forbidden"
    );
    let r = w.gql(Some(&maker), SET, set.clone()).await;
    let named = json!({ "badgeId": badge, "siteName": "First one" });
    assert_eq!(r["data"]["setBadgeSiteName"], named, "{r}");
    assert_eq!(names().await, json!([named]));
    let updates = async || {
        w.audit_actions()
            .await
            .iter()
            .filter(|a| *a == "badge.updated")
            .count()
    };
    assert_eq!(updates().await, 1);
    // The same again changes nothing.
    w.gql(Some(&maker), SET, set).await;
    assert_eq!(updates().await, 1);

    // What chat clients read is as before, to the byte.
    let after = w.get_as("/v1/cosmetics", None, None).await;
    assert_eq!(after.body, before.body);
    assert_eq!(after.etag, before.etag);
    assert_eq!(after.body["badges"][0]["name"], "cyex.tv Founder");

    let long = json!({ "b": badge, "n": "n".repeat(33) });
    assert_eq!(code(&w.gql(Some(&maker), SET, long).await), "bad_name");
    let unknown = json!({ "b": "1", "n": "x" });
    assert_eq!(code(&w.gql(Some(&maker), SET, unknown).await), "not_found");

    // Empty: its own name again. And it goes with the badge.
    let r = w
        .gql(Some(&maker), SET, json!({ "b": badge, "n": " " }))
        .await;
    assert_eq!(r["data"]["setBadgeSiteName"], Value::Null, "{r}");
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(names().await, json!([]));
    w.gql(Some(&maker), SET, json!({ "b": badge, "n": "Again" }))
        .await;
    w.gql(Some(&owner), DELETE_BADGE, json!({ "id": badge }))
        .await;
    assert_eq!(names().await, json!([]));
}

#[tokio::test]
async fn a_paint_edited_again_and_again_keeps_nothing_from_before() {
    // A personal paint changed every few weeks: gradient, then a picture, then another picture
    // with new shadows, then a gradient again. Each edit replaces the whole paint: no stop,
    // shadow or picture from an earlier version is left, and a new picture is a new file address.
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let paint = w.paint(&owner, "Mine").await;
    const FULL: &str = "mutation($id: String!, $p: PaintInput!) {
        updatePaint(id: $id, input: $p) {
            id name kind angle repeat shape color stops { at color } shadows { x y radius color }
            image { id host }
        }
    }";
    let edit = |p: Value| {
        let w = &w;
        let owner = &owner;
        let paint = paint.clone();
        async move {
            let r = w
                .gql(Some(owner), FULL, json!({ "id": paint, "p": p }))
                .await;
            assert!(r["errors"].is_null(), "{r}");
            r["data"]["updatePaint"].clone()
        }
    };

    // 1. A picture, no shadows: the gradient's stops and shadow are gone.
    let first = w.picture(&owner, "paint", 64).await;
    let v1 =
        edit(json!({ "name": "Mine", "kind": "IMAGE", "imageId": first, "repeat": true })).await;
    assert_eq!(v1["kind"], "IMAGE");
    assert_eq!(v1["image"]["id"], first.as_str());
    assert_eq!(v1["stops"], json!([]));
    assert_eq!(v1["shadows"], json!([]));
    let host1 = v1["image"]["host"].as_str().unwrap().to_owned();

    // 2. Another picture with two shadows: a new file address, exactly the new shadows.
    let second = w.picture(&owner, "paint", 72).await;
    let shadows = json!([
        { "x": 1.0, "y": 1.0, "radius": 3.0, "color": "#FF000080" },
        { "x": -1.0, "y": 0.0, "radius": 1.0, "color": "#00FF00" }
    ]);
    let v2 =
        edit(json!({ "name": "Mine", "kind": "IMAGE", "imageId": second, "shadows": shadows }))
            .await;
    assert_eq!(v2["image"]["id"], second.as_str());
    let host2 = v2["image"]["host"].as_str().unwrap();
    assert_ne!(
        host2, host1,
        "a new picture must not reuse the old file address"
    );
    assert_eq!(v2["shadows"].as_array().unwrap().len(), 2);
    assert_eq!(v2["shadows"][0]["color"], "#FF000080");
    assert_eq!(
        v2["repeat"], false,
        "fields left out go back to their defaults"
    );

    // 3. A gradient again, no shadows: no picture and no shadow from before.
    let v3 = edit(json!({
        "name": "Mine v3",
        "kind": "RADIAL_GRADIENT",
        "shape": "ELLIPSE",
        "stops": [{ "at": 0.0, "color": "#112233" }, { "at": 1.0, "color": "#445566" }]
    }))
    .await;
    assert_eq!(v3["kind"], "RADIAL_GRADIENT");
    assert!(v3["image"].is_null(), "{v3}");
    assert_eq!(v3["shadows"], json!([]));
    assert_eq!(v3["stops"][1]["color"], "#445566");

    // Readers get the last version, not a mix: the public catalog has it as it is now.
    let rest = w.get_as("/v1/cosmetics", None, Some(&owner)).await;
    let now = rest.body["paints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == paint.as_str())
        .unwrap_or_else(|| panic!("{}", rest.body));
    assert_eq!(now["name"], "Mine v3");
    assert!(now["image"].is_null(), "{now}");
    assert_eq!(now["shadows"], json!([]));
}

#[tokio::test]
async fn every_cosmetic_is_public_and_announced_from_creation() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let viewer = w.user("910").await;
    let granter = w.staff("911", &["cosmetics.grant"]).await;
    let other_staff = w.staff("912", &["users.view"]).await;

    let before_any = w.events().await.len();
    let secret_badge = w.badge(&owner, "Secret").await;
    let _secret_paint = w.paint(&owner, "Hidden").await;
    let held_badge = w.badge(&owner, "Held").await;
    let held_paint = w.paint(&owner, "Worn").await;
    let sale_badge = w.badge(&owner, "Sale").await;
    let later_paint = w.paint(&owner, "Later").await;
    let after_events = w.events().await.len();

    // Held by an account.
    let r = w.grant(&owner, &viewer, "BADGE", &held_badge).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.grant(&owner, &viewer, "PAINT", &held_paint).await;
    assert!(r["errors"].is_null(), "{r}");
    // In a shop item: one on sale (visible), and one that is not (hidden).
    let item = |name: &str, badges: &[&str], paints: &[&str], visible: bool| {
        json!({
            "name": name, "description": "x", "priceCents": 499,
            "badgeIds": badges, "paintIds": paints, "visible": visible,
        })
    };
    for input in [
        item("On sale", &[&sale_badge], &[], true),
        item("Hidden", &[], &[&later_paint], false),
    ] {
        let r = w
            .gql(
                Some(&owner),
                "mutation($input: ShopItemInput!) { createShopItem(input: $input) { id } }",
                json!({ "input": input }),
            )
            .await;
        assert!(r["errors"].is_null(), "{r}");
    }

    // Each was told on the public topic when it was made, before anyone held it or could buy it.
    let created: Vec<String> = w.events().await[before_any..after_events]
        .iter()
        .filter(|e| e.event_type == "cosmetic.created" && e.topics == ["cosmetics"])
        .map(|e| {
            e.payload["cosmetic"]["name"]
                .as_str()
                .unwrap_or("")
                .to_owned()
        })
        .collect();
    assert_eq!(
        created,
        ["Secret", "Hidden", "Held", "Worn", "Sale", "Later"]
    );

    let all_badges = ["Held", "Sale", "Secret"];
    let all_paints = ["Hidden", "Later", "Worn"];
    // The same whole list for everyone, over both reads: one answer shared caches may keep.
    for who in [
        None,
        Some(&viewer),
        Some(&other_staff),
        Some(&owner),
        Some(&granter),
    ] {
        let g = w.gql(who, CATALOG, json!({})).await;
        assert_eq!(names(&g, "badges"), all_badges);
        assert_eq!(names(&g, "paints"), all_paints);
        let rest = w.get_as("/v1/cosmetics", None, who).await;
        assert_eq!(rest.status, StatusCode::OK);
        assert_eq!(
            rest.headers["cache-control"],
            "public, max-age=60, stale-while-revalidate=120, stale-if-error=3600"
        );
        assert_eq!(rest.headers["vary"], "Accept-Encoding");
        assert_eq!(names(&rest.body, "badges"), all_badges);
        assert_eq!(names(&rest.body, "paints"), all_paints);
        assert!(rest.body["badges"][0]["image"]["host"].is_string());
    }
    // The counts list them too, zeros included.
    let counts = w.get("/v1/cosmetics/counts", None).await;
    assert_eq!(counts.body["badges"].as_array().unwrap().len(), 3);
    assert_eq!(counts.body["paints"].as_array().unwrap().len(), 3);

    // The first grant of the secret badge releases it.
    let r = w.grant(&owner, &viewer, "BADGE", &secret_badge).await;
    assert!(r["errors"].is_null(), "{r}");
    let events = w.events().await;
    let told: Vec<(&str, &str)> = events[after_events..]
        .iter()
        .filter(|e| e.topics == ["cosmetics"])
        .map(|e| {
            (
                e.event_type.as_str(),
                e.payload["cosmetic"]["name"].as_str().unwrap_or(""),
            )
        })
        .collect();
    // Releases (held, or put on sale) are told as they happen; the others have none.
    assert!(told.contains(&("cosmetic.updated", "Secret")), "{told:?}");
    assert!(told.contains(&("cosmetic.updated", "Held")), "{told:?}");
    assert!(told.contains(&("cosmetic.updated", "Sale")), "{told:?}");
    assert!(
        told.iter()
            .all(|(_, name)| *name != "Hidden" && *name != "Later"),
        "{told:?}"
    );
    // Each new one is also announced, once, with its name and the whole cosmetic.
    let released = |events: &[outbox::Event]| -> Vec<String> {
        let mut names: Vec<String> = events
            .iter()
            .filter(|e| e.event_type == "cosmetic.released")
            .map(|e| {
                assert_eq!(e.topics, ["cosmetics"]);
                assert_eq!(
                    e.payload["name"], e.payload["cosmetic"]["name"],
                    "{:?}",
                    e.payload
                );
                e.payload["name"].as_str().unwrap_or("").to_owned()
            })
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        released(&events[after_events..]),
        ["Held", "Sale", "Secret", "Worn"]
    );
    // A second holder, or the same badge put on sale again, announces nothing more.
    let before = events.len();
    let r = w.grant(&owner, &granter, "BADGE", &secret_badge).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(
            Some(&owner),
            "mutation($input: ShopItemInput!) { createShopItem(input: $input) { id } }",
            json!({ "input": item("Again", &[&secret_badge], &[], true) }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert!(released(&w.events().await[before..]).is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn counts_tell_owners_and_who_shows_each_cosmetic() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("920").await;
    let other = w.user("921").await;
    let held = w.badge(&owner, "Held").await;
    let worn = w.paint(&owner, "Worn").await;
    let secret = w.badge(&owner, "Secret").await;
    for who in [&fan, &other] {
        let r = w.grant(&owner, who, "BADGE", &held).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let r = w.grant(&owner, &fan, "PAINT", &worn).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(Some(&fan), SELECT_BOTH, json!({ "b": held, "p": worn }))
        .await;
    assert!(r["errors"].is_null(), "{r}");

    let rest = w.get("/v1/cosmetics/counts", None).await;
    assert_eq!(rest.status, StatusCode::OK);
    assert_eq!(
        rest.headers["cache-control"],
        "public, max-age=60, stale-while-revalidate=120, stale-if-error=600"
    );
    // Every cosmetic, zeros included where nobody has or shows one.
    assert_eq!(
        rest.body,
        json!({
            "badges": [
                { "id": held, "owners": 2, "active": 1 },
                { "id": secret, "owners": 0, "active": 0 },
            ],
            "paints": [{ "id": worn, "owners": 1, "active": 1 }],
        })
    );
    let g = w
        .gql(
            None,
            "{ cosmeticCounts { badges { id owners active } paints { id owners active } } }",
            json!({}),
        )
        .await;
    assert_eq!(g["data"]["cosmeticCounts"], rest.body, "{g}");

    // "All cosmetics" owns every one: counted where nobody holds it, and once where the account
    // also holds it. Wearing one through it counts as active.
    let every = w.user("922").await;
    for who in [&every, &fan] {
        let r = w
            .gql(Some(&owner), SET_ALL, json!({ "a": who.tid(), "e": true }))
            .await;
        assert_eq!(r["data"]["setAllCosmetics"]["enabled"], true, "{r}");
    }
    let r = w
        .gql(Some(&every), SELECT_BOTH, json!({ "b": secret, "p": worn }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let rest = w.get("/v1/cosmetics/counts", None).await;
    assert_eq!(
        rest.body,
        json!({
            "badges": [
                { "id": held, "owners": 3, "active": 1 },
                { "id": secret, "owners": 2, "active": 1 },
            ],
            "paints": [{ "id": worn, "owners": 2, "active": 2 }],
        })
    );

    // One cosmetic by its ID, a badge or a paint.
    const ONE: &str = "query($id: String!) { cosmeticCount(id: $id) { id owners active } }";
    for (id, want) in [
        (&secret, json!({ "id": secret, "owners": 2, "active": 1 })),
        (&worn, json!({ "id": worn, "owners": 2, "active": 2 })),
    ] {
        let one = w.get(&format!("/v1/cosmetics/{id}/counts"), None).await;
        assert_eq!(one.status, StatusCode::OK);
        assert_eq!(one.body, want);
        let g = w.gql(None, ONE, json!({ "id": id })).await;
        assert_eq!(g["data"]["cosmeticCount"], want, "{g}");
    }
    for id in ["01M98WFZFN7Q3KA0BDZF6F6ZFG", "nope"] {
        let one = w.get(&format!("/v1/cosmetics/{id}/counts"), None).await;
        assert_eq!(one.status, StatusCode::NOT_FOUND);
        let g = w.gql(None, ONE, json!({ "id": id })).await;
        assert!(
            g["errors"].is_null() && g["data"]["cosmeticCount"].is_null(),
            "{g}"
        );
    }
    w.db.close().await;
}

#[tokio::test]
async fn the_counts_are_kept_for_a_minute_and_weigh_what_they_cost() {
    let long = std::time::Duration::from_secs(60);
    let Some(w) = World::with_state(|s| s.with_hot_caches(long, long)).await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("923").await;
    let badge = w.badge(&owner, "Kept").await;
    let counts = || async { w.get("/v1/cosmetics/counts", None).await.body };
    let first = counts().await;
    assert_eq!(first["badges"][0]["owners"], 0, "{first}");
    w.grant(&owner, &fan, "BADGE", &badge).await;
    assert_eq!(counts().await, first);
    // One cosmetic's own count reads one cosmetic, so it is always fresh.
    let one = w.get(&format!("/v1/cosmetics/{badge}/counts"), None).await;
    assert_eq!(one.body["owners"], 1);

    // A page asks for them once; asking for them a dozen times over is refused.
    let asked = |times: usize| {
        let fields: Vec<String> = (0..times)
            .map(|n| format!("c{n}: cosmeticCounts {{ badges {{ id owners }} }}"))
            .collect();
        format!("{{ {} }}", fields.join(" "))
    };
    let r = w.gql(None, &asked(1), json!({})).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(None, &asked(12), json!({})).await;
    assert!(r["data"].is_null() && r["errors"].is_array(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn validation_is_enforced() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let mut bad = gradient("Bad");
    bad["stops"] = json!([{ "at": 0.0, "color": "#ff0000" }]);
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_stops"
    );
    let mut bad = gradient("Bad");
    bad["stops"] = json!([{ "at": 0.7, "color": "#ff0000" }, { "at": 0.2, "color": "#00ff00" }]);
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_stops"
    );
    let mut bad = gradient("Bad");
    bad["color"] = json!("orange");
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_color"
    );
    let mut bad = gradient("Bad");
    bad["angle"] = json!(400);
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_angle"
    );
    let mut bad = gradient("Bad");
    bad["shadows"] = json!(vec![
        json!({ "x": 0, "y": 0, "radius": 1, "color": "#000000" });
        5
    ]);
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_shadows"
    );
    let bad = gradient("Na\u{202E}me");
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_name"
    );
    let bad = gradient(&"x".repeat(33));
    assert_eq!(
        code(&w.gql(Some(&owner), CREATE_PAINT, json!({ "p": bad })).await),
        "bad_name"
    );

    // Pictures: a badge must be square and at least 72 px.
    assert_eq!(
        w.upload(&owner, "badge", &png(36, 36)).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        w.upload(&owner, "badge", &png(96, 72)).await.body["error"],
        "bad_dimensions"
    );
    assert_eq!(
        w.upload(&owner, "hat", &png(72, 72)).await.body["error"],
        "bad_kind"
    );
    assert_eq!(
        w.upload(&owner, "badge", b"<svg/>").await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );

    // An upload stores the original out of public reach and queues the files.
    let r = w.upload(&owner, "badge", &png(72, 72)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(r.body["ready"], false);
    let image = r.body["id"].as_str().unwrap().to_owned();
    assert!(
        w.store
            .keys()
            .iter()
            .any(|k| k.starts_with("originals/cosmetics/"))
    );
    let mut conn = w.db.conn().await;
    let queued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'cosmetic.transcode'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    drop(conn);
    assert_eq!(queued, 1);
    // The same bytes again: the same picture.
    let again = w.upload(&owner, "badge", &png(72, 72)).await;
    assert_eq!(again.body["id"], image.as_str());
    // Not usable until its files are made.
    let early = w
        .gql(
            Some(&owner),
            CREATE_BADGE,
            json!({ "n": "Early", "t": "x", "i": image }),
        )
        .await;
    assert_eq!(code(&early), "image_not_ready");
    assert_eq!(
        w.gql(Some(&owner), IMAGE, json!({ "id": image })).await["data"]["cosmeticImage"]["ready"],
        false
    );
    w.finish(&image).await;
    assert_eq!(
        w.gql(Some(&owner), IMAGE, json!({ "id": image })).await["data"]["cosmeticImage"]["ready"],
        true
    );
    w.db.close().await;
}

#[tokio::test]
async fn permissions_are_checked() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let nobody = w.user("11").await;
    let maker = w.staff("12", &["cosmetics.manage"]).await;
    let granter = w.staff("13", &["cosmetics.grant"]).await;

    // No permission: no uploads, no creating, no granting, no entitlement reads.
    assert_eq!(
        w.upload(&nobody, "badge", &png(72, 72)).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&nobody),
                CREATE_PAINT,
                json!({ "p": gradient("Mine") })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(None, CREATE_PAINT, json!({ "p": gradient("Mine") }))
                .await
        ),
        "signed_out"
    );

    // cosmetics.manage makes, but doesn't grant.
    let paint = w.paint(&maker, "Maker").await;
    assert_eq!(
        code(&w.grant(&maker, &nobody, "PAINT", &paint).await),
        "forbidden"
    );
    assert_eq!(
        code(&w.grant(&nobody, &nobody, "PAINT", &paint).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(Some(&maker), ENTITLEMENTS, json!({ "k": "PAINT" }))
                .await
        ),
        "forbidden"
    );

    // cosmetics.grant grants, but doesn't make.
    assert_eq!(
        code(
            &w.gql(
                Some(&granter),
                CREATE_PAINT,
                json!({ "p": gradient("Nope") })
            )
            .await
        ),
        "forbidden"
    );
    let granted = w.grant(&granter, &nobody, "PAINT", &paint).await;
    assert_eq!(
        granted["data"]["grantCosmetic"]["source"], "GRANT",
        "{granted}"
    );
    assert_eq!(
        granted["data"]["grantCosmetic"]["grantedBy"]["id"],
        w.db.public(granter.id).await.as_str()
    );
    assert_eq!(
        code(&w.grant(&granter, &nobody, "PAINT", &paint).await),
        "already_owned"
    );
    assert_eq!(
        code(&w.grant(&granter, &nobody, "BADGE", &paint).await),
        "not_found"
    );
    let list = w
        .gql(
            Some(&granter),
            ENTITLEMENTS,
            json!({ "k": "PAINT", "c": paint }),
        )
        .await;
    assert_eq!(list["data"]["cosmeticEntitlements"]["total"], 1);
    assert_eq!(
        list["data"]["cosmeticEntitlements"]["items"][0]["reason"],
        "for testing"
    );

    // The owner holds both.
    let badge = w.badge(&owner, "Owner").await;
    assert!(w.grant(&owner, &nobody, "BADGE", &badge).await["errors"].is_null());
    w.db.close().await;
}

#[tokio::test]
async fn a_grant_needs_no_reason_and_its_notification_says_none() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("21").await;
    let other = w.user("22").await;
    let badge = w.badge(&owner, "Plain").await;
    let paint = w.paint(&owner, "Plain paint").await;

    // Left out, null and blank all mean no reason.
    let r = w
        .gql(
            Some(&owner),
            GRANT_PLAIN,
            json!({ "a": fan.tid(), "k": "BADGE", "c": badge }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["grantCosmetic"]["reason"], Value::Null);
    let r = w
        .gql(
            Some(&owner),
            GRANT_PLAIN,
            json!({ "a": fan.tid(), "k": "PAINT", "c": paint, "r": "   " }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(r["data"]["grantCosmetic"]["reason"], Value::Null);
    let r = w
        .gql(
            Some(&owner),
            GRANT_PLAIN,
            json!({ "a": other.tid(), "k": "BADGE", "c": badge, "r": null }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    // The notifications carry no reason at all; one given still shows.
    let mut conn = w.db.conn().await;
    let notes = cyex_tv_db::notifications::all_for(&mut conn, fan.id)
        .await
        .unwrap();
    drop(conn);
    let granted: Vec<_> = notes
        .iter()
        .filter(|n| n.kind == "cosmetic.granted")
        .collect();
    assert_eq!(granted.len(), 2);
    for n in granted {
        assert!(n.payload.get("reason").is_none(), "{}", n.payload);
    }
    w.db.close().await;
}

fn owned_ids(mine: &Value, key: &str) -> Vec<String> {
    mine["data"]["myCosmetics"][key]
        .as_array()
        .unwrap_or_else(|| panic!("{mine}"))
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn all_cosmetics_is_a_computed_source_that_leaves_other_sources_alone() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("41").await;
    let nobody = w.user("42").await;
    let first = w.badge(&owner, "First").await;
    let held = w.badge(&owner, "Held").await;
    let bought = w.badge(&owner, "Bought").await;
    let glow = w.paint(&owner, "Glow").await;

    // Only staff with cosmetics.grant_all set it (owner rule 2026/11/30: its own permission;
    // cosmetics.grant alone grants single items).
    let r = w
        .gql(Some(&nobody), SET_ALL, json!({ "a": fan.tid(), "e": true }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let granter = w.staff("43", &["cosmetics.grant"]).await;
    let r = w
        .gql(
            Some(&granter),
            SET_ALL,
            json!({ "a": fan.tid(), "e": true }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let setter = w.staff("44", &["cosmetics.grant_all"]).await;
    let r = w
        .gql(
            Some(&setter),
            SET_ALL,
            json!({ "a": fan.tid(), "e": false }),
        )
        .await;
    assert_eq!(r["data"]["setAllCosmetics"]["enabled"], false, "{r}");

    // On: every badge and paint, and one made afterwards. No rows are copied.
    let r = w
        .gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": true }))
        .await;
    assert_eq!(r["data"]["setAllCosmetics"]["enabled"], true, "{r}");
    assert_eq!(
        r["data"]["setAllCosmetics"]["by"],
        w.db.public(owner.id).await.as_str()
    );
    let later = w.badge(&owner, "Later").await;
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    let badges = owned_ids(&mine, "badges");
    for id in [&first, &held, &bought, &later] {
        assert!(badges.contains(id), "{id} in {badges:?}");
    }
    assert_eq!(owned_ids(&mine, "paints"), vec![glow.clone()]);
    let mut conn = w.db.conn().await;
    let rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM badge_entitlements) + (SELECT count(*) FROM paint_entitlements)",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(rows, 0);
    drop(conn);

    // The graph names the source; a staff grant while on is its own row.
    assert!(w.grant(&owner, &fan, "BADGE", &held).await["errors"].is_null());
    let graph = w.gql(Some(&owner), GRAPH, json!({ "a": fan.tid() })).await;
    let sources = |id: &str| -> Vec<String> {
        graph["data"]["entitlementGraph"]
            .as_array()
            .unwrap_or_else(|| panic!("{graph}"))
            .iter()
            .filter(|g| g["itemId"] == id)
            .map(|g| g["source"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(sources(&first), vec!["ALL_COSMETICS"]);
    assert_eq!(sources(&glow), vec!["ALL_COSMETICS"]);
    assert_eq!(sources(&held), vec!["STAFF"]);

    // An item from another source that arrives while on (a purchase, a code, an event).
    let mut conn = w.db.conn().await;
    sqlx::query(
        "INSERT INTO badge_entitlements (account_id, badge_id, source) VALUES ($1, $2, 'event')",
    )
    .bind(fan.id)
    .bind(ids::from_text(&bought).unwrap())
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);

    // Equipped: a flag-only badge and paint, and the granted one is kept below.
    let r = w
        .gql(Some(&fan), SELECT_BOTH, json!({ "b": first, "p": glow }))
        .await;
    assert_eq!(
        r["data"]["selectCosmetics"]["badgeId"],
        first.as_str(),
        "{r}"
    );

    // Off: what only the flag gave goes, what was held another way stays, and the equipped
    // badge and paint that were lost are unequipped.
    let r = w
        .gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": false }))
        .await;
    assert_eq!(r["data"]["setAllCosmetics"]["enabled"], false, "{r}");
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    let mut badges = owned_ids(&mine, "badges");
    badges.sort();
    let mut expected = vec![held.clone(), bought.clone()];
    expected.sort();
    assert_eq!(badges, expected, "{mine}");
    assert!(owned_ids(&mine, "paints").is_empty());
    assert_eq!(mine["data"]["myCosmetics"]["badgeId"], Value::Null);
    assert_eq!(mine["data"]["myCosmetics"]["paintId"], Value::Null);

    // Equipped through a row, it survives the flag going off; turning it off twice is harmless.
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": true }))
        .await;
    let r = w
        .gql(Some(&fan), SELECT_BOTH, json!({ "b": bought, "p": null }))
        .await;
    assert_eq!(
        r["data"]["selectCosmetics"]["badgeId"],
        bought.as_str(),
        "{r}"
    );
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": false }))
        .await;
    let r = w
        .gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": false }))
        .await;
    assert_eq!(r["data"]["setAllCosmetics"]["enabled"], false, "{r}");
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    assert_eq!(mine["data"]["myCosmetics"]["badgeId"], bought.as_str());

    // Revoking the held row while the flag is on keeps the equipped item; once off it is gone.
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": true }))
        .await;
    let r = w
        .gql(
            Some(&owner),
            REVOKE,
            json!({ "a": fan.tid(), "k": "BADGE", "c": bought }),
        )
        .await;
    assert_eq!(r["data"]["revokeCosmetic"], true, "{r}");
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    assert_eq!(mine["data"]["myCosmetics"]["badgeId"], bought.as_str());
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": false }))
        .await;
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    assert_eq!(mine["data"]["myCosmetics"]["badgeId"], Value::Null);

    let actions = w.audit_actions().await;
    assert!(actions.iter().any(|a| a == "cosmetics.all_enabled"));
    assert!(actions.iter().any(|a| a == "cosmetics.all_disabled"));
    w.db.close().await;
}

#[tokio::test]
async fn a_cosmetic_worn_through_all_cosmetics_is_released() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("41").await;
    // Nobody holds it and it is not for sale: not released, but in the catalog.
    let crest = w.badge(&owner, "Unheld crest").await;
    let names = |v: &Value| -> Vec<String> {
        v["data"]["cosmetics"]["badges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let r = w.gql(None, CATALOG, json!({})).await;
    assert!(names(&r).contains(&"Unheld crest".to_owned()), "{r}");

    // Worn through All cosmetics, it shows in chat, so chat clients must be able to draw it.
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": true }))
        .await;
    let after_events = w.events().await.len();
    let r = w.gql(Some(&fan), SELECT_BADGE, json!({ "b": crest })).await;
    assert_eq!(
        r["data"]["selectCosmetics"]["badgeId"],
        crest.as_str(),
        "{r}"
    );
    let r = w.gql(None, CATALOG, json!({})).await;
    assert!(names(&r).contains(&"Unheld crest".to_owned()), "{r}");
    let users = w
        .get("/v1/cosmetics/users?platform=twitch&ids=41", None)
        .await;
    assert_eq!(users.status, StatusCode::OK);
    assert!(
        users.body.to_string().contains(crest.as_str()),
        "{}",
        users.body
    );
    // Announced on the public topic before the pick that shows it.
    let events = w.events().await;
    let told: Vec<&str> = events[after_events..]
        .iter()
        .map(|e| e.event_type.as_str())
        .collect();
    let released = told.iter().position(|t| *t == "cosmetic.updated");
    let picked = told.iter().position(|t| *t == "user.cosmetics_updated");
    assert!(
        matches!((released, picked), (Some(a), Some(b)) if a < b),
        "{told:?}"
    );

    w.db.close().await;
}

#[tokio::test]
async fn all_cosmetics_lifts_every_lock() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("41").await;
    let crest = w.badge(&owner, "Crest").await;
    let reward = w.badge(&owner, "Reward").await;
    let aurora = w.paint(&owner, "Aurora").await;
    for (kind, id) in [("BADGE", &crest), ("PAINT", &aurora)] {
        let r = w
            .gql(
                Some(&owner),
                &format!(
                    "mutation($id: String!) {{ setCosmeticRequiresSubscription(kind: {kind}, id: $id, required: true) }}"
                ),
                json!({ "id": id }),
            )
            .await;
        assert_eq!(r["data"]["setCosmeticRequiresSubscription"], true, "{r}");
    }
    // Held through a subscriber reward, without a running subscription.
    let mut conn = w.db.conn().await;
    sqlx::query(
        "INSERT INTO badge_entitlements (account_id, badge_id, source) VALUES ($1, $2, 'subscriber')",
    )
    .bind(fan.id)
    .bind(ids::from_text(&reward).unwrap())
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    const LOCKS: &str = "{ myCosmetics { subscribed lockedBadgeIds lockedPaintIds } }";

    // Without the flag, the subscriber-only ones and the reward are locked.
    w.grant(&owner, &fan, "BADGE", &crest).await;
    w.grant(&owner, &fan, "PAINT", &aurora).await;
    let r = w.gql(Some(&fan), LOCKS, json!({})).await;
    assert_eq!(r["data"]["myCosmetics"]["subscribed"], false, "{r}");
    let mut locked: Vec<String> =
        serde_json::from_value(r["data"]["myCosmetics"]["lockedBadgeIds"].clone()).unwrap();
    locked.sort();
    let mut want = vec![crest.clone(), reward.clone()];
    want.sort();
    assert_eq!(locked, want, "{r}");
    let r = w
        .gql(Some(&fan), SELECT_BOTH, json!({ "b": crest, "p": aurora }))
        .await;
    assert_eq!(code(&r), "subscription_required", "{r}");

    // With it, nothing is locked: every one can be picked and shows in chat, with no subscription.
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": true }))
        .await;
    let r = w.gql(Some(&fan), LOCKS, json!({})).await;
    assert_eq!(r["data"]["myCosmetics"]["subscribed"], false, "{r}");
    assert_eq!(r["data"]["myCosmetics"]["lockedBadgeIds"], json!([]), "{r}");
    assert_eq!(r["data"]["myCosmetics"]["lockedPaintIds"], json!([]), "{r}");
    for badge in [&reward, &crest] {
        let r = w
            .gql(Some(&fan), SELECT_BOTH, json!({ "b": badge, "p": aurora }))
            .await;
        assert_eq!(
            r["data"]["selectCosmetics"]["badgeId"],
            badge.as_str(),
            "{r}"
        );
        assert_eq!(
            r["data"]["selectCosmetics"]["paintId"],
            aurora.as_str(),
            "{r}"
        );
    }
    let r = w.gql(None, LOOKUP, json!({ "ids": ["41"] })).await;
    assert_eq!(
        r["data"]["userCosmetics"],
        json!([{ "platformUserId": "41", "badgeId": crest, "paintId": aurora }]),
        "{r}"
    );

    // Off again: the picks are kept but show as none until they subscribe.
    w.gql(Some(&owner), SET_ALL, json!({ "a": fan.tid(), "e": false }))
        .await;
    let r = w.gql(None, LOOKUP, json!({ "ids": ["41"] })).await;
    let shown = &r["data"]["userCosmetics"][0];
    assert_eq!(shown["badgeId"], Value::Null, "{r}");
    assert_eq!(shown["paintId"], Value::Null, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn selections_are_only_of_owned_cosmetics() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("21").await;
    let badge = w.badge(&owner, "Fan").await;
    let other = w.badge(&owner, "Other").await;
    let paint = w.paint(&owner, "Glow").await;

    // Not owned yet.
    let r = w
        .gql(Some(&fan), SELECT_BOTH, json!({ "b": badge, "p": null }))
        .await;
    assert_eq!(code(&r), "not_owned");

    w.grant(&owner, &fan, "BADGE", &badge).await;
    w.grant(&owner, &fan, "PAINT", &paint).await;
    let r = w
        .gql(Some(&fan), SELECT_BOTH, json!({ "b": badge, "p": paint }))
        .await;
    assert_eq!(
        r["data"]["selectCosmetics"]["badgeId"],
        badge.as_str(),
        "{r}"
    );
    assert_eq!(r["data"]["selectCosmetics"]["paintId"], paint.as_str());
    assert_eq!(
        r["data"]["selectCosmetics"]["badges"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        code(&w.gql(Some(&fan), SELECT_BADGE, json!({ "b": other })).await),
        "not_owned"
    );

    // Leaving a field out keeps it; null clears it.
    let r = w.gql(Some(&fan), SELECT_BADGE, json!({ "b": null })).await;
    assert_eq!(r["data"]["selectCosmetics"]["badgeId"], Value::Null);
    assert_eq!(r["data"]["selectCosmetics"]["paintId"], paint.as_str());
    w.gql(Some(&fan), SELECT_BADGE, json!({ "b": badge })).await;

    // The selection went out on the fan's user topic.
    let topic = format!("user:twitch:{}", fan.twitch_id);
    let updates: Vec<outbox::Event> = w
        .events()
        .await
        .into_iter()
        .filter(|e| e.event_type == "user.cosmetics_updated")
        .collect();
    assert_eq!(updates.len(), 3);
    assert!(updates.iter().all(|e| e.topics == [topic.clone()]));
    assert_eq!(updates[0].payload["badge_id"], badge.as_str());
    let model = cyex_tv_hub::model_event(&updates[1], &topic);
    assert_eq!(
        (model.badge_id, model.paint_id.as_deref()),
        (None, Some(paint.as_str()))
    );

    // Revoking what's shown clears it, and says so.
    let r = w
        .gql(
            Some(&owner),
            REVOKE,
            json!({ "a": fan.tid(), "k": "BADGE", "c": badge }),
        )
        .await;
    assert_eq!(r["data"]["revokeCosmetic"], true, "{r}");
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    assert_eq!(mine["data"]["myCosmetics"]["badgeId"], Value::Null);
    assert_eq!(mine["data"]["myCosmetics"]["badges"], json!([]));
    assert_eq!(mine["data"]["myCosmetics"]["paintId"], paint.as_str());
    let last = w.events().await.pop().unwrap();
    assert_eq!(last.event_type, "user.cosmetics_updated");
    assert!(last.payload["badge_id"].is_null());
    assert_eq!(
        w.gql(
            Some(&owner),
            REVOKE,
            json!({ "a": fan.tid(), "k": "BADGE", "c": badge })
        )
        .await["data"]["revokeCosmetic"],
        false
    );

    // Deleting a paint clears every selection of it.
    w.gql(Some(&owner), DELETE_PAINT, json!({ "id": paint }))
        .await;
    let mine = w.gql(Some(&fan), MINE, json!({})).await;
    assert_eq!(mine["data"]["myCosmetics"]["paintId"], Value::Null);
    assert_eq!(mine["data"]["myCosmetics"]["paints"], json!([]));

    let actions = w.audit_actions().await;
    assert!(actions.iter().any(|a| a == "cosmetic.granted"));
    assert!(actions.iter().any(|a| a == "cosmetic.revoked"));
    // An account's own selection is audited too, for its public activity feed (tests/activity.rs).
    assert!(actions.iter().any(|a| a == "cosmetics.selected"));
    w.db.close().await;
}

#[tokio::test]
async fn account_editors_with_profile_pick_for_the_owner() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let streamer = w.user("31").await;
    let manager = w.user("32").await;
    let modder = w.user("33").await;
    let mut conn = w.db.conn().await;
    editors::add(
        &mut conn,
        streamer.id,
        manager.id,
        &["profile".to_owned()],
        None,
    )
    .await
    .unwrap();
    editors::add(
        &mut conn,
        streamer.id,
        modder.id,
        &["emotes".to_owned(), "sets".to_owned(), "editors".to_owned()],
        None,
    )
    .await
    .unwrap();
    drop(conn);
    let badge = w.badge(&owner, "Streamer").await;
    w.grant(&owner, &streamer, "BADGE", &badge).await;

    // With `profile`: reads and picks for the owner.
    let r = w
        .gql(Some(&manager), MINE, json!({ "a": streamer.tid() }))
        .await;
    assert_eq!(
        r["data"]["myCosmetics"]["account"]["id"],
        w.db.public(streamer.id).await.as_str(),
        "{r}"
    );
    let r = w
        .gql(
            Some(&manager),
            SELECT_BADGE,
            json!({ "b": badge, "o": streamer.tid() }),
        )
        .await;
    assert_eq!(
        r["data"]["selectCosmetics"]["badgeId"],
        badge.as_str(),
        "{r}"
    );
    let actions = w.audit_actions().await;
    assert!(actions.iter().any(|a| a == "cosmetics.selected"));

    // The editor's grant covers the owner only: their own pick needs their own badge.
    assert_eq!(
        code(
            &w.gql(Some(&manager), SELECT_BADGE, json!({ "b": badge }))
                .await
        ),
        "not_owned"
    );
    // Editors never grant.
    assert_eq!(
        code(&w.grant(&manager, &manager, "BADGE", &badge).await),
        "forbidden"
    );

    // Without `profile`: nothing.
    assert_eq!(
        code(
            &w.gql(
                Some(&modder),
                SELECT_BADGE,
                json!({ "b": null, "o": streamer.tid() })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(Some(&modder), MINE, json!({ "a": streamer.tid() }))
                .await
        ),
        "forbidden"
    );
    // And someone who isn't an editor at all.
    assert_eq!(
        code(
            &w.gql(Some(&modder), MINE, json!({ "a": owner.tid() }))
                .await
        ),
        "forbidden"
    );

    // Removing the grant takes effect at once.
    let mut conn = w.db.conn().await;
    editors::remove(&mut conn, streamer.id, manager.id)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        code(
            &w.gql(
                Some(&manager),
                SELECT_BADGE,
                json!({ "b": null, "o": streamer.tid() })
            )
            .await
        ),
        "forbidden"
    );
    w.db.close().await;
}

#[tokio::test]
async fn chatters_are_looked_up_in_batches() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let a = w.user("41").await;
    let b = w.user("42").await;
    let quiet = w.user("43").await;
    let badge = w.badge(&owner, "Lookup").await;
    let paint = w.paint(&owner, "Lookup").await;
    for user in [&a, &b] {
        w.grant(&owner, user, "BADGE", &badge).await;
    }
    w.grant(&owner, &b, "PAINT", &paint).await;
    w.gql(Some(&a), SELECT_BADGE, json!({ "b": badge })).await;
    w.gql(Some(&b), SELECT_BOTH, json!({ "b": badge, "p": paint }))
        .await;

    let ids = json!(["41", "42", "43", "999", "41", "not-a-number"]);
    let r = w.gql(None, LOOKUP, json!({ "ids": ids })).await;
    assert_eq!(
        r["data"]["userCosmetics"],
        json!([
            { "platformUserId": "41", "badgeId": badge, "paintId": null },
            { "platformUserId": "42", "badgeId": badge, "paintId": paint },
        ])
    );
    let _ = quiet;

    let rest = w
        .get("/v1/cosmetics/users?platform=twitch&ids=42,41,43", None)
        .await;
    assert_eq!(rest.status, StatusCode::OK);
    assert_eq!(rest.body["users"][0]["platform_user_id"], "41");
    assert_eq!(rest.body["users"][1]["paint_id"], paint.as_str());
    let tag = rest.etag.unwrap();
    assert_eq!(
        w.get(
            "/v1/cosmetics/users?platform=twitch&ids=42,41,43",
            Some(&tag)
        )
        .await
        .status,
        StatusCode::NOT_MODIFIED
    );
    assert_eq!(
        w.get("/v1/cosmetics/users?platform=kick&ids=41", None)
            .await
            .body["users"],
        json!([])
    );
    let many: Vec<String> = (0..101).map(|i| i.to_string()).collect();
    let r = w
        .get(
            &format!("/v1/cosmetics/users?platform=twitch&ids={}", many.join(",")),
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        code(&w.gql(None, LOOKUP, json!({ "ids": many })).await),
        "too_many"
    );

    // A blocked account shows nothing.
    let mut conn = w.db.conn().await;
    accounts::set_blocked(&mut conn, a.id, true).await.unwrap();
    drop(conn);
    let r = w.gql(None, LOOKUP, json!({ "ids": ["41", "42"] })).await;
    assert_eq!(r["data"]["userCosmetics"].as_array().unwrap().len(), 1);
    // And can't be granted anything.
    assert_eq!(
        code(&w.grant(&owner, &a, "PAINT", &paint).await),
        "not_found"
    );
    w.db.close().await;
}

#[tokio::test]
async fn known_pictures_whose_original_is_gone_are_stored_and_made_again() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    // A finished picture, then the storage moved and took everything with it.
    let id = w.picture(&owner, "badge", 72).await;
    for key in w.store.keys() {
        w.store.delete(&key).await.unwrap();
    }
    // The same bytes again: the same picture, not ready, its original back and a new job queued.
    let r = w.upload(&owner, "badge", &png(72, 72)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(r.body["id"], id.as_str());
    assert_eq!(r.body["ready"], false);
    assert!(
        w.store
            .keys()
            .iter()
            .any(|k| k.starts_with("originals/cosmetics/"))
    );
    let mut conn = w.db.conn().await;
    let queued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'cosmetic.transcode'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(queued, 2);
    // A picture whose original is still there stays as it was.
    w.finish(&id).await;
    drop(conn);
    let same = w.upload(&owner, "badge", &png(72, 72)).await;
    assert_eq!(same.body["ready"], true, "{}", same.body);
}

/// A 16-bit RGBA PNG of noise: it doesn't compress, so it is about `side² × 8` bytes.
fn noise_png(side: u32) -> Vec<u8> {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as u16
    };
    let picture: image::ImageBuffer<Rgba<u16>, Vec<u16>> =
        image::ImageBuffer::from_fn(side, side, |_, _| Rgba([next(), next(), next(), 65535]));
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn gif(side: u32, frames: u32, delay_ms: u32) -> Vec<u8> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Infinite).unwrap();
        for i in 0..frames {
            let frame = RgbaImage::from_fn(side, side, |x, y| {
                Rgba([(x * 3) as u8, (y * 3) as u8, (i * 2) as u8, 255])
            });
            enc.encode_frame(Frame::from_parts(
                frame,
                0,
                0,
                Delay::from_numer_denom_ms(delay_ms, 1),
            ))
            .unwrap();
        }
    }
    out
}

fn jpeg(side: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(RgbaImage::from_fn(side, side, |x, y| {
        Rgba([x as u8, y as u8, 40, 255])
    }))
    .to_rgb8()
    .write_to(&mut out, ImageFormat::Jpeg)
    .unwrap();
    out.into_inner()
}

const REMAKE: &str = "mutation($id: String!) { remakeCosmeticImage(id: $id) { id ready } }";

impl World {
    /// What the worker records for a badge made on the size ladder.
    async fn finish_ladder(&self, image_id: &str) {
        let files: Vec<Value> = [
            ("1x", 1, 18),
            ("2x", 2, 36),
            ("4x", 4, 72),
            ("128", 7, 128),
            ("256", 14, 256),
            ("512", 28, 512),
            ("original", 4, 72),
        ]
        .iter()
        .map(|(stem, scale, px)| {
            json!({ "name": format!("{stem}.webp"), "format": "webp", "scale": scale, "width": px, "height": px, "size": 100, "is_static": false })
        })
        .collect();
        let mut conn = self.db.conn().await;
        cosmetics::set_image_variants(&mut conn, ids::from_text(image_id).unwrap(), &json!(files))
            .await
            .unwrap();
    }

    async fn transcode_jobs(&self) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'cosmetic.transcode'")
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }
}

/// The most bytes a badge file may have.
const BADGE_MAX: usize = 24 * 1024 * 1024;

#[tokio::test]
async fn badge_pictures_follow_the_badge_upload_rules() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;

    // Up to 24 MB for a badge, 8 MB for a paint.
    let big = noise_png(900);
    assert!(big.len() > 5 * 1024 * 1024 && big.len() < 8 * 1024 * 1024);
    let r = w.upload(&owner, "badge", &big).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    let r = w.upload(&owner, "paint", &big).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    let bigger = noise_png(1060);
    assert!(bigger.len() > 8 * 1024 * 1024);
    let r = w.upload(&owner, "badge", &bigger).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(r.body["limits_used"]["max_bytes"], BADGE_MAX, "{}", r.body);
    // 24 MB exactly passes (what follows the picture in the file is ignored), a byte more doesn't,
    // nor does a file far over it.
    let mut full = bigger;
    full.resize(BADGE_MAX, 0);
    let r = w.upload(&owner, "badge", &full).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    let r = w.upload(&owner, "paint", &full).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(r.body["message"], "File exceeds the 8 MB upload limit.");
    for over in [BADGE_MAX + 1, 40 * 1024 * 1024] {
        full.resize(over, 0);
        let r = w.upload(&owner, "badge", &full).await;
        assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
        assert_eq!(r.body["error"], "too_large");
        assert_eq!(r.body["message"], "File exceeds the 24 MB upload limit.");
    }

    // JPEG is a badge picture too; still square and at least 72 px.
    let r = w.upload(&owner, "badge", &jpeg(96)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(
        w.upload(&owner, "badge", &jpeg(64)).await.body["error"],
        "bad_dimensions"
    );

    // Animated: at most 500 frames and 10 seconds (500 exactly is tested in the media crate; a
    // short animation keeps this quick, and the 501st frame is refused before any work).
    let r = w.upload(&owner, "badge", &gif(72, 30, 20)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(r.body["animated"], true);
    let r = w.upload(&owner, "badge", &gif(72, 501, 20)).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(
        r.body["message"],
        "Animation exceeds the limit of 500 frames."
    );
    let r = w.upload(&owner, "badge", &gif(72, 6, 2000)).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(
        r.body["message"],
        "Animation exceeds the maximum duration of 10 seconds."
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_512_badge_is_stored_as_uploaded_and_a_bigger_one_is_kept_for_the_worker() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;

    // 512×512 is stored as it was sent: its record says 512, the original bytes are untouched
    // (the worker then makes the ladder and an `original` file at 512).
    let file = png(512, 512);
    let r = w.upload(&owner, "badge", &file).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(
        (r.body["width"].as_u64(), r.body["height"].as_u64()),
        (Some(512), Some(512))
    );
    assert!(
        w.store
            .keys()
            .iter()
            .any(|k| k.starts_with("originals/cosmetics/")),
        "the original is stored"
    );
    // The size ladder is still what the picture is made at.
    assert_eq!(
        cyex_tv_media::encode::Profile::BADGE.stems(),
        ["1x", "2x", "4x", "128", "256", "512", "original"]
    );
    // A smaller one is its own size too (the worker doesn't scale it up).
    let r = w.upload(&owner, "badge", &png(300, 300)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(r.body["width"], 300);
    // Over 512 is accepted as before; the worker fits its original to 512.
    let r = w.upload(&owner, "badge", &png(1024, 1024)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    w.db.close().await;
}

#[tokio::test]
async fn paint_pictures_follow_the_badge_upload_rules_and_their_own_shape() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;

    // Over 8 MB is refused, with the readable message.
    let over = noise_png(1060);
    assert!(over.len() > 8 * 1024 * 1024);
    let r = w.upload(&owner, "paint", &over).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(r.body["error"], "too_large");
    assert_eq!(r.body["message"], "File exceeds the 8 MB upload limit.");

    // JPEG is a paint picture too.
    let r = w.upload(&owner, "paint", &jpeg(96)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);

    // Animated: at most 500 frames, 10 seconds, as for badges.
    let r = w.upload(&owner, "paint", &gif(72, 30, 20)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    assert_eq!(r.body["animated"], true);
    let r = w.upload(&owner, "paint", &gif(72, 501, 20)).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(
        r.body["message"],
        "Animation exceeds the limit of 500 frames."
    );
    let r = w.upload(&owner, "paint", &gif(72, 6, 2000)).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", r.body);
    assert_eq!(
        r.body["message"],
        "Animation exceeds the maximum duration of 10 seconds."
    );

    // Paint's own shape: at least 64 px tall, at most 8:1.
    let r = w.upload(&owner, "paint", &png(512, 64)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    let r = w.upload(&owner, "paint", &png(2048, 256)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    let r = w.upload(&owner, "paint", &png(200, 63)).await;
    assert_eq!(r.body["error"], "bad_dimensions", "{}", r.body);
    assert_eq!(
        r.body["message"],
        "Paint pictures must be at least 64 px tall."
    );
    let r = w.upload(&owner, "paint", &png(520, 64)).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.body);
    assert_eq!(r.body["error"], "bad_dimensions");
    assert_eq!(
        r.body["message"],
        "Paint pictures can be at most 8 times as wide as they are tall (8:1)."
    );
    w.db.close().await;
}

#[tokio::test]
async fn badges_made_before_the_ladder_are_made_again() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let nobody = w.user("11").await;
    // Made with 1x, 2x and 4x only (`finish`): the same bytes again queue the larger sizes.
    let id = w.picture(&owner, "badge", 80).await;
    let before = w.transcode_jobs().await;
    let r = w.upload(&owner, "badge", &png(80, 80)).await;
    assert_eq!(r.body["id"], id.as_str());
    assert_eq!(r.body["ready"], true, "its files stay in use meanwhile");
    assert_eq!(w.transcode_jobs().await, before + 1);
    // Made on the ladder: nothing to do.
    w.finish_ladder(&id).await;
    w.upload(&owner, "badge", &png(80, 80)).await;
    assert_eq!(w.transcode_jobs().await, before + 1);

    // Staff can ask for it outright, audited; others can't.
    assert_eq!(
        code(&w.gql(Some(&nobody), REMAKE, json!({ "id": id })).await),
        "forbidden"
    );
    let r = w.gql(Some(&owner), REMAKE, json!({ "id": id })).await;
    assert_eq!(r["data"]["remakeCosmeticImage"]["id"], id.as_str(), "{r}");
    assert_eq!(r["data"]["remakeCosmeticImage"]["ready"], true);
    assert_eq!(w.transcode_jobs().await, before + 2);
    assert!(
        w.audit_actions()
            .await
            .contains(&"cosmetic_image.remade".to_owned())
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&owner),
                REMAKE,
                json!({ "id": ids::to_text(ids::new_id()) })
            )
            .await
        ),
        "not_found"
    );
    // A paint made before the 512 px size is made again the same way.
    let paint = w.picture(&owner, "paint", 128).await;
    let before = w.transcode_jobs().await;
    let r = w.upload(&owner, "paint", &png(512, 128)).await;
    assert_eq!(r.body["id"], paint.as_str());
    assert_eq!(r.body["ready"], true, "its files stay in use meanwhile");
    assert_eq!(w.transcode_jobs().await, before + 1);
    let r = w.gql(Some(&owner), REMAKE, json!({ "id": paint })).await;
    assert_eq!(
        r["data"]["remakeCosmeticImage"]["id"],
        paint.as_str(),
        "{r}"
    );
    assert_eq!(w.transcode_jobs().await, before + 2);
    // The original gone: say so, queue nothing.
    for key in w.store.keys() {
        w.store.delete(&key).await.unwrap();
    }
    assert_eq!(
        code(&w.gql(Some(&owner), REMAKE, json!({ "id": id })).await),
        "original_missing"
    );
    assert_eq!(w.transcode_jobs().await, before + 2);
    w.db.close().await;
}

#[tokio::test]
async fn cosmetics_delete_only_deletes() {
    let Some(w) = World::new().await else {
        return;
    };
    let maker = w.staff("1401", &["cosmetics.manage"]).await;
    let deleter = w.staff("1402", &["cosmetics.delete"]).await;
    let paint = w.paint(&maker, "To delete").await;

    // Only cosmetics.delete: can't make or change a paint ...
    assert_eq!(
        code(
            &w.gql(
                Some(&deleter),
                CREATE_PAINT,
                json!({ "p": gradient("Nope") })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&deleter),
                UPDATE_PAINT,
                json!({ "id": paint, "p": gradient("Nope") })
            )
            .await
        ),
        "forbidden"
    );
    // ... but deletes one.
    let r = w
        .gql(Some(&deleter), DELETE_PAINT, json!({ "id": paint }))
        .await;
    assert_eq!(r["data"]["deletePaint"], true, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn anyone_sees_what_an_account_owns_and_grant_staff_pick_for_it() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("31").await;
    let stranger = w.user("32").await;
    let granter = w.staff("33", &["cosmetics.grant"]).await;
    let first = w.badge(&owner, "First").await;
    let second = w.badge(&owner, "Second").await;
    let paint = w.paint(&owner, "Shine").await;
    for (kind, id) in [("BADGE", &first), ("BADGE", &second), ("PAINT", &paint)] {
        w.grant(&owner, &fan, kind, id).await;
    }

    // Every owned badge and paint, for anyone, signed in or not.
    const COLLECTION: &str = "query($a: String!) {
        cosmeticCollection(accountId: $a) { accountId badges { id } paints { id } }
    }";
    for viewer in [None, Some(&stranger)] {
        let r = w.gql(viewer, COLLECTION, json!({ "a": fan.tid() })).await;
        let c = &r["data"]["cosmeticCollection"];
        let mut badges: Vec<&str> = c["badges"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|b| b["id"].as_str().unwrap())
            .collect();
        badges.sort_unstable();
        let mut want = vec![first.as_str(), second.as_str()];
        want.sort_unstable();
        assert_eq!(badges, want, "{r}");
        assert_eq!(c["paints"][0]["id"], paint.as_str(), "{r}");
        // Asked with the legacy ULID, answered with the account's public ID.
        assert_eq!(c["accountId"], w.db.public(fan.id).await.as_str(), "{r}");
    }
    // A blocked account's profile is gone, and with it what it owns.
    for blocked in [true, false] {
        let mut conn = w.db.conn().await;
        let hold = cyex_tv_db::accounts::Hold::Account;
        cyex_tv_db::accounts::set_hold(&mut conn, fan.id, hold, blocked, None)
            .await
            .unwrap();
        drop(conn);
        let r = w.gql(None, COLLECTION, json!({ "a": fan.tid() })).await;
        let badges = &r["data"]["cosmeticCollection"]["badges"];
        assert_eq!(
            badges.as_array().map(Vec::len),
            Some(if blocked { 0 } else { 2 }),
            "{r}"
        );
    }

    // A stranger can't read the private view or pick; staff with cosmetics.grant can do both.
    let r = w
        .gql(Some(&stranger), MINE, json!({ "a": fan.tid() }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(
            Some(&stranger),
            SELECT_BADGE,
            json!({ "b": second, "o": fan.tid() }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&granter), MINE, json!({ "a": fan.tid() })).await;
    assert_eq!(
        r["data"]["myCosmetics"]["account"]["id"],
        w.db.public(fan.id).await.as_str(),
        "{r}"
    );
    let r = w
        .gql(
            Some(&granter),
            SELECT_BADGE,
            json!({ "b": second, "o": fan.tid() }),
        )
        .await;
    assert_eq!(
        r["data"]["selectCosmetics"]["badgeId"],
        second.as_str(),
        "{r}"
    );
    // Still only what the account owns.
    let other = w.badge(&owner, "NotTheirs").await;
    let r = w
        .gql(
            Some(&granter),
            SELECT_BADGE,
            json!({ "b": other, "o": fan.tid() }),
        )
        .await;
    assert_eq!(code(&r), "not_owned", "{r}");
}

/// Staff who may give cosmetics can't give them to themselves; the owner can.
#[tokio::test]
async fn nobody_but_the_owner_gives_themselves_a_cosmetic() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let granter = w
        .staff("41", &["cosmetics.grant", "cosmetics.grant_all"])
        .await;
    let badge = w.badge(&owner, "Nice").await;
    let all = |who: &User, on: bool| json!({ "a": who.tid(), "e": on });
    let r = w.grant(&granter, &granter, "BADGE", &badge).await;
    assert_eq!(code(&r), "own_account", "{r}");
    let r = w.gql(Some(&granter), SET_ALL, all(&granter, true)).await;
    assert_eq!(code(&r), "own_account", "{r}");
    // Giving it up is always fine.
    let r = w.gql(Some(&granter), SET_ALL, all(&granter, false)).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.grant(&owner, &owner, "BADGE", &badge).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&owner), SET_ALL, all(&owner, true)).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

/// Turning "all cosmetics" off tells the account when that changed what it shows: a badge it
/// loses, or one it keeps and can't show without the flag. Its own switch tells nobody.
#[tokio::test]
async fn whoever_loses_what_they_show_with_all_cosmetics_is_told() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let staff = w.staff("961", &["cosmetics.grant_all"]).await;
    let fan = w.user("962").await;
    let crest = w.badge(&owner, "Crest").await;
    let locked = w.badge(&owner, "Locked").await;
    let r = w
        .gql(
            Some(&owner),
            "mutation($id: String!) { setCosmeticRequiresSubscription(kind: BADGE, id: $id, required: true) }",
            json!({ "id": locked }),
        )
        .await;
    assert_eq!(r["data"]["setCosmeticRequiresSubscription"], true, "{r}");
    w.grant(&owner, &fan, "BADGE", &locked).await;
    let told = async |who: &User| -> Vec<Value> {
        let mut conn = w.db.conn().await;
        cyex_tv_db::notifications::all_for(&mut conn, who.id)
            .await
            .unwrap()
            .into_iter()
            .filter(|n| n.kind == "account.cosmetics_changed")
            .map(|n| n.payload)
            .collect()
    };
    let set = |who: &User, on: bool| json!({ "a": who.tid(), "e": on });

    // Showing nothing, there is nothing to tell.
    for on in [true, false] {
        let r = w.gql(Some(&staff), SET_ALL, set(&fan, on)).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    assert!(told(&fan).await.is_empty());

    for (n, badge) in [&crest, &locked].into_iter().enumerate() {
        w.gql(Some(&staff), SET_ALL, set(&fan, true)).await;
        let r = w.gql(Some(&fan), SELECT_BADGE, json!({ "b": badge })).await;
        assert_eq!(
            r["data"]["selectCosmetics"]["badgeId"],
            badge.as_str(),
            "{r}"
        );
        let r = w.gql(Some(&staff), SET_ALL, set(&fan, false)).await;
        assert_eq!(r["data"]["setAllCosmetics"]["enabled"], false, "{r}");
        let notes = told(&fan).await;
        assert_eq!(notes.len(), n + 1, "{notes:?}");
        assert!(
            notes
                .iter()
                .all(|p| *p == json!({ "badge_id": null, "paint_id": null, "font_id": null })),
            "{notes:?}"
        );
    }

    // The owner's own.
    w.gql(Some(&owner), SET_ALL, set(&owner, true)).await;
    let r = w
        .gql(Some(&owner), SELECT_BADGE, json!({ "b": crest }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&owner), SET_ALL, set(&owner, false)).await;
    assert_eq!(r["data"]["setAllCosmetics"]["enabled"], false, "{r}");
    assert!(told(&owner).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn staff_change_cosmetics_only_of_accounts_below_them() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let staff = w
        .staff("951", &["cosmetics.grant", "cosmetics.grant_all"])
        .await;
    let peer = w.staff("952", &["emotes.review"]).await;
    let fan = w.user("953").await;
    let first = w.badge(&owner, "First").await;
    let second = w.badge(&owner, "Second").await;
    for who in [&owner, &staff, &peer, &fan] {
        for id in [&first, &second] {
            w.grant(&owner, who, "BADGE", id).await;
        }
    }
    let revoke = |who: &User| json!({ "a": who.tid(), "k": "BADGE", "c": first });
    let all = |who: &User| json!({ "a": who.tid(), "e": true });
    let pick = |who: &User| json!({ "b": second, "o": who.tid() });

    // The owners' and an equal's are out of reach, whichever way.
    for (who, refusal) in [(&owner, "owner_protected"), (&peer, "not_below_you")] {
        for (document, vars) in [
            (REVOKE, revoke(who)),
            (SET_ALL, all(who)),
            (SELECT_BADGE, pick(who)),
        ] {
            let r = w.gql(Some(&staff), document, vars).await;
            assert_eq!(code(&r), refusal, "{document}: {r}");
        }
    }
    // Below them, and themselves.
    for who in [&fan, &staff] {
        for (document, vars) in [(SELECT_BADGE, pick(who)), (REVOKE, revoke(who))] {
            let r = w.gql(Some(&staff), document, vars).await;
            assert!(r["errors"].is_null(), "{document}: {r}");
        }
    }
    let r = w.gql(Some(&staff), SET_ALL, all(&fan)).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&staff), SET_ALL, all(&staff)).await;
    assert_eq!(code(&r), "own_account", "{r}");
    // The owner reaches everyone.
    let r = w.gql(Some(&owner), REVOKE, revoke(&peer)).await;
    assert_eq!(r["data"]["revokeCosmetic"], true, "{r}");

    // The pick for someone else is the staff member's in the log, and that account hears of it.
    let mut conn = w.db.conn().await;
    let via: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT after_json ->> 'via' FROM audit_log WHERE action = 'cosmetics.selected' ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(via, [Some("cosmetics.grant".to_owned()), None]);
    for (who, told) in [(&fan, 1), (&staff, 0)] {
        let notes = cyex_tv_db::notifications::all_for(&mut conn, who.id)
            .await
            .unwrap();
        let picks: Vec<_> = notes
            .iter()
            .filter(|n| n.kind == "account.cosmetics_changed")
            .collect();
        assert_eq!(picks.len(), told);
        assert!(
            picks
                .iter()
                .all(|n| n.payload["badge_id"] == second.as_str())
        );
    }
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_badge_without_a_tooltip_uses_its_name() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let image = w.picture(&owner, "badge", 80).await;
    let r = w
        .gql(
            Some(&owner),
            CREATE_BADGE,
            json!({ "n": "Plain", "t": "  ", "i": image }),
        )
        .await;
    assert_eq!(r["data"]["createBadge"]["tooltip"], "Plain", "{r}");
    let id = r["data"]["createBadge"]["id"].as_str().unwrap().to_owned();
    // Left out entirely works too.
    let image = w.picture(&owner, "badge", 81).await;
    let r = w
        .gql(
            Some(&owner),
            "mutation($i: String!) { createBadge(input: { name: \"NoTip\", imageId: $i }) { tooltip } }",
            json!({ "i": image }),
        )
        .await;
    assert_eq!(r["data"]["createBadge"]["tooltip"], "NoTip", "{r}");
    // Emptied on an edit: the (new) name.
    let r = w
        .gql(
            Some(&owner),
            "mutation($id: String!) { updateBadge(id: $id, input: { name: \"Renamed\", tooltip: \"\" }) { tooltip } }",
            json!({ "id": id }),
        )
        .await;
    assert_eq!(r["data"]["updateBadge"]["tooltip"], "Renamed", "{r}");
}

#[tokio::test]
async fn the_paint_generator_history_is_kept_per_account() {
    let Some(w) = World::new().await else {
        return;
    };
    let maker = w.staff("960", &["cosmetics.manage"]).await;
    let other = w.staff("961", &["cosmetics.manage"]).await;
    let viewer = w.user("962").await;
    const READ: &str = "{ paintStudioHistory }";
    const SAVE: &str = "mutation($h: String!) { savePaintStudioHistory(history: $h) }";

    // None yet: an empty list.
    let r = w.gql(Some(&maker), READ, json!({})).await;
    assert_eq!(r["data"]["paintStudioHistory"], "[]", "{r}");

    // Saved, read back as it was, and only for its own account.
    let list = json!([{ "seed": 12, "locked": true, "g": { "type": "static" } }, { "seed": 7 }]);
    let r = w
        .gql(Some(&maker), SAVE, json!({ "h": list.to_string() }))
        .await;
    assert_eq!(r["data"]["savePaintStudioHistory"], true, "{r}");
    let r = w.gql(Some(&maker), READ, json!({})).await;
    let back: Value =
        serde_json::from_str(r["data"]["paintStudioHistory"].as_str().unwrap()).unwrap();
    assert_eq!(back, list);
    let r = w.gql(Some(&other), READ, json!({})).await;
    assert_eq!(r["data"]["paintStudioHistory"], "[]", "{r}");

    // Saving again replaces it.
    let r = w.gql(Some(&maker), SAVE, json!({ "h": "[]" })).await;
    assert_eq!(r["data"]["savePaintStudioHistory"], true, "{r}");
    let r = w.gql(Some(&maker), READ, json!({})).await;
    assert_eq!(r["data"]["paintStudioHistory"], "[]", "{r}");

    // Not a list of objects: refused, and nothing changes.
    let r = w.gql(Some(&maker), SAVE, json!({ "h": "{\"x\":1}" })).await;
    assert_eq!(code(&r), "bad_studio_history", "{r}");

    // Without cosmetics.manage: no history either way.
    let r = w.gql(Some(&viewer), READ, json!({})).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&viewer), SAVE, json!({ "h": "[]" })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(None, READ, json!({})).await;
    assert!(
        r["data"].is_null() || r["data"]["paintStudioHistory"].is_null(),
        "{r}"
    );
}

#[tokio::test]
async fn badges_and_paints_have_a_permission_each() {
    let Some(w) = World::new().await else {
        return;
    };
    let badges = w.staff("2901", &["cosmetics.badges"]).await;
    let paints = w.staff("2902", &["cosmetics.paints"]).await;

    // Each makes its own kind, picture included ...
    w.badge(&badges, "Made by badges").await;
    let paint = w.paint(&paints, "Made by paints").await;
    // ... not the other, and neither deletes.
    let r = w
        .gql(
            Some(&badges),
            CREATE_PAINT,
            json!({ "p": gradient("Nope") }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(
            Some(&badges),
            UPDATE_PAINT,
            json!({ "id": paint, "p": gradient("Nope") }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(Some(&paints), DELETE_PAINT, json!({ "id": paint }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let file = png(128, 128);
    assert_eq!(
        w.upload(&paints, "badge", &file).await.status,
        StatusCode::FORBIDDEN
    );
    w.db.close().await;
}

/// The badge in each `user.cosmetics_updated` on a user's topic after the event `after`.
async fn told(w: &World, topic: &str, after: i64) -> Vec<Value> {
    w.events()
        .await
        .into_iter()
        .filter(|e| e.id > after && e.event_type == "user.cosmetics_updated")
        .filter(|e| e.topics.iter().any(|t| t == topic))
        .map(|e| e.payload["badge_id"].clone())
        .collect()
}

async fn last_event(w: &World) -> i64 {
    w.events().await.last().map_or(0, |e| e.id)
}

/// Whatever ends or brings back what an account may show is told to chat, and never more than it
/// may show.
#[tokio::test]
async fn chat_hears_when_an_account_stops_and_starts_showing() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("61").await;
    let badge = w.badge(&owner, "Worn").await;
    w.grant(&owner, &fan, "BADGE", &badge).await;
    w.gql(Some(&fan), SELECT_BADGE, json!({ "b": badge })).await;
    let topic = "user:twitch:61";
    let block = "mutation($a: String!, $b: Boolean) { restrictAccount(accountId: $a, blocked: $b) { blocked } }";

    let from = last_event(&w).await;
    for on in [true, false] {
        let r = w
            .gql(Some(&owner), block, json!({ "a": fan.tid(), "b": on }))
            .await;
        assert_eq!(r["data"]["restrictAccount"]["blocked"], on, "{r}");
    }
    assert_eq!(told(&w, topic, from).await, [Value::Null, json!(badge)]);

    // Deleted while it could show the badge, restored when it no longer can.
    let from = last_event(&w).await;
    let mut conn = w.db.conn().await;
    let later = chrono::Utc::now() + Duration::days(7);
    assert!(
        privacy::schedule_erase(&mut conn, fan.id, later)
            .await
            .unwrap()
    );
    sqlx::query("UPDATE badges SET requires_subscription = true")
        .execute(&mut *conn)
        .await
        .unwrap();
    assert!(privacy::restore(&mut conn, fan.id).await.unwrap());
    drop(conn);
    let after = told(&w, topic, from).await;
    assert!(!after.is_empty());
    assert!(after.iter().all(Value::is_null), "{after:?}");
    w.db.close().await;
}

/// One account switching its badge as fast as it can reaches chat only so often.
#[tokio::test]
async fn switching_back_and_forth_is_held_back() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("62").await;
    let badge = w.badge(&owner, "Flicker").await;
    w.grant(&owner, &fan, "BADGE", &badge).await;
    let from = last_event(&w).await;
    let started = std::time::Instant::now();
    let mut refused = 0;
    for n in 0..80 {
        let pick = (n % 2 == 0).then_some(&badge);
        let r = w.gql(Some(&fan), SELECT_BADGE, json!({ "b": pick })).await;
        if code(&r) == "rate_limited" {
            refused += 1;
        }
    }
    // One more is let through every two seconds.
    let most = 31 + started.elapsed().as_secs() / 2;
    let sent = told(&w, "user:twitch:62", from).await.len() as u64;
    assert!((30..=most).contains(&sent), "{sent} of at most {most}");
    assert!(refused > 0);
    w.db.close().await;
}

/// With the cache on, a lookup after the event has the new badge.
#[tokio::test]
async fn a_kept_look_goes_with_the_change() {
    let hub = Hub::new();
    let fed = hub.clone();
    let Some(w) = World::with_state(|mut state| {
        state.hub = fed;
        state.with_read_cache(std::time::Duration::from_secs(60))
    })
    .await
    else {
        return;
    };
    let owner = w.user(OWNER).await;
    let fan = w.user("63").await;
    let badge = w.badge(&owner, "Kept").await;
    w.grant(&owner, &fan, "BADGE", &badge).await;
    let mut feeder = Feeder::new(last_event(&w).await);
    let path = "/v1/cosmetics/users?platform=twitch&ids=63";
    assert_eq!(w.get(path, None).await.body["users"], json!([]));
    w.gql(Some(&fan), SELECT_BADGE, json!({ "b": badge })).await;
    feeder.tick(&w.db.pool, &hub).await.unwrap();
    let r = w.get(path, None).await;
    assert_eq!(r.body["users"][0]["badge_id"], badge.as_str(), "{}", r.body);
    w.db.close().await;
}
