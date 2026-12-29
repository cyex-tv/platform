//! Faster client reads (ADR 0035): bulk reads (`emotes`, `sets`, `channels` and their REST
//! twins) with caps, the single reads' visibility and a query count that doesn't grow with the
//! IDs; whole sets read only when asked for, one at a time; the chatters' lookup and the resync
//! read once for everyone; set versions bumped by every write path and delta sync (`setChanges`,
//! `GET /v1/sets/{id}?since=`) including a `since` too old; persisted queries over `GET` (hash
//! miss and hit, mutations refused, cache headers public or private). Through the real router
//! against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips
//! otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, EmotePatch, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{channels, files, sets};
use cyex_tv_hub::feeder::Feeder;
use cyex_tv_shared::model::{EmoteState, Platform, SetKind};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
}

struct World {
    db: TestDb,
    app: Router,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn data<'a>(r: &'a Value, field: &str) -> &'a Value {
    assert!(r["errors"].is_null(), "{r}");
    &r["data"][field]
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect()
}

fn member_ids(set: &Value) -> Vec<String> {
    set["emotes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["emote"]["id"].as_str().unwrap().to_owned())
        .collect()
}

fn header(a: &Answer, name: &str) -> String {
    a.headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}

impl World {
    async fn new() -> Option<Self> {
        Self::with(|state| state).await
    }

    /// A world whose app state `tune` adjusts (limits, the read cache).
    async fn with(tune: impl FnOnce(AppState) -> AppState) -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        Some(Self {
            app: cyex_tv_api::app(tune(AppState::new(db.pool.clone(), auth))),
            db,
        })
    }

    async fn user(&self, twitch_id: &str, login: &str, kind: SessionKind) -> User {
        let mut conn = self.db.conn().await;
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: twitch_id,
                login,
                display_name: login,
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
            kind,
            Duration::days(1),
        )
        .await
        .unwrap();
        User {
            id: signed.account.id,
            token,
        }
    }

    /// An emote of `owner`, approved unless `pending`; (row, ID as the API shows it).
    async fn emote(&self, owner: &User, name: &str, pending: bool) -> (Uuid, String) {
        let mut conn = self.db.conn().await;
        let e = emotes::create(
            &mut conn,
            &NewEmote {
                owner_account_id: owner.id,
                name,
                ..NewEmote::default()
            },
        )
        .await
        .unwrap();
        if !pending {
            emotes::set_state(&mut conn, e.id, EmoteState::Approved)
                .await
                .unwrap();
        }
        (e.id, self.db.public(e.id).await)
    }

    /// A channel set of `owner` holding `members`; (row, ID as the API shows it).
    async fn set(&self, owner: &User, name: &str, members: &[Uuid]) -> (Uuid, String) {
        let mut conn = self.db.conn().await;
        let set = sets::create(&mut conn, owner.id, name, SetKind::Channel)
            .await
            .unwrap();
        for m in members {
            sets::add_member(
                &mut conn,
                set.id,
                sets::NewMember {
                    emote_id: *m,
                    name: None,
                    added_by: Some(owner.id),
                },
            )
            .await
            .unwrap();
        }
        (set.id, self.db.public(set.id).await)
    }

    /// `owner`'s personal set, with `emote` in it.
    async fn personal(&self, owner: &User, emote: Uuid) -> Uuid {
        let mut conn = self.db.conn().await;
        let set = sets::ensure_personal(&mut conn, owner.id).await.unwrap();
        sets::add_member(
            &mut conn,
            set.id,
            sets::NewMember {
                emote_id: emote,
                name: None,
                added_by: Some(owner.id),
            },
        )
        .await
        .unwrap();
        set.id
    }

    async fn version(&self, set: Uuid) -> i64 {
        let mut conn = self.db.conn().await;
        sets::get(&mut conn, set).await.unwrap().unwrap().version
    }

    async fn kinds_after(&self, set: Uuid, since: i64) -> Vec<String> {
        let mut conn = self.db.conn().await;
        sets::changes_since(&mut conn, set, since, i64::MAX, 1000)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.kind)
            .collect()
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Answer {
            status,
            headers,
            body,
        }
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        self.post_gql(user, json!({ "query": query, "variables": variables }))
            .await
            .body
    }

    async fn post_gql(&self, user: Option<&User>, body: Value) -> Answer {
        let mut request = Request::post("/v1/gql").header("content-type", "application/json");
        if let Some(user) = user {
            request = request
                .header(
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
                )
                .header("origin", "https://cyex.tv");
        }
        self.send(request.body(Body::from(body.to_string())).unwrap())
            .await
    }

    async fn post(&self, path: &str, body: Value) -> Answer {
        self.send(
            Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    /// `GET /v1/gql` with these query-string fields, and extra headers.
    async fn get_gql(&self, fields: &[(&str, String)], headers: &[(&str, String)]) -> Answer {
        let query: String = fields
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k}={}",
                    url::form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>()
                )
            })
            .collect::<Vec<_>>()
            .join("&");
        let mut request = Request::get(format!("/v1/gql?{query}"));
        for (k, v) in headers {
            request = request.header(*k, v.as_str());
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }

    async fn get(&self, path: &str, headers: &[(&str, String)]) -> Answer {
        let mut request = Request::get(path);
        for (k, v) in headers {
            request = request.header(*k, v.as_str());
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }
}

// Counting queries: sqlx logs every statement under the `sqlx::query` target, through the `log`
// facade while no tracing subscriber is set (none is in these tests). A process-wide logger counts
// them per thread; the tests run on a current-thread runtime, so a test counts only its own.

thread_local! {
    static COUNTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static COUNTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct StatementLog;

impl log::Log for StatementLog {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == "sqlx::query"
    }
    fn log(&self, record: &log::Record<'_>) {
        if record.target() == "sqlx::query" && COUNTING.with(std::cell::Cell::get) {
            COUNTED.with(|c| c.set(c.get() + 1));
        }
    }
    fn flush(&self) {}
}

static LOGGER: StatementLog = StatementLog;

/// How many statements `run` made.
async fn statements<F: std::future::Future<Output = Value>>(run: F) -> (usize, Value) {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let _ = log::set_logger(&LOGGER);
        log::set_max_level(log::LevelFilter::Trace);
    });
    COUNTED.with(|c| c.set(0));
    COUNTING.with(|c| c.set(true));
    let out = run.await;
    COUNTING.with(|c| c.set(false));
    (COUNTED.with(std::cell::Cell::get), out)
}

const SETS: &str =
    "query($ids: [ID!]!) { sets(ids: $ids) { id version emotes { name emote { id } } } }";
const SET_FACTS: &str = "query($ids: [ID!]!) { sets(ids: $ids) { id version slotsUsed } }";
const EMOTES: &str = "query($ids: [ID!]!) { emotes(ids: $ids) { id name } }";
const CHANNELS: &str =
    "query($ids: [String!]!) { channels(platform: TWITCH, ids: $ids) { platformChannelId login } }";
const CHANGES: &str = "query($id: String!, $since: Int!) {
    setChanges(id: $id, since: $since) {
        id version since full name set { id emotes { emote { id } } }
        added { name emote { id } } renamed { name emote { id } } updated { emote { id } } removedIds
    }
}";

