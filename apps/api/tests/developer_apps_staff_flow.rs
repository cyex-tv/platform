//! Developer apps for staff (ADR 0100): who sees and changes them, what revoking and taking a
//! scope does to the sign-ins there are, that the app's owner can't undo either, and the usage
//! counts. Through the real router against a real Postgres; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, app, cookies, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{privacy, roles};
use cyex_tv_shared::model::Platform;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const OWNER: &str = "3000";

struct User {
    id: Uuid,
    site: String,
}

struct World {
    db: TestDb,
    state: AppState,
    app: Router,
}

const ME: &str = "{ me { id } }";
const SELECT: &str = "mutation { selectCosmetics(paintId: null) { paintId } }";
const REMOVE: &str = "mutation { removeSetEmote(setId: \"1\", emoteId: \"1\") }";
const MY_APPS: &str = "{ myApps { id name scopes revokedAt revokedReason blockedScopes } }";
const CREATE: &str = "mutation($i: DeveloperAppInput!) { createApp(input: $i) { id clientId } }";
const UPDATE: &str =
    "mutation($id: String!, $i: DeveloperAppInput!) { updateApp(id: $id, input: $i) { scopes } }";
const DELETE: &str = "mutation($id: String!) { deleteApp(id: $id) }";
const LIST: &str = "query($f: DeveloperAppFilter, $s: DeveloperAppSort! = NEWEST) {
    developerApps(filter: $f, sort: $s) { total items { name status users owner { displayName } } }
}";
const ONE: &str = "query($id: String!) { developerApp(id: $id) {
    name status scopes blockedScopes users lastUsedAt revokedReason revokedBy { displayName }
} }";
const STATS: &str = "query($id: String!) { developerAppStats(id: $id, days: 7) {
    users sessions activeWeek activeMonth countedFrom
    days { day requests signIns refused } scopes { scope users uses }
} }";
const REVOKE: &str = "mutation($id: String!, $r: String) {
    revokeDeveloperApp(id: $id, reason: $r) { status revokedReason users }
}";
const RESTORE: &str = "mutation($id: String!) { restoreDeveloperApp(id: $id) { status } }";
const SCOPES: &str = "mutation($id: String!, $s: [String!]!) {
    setDeveloperAppScopes(id: $id, scopes: $s) { scopes blockedScopes }
}";

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

#[track_caller]
fn ok(r: Value) -> Value {
    assert!(r["errors"].is_null(), "{r}");
    r["data"].clone()
}