#[tokio::test]
async fn bulk_reads_keep_order_hide_like_single_reads_and_cap() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let other = w.user("2", "other", SessionKind::Site).await;
    let (a, a_id) = w.emote(&owner, "Alpha", false).await;
    let (b, b_id) = w.emote(&owner, "Beta", false).await;
    let (p, p_id) = w.emote(&owner, "Pend", true).await;
    {
        // Private, so it stays hidden until it is approved (ADR 0092).
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
            .bind(p)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let (_, s1) = w.set(&owner, "One", &[a, b, p]).await;
    let (_, s2) = w.set(&other, "Two", &[]).await;
    let (_, s3) = w.set(&owner, "Hidden", &[a]).await;
    w.db.hide_set(&s3, "PRIVATE").await;

    // Order asked, each once, unknown and hidden ones left out; pending only for the owner.
    let ask = json!({ "ids": [s2, s1, s3, "999999", s1] });
    let anon = w.gql(None, SETS, ask.clone()).await;
    let got = data(&anon, "sets");
    assert_eq!(ids(got), vec![s2.clone(), s1.clone()]);
    assert_eq!(member_ids(&got[1]), vec![a_id.clone(), b_id.clone()]);
    let mine = w.gql(Some(&owner), SETS, ask).await;
    let got = data(&mine, "sets");
    assert_eq!(ids(got), vec![s2.clone(), s1.clone(), s3.clone()]);
    assert_eq!(
        member_ids(&got[1]),
        vec![a_id.clone(), b_id.clone(), p_id.clone()]
    );
    // The same as the single read.
    let single = w
        .gql(
            None,
            "query($id: String!) { set(id: $id) { id version emotes { name emote { id } } } }",
            json!({ "id": s1 }),
        )
        .await;
    assert_eq!(data(&single, "set"), &data(&anon, "sets")[1]);

    let anon = w
        .gql(None, EMOTES, json!({ "ids": [p_id, b_id, a_id, b_id] }))
        .await;
    assert_eq!(ids(data(&anon, "emotes")), vec![b_id.clone(), a_id.clone()]);
    let mine = w
        .gql(Some(&owner), EMOTES, json!({ "ids": [p_id, b_id, a_id] }))
        .await;
    assert_eq!(
        ids(data(&mine, "emotes")),
        vec![p_id.clone(), b_id.clone(), a_id.clone()]
    );
    let others = w
        .gql(Some(&other), EMOTES, json!({ "ids": [p_id, a_id] }))
        .await;
    assert_eq!(ids(data(&others, "emotes")), vec![a_id.clone()]);

    {
        let mut conn = w.db.conn().await;
        channels::upsert(&mut conn, owner.id, Platform::Twitch, "1", "owner")
            .await
            .unwrap();
        channels::upsert(&mut conn, other.id, Platform::Twitch, "2", "other")
            .await
            .unwrap();
    }
    let r = w
        .gql(None, CHANNELS, json!({ "ids": ["2", "404", "1", "2"] }))
        .await;
    let logins: Vec<&str> = data(&r, "channels")
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["login"].as_str().unwrap())
        .collect();
    assert_eq!(logins, vec!["other", "owner"]);

    // REST twins: the public view.
    let r = w
        .post("/v1/sets/lookup", json!({ "ids": [s3, s1, s2] }))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(ids(&r.body["sets"]), vec![s1.clone(), s2.clone()]);
    assert_eq!(
        member_ids(&r.body["sets"][0]),
        vec![a_id.clone(), b_id.clone()]
    );
    assert!(r.body["sets"][0]["version"].is_i64());
    assert!(!header(&r, "ratelimit-limit").is_empty());
    let r = w
        .post(
            "/v1/channels/lookup",
            json!({ "platform": "twitch", "ids": ["1", "2", "3"] }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["channels"].as_array().unwrap().len(), 2);
    assert_eq!(r.body["channels"][0]["login"], "owner");

    // Caps.
    let many = |n: usize| (0..n).map(|i| (i + 1).to_string()).collect::<Vec<_>>();
    let r = w.gql(None, SETS, json!({ "ids": many(26) })).await;
    assert_eq!(code(&r), "too_many", "{r}");
    assert_eq!(r["errors"][0]["extensions"]["limit"], 25, "{r}");
    assert_eq!(r["errors"][0]["extensions"]["current"], 26, "{r}");
    assert!(data(&w.gql(None, SETS, json!({ "ids": many(25) })).await, "sets").is_array());
    let r = w.gql(None, EMOTES, json!({ "ids": many(101) })).await;
    assert_eq!(code(&r), "too_many", "{r}");
    let r = w.gql(None, CHANNELS, json!({ "ids": many(101) })).await;
    assert_eq!(code(&r), "too_many", "{r}");
    let r = w.post("/v1/sets/lookup", json!({ "ids": many(26) })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.body["error"], "too_many");
    assert_eq!(r.body["details"], json!({ "limit": 25, "current": 26 }));
    let r = w
        .post(
            "/v1/channels/lookup",
            json!({ "platform": "twitch", "ids": many(101) }),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.body["error"], "too_many");
    w.db.close().await;
}

#[tokio::test(flavor = "current_thread")]
async fn bulk_reads_cost_the_same_queries_for_2_ids_as_for_20() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let mut emote_rows = Vec::new();
    let mut emote_ids = Vec::new();
    for i in 0..20 {
        let (row, id) = w.emote(&owner, &format!("E{i:02}"), false).await;
        emote_rows.push(row);
        emote_ids.push(id);
    }
    let mut set_ids = Vec::new();
    for i in 0..20 {
        let (_, id) = w.set(&owner, &format!("S{i}"), &emote_rows[..3]).await;
        set_ids.push(id);
    }
    {
        let mut conn = w.db.conn().await;
        for i in 0..20 {
            let account = w
                .user(&format!("10{i}"), &format!("ch{i}"), SessionKind::Site)
                .await;
            channels::upsert(
                &mut conn,
                account.id,
                Platform::Twitch,
                &format!("10{i}"),
                &format!("ch{i}"),
            )
            .await
            .unwrap();
        }
    }
    let channel_ids: Vec<String> = (0..20).map(|i| format!("10{i}")).collect();
    for who in [None, Some(&owner)] {
        // Warm the per-account limits cache, so it isn't counted in the first round only.
        w.gql(who, "{ __typename }", json!({})).await;
        for (query, list) in [
            (SET_FACTS, &set_ids),
            (SETS, &set_ids),
            (EMOTES, &emote_ids),
            (CHANNELS, &channel_ids),
        ] {
            // The first read of the whole list also looks up the ID pairs this instance doesn't
            // know yet (one statement each way, whatever the length); after it they are known.
            let (cold, c) = statements(w.gql(who, query, json!({ "ids": list }))).await;
            assert!(c["errors"].is_null(), "{c}");
            let (few, a) = statements(w.gql(who, query, json!({ "ids": list[..2] }))).await;
            let (all, b) = statements(w.gql(who, query, json!({ "ids": list }))).await;
            assert!(a["errors"].is_null() && b["errors"].is_null(), "{a} {b}");
            assert!(few > 0, "statements are counted");
            if query == SETS {
                // The emotes of whole sets are read one set after the other, in the same few
                // statements for each.
                let each = (all - few) / 18;
                assert_eq!(all, few + 18 * each, "{few} for 2 sets, {all} for 20");
                assert!((1..=4).contains(&each), "{each} statements per set");
            } else {
                assert_eq!(
                    few, all,
                    "{query}: {few} statements for 2 IDs, {all} for 20"
                );
            }
            assert!(
                cold <= all + 2,
                "{query}: {cold} statements for 20 unknown IDs, {all} once known"
            );
        }
    }
    w.db.close().await;
}

#[tokio::test]
async fn every_write_path_bumps_the_set_version_and_logs_the_change() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, a_id) = w.emote(&owner, "Alpha", false).await;
    let (b, b_id) = w.emote(&owner, "Beta", false).await;
    let (p, _) = w.emote(&owner, "Pend", true).await;
    let (set, set_id) = w.set(&owner, "Main", &[]).await;
    let (other_set, _) = w.set(&owner, "Other", &[a]).await;
    assert_eq!(w.version(set).await, 0, "a new set starts at 0");

    let mut v = 0;
    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name } }",
            json!({ "s": set_id, "e": a_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    v = step(&w, set, v, "addSetEmote", "added").await;
    w.gql(
        Some(&owner),
        "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name } }",
        json!({ "s": set_id, "e": b_id }),
    )
    .await;
    v = step(&w, set, v, "addSetEmote again", "added").await;
    let r = w
        .gql(Some(&owner), "mutation($s: String!, $e: String!) { updateSetEmote(setId: $s, emoteId: $e, input: { name: \"Bee\" }) { name } }", json!({ "s": set_id, "e": b_id }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    v = step(&w, set, v, "updateSetEmote", "renamed").await;
    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!) { updateSet(id: $s, input: { name: \"Renamed\" }) { name } }",
            json!({ "s": set_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    v = step(&w, set, v, "updateSet name", "set").await;
    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!) { updateSet(id: $s, input: { capacity: 500 }) { capacity } }",
            json!({ "s": set_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        w.version(set).await,
        v,
        "capacity isn't something a set shows in chat"
    );
    {
        let mut conn = w.db.conn().await;
        sets::add_member(
            &mut conn,
            set,
            sets::NewMember {
                emote_id: p,
                name: None,
                added_by: None,
            },
        )
        .await
        .unwrap();
    }
    v = step(&w, set, v, "pending member", "added").await;
    {
        let mut conn = w.db.conn().await;
        emotes::set_state(&mut conn, p, EmoteState::Approved)
            .await
            .unwrap();
    }
    v = step(&w, set, v, "emote approved", "emote").await;
    {
        let mut conn = w.db.conn().await;
        emotes::update(
            &mut conn,
            a,
            &EmotePatch {
                name: Some("AlphaNew"),
                ..EmotePatch::default()
            },
        )
        .await
        .unwrap();
    }
    v = step(&w, set, v, "emote renamed", "emote").await;
    {
        let mut conn = w.db.conn().await;
        let file = files::insert_or_get(
            &mut conn,
            &files::NewFile {
                sha256: &[7u8; 32],
                dhash: None,
                mime: "image/png",
                width: 32,
                height: 32,
                frame_count: 1,
                storage_key: "uploads/test-file",
            },
        )
        .await
        .unwrap()
        .0;
        sqlx::query("UPDATE emotes SET file_id = $2 WHERE id = $1")
            .bind(b)
            .bind(file.id)
            .execute(&mut *conn)
            .await
            .unwrap();
        files::set_variants(&mut conn, file.id, &json!([{ "name": "1x.webp" }]))
            .await
            .unwrap();
    }
    v = step(&w, set, v, "file finished", "emote").await;
    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!, $e: String!) { removeSetEmote(setId: $s, emoteId: $e) }",
            json!({ "s": set_id, "e": a_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    v = step(&w, set, v, "removeSetEmote", "removed").await;
    {
        let mut conn = w.db.conn().await;
        emotes::delete(&mut conn, b).await.unwrap();
    }
    step(&w, set, v, "emote deleted", "emote").await;
    // The other set holding `a` saw a's rename too; nothing else.
    assert!(
        w.kinds_after(other_set, 1)
            .await
            .iter()
            .all(|k| k == "emote")
    );

    // A copy: its members arrive as changes of the new set.
    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!) { cloneSet(id: $s, name: \"Copy\") { set { id version } } }",
            json!({ "s": set_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let copy =
        w.db.row(r["data"]["cloneSet"]["set"]["id"].as_str().unwrap())
            .await;
    assert!(w.version(copy).await > 0);
    assert!(w.kinds_after(copy, 0).await.iter().all(|k| k == "added"));
    // Deleting a set takes its log with it, without tripping over its own members' removal.
    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!) { deleteSet(id: $s) }",
            json!({ "s": set_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert!(w.kinds_after(set, 0).await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn deltas_bring_a_copy_up_to_date_and_old_versions_get_a_full_resync() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, a_id) = w.emote(&owner, "Alpha", false).await;
    let (b, b_id) = w.emote(&owner, "Beta", false).await;
    let (c, c_id) = w.emote(&owner, "Gamma", false).await;
    let (p, p_id) = w.emote(&owner, "Pend", true).await;
    {
        // Private, so it stays hidden until it is approved (ADR 0092).
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
            .bind(p)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let (set, set_id) = w.set(&owner, "Main", &[a]).await;
    let start = w.version(set).await;
    let full = w.get(&format!("/v1/sets/{set_id}"), &[]).await;
    assert_eq!(full.body["version"], start);

    // Nothing changed: an empty delta.
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": start }))
        .await;
    let d = data(&r, "setChanges");
    assert_eq!(d["full"], false);
    assert_eq!(d["version"], start);
    assert!(
        d["added"].as_array().unwrap().is_empty() && d["removedIds"].as_array().unwrap().is_empty()
    );

    {
        let mut conn = w.db.conn().await;
        for e in [b, c, p] {
            sets::add_member(
                &mut conn,
                set,
                sets::NewMember {
                    emote_id: e,
                    name: None,
                    added_by: None,
                },
            )
            .await
            .unwrap();
        }
        sets::update_member(&mut conn, set, c, None, "Gam")
            .await
            .unwrap();
        sets::update_member(&mut conn, set, a, None, "Alf")
            .await
            .unwrap();
        sets::remove_member(&mut conn, set, b, None).await.unwrap();
        sets::rename(&mut conn, set, "Main2").await.unwrap();
    }
    let now = w.version(set).await;
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": start }))
        .await;
    let d = data(&r, "setChanges");
    assert_eq!(d["full"], false, "{d}");
    assert_eq!(d["version"], now);
    assert_eq!(d["name"], "Main2");
    // c was added and renamed since: one upsert, under added, with its new name.
    let added: Vec<(String, String)> = d["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["emote"]["id"].as_str().unwrap().to_owned(),
                m["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(added, vec![(c_id.clone(), "Gam".to_owned())]);
    assert_eq!(d["renamed"][0]["emote"]["id"], a_id);
    assert_eq!(d["renamed"][0]["name"], "Alf");
    // b went. The public never saw the private one that waits for review, so nothing names it.
    assert_eq!(ids_text(&d["removedIds"]), vec![b_id.clone()]);
    assert!(!r.to_string().contains(&p_id), "{r}");
    // The owner sees the pending one as added.
    let r = w
        .gql(
            Some(&owner),
            CHANGES,
            json!({ "id": set_id, "since": start }),
        )
        .await;
    let d = data(&r, "setChanges");
    assert!(
        d["added"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["emote"]["id"] == p_id)
    );
    // Applying the delta to the old copy gives what a full read gives now.
    let mut copy: Vec<String> = member_ids(&full.body);
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": start }))
        .await;
    let d = data(&r, "setChanges");
    for list in ["added", "renamed", "updated"] {
        for m in d[list].as_array().unwrap() {
            let id = m["emote"]["id"].as_str().unwrap().to_owned();
            if !copy.contains(&id) {
                copy.push(id);
            }
        }
    }
    copy.retain(|id| !ids_text(&d["removedIds"]).contains(id));
    let now_full = w.get(&format!("/v1/sets/{set_id}"), &[]).await;
    let mut want = member_ids(&now_full.body);
    want.sort();
    copy.sort();
    assert_eq!(copy, want);
    // The same when it leaves; its owner, who saw it there, is told.
    {
        let mut conn = w.db.conn().await;
        sets::remove_member(&mut conn, set, p, None).await.unwrap();
    }
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": now }))
        .await;
    assert_eq!(data(&r, "setChanges")["removedIds"], json!([]), "{r}");
    let r = w
        .gql(Some(&owner), CHANGES, json!({ "id": set_id, "since": now }))
        .await;
    assert_eq!(data(&r, "setChanges")["removedIds"], json!([p_id]), "{r}");
    {
        let mut conn = w.db.conn().await;
        sets::add_member(
            &mut conn,
            set,
            sets::NewMember {
                emote_id: p,
                name: None,
                added_by: None,
            },
        )
        .await
        .unwrap();
    }
    let now = w.version(set).await;

    // Approval reaches the public as an upsert.
    {
        let mut conn = w.db.conn().await;
        emotes::set_state(&mut conn, p, EmoteState::Approved)
            .await
            .unwrap();
    }
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": now }))
        .await;
    let d = data(&r, "setChanges");
    assert_eq!(d["updated"][0]["emote"]["id"], p_id, "{d}");

    // REST: snake_case, an ETag and 304.
    let r = w.get(&format!("/v1/sets/{set_id}?since={now}"), &[]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["full"], false);
    assert!(r.body["removed_ids"].is_array());
    let etag = header(&r, "etag");
    assert!(!etag.is_empty());
    let again = w
        .get(
            &format!("/v1/sets/{set_id}?since={now}"),
            &[("if-none-match", etag)],
        )
        .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);

    // A since from the future, or one the pruned log no longer reaches: a full resync.
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": now + 1000 }))
        .await;
    let d = data(&r, "setChanges");
    assert_eq!(d["full"], true);
    assert_eq!(
        member_ids(&d["set"]).len(),
        member_ids(&now_full.body).len() + 1
    );
    {
        let mut conn = w.db.conn().await;
        let gone = sets::prune_changes(&mut conn, chrono::Utc::now() + Duration::days(1), 1000)
            .await
            .unwrap();
        assert!(gone > 0);
    }
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": start }))
        .await;
    assert_eq!(data(&r, "setChanges")["full"], true);
    let latest = w.version(set).await;
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": latest }))
        .await;
    assert_eq!(
        data(&r, "setChanges")["full"],
        false,
        "the newest version stays answerable"
    );
    let r = w.get(&format!("/v1/sets/{set_id}?since=0"), &[]).await;
    assert_eq!(r.body["full"], true);
    assert_eq!(r.body["set"]["id"], set_id);

    // Only the newest 1.000 versions keep their rows.
    {
        let mut conn = w.db.conn().await;
        for i in 0..5 {
            sets::rename(&mut conn, set, &format!("Name{i}"))
                .await
                .unwrap();
        }
        sets::prune_changes(&mut conn, chrono::Utc::now() - Duration::days(7), 2)
            .await
            .unwrap();
        let s = sets::get(&mut conn, set).await.unwrap().unwrap();
        assert_eq!(s.change_floor, s.version - 2);
    }
    // Hidden sets stay hidden.
    w.db.hide_set(&set_id, "PRIVATE").await;
    let r = w
        .gql(None, CHANGES, json!({ "id": set_id, "since": 0 }))
        .await;
    assert!(data(&r, "setChanges").is_null());
    w.db.close().await;
}

const MINUTE: std::time::Duration = std::time::Duration::from_secs(60);

/// A set's emotes are read when the query selects them, also through a fragment, and only then.
#[tokio::test(flavor = "current_thread")]
async fn set_emotes_are_read_only_when_selected() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, _) = w.emote(&owner, "Alpha", false).await;
    let (b, _) = w.emote(&owner, "Beta", false).await;
    let (_, id) = w.set(&owner, "Main", &[a, b]).await;
    let vars = json!({ "id": id });
    let me = Some(&owner);
    w.gql(me, "{ __typename }", json!({})).await;
    for (field, head) in [
        ("set", "query($id: String!) { set(id: $id)"),
        ("mySets", "{ mySets"),
    ] {
        let set_of = |r: &Value| -> Value {
            let found = data(r, field);
            found.get(0).unwrap_or(found).clone()
        };
        let facts = format!("{head} {{ id name slotsUsed }} }}");
        w.gql(me, &facts, vars.clone()).await;
        let (few, r) = statements(w.gql(me, &facts, vars.clone())).await;
        assert_eq!(set_of(&r)["slotsUsed"], 2, "{r}");
        let whole = format!("{head} {{ id slotsUsed emotes {{ name }} }} }}");
        let (more, r) = statements(w.gql(me, &whole, vars.clone())).await;
        assert_eq!(
            set_of(&r)["emotes"],
            json!([{ "name": "Alpha" }, { "name": "Beta" }]),
            "{r}"
        );
        assert!(few < more, "{field}: {few} without the emotes, {more} with");
        let named =
            format!("{head} {{ ...Some }} }} fragment Some on EmoteSet {{ id emotes {{ name }} }}");
        let r = w.gql(me, &named, vars.clone()).await;
        assert_eq!(set_of(&r)["emotes"].as_array().unwrap().len(), 2, "{r}");
    }
    w.db.close().await;
}

/// A GraphQL answer holds its sets in memory all at once, so they have a most of emotes together.
#[tokio::test]
async fn an_answer_has_whole_sets_of_at_most_8000_emotes() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let mut rows = Vec::new();
    let mut ids = Vec::new();
    for i in 0..3 {
        let (row, id) = w.set(&owner, &format!("Big {i}"), &[]).await;
        rows.push(row);
        ids.push(id);
    }
    sqlx::query("UPDATE emote_sets SET capacity = 3000 WHERE id = ANY($1)")
        .bind(&rows)
        .execute(&w.db.pool)
        .await
        .unwrap();
    sqlx::query(
        "WITH made AS (
             INSERT INTO emotes (id, owner_account_id, name, state)
             SELECT gen_random_uuid(), $1, 'big' || n, 'approved' FROM generate_series(1, 3000) n
             RETURNING id, name
         )
         INSERT INTO emote_set_members (set_id, emote_id, name)
         SELECT set_id, made.id, made.name FROM made CROSS JOIN unnest($2::uuid[]) AS s(set_id)",
    )
    .bind(owner.id)
    .bind(&rows)
    .execute(&w.db.pool)
    .await
    .unwrap();
    for (query, vars) in [
        (SETS, json!({ "ids": ids })),
        ("{ mySets { id emotes { name } } }", json!({})),
    ] {
        let r = w.gql(Some(&owner), query, vars).await;
        assert_eq!(code(&r), "too_many", "{r}");
        assert_eq!(r["errors"][0]["extensions"]["limit"], 8000, "{r}");
        assert_eq!(r["errors"][0]["extensions"]["current"], 9000, "{r}");
    }
    // Without the emotes there is nothing to hold.
    let r = w.gql(Some(&owner), SET_FACTS, json!({ "ids": ids })).await;
    assert_eq!(data(&r, "sets")[2]["slotsUsed"], 3000, "{r}");
    w.db.close().await;
}

/// Emotes of `owner` in the set, `count` of them, all added at one moment.
async fn fill(w: &World, owner: &User, set: Uuid, count: i32) {
    sqlx::query("UPDATE emote_sets SET capacity = $2 WHERE id = $1")
        .bind(set)
        .bind(count + 10)
        .execute(&w.db.pool)
        .await
        .unwrap();
    sqlx::query(
        "WITH made AS (
             INSERT INTO emotes (id, owner_account_id, name, state)
             SELECT gen_random_uuid(), $1, 'big' || n, 'approved' FROM generate_series(1, $3) n
             RETURNING id, name
         )
         INSERT INTO emote_set_members (set_id, emote_id, name)
         SELECT $2, made.id, made.name FROM made",
    )
    .bind(owner.id)
    .bind(set)
    .bind(count)
    .execute(&w.db.pool)
    .await
    .unwrap();
}

/// A set staff made bigger than any other isn't read whole over GraphQL, only in pages.
#[tokio::test]
async fn a_set_of_more_than_10000_emotes_is_read_in_pages() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (row, id) = w.set(&owner, "Huge", &[]).await;
    fill(&w, &owner, row, 10_001).await;
    let whole = "query($id: String!) { set(id: $id) { slotsUsed emotes { name } } }";
    for who in [Some(&owner), None] {
        let r = w.gql(who, whole, json!({ "id": id })).await;
        assert_eq!(code(&r), "too_many", "{r}");
        assert_eq!(r["errors"][0]["extensions"]["limit"], 10_000, "{r}");
        assert_eq!(r["errors"][0]["extensions"]["current"], 10_001, "{r}");
    }
    let pages = "query($id: String!) {
        set(id: $id) { slotsUsed }
        setEmotes(id: $id, perPage: 2) { total items { name } }
    }";
    let r = w.gql(None, pages, json!({ "id": id })).await;
    assert_eq!(data(&r, "set")["slotsUsed"], 10_001, "{r}");
    let page = data(&r, "setEmotes");
    assert_eq!(page["total"], 10_001, "{r}");
    assert_eq!(page["items"].as_array().map(Vec::len), Some(2), "{r}");
    w.db.close().await;
}

/// The JSON of a gzipped answer.
async fn unzipped(w: &World, path: &str) -> Value {
    use std::io::Read;
    let request = Request::get(path).header("accept-encoding", "gzip");
    let request = request.body(Body::empty()).unwrap();
    let response = w.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    assert_eq!(response.headers()["content-encoding"], "gzip", "{path}");
    let sent = response.into_body().collect().await.unwrap().to_bytes();
    let mut text = String::new();
    flate2::read::GzDecoder::new(&sent[..])
        .read_to_string(&mut text)
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// A set that is read in parts and kept packed answers as any other, in every form, and isn't
/// built again for the next viewer, or once its entry in the cache is old.
#[tokio::test(flavor = "current_thread")]
async fn a_big_set_is_built_once_and_shared() {
    let short = std::time::Duration::from_millis(300);
    let Some(w) = World::with(|state| state.with_read_cache(short)).await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (row, id) = w.set(&owner, "Big", &[]).await;
    fill(&w, &owner, row, 2_300).await;
    let path = format!("/v1/sets/{id}");

    let (built, answers) = statements(async {
        let asked = (0..10).map(|_| w.get(&path, &[]));
        let answers = futures_util::future::join_all(asked).await;
        Value::from(answers.into_iter().map(|a| a.body).collect::<Vec<_>>())
    })
    .await;
    let whole = &answers[0];
    assert!(answers.as_array().unwrap().iter().all(|a| a == whole));
    assert_eq!(whole["slots_used"], 2_300);
    let mut names: Vec<&str> = whole["emotes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2_300);
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 2_300, "each once");

    // Old in the cache, the set the same: only its facts are read again.
    tokio::time::sleep(short * 2).await;
    let (again, same) = statements(async { w.get(&path, &[]).await.body }).await;
    assert_eq!(&same, whole);
    assert!(again * 3 < built, "{built} statements, then {again}");

    // Gzipped, in a lookup and as a full resync: the same set.
    assert_eq!(&unzipped(&w, &path).await, whole);
    let r = w.post("/v1/sets/lookup", json!({ "ids": [id, id] })).await;
    assert_eq!(r.body, json!({ "sets": [whole] }));
    let resync = format!("{path}?since=5000000");
    let plain = w.get(&resync, &[]).await;
    assert_eq!(plain.body["full"], true);
    assert_eq!(plain.body["since"], 5_000_000);
    assert_eq!(plain.body["version"], whole["version"]);
    assert_eq!(&plain.body["set"], whole);
    assert_eq!(unzipped(&w, &resync).await, plain.body);

    // `304` for the tag of either form.
    for path in [&path, &resync] {
        let gzip = ("accept-encoding", "gzip".to_owned());
        for headers in [vec![], vec![gzip.clone()]] {
            let mut headers: Vec<(&str, String)> = headers;
            let tag = header(&w.get(path, &headers).await, "etag");
            headers.push(("if-none-match", tag));
            let r = w.get(path, &headers).await;
            assert_eq!(r.status, StatusCode::NOT_MODIFIED, "{path}");
        }
    }

    // A change is seen: the kept body was another version's.
    let (late, _) = w.emote(&owner, "Late", false).await;
    {
        let mut conn = w.db.conn().await;
        let new = sets::NewMember {
            emote_id: late,
            name: None,
            added_by: None,
        };
        sets::add_member(&mut conn, row, new).await.unwrap();
    }
    tokio::time::sleep(short * 2).await;
    let changed = w.get(&path, &[]).await.body;
    assert_eq!(changed["slots_used"], 2_301);
    let last = changed["emotes"].as_array().unwrap().last().unwrap();
    assert_eq!(last["name"], "Late");
    w.db.close().await;
}

/// `set(emotesUpTo)`: past the limit the set comes without its emotes, which aren't read or
/// counted; up to it they are there.
#[tokio::test(flavor = "current_thread")]
async fn a_set_past_emotes_up_to_comes_without_its_emotes() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, _) = w.emote(&owner, "Alpha", false).await;
    let (b, _) = w.emote(&owner, "Beta", false).await;
    let (p, _) = w.emote(&owner, "Pend", true).await;
    sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
        .bind(p)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let (_, id) = w.set(&owner, "Main", &[a, b, p]).await;
    const UP_TO: &str = "query($id: String!, $n: Int) {
        set(id: $id, emotesUpTo: $n) { id slotsUsed emotes { name } }
    }";
    // The owner's three slots, and the two that others see.
    for (who, slots) in [(Some(&owner), 3), (None, 2)] {
        for (most, shown) in [
            (json!(slots - 1), 0),
            (json!(slots), slots),
            (json!(slots + 1), slots),
            (json!(0), 0),
            (Value::Null, slots),
        ] {
            let vars = json!({ "id": id, "n": most });
            let r = w.gql(who, UP_TO, vars).await;
            let set = data(&r, "set");
            assert_eq!(set["slotsUsed"], slots, "{r}");
            assert_eq!(set["emotes"].as_array().unwrap().len(), shown, "{r}");
        }
    }
    let r = w.gql(None, UP_TO, json!({ "id": id, "n": -1 })).await;
    assert!(r["errors"].is_array(), "{r}");
    assert!(r["data"]["set"].is_null(), "{r}");

    // Nothing is read for the empty list.
    let facts = "query($id: String!) { set(id: $id) { id slotsUsed } }";
    let vars = json!({ "id": id, "n": 1 });
    w.gql(None, UP_TO, vars.clone()).await;
    let (few, _) = statements(w.gql(None, facts, json!({ "id": id }))).await;
    let (cut, _) = statements(w.gql(None, UP_TO, vars)).await;
    assert_eq!(cut, few);

    // A private set is nobody else's, whatever the limit.
    let (_, hidden) = w.set(&owner, "Hidden", &[a, b]).await;
    w.db.hide_set(&hidden, "PRIVATE").await;
    for most in [json!(1), json!(100)] {
        let vars = json!({ "id": hidden, "n": most });
        let r = w.gql(None, UP_TO, vars.clone()).await;
        assert!(data(&r, "set").is_null(), "{r}");
        let r = w.gql(Some(&owner), UP_TO, vars).await;
        assert_eq!(data(&r, "set")["slotsUsed"], 2, "{r}");
    }

    // Nor does it count to what one answer may have: three of 3.000 would be too many.
    let mut big = Vec::new();
    for i in 0..3 {
        let (row, id) = w.set(&owner, &format!("Big {i}"), &[]).await;
        fill(&w, &owner, row, 3_000).await;
        big.push(id);
    }
    let asked = |most: u32| -> String {
        let sets = big.iter().enumerate().map(|(i, id)| {
            format!(
                "s{i}: set(id: \"{id}\", emotesUpTo: {most}) {{ slotsUsed emotes {{ name }} }} "
            )
        });
        format!("{{ {} }}", sets.collect::<String>())
    };
    let r = w.gql(None, &asked(2_000), json!({})).await;
    for field in ["s0", "s1", "s2"] {
        let set = data(&r, field);
        assert_eq!(*set, json!({ "slotsUsed": 3_000, "emotes": [] }), "{r}");
    }
    let r = w.gql(None, &asked(3_000), json!({})).await;
    assert_eq!(code(&r), "too_many", "{r}");
    w.db.close().await;
}

/// The lookup is sent set by set: each as its own read answers it, and from the same cache.
#[tokio::test(flavor = "current_thread")]
async fn a_lookup_has_each_set_as_its_own_read_answers_it() {
    let Some(w) = World::with(|state| state.with_read_cache(MINUTE)).await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, _) = w.emote(&owner, "Alpha", false).await;
    let (b, _) = w.emote(&owner, "Beta", false).await;
    let (_, full) = w.set(&owner, "Full", &[a, b]).await;
    let (_, empty) = w.set(&owner, "Empty", &[]).await;
    let (_, hidden) = w.set(&owner, "Hidden", &[a]).await;
    w.db.hide_set(&hidden, "PRIVATE").await;

    let r = w
        .post(
            "/v1/sets/lookup",
            json!({ "ids": [hidden, full, "999999", empty, full] }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(header(&r, "content-type"), "application/json");
    let one = w.get(&format!("/v1/sets/{full}"), &[]).await.body;
    let two = w.get(&format!("/v1/sets/{empty}"), &[]).await.body;
    assert_eq!(member_ids(&one).len(), 2);
    assert_eq!(r.body, json!({ "sets": [one, two] }));
    let (read, again) = statements(async {
        w.post("/v1/sets/lookup", json!({ "ids": [full, empty, hidden] }))
            .await
            .body
    })
    .await;
    assert_eq!(again, r.body);
    assert_eq!(read, 0, "every set was in the cache");
    for none in [json!([]), json!([hidden])] {
        let r = w.post("/v1/sets/lookup", json!({ "ids": none })).await;
        assert_eq!(r.body, json!({ "sets": [] }));
    }
    w.db.close().await;
}

/// A public emote shows while it waits for review. When it goes private, naming it would tell
/// everyone which one it is: whoever can't see it gets the whole set, without it.
#[tokio::test]
async fn a_delta_over_an_emote_that_went_private_is_a_full_resync() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, a_id) = w.emote(&owner, "Alpha", false).await;
    let (p, p_id) = w.emote(&owner, "Pend", true).await;
    let (set, set_id) = w.set(&owner, "Main", &[a, p]).await;
    let start = w.version(set).await;
    let shown = w.get(&format!("/v1/sets/{set_id}"), &[]).await;
    assert!(member_ids(&shown.body).contains(&p_id), "{}", shown.body);
    {
        let mut conn = w.db.conn().await;
        let private = emotes::EmotePatch {
            private: Some(true),
            ..emotes::EmotePatch::default()
        };
        emotes::update(&mut conn, p, &private).await.unwrap();
    }

    let since = json!({ "id": set_id, "since": start });
    let r = w.gql(None, CHANGES, since.clone()).await;
    let d = data(&r, "setChanges");
    assert_eq!(d["full"], true, "{r}");
    assert_eq!(member_ids(&d["set"]), std::slice::from_ref(&a_id), "{r}");
    assert!(!r.to_string().contains(&p_id), "{r}");
    let r = w
        .get(&format!("/v1/sets/{set_id}?since={start}"), &[])
        .await;
    assert_eq!(r.body["full"], true, "{}", r.body);
    assert_eq!(member_ids(&r.body["set"]), [a_id], "{}", r.body);
    assert!(!r.body.to_string().contains(&p_id), "{}", r.body);
    // Its owner still sees it there.
    let r = w.gql(Some(&owner), CHANGES, since).await;
    let d = data(&r, "setChanges");
    assert_eq!(d["full"], false, "{r}");
    assert_eq!(d["updated"][0]["emote"]["id"], p_id, "{r}");
    w.db.close().await;
}

/// A version the change log doesn't reach gets the whole set: one answer, read once, whichever
/// version is asked from.
#[tokio::test(flavor = "current_thread")]
async fn a_full_resync_is_read_once_for_every_version() {
    let Some(w) = World::with(|state| state.with_read_cache(MINUTE)).await else {
        return;
    };
    let owner = w.user("1", "owner", SessionKind::Site).await;
    let (a, _) = w.emote(&owner, "Alpha", false).await;
    let (_, id) = w.set(&owner, "Main", &[a]).await;
    let uri = |since: i64| format!("/v1/sets/{id}?since={since}");
    let (first, one) = statements(async { w.get(&uri(5_000), &[]).await.body }).await;
    let (second, two) = statements(async { w.get(&uri(6_000), &[]).await.body }).await;
    // The set itself is the same body: nothing is left to read for it.
    let read = async { w.get(&format!("/v1/sets/{id}"), &[]).await.body };
    let (third, whole) = statements(read).await;
    assert_eq!(third, 0);
    for (answer, since) in [(&one, 5_000), (&two, 6_000)] {
        assert_eq!(answer["full"], true, "{answer}");
        assert_eq!(answer["since"], since, "{answer}");
        assert_eq!(answer["version"], whole["version"], "{answer}");
        assert_eq!(answer["added"], json!([]), "{answer}");
        assert_eq!(answer["set"], whole, "{answer}");
    }
    assert!(second < first, "{first} statements, then {second}");

    // They differ in `since`, so each has its own tag.
    let tag = header(&w.get(&uri(5_000), &[]).await, "etag");
    let same = w.get(&uri(5_000), &[("if-none-match", tag.clone())]).await;
    assert_eq!(same.status, StatusCode::NOT_MODIFIED);
    let other = w.get(&uri(6_000), &[("if-none-match", tag)]).await;
    assert_eq!(other.status, StatusCode::OK);
    assert_eq!(other.body["since"], 6_000);
    w.db.close().await;
}

/// What the read cache keeps goes by the ID asked for, so a text that isn't one is answered
/// without it: it finds nobody, and takes nothing from whoever it resembles.
#[tokio::test]
async fn a_text_that_is_no_id_is_nobody_and_leaves_the_kept_reads_alone() {
    let Some(w) = World::with(|state| state.with_read_cache(MINUTE)).await else {
        return;
    };
    let owner = w.user("501", "owner", SessionKind::Site).await;
    let (pog, _) = w.emote(&owner, "Pog", false).await;
    w.personal(&owner, pog).await;
    for path in [
        "/v1/users/twitch/501%23sets",
        "/v1/channels/twitch/501%23sets",
    ] {
        let r = w.get(path, &[]).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{path}: {}", r.body);
    }
    let ask = json!({ "users": [{ "platform": "twitch", "id": "501#sets" }] });
    let r = w.post("/v1/users/lookup", ask).await;
    assert_eq!(r.body["users"], json!([]), "{}", r.body);

    let ask = json!({ "platform": "twitch", "user_ids": ["501"] });
    let r = w.post("/v1/personal-sets/lookup", ask).await;
    assert_eq!(r.body["sets"][0]["platform_user_id"], "501", "{}", r.body);
    w.db.close().await;
}

/// Everyone in a chat asks about the same chatter at once: the answer is read once, and again when
/// that chatter's set changes.
#[tokio::test(flavor = "current_thread")]
async fn a_chatters_sets_are_read_once_until_they_change() {
    let mut hub = None;
    let cached = |state: AppState| {
        let state = state.with_read_cache(MINUTE);
        hub = Some(state.hub.clone());
        state
    };
    let Some(w) = World::with(cached).await else {
        return;
    };
    let hub = hub.unwrap();
    let mut feeder = Feeder::new(0);
    let owner = w.user("501", "owner", SessionKind::Site).await;
    let (pog, pog_id) = w.emote(&owner, "Pog", false).await;
    let (_, kek_id) = w.emote(&owner, "Kek", false).await;
    let set = w.personal(&owner, pog).await;
    let set_id = w.db.public(set).await;
    let look = async |users: Value| {
        let ask = json!({ "platform": "twitch", "user_ids": users });
        let r = w.post("/v1/personal-sets/lookup", ask).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
        r.body
    };
    while feeder.tick(&w.db.pool, &hub).await.unwrap().0 > 0 {}

    let (first, a) = statements(look(json!(["501", "502"]))).await;
    assert_eq!(a["sets"].as_array().unwrap().len(), 1, "{a}");
    assert_eq!(a["sets"][0]["platform_user_id"], "501", "{a}");
    assert_eq!(a["sets"][0]["set"]["id"], set_id.as_str(), "{a}");
    assert_eq!(
        member_ids(&a["sets"][0]["set"]),
        std::slice::from_ref(&pog_id),
        "{a}"
    );
    assert_eq!(a["event_holders"], json!([]), "{a}");
    assert_eq!(a["event_sets"], json!([]), "{a}");
    assert!(first > 0);
    let (second, b) = statements(look(json!(["502", "501"]))).await;
    assert_eq!(b, a);
    assert_eq!(second, 0, "both chatters were in the cache");
    // Only the one that is missing is read.
    let (third, c) = statements(look(json!(["501", "503"]))).await;
    assert_eq!(c, a);
    assert!(0 < third && third <= first, "{third} after {first}");

    let r = w
        .gql(
            Some(&owner),
            "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name } }",
            json!({ "s": set_id, "e": kek_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    while feeder.tick(&w.db.pool, &hub).await.unwrap().0 > 0 {}
    let changed = look(json!(["501"])).await;
    let mut shown = member_ids(&changed["sets"][0]["set"]);
    shown.sort();
    let mut want = vec![pog_id, kek_id];
    want.sort();
    assert_eq!(shown, want, "{changed}");
    w.db.close().await;
}

/// The version after the step `what`, which must have gone up and logged a `kind` change.
async fn step(w: &World, set: Uuid, v: i64, what: &str, kind: &str) -> i64 {
    let now = w.version(set).await;
    assert!(now > v, "{what}: version {now} did not go past {v}");
    let kinds = w.kinds_after(set, v).await;
    assert!(
        kinds.iter().any(|k| k == kind),
        "{what}: {kinds:?} has no {kind}"
    );
    now
}

fn ids_text(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn persisted_queries_over_get_miss_hit_refuse_mutations_and_cache_publicly() {
    let Some(w) = World::new().await else {
        return;
    };
    let site = w.user("1", "owner", SessionKind::Site).await;
    let console = w.user("2", "dev", SessionKind::Console).await;
    let query = "{ globalSet { id name } }";
    let hash = cyex_tv_api::gql::hash_of(query);
    let ext = |h: &str| json!({ "persistedQuery": { "version": 1, "sha256Hash": h } }).to_string();

    // Miss: the hash alone is unknown.
    let r = w.get_gql(&[("extensions", ext(&hash))], &[]).await;
    assert_eq!(code(&r.body), "persisted_query_not_found", "{}", r.body);
    assert_eq!(r.body["errors"][0]["message"], "PersistedQueryNotFound");
    assert_eq!(header(&r, "cache-control"), "no-store");
    // A wrong hash with the text is refused, and stores nothing.
    let r = w
        .get_gql(
            &[
                ("query", query.to_owned()),
                ("extensions", ext(&"0".repeat(64))),
            ],
            &[],
        )
        .await;
    assert_eq!(code(&r.body), "persisted_query_mismatch");
    let r = w.get_gql(&[("extensions", ext("nothex"))], &[]).await;
    assert_eq!(code(&r.body), "bad_persisted_query");
    // Register with the text, then hit by the hash alone.
    let r = w
        .get_gql(
            &[("query", query.to_owned()), ("extensions", ext(&hash))],
            &[],
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body["errors"].is_null(), "{}", r.body);
    let hit = w.get_gql(&[("extensions", ext(&hash))], &[]).await;
    assert_eq!(hit.status, StatusCode::OK);
    assert_eq!(hit.body["data"], r.body["data"]);
    // Public: cacheable, with an ETag, a 304, and Vary on Authorization.
    let cache = header(&hit, "cache-control");
    assert!(cache.starts_with("public, max-age=30"), "{cache}");
    assert!(
        header(&hit, "vary")
            .to_lowercase()
            .contains("authorization")
    );
    let etag = header(&hit, "etag");
    assert!(!etag.is_empty());
    let again = w
        .get_gql(&[("extensions", ext(&hash))], &[("if-none-match", etag)])
        .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    // POST takes persisted queries too, and still answers as before.
    let r = w
        .post_gql(
            None,
            json!({ "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } } }),
        )
        .await;
    assert!(r.body["errors"].is_null(), "{}", r.body);
    assert_eq!(r.body["data"], hit.body["data"]);

    // Mutations never run over GET: by text, or persisted (registered over POST) by hash.
    let mutation = "mutation { revokeOtherSessions }";
    let r = w.get_gql(&[("query", mutation.to_owned())], &[]).await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(code(&r.body), "post_required");
    assert_eq!(header(&r, "allow"), "POST");
    let m_hash = cyex_tv_api::gql::hash_of(mutation);
    w.post_gql(Some(&site), json!({ "query": mutation, "extensions": { "persistedQuery": { "version": 1, "sha256Hash": m_hash } } }))
        .await;
    let r = w
        .get_gql(
            &[("extensions", ext(&m_hash))],
            &[("authorization", format!("Bearer {}", console.token))],
        )
        .await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(code(&r.body), "post_required");
    let sub = "subscription { events(topics: [\"set:1\"]) { id } }";
    let r = w.get_gql(&[("query", sub.to_owned())], &[]).await;
    assert_eq!(code(&r.body), "post_required");
    // A document mixing a query with a mutation is refused whole.
    let r = w
        .get_gql(
            &[
                (
                    "query",
                    "query A { globalSet { id } } mutation B { revokeOtherSessions }".to_owned(),
                ),
                ("operationName", "A".to_owned()),
            ],
            &[],
        )
        .await;
    assert_eq!(code(&r.body), "post_required");

    // The cookie is never read over GET: a signed-in browser runs signed out there.
    let me = "{ me { id } }";
    let r = w
        .get_gql(
            &[("query", me.to_owned())],
            &[
                (
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, site.token),
                ),
                ("origin", "https://cyex.tv".to_owned()),
            ],
        )
        .await;
    assert_eq!(code(&r.body), "signed_out", "{}", r.body);
    // A Bearer token is: its answers are private.
    let r = w
        .get_gql(
            &[("query", me.to_owned())],
            &[("authorization", format!("Bearer {}", console.token))],
        )
        .await;
    assert!(r.body["errors"].is_null(), "{}", r.body);
    assert!(!r.body["data"]["me"].is_null());
    assert_eq!(header(&r, "cache-control"), "private, no-cache");
    // GET without a query still opens GraphiQL.
    let r = w
        .send(Request::get("/v1/gql").body(Body::empty()).unwrap())
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(header(&r, "content-type").starts_with("text/html"));
    w.db.close().await;
}

/// `POST /v1/sets/lookup` costs one public read per ID sent, as asking for each set would, and
/// serves each set through the same per-instance cache as `GET /v1/sets/{id}`: what a lookup
/// loaded, a single read is served from, and the other way round. GraphQL `sets(ids)` takes one
/// read per ID too.
#[tokio::test]
async fn bulk_set_reads_cost_a_read_per_id_and_share_the_set_cache() {
    use cyex_tv_api::limits::{Limits, Rates};
    let Some(w) = World::with(|state| {
        state
            .with_limits(Limits::new(
                Rates {
                    reads: cyex_tv_shared::ratelimit::Rate::per_hour(6),
                    ..Rates::default()
                },
                false,
            ))
            .with_read_cache(std::time::Duration::from_secs(600))
    })
    .await
    else {
        return;
    };
    let owner = w.user("9601", "owner", SessionKind::Site).await;
    let (a, _) = w.emote(&owner, "wave", false).await;
    let (s1_row, s1) = w.set(&owner, "First", &[a]).await;
    let (_, s2) = w.set(&owner, "Second", &[a]).await;
    let (_, s3) = w.set(&owner, "Third", &[]).await;

    let r = w
        .post("/v1/sets/lookup", json!({ "ids": [s1, s2, s3] }))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(
        ids(&r.body["sets"]),
        vec![s1.clone(), s2.clone(), s3.clone()]
    );
    assert_eq!(
        header(&r, "ratelimit-remaining"),
        "3",
        "three IDs, three reads"
    );

    // Renamed behind the API's back (no event): the single read is served from what the lookup
    // cached, so it still shows the old name.
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emote_sets SET name = 'Renamed' WHERE id = $1")
            .bind(s1_row)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let single = w
        .send(
            Request::get(format!("/v1/sets/{s1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(single.status, StatusCode::OK);
    assert_eq!(
        single.body["name"], "First",
        "served from the lookup's entry"
    );
    assert_eq!(single.body, r.body["sets"][0], "the same body either way");

    let r = w.post("/v1/sets/lookup", json!({ "ids": [s1, s2] })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["sets"][0]["name"], "First");
    assert_eq!(header(&r, "ratelimit-remaining"), "0");
    let r = w.post("/v1/sets/lookup", json!({ "ids": [s1] })).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(header(&r, "ratelimit-remaining"), "0");

    // GraphQL `sets(ids)` takes from the same reads, so it is refused now too.
    let g = w
        .gql(
            None,
            "query($ids: [ID!]!) { sets(ids: $ids) { id } }",
            json!({ "ids": [s1] }),
        )
        .await;
    assert_eq!(code(&g), "rate_limited", "{g}");
}

/// What someone may edit on a channel is read for all of its sets at once.
#[tokio::test]
async fn editable_sets_take_the_same_statements_for_two_sets_or_twenty() {
    let Some(w) = World::new().await else {
        return;
    };
    let few = w.user("81", "few", SessionKind::Site).await;
    let many = w.user("82", "many", SessionKind::Site).await;
    let viewer = w.user("83", "viewer", SessionKind::Site).await;
    for (owner, id, login, n) in [(&few, "81", "few", 2), (&many, "82", "many", 20)] {
        let mut conn = w.db.conn().await;
        channels::upsert(&mut conn, owner.id, Platform::Twitch, id, login)
            .await
            .unwrap();
        cyex_tv_db::editors::add(&mut conn, owner.id, viewer.id, &["emotes".to_owned()], None)
            .await
            .unwrap();
        drop(conn);
        for i in 0..n {
            w.set(owner, &format!("Set {i}"), &[]).await;
        }
    }
    let query = "query($c: String!) {
        channelEditableSets(platform: TWITCH, id: $c) { role sets { access set { id } } }
    }";
    // Warm what is read once per account and per ID.
    for c in ["81", "82"] {
        w.gql(Some(&viewer), query, json!({ "c": c })).await;
    }
    let (two, a) = statements(w.gql(Some(&viewer), query, json!({ "c": "81" }))).await;
    let (twenty, b) = statements(w.gql(Some(&viewer), query, json!({ "c": "82" }))).await;
    for (answer, n) in [(&a, 2), (&b, 20)] {
        let found = data(answer, "channelEditableSets");
        assert_eq!(found["role"], "ACCOUNT_EDITOR", "{answer}");
        let sets = found["sets"].as_array().unwrap();
        assert_eq!(sets.len(), n, "{answer}");
        assert!(sets.iter().all(|s| s["access"] == "ACCOUNT_EDITOR"));
    }
    assert!(two > 0, "statements are counted");
    assert_eq!(two, twenty);
    w.db.close().await;
}