fn form(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

fn input(name: &str, scopes: &[&str]) -> Value {
    json!({ "name": name, "scopes": scopes, "deviceSignIn": true })
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|name| {
            (name == "CYEX_TV_OWNER_IDS").then(|| format!("twitch:{OWNER}"))
        })
        .unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()));
        Some(Self {
            app: cyex_tv_api::app(state.clone()),
            state,
            db,
        })
    }

    /// `user<id>` with a website session, and a role of their own with `permissions` if any.
    async fn user(&self, twitch_id: &str, position: i32, permissions: &[&str]) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let id = accounts::sign_in(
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
        .unwrap()
        .account
        .id;
        let site = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&site),
            id,
            SessionKind::Site,
            Duration::days(30),
        )
        .await
        .unwrap();
        if !permissions.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("role{twitch_id}"),
                    description: None,
                    position,
                    permissions,
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::assign(&mut conn, id, role.id, None).await.unwrap();
        }
        User { id, site }
    }

    async fn send(&self, request: Request<Body>) -> Value {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    async fn gql(&self, bearer: &str, query: &str) -> Value {
        self.send(
            Request::post("/v1/gql")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {bearer}"))
                .body(Body::from(json!({ "query": query }).to_string()))
                .unwrap(),
        )
        .await
    }

    /// As the website: the cookie session and the site's `Origin`.
    async fn site(&self, user: &User, query: &str, variables: Value) -> Value {
        self.send(
            Request::post("/v1/gql")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, user.site))
                .body(Body::from(
                    json!({ "query": query, "variables": variables }).to_string(),
                ))
                .unwrap(),
        )
        .await
    }

    /// The ID and client ID of a new app.
    async fn app(&self, user: &User, name: &str, scopes: &[&str]) -> (String, String) {
        let r = ok(self
            .site(user, CREATE, json!({ "i": input(name, scopes) }))
            .await);
        let text = |key: &str| r["createApp"][key].as_str().unwrap().to_owned();
        (text("id"), text("clientId"))
    }

    async fn post_form(&self, path: &str, pairs: &[(&str, &str)]) -> Value {
        self.send(
            Request::post(path)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(form(pairs)))
                .unwrap(),
        )
        .await
    }

    async fn device(&self, client: &str) -> Value {
        self.post_form("/v1/auth/app/device", &[("client_id", client)])
            .await
    }

    async fn poll(&self, client: &str, device: &Value) -> Value {
        self.post_form(
            "/v1/auth/app/token",
            &[
                ("grant_type", DEVICE_GRANT),
                ("client_id", client),
                ("device_code", device["device_code"].as_str().unwrap()),
            ],
        )
        .await
    }

    async fn approve(&self, user: &User, device: &Value) -> Value {
        let all: Vec<&str> = app::SCOPES.iter().map(|s| s.id).collect();
        self.send(
            Request::post("/v1/auth/app/device/approve")
                .header("content-type", "application/json")
                .header("origin", SITE)
                .header("cookie", format!("{}={}", cookies::SESSION, user.site))
                .body(Body::from(
                    json!({ "userCode": device["user_code"], "scopes": all, "allow": true })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
    }

    /// Signs `user` in with the app: the access and the refresh token.
    async fn sign_in(&self, client: &str, user: &User) -> (String, String) {
        let d = self.device(client).await;
        self.approve(user, &d).await;
        let t = self.poll(client, &d).await;
        let text = |key: &str| {
            t[key]
                .as_str()
                .unwrap_or_else(|| panic!("no {key}: {t}"))
                .to_owned()
        };
        (text("access_token"), text("refresh_token"))
    }

    /// How many people are signed in with the app.
    async fn sessions_of(&self, client: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM sessions WHERE app_client_id = $1 AND expires_at > now()",
        )
        .bind(client)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// The payloads of an account's notifications of one kind, oldest first.
    async fn notes(&self, user: &User, kind: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload FROM notifications WHERE account_id = $1 AND kind = $2
             ORDER BY created_at, id",
        )
        .bind(user.id)
        .bind(kind)
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    async fn audited(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT action FROM audit_log WHERE target_kind = 'developer_app' AND action LIKE 'developer_app.%'
             ORDER BY created_at, id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn each_permission_opens_only_its_own_part() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("3001", 0, &[]).await;
    let viewer = w.user("3002", 10, &["apps.view"]).await;
    let scoper = w.user("3003", 10, &["apps.scopes"]).await;
    let revoker = w.user("3004", 10, &["apps.revoke"]).await;
    let other = w.user("3005", 10, &["users.block"]).await;
    let (id, _) = w
        .app(&dev, "Deck tool", &["sets.emotes", "cosmetics.select"])
        .await;
    let of = json!({ "id": id });
    let set = json!({ "id": id, "s": ["sets.emotes"] });

    for see in [LIST, ONE, STATS] {
        for staff in [&viewer, &scoper, &revoker] {
            ok(w.site(staff, see, of.clone()).await);
        }
        for none in [&other, &dev] {
            assert_eq!(code(&w.site(none, see, of.clone()).await), "forbidden");
        }
    }
    for staff in [&viewer, &revoker, &other, &dev] {
        assert_eq!(code(&w.site(staff, SCOPES, set.clone()).await), "forbidden");
    }
    for change in [REVOKE, RESTORE] {
        for staff in [&viewer, &scoper, &other, &dev] {
            assert_eq!(code(&w.site(staff, change, of.clone()).await), "forbidden");
        }
    }
    assert!(w.audited().await.is_empty());
    ok(w.site(&scoper, SCOPES, set).await);
    ok(w.site(&revoker, REVOKE, of).await);
    w.db.close().await;
}

#[tokio::test]
async fn staff_cannot_act_on_their_own_app_or_one_above_them() {
    let Some(w) = World::new().await else { return };
    let owner = w.user(OWNER, 0, &[]).await;
    let all = &["apps.revoke", "apps.scopes"];
    let staff = w.user("3101", 10, all).await;
    let above = w.user("3102", 20, all).await;
    let (own, _) = w.app(&staff, "Mine", &["sets.emotes"]).await;
    let (higher, _) = w.app(&above, "Higher", &["sets.emotes"]).await;
    let (owners, _) = w.app(&owner, "Owned", &["sets.emotes"]).await;

    for (id, want) in [
        (&own, "own_app"),
        (&higher, "not_below_you"),
        (&owners, "owner_protected"),
    ] {
        for (query, vars) in [
            (REVOKE, json!({ "id": id })),
            (RESTORE, json!({ "id": id })),
            (SCOPES, json!({ "id": id, "s": ["cosmetics.select"] })),
        ] {
            let r = w.site(&staff, query, vars).await;
            assert_eq!(code(&r), want, "{r}");
        }
    }
    // An owner may, their own included.
    ok(w.site(&owner, REVOKE, json!({ "id": higher })).await);
    ok(w.site(&owner, REVOKE, json!({ "id": owners })).await);
    w.db.close().await;
}

#[tokio::test]
async fn revoking_ends_everything_at_once_and_stays_until_staff_restore() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("3201", 0, &[]).await;
    let fay = w.user("3202", 0, &[]).await;
    let staff = w.user("3203", 10, &["apps.revoke"]).await;
    let (id, client) = w.app(&dev, "Deck tool", &["cosmetics.select"]).await;
    let (other, other_client) = w.app(&dev, "Other", &["cosmetics.select"]).await;
    let (access, refresh) = w.sign_in(&client, &fay).await;
    let (kept, _) = w.sign_in(&other_client, &fay).await;
    // One waiting for an answer and one allowed but not picked up yet.
    let waiting = w.device(&client).await;
    let allowed = w.device(&client).await;
    w.approve(&fay, &allowed).await;

    let r = ok(w
        .site(&staff, REVOKE, json!({ "id": id, "r": "  Spams chats.  " }))
        .await);
    assert_eq!(
        r["revokeDeveloperApp"],
        json!({ "status": "REVOKED", "revokedReason": "Spams chats.", "users": 0 })
    );
    assert_eq!(code(&w.gql(&access, ME).await), "signed_out");
    assert_eq!(w.sessions_of(&client).await, 0);
    let refreshed = w
        .post_form(
            "/v1/auth/app/token",
            &[
                ("grant_type", "refresh_token"),
                ("client_id", &client),
                ("refresh_token", &refresh),
            ],
        )
        .await;
    assert!(refreshed["access_token"].is_null(), "{refreshed}");
    for d in [&waiting, &allowed] {
        assert!(w.poll(&client, d).await["access_token"].is_null());
    }
    assert!(w.device(&client).await["device_code"].is_null());
    // The owner's other app goes on.
    ok(w.gql(&kept, ME).await);

    // The owner sees why, and can't change it, delete it or start over.
    let mine = ok(w.site(&dev, MY_APPS, json!({})).await);
    let app = mine["myApps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id.as_str())
        .unwrap()
        .clone();
    assert!(app["revokedAt"].is_string());
    assert_eq!(app["revokedReason"], "Spams chats.");
    let edit = json!({ "id": id, "i": input("Deck tool", &["cosmetics.select"]) });
    assert_eq!(code(&w.site(&dev, UPDATE, edit).await), "app_revoked");
    assert_eq!(
        code(&w.site(&dev, DELETE, json!({ "id": id })).await),
        "app_revoked"
    );
    let again = json!({ "i": input("Deck tool 2", &["cosmetics.select"]) });
    assert_eq!(code(&w.site(&dev, CREATE, again).await), "app_revoked");
    assert_eq!(
        w.notes(&dev, "developer_app.revoked").await,
        [json!({ "name": "Deck tool", "reason": "Spams chats." })]
    );

    // Revoking it again changes nothing and tells nobody.
    ok(w.site(&staff, REVOKE, json!({ "id": id, "r": "Again" }))
        .await);
    assert_eq!(w.notes(&dev, "developer_app.revoked").await.len(), 1);

    let r = ok(w.site(&staff, RESTORE, json!({ "id": id })).await);
    assert_eq!(r["restoreDeveloperApp"]["status"], "ACTIVE");
    assert_eq!(code(&w.gql(&access, ME).await), "signed_out");
    let (back, _) = w.sign_in(&client, &fay).await;
    ok(w.gql(&back, ME).await);
    assert_eq!(
        w.audited().await,
        ["developer_app.revoked", "developer_app.restored"]
    );

    // Without a reason, none is made up.
    ok(w.site(&staff, REVOKE, json!({ "id": other, "r": " " }))
        .await);
    assert_eq!(
        w.notes(&dev, "developer_app.revoked").await[1],
        json!({ "name": "Other" })
    );
    w.db.close().await;
}

#[tokio::test]
async fn deleting_and_undoing_the_account_does_not_clear_a_revoke() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("3301", 0, &[]).await;
    let staff = w.user("3302", 10, &["apps.revoke"]).await;
    let (id, client) = w.app(&dev, "Deck tool", &["sets.emotes"]).await;
    w.app(&dev, "Fine", &["sets.emotes"]).await;
    ok(w.site(&staff, REVOKE, json!({ "id": id })).await);
    let mut conn = w.db.conn().await;
    privacy::schedule_erase(&mut conn, dev.id, chrono::Utc::now() + Duration::days(30))
        .await
        .unwrap();
    let left: Vec<String> =
        sqlx::query_scalar("SELECT client_id FROM developer_apps WHERE owner_id = $1")
            .bind(dev.id)
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(left, [client]);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_scope_taken_off_stops_at_once_and_one_added_needs_a_new_sign_in() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("3401", 0, &[]).await;
    let gus = w.user("3402", 0, &[]).await;
    let staff = w.user("3403", 10, &["apps.scopes"]).await;
    let both = ["sets.emotes", "cosmetics.select"];
    let (id, client) = w.app(&dev, "Deck tool", &both).await;
    let (other, _) = w.app(&dev, "Other", &["sets.emotes"]).await;
    let (access, _) = w.sign_in(&client, &gus).await;
    // Allowed before the change, picked up after it.
    let allowed = w.device(&client).await;
    w.approve(&gus, &allowed).await;
    ok(w.gql(&access, SELECT).await);

    let set = |scopes: &[&str]| json!({ "id": id, "s": scopes });
    for bad in [set(&[]), set(&["made.up"])] {
        assert_eq!(code(&w.site(&staff, SCOPES, bad).await), "bad_scopes");
    }
    let r = ok(w.site(&staff, SCOPES, set(&["sets.emotes"])).await);
    assert_eq!(
        r["setDeveloperAppScopes"],
        json!({ "scopes": ["sets.emotes"], "blockedScopes": ["cosmetics.select"] })
    );
    // Still signed in, without what was taken.
    ok(w.gql(&access, ME).await);
    assert_eq!(code(&w.gql(&access, SELECT).await), "insufficient_scope");
    assert_ne!(code(&w.gql(&access, REMOVE).await), "insufficient_scope");
    let late = w.poll(&client, &allowed).await;
    assert_eq!(late["scope"], "sets.emotes", "{late}");
    let late = late["access_token"].as_str().unwrap().to_owned();

    // The owner can't put it back, nor move it to another app, nor delete and start over.
    let edit = |id: &str, scopes: &[&str]| json!({ "id": id, "i": input("Deck tool", scopes) });
    for (app, query, vars) in [
        ("it", UPDATE, edit(&id, &both)),
        ("another", UPDATE, edit(&other, &both)),
        ("a new one", CREATE, json!({ "i": input("New", &both) })),
    ] {
        let r = w.site(&dev, query, vars).await;
        assert_eq!(code(&r), "app_scope_blocked", "{app}: {r}");
    }
    assert_eq!(
        code(&w.site(&dev, DELETE, json!({ "id": id })).await),
        "app_limited"
    );
    ok(w.site(&dev, UPDATE, edit(&id, &["sets.emotes"])).await);

    // Given back: only a new sign-in, with its own consent, has it.
    let r = ok(w.site(&staff, SCOPES, set(&both)).await);
    assert_eq!(r["setDeveloperAppScopes"]["blockedScopes"], json!([]));
    for old in [&access, &late] {
        assert_eq!(code(&w.gql(old, SELECT).await), "insufficient_scope");
    }
    let (fresh, _) = w.sign_in(&client, &gus).await;
    ok(w.gql(&fresh, SELECT).await);

    // No change, no notice.
    ok(w.site(&staff, SCOPES, set(&both)).await);
    assert_eq!(
        w.notes(&dev, "developer_app.scopes_changed").await,
        [
            json!({ "name": "Deck tool", "removed": ["cosmetics.select"], "added": [] }),
            json!({ "name": "Deck tool", "removed": [], "added": ["cosmetics.select"] }),
        ]
    );
    assert_eq!(w.audited().await.len(), 2);
    w.db.close().await;
}

#[tokio::test]
async fn usage_is_counted_in_memory_and_shown_in_numbers() {
    let Some(w) = World::new().await else { return };
    let dev = w.user("3501", 0, &[]).await;
    let hal = w.user("3502", 0, &[]).await;
    let staff = w.user("3503", 10, &["apps.view"]).await;
    let (id, client) = w.app(&dev, "Deck tool", &["cosmetics.select"]).await;
    let (access, _) = w.sign_in(&client, &hal).await;
    ok(w.gql(&access, ME).await);
    ok(w.gql(&access, SELECT).await);
    assert_eq!(code(&w.gql(&access, REMOVE).await), "insufficient_scope");
    let rows = "SELECT count(*) FROM developer_app_usage";
    let written: i64 = sqlx::query_scalar(rows)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(written, 0, "no request writes a row");
    w.state.app_usage.flush(&w.db.pool).await.unwrap();
    ok(w.gql(&access, SELECT).await);
    w.state.app_usage.flush(&w.db.pool).await.unwrap();

    let r = ok(w.site(&staff, STATS, json!({ "id": id })).await);
    let s = &r["developerAppStats"];
    assert_eq!(s["users"], 1);
    assert_eq!(s["sessions"], 1);
    assert_eq!(s["activeWeek"], 1);
    // Registered today, so there is one day and no made-up zeros before it.
    let days = s["days"].as_array().unwrap();
    assert_eq!(days[0]["day"], s["countedFrom"]);
    let sum = |key: &str| -> i64 { days.iter().map(|d| d[key].as_i64().unwrap()).sum() };
    assert_eq!((sum("requests"), sum("signIns"), sum("refused")), (4, 1, 1));
    assert_eq!(
        s["scopes"],
        json!([{ "scope": "cosmetics.select", "users": 1, "uses": 2 }])
    );
    let r = ok(w.site(&staff, ONE, json!({ "id": id })).await);
    assert!(r["developerApp"]["lastUsedAt"].is_string());
    // Neither names who is signed in.
    assert!(!r.to_string().contains("user3502"));
    w.db.close().await;
}

#[tokio::test]
async fn the_list_searches_filters_and_sorts() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("3601", 10, &["apps.revoke", "apps.scopes"]).await;
    let ann = w.user("3602", 0, &[]).await;
    let ben = w.user("3603", 0, &[]).await;
    let (_, busy) = w.app(&ann, "Zebra", &["sets.emotes"]).await;
    let (cut, _) = w
        .app(&ann, "100% deck", &["sets.emotes", "cosmetics.select"])
        .await;
    let (gone, _) = w.app(&ann, "Gone", &["cosmetics.select"]).await;
    w.app(&ben, "Paused", &["editors.read"]).await;
    w.sign_in(&busy, &ben).await;
    ok(w.site(&staff, REVOKE, json!({ "id": gone })).await);
    ok(
        w.site(&staff, SCOPES, json!({ "id": cut, "s": ["sets.emotes"] }))
            .await,
    );
    sqlx::query("UPDATE accounts SET blocked_at = now() WHERE id = $1")
        .bind(ben.id)
        .execute(&w.db.pool)
        .await
        .unwrap();

    for (filter, sort, want) in [
        (
            json!({}),
            "NEWEST",
            vec!["Paused", "Gone", "100% deck", "Zebra"],
        ),
        (
            json!({}),
            "NAME",
            vec!["100% deck", "Gone", "Paused", "Zebra"],
        ),
        (json!({ "search": "user3603" }), "NEWEST", vec!["Paused"]),
        (json!({ "search": "0%" }), "NEWEST", vec!["100% deck"]),
        (json!({ "search": busy }), "NEWEST", vec!["Zebra"]),
        (
            json!({ "status": "ACTIVE" }),
            "NAME",
            vec!["100% deck", "Zebra"],
        ),
        (json!({ "status": "PAUSED" }), "NAME", vec!["Paused"]),
        (json!({ "status": "REVOKED" }), "NAME", vec!["Gone"]),
        (
            json!({ "scope": "sets.emotes" }),
            "NAME",
            vec!["100% deck", "Zebra"],
        ),
        (json!({ "limited": true }), "NAME", vec!["100% deck"]),
    ] {
        let r = ok(w
            .site(&staff, LIST, json!({ "f": filter, "s": sort }))
            .await);
        let names: Vec<&str> = r["developerApps"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, want, "{filter} {sort}");
        assert_eq!(r["developerApps"]["total"], want.len());
    }
    let r = ok(w.site(&staff, LIST, json!({ "s": "USERS" })).await);
    assert_eq!(r["developerApps"]["items"][0]["name"], "Zebra");
    assert_eq!(r["developerApps"]["items"][0]["users"], 1);
    w.db.close().await;
}
