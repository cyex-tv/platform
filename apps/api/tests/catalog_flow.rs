//! Channels, sets, members, editors and the chat-client reads, through the real router against a
//! real Postgres. Accounts are made directly in the database and call with site (cookie) sessions,
//! so these tests don't depend on the OAuth flow (`auth_flow.rs` covers that). They run when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skip otherwise.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{channels, ids, outbox, roles};
use cyex_tv_hub::feeder::Feeder;
use cyex_tv_shared::model::{EmoteState, Platform};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

struct World {
    db: TestDb,
    app: Router,
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth).with_cdn_url("https://cdn.example.test/");
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// With the read cache on and a feeder keeping it current, as the api binary runs. The feeder
    /// is driven here by ticks, so the test can read how far it got (the number returned).
    async fn cached() -> Option<(Self, tokio::task::JoinHandle<()>, Arc<AtomicI64>)> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test/")
            .with_read_cache(std::time::Duration::from_secs(60));
        let fed = Arc::new(AtomicI64::new(0));
        let feeder = tokio::spawn({
            let (db, hub, fed) = (state.db.clone(), state.hub.clone(), fed.clone());
            async move {
                let mut feeder = Feeder::new(0).with_gap_wait(std::time::Duration::from_millis(50));
                loop {
                    while let Ok((_, true)) = feeder.tick(&db, &hub).await {}
                    fed.store(feeder.watermark(), Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
        });
        Some((
            Self {
                app: cyex_tv_api::app(state),
                db,
            },
            feeder,
            fed,
        ))
    }

    /// A Twitch user with a channel and a site session.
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
        channels::upsert(
            &mut conn,
            signed.account.id,
            Platform::Twitch,
            twitch_id,
            &login,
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

    async fn emote(&self, owner: &User, name: &str, state: EmoteState, private: bool) -> String {
        let mut conn = self.db.conn().await;
        let emote = emotes::create(
            &mut conn,
            &NewEmote {
                owner_account_id: owner.id,
                name,
                private,
                ..NewEmote::default()
            },
        )
        .await
        .unwrap();
        if state != EmoteState::Pending {
            emotes::set_state(&mut conn, emote.id, state).await.unwrap();
        }
        self.db.public(emote.id).await
    }

    async fn grant(&self, user: &User, permission: &str) {
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: &format!("{permission} holders {}", ids::to_text(user.id)),
                description: None,
                position: 10,
                permissions: &[permission],
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, user.id, role.id, None)
            .await
            .unwrap();
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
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
        let reply = self
            .send(
                request
                    .body(Body::from(
                        json!({ "query": query, "variables": variables }).to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);
        reply.body
    }

    async fn get(&self, uri: &str, if_none_match: Option<&str>) -> Reply {
        let mut request = Request::get(uri);
        if let Some(tag) = if_none_match {
            request = request.header("if-none-match", tag);
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }

    async fn create_set(&self, user: &User, name: &str, kind: &str) -> String {
        let r = self
            .gql(
                Some(user),
                "mutation($n: String!, $k: SetKind!) { createSet(input: { name: $n, kind: $k }) { id kind capacity } }",
                json!({ "n": name, "k": kind }),
            )
            .await;
        r["data"]["createSet"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    async fn add(&self, user: &User, set: &str, emote: &str, alias: Option<&str>) -> Value {
        self.gql(
            Some(user),
            "mutation($s: String!, $e: String!, $n: String) { addSetEmote(setId: $s, emoteId: $e, input: { name: $n }) { name emote { id name state } } }",
            json!({ "s": set, "e": emote, "n": alias }),
        )
        .await
    }

    async fn events(&self) -> Vec<outbox::Event> {
        let mut conn = self.db.conn().await;
        sqlx::query_as(
            "SELECT id, type, topics, set_id, payload, created_at FROM events_outbox ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }

    /// Audit actions oldest first, without the owners' own changes, which are audited for their
    /// public activity feed (they have a subject account; see tests/activity.rs).
    async fn audit_actions(&self) -> Vec<String> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(
            "SELECT action FROM audit_log WHERE subject_account_id IS NULL ORDER BY id",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    }
}

/// The chat-client reads are shared from the cache until an event says they changed.
#[tokio::test]
async fn cached_reads_follow_events() {
    let Some((w, feeder, fed)) = World::cached().await else {
        return;
    };
    let alice = w.user("151").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let first = w
        .emote(&alice, "cacheOne", EmoteState::Approved, false)
        .await;
    let second = w
        .emote(&alice, "cacheTwo", EmoteState::Approved, false)
        .await;
    w.add(&alice, &set, &first, None).await;
    // Wait until the feeder has handed over every event so far, so none can drop the entry made
    // below, and let the cache take them in.
    let uri = format!("/v1/sets/{set}");
    let last = {
        let mut conn = w.db.conn().await;
        outbox::latest_id(&mut conn).await.unwrap()
    };
    common::wait_until("the feeder to hand over every event", || async {
        fed.load(Ordering::SeqCst) >= last
    })
    .await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    common::wait_until("the set to show its emote", || async {
        w.get(&uri, None).await.body["emotes"]
            .as_array()
            .map(Vec::len)
            == Some(1)
    })
    .await;
    let read = w.get(&uri, None).await;
    let etag = read.headers["etag"].to_str().unwrap().to_owned();

    // A change that makes no event isn't seen while the entry lasts...
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emote_sets SET name = 'Renamed' WHERE id = $1")
        .bind(w.db.row(&set).await)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let same = w.get(&uri, Some(&etag)).await;
    assert_eq!(same.status, StatusCode::NOT_MODIFIED);
    // ...and an event about the set drops it: the next read has both changes.
    w.add(&alice, &set, &second, None).await;
    let mut fresh = None;
    for _ in 0..100 {
        let r = w.get(&uri, Some(&etag)).await;
        if r.status == StatusCode::OK {
            fresh = Some(r);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let fresh = fresh.expect("the event never dropped the cached set");
    assert_eq!(fresh.body["name"], "Renamed");
    assert_eq!(fresh.body["emotes"].as_array().unwrap().len(), 2);
    assert_ne!(fresh.headers["etag"].to_str().unwrap(), etag);

    // Not found is shared too, and still a 404 with the error body.
    let r = w.get("/v1/sets/01HZZZZZZZZZZZZZZZZZZZZZZZ", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["error"], "not_found");
    feeder.abort();
    w.db.close().await;
}

/// A delta read (`?since=`) is shared like the set and dropped by the same events: a second
/// change inside the entry's lifetime is not answered from the entry the first one left.
#[tokio::test]
async fn cached_delta_reads_follow_events() {
    let Some((w, feeder, fed)) = World::cached().await else {
        return;
    };
    let alice = w.user("171").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let mut emotes = Vec::new();
    for name in ["deltaOne", "deltaTwo", "deltaThree"] {
        emotes.push(w.emote(&alice, name, EmoteState::Approved, false).await);
    }
    w.add(&alice, &set, &emotes[0], None).await;
    let last = {
        let mut conn = w.db.conn().await;
        outbox::latest_id(&mut conn).await.unwrap()
    };
    common::wait_until("the feeder to hand over every event", || async {
        fed.load(Ordering::SeqCst) >= last
    })
    .await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    common::wait_until("the set to show its emote", || async {
        w.get(&format!("/v1/sets/{set}"), None).await.body["emotes"]
            .as_array()
            .map(Vec::len)
            == Some(1)
    })
    .await;
    let version = w.get(&format!("/v1/sets/{set}"), None).await.body["version"]
        .as_i64()
        .unwrap();
    let added = |r: &Reply| r.body["added"].as_array().map(Vec::len);

    // Nothing changed since `version`. The answer is kept: a change that makes no event isn't
    // seen while the entry lasts.
    let uri = format!("/v1/sets/{set}?since={version}");
    let nothing = w.get(&uri, None).await;
    assert_eq!(nothing.status, StatusCode::OK, "{}", nothing.body);
    assert_eq!(nothing.body["version"], version);
    assert_eq!(nothing.body["full"], false);
    assert_eq!(added(&nothing), Some(0));
    assert_eq!(
        nothing.headers["cache-control"],
        "public, max-age=30, stale-while-revalidate=60, stale-if-error=600"
    );
    let etag = nothing.headers["etag"].to_str().unwrap().to_owned();
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emote_sets SET name = 'Renamed' WHERE id = $1")
        .bind(w.db.row(&set).await)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let same = w.get(&uri, None).await;
    assert_eq!(same.body["name"], "Main", "served from the entry");
    assert_eq!(same.headers["etag"].to_str().unwrap(), etag);
    assert_eq!(
        w.get(&uri, Some(&etag)).await.status,
        StatusCode::NOT_MODIFIED
    );

    // The first change drops the entry: the same question now has an answer.
    w.add(&alice, &set, &emotes[1], None).await;
    let mut first = None;
    for _ in 0..100 {
        let r = w.get(&uri, None).await;
        if added(&r) == Some(1) {
            first = Some(r);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let first = first.expect("the event never dropped the cached delta");
    assert_eq!(first.body["name"], "Renamed");
    let after_first = first.body["version"].as_i64().unwrap();
    assert!(after_first > version);
    // A client that took the first change asks from there, and that answer is kept too.
    let caught_up = format!("/v1/sets/{set}?since={after_first}");
    assert_eq!(added(&w.get(&caught_up, None).await), Some(0));

    // The second change, seconds into entries that last a minute: neither is served stale.
    w.add(&alice, &set, &emotes[2], None).await;
    let mut second = false;
    for _ in 0..100 {
        if added(&w.get(&caught_up, None).await) == Some(1)
            && added(&w.get(&uri, None).await) == Some(2)
        {
            second = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(second, "a cached delta outlived the set's second change");

    // A `since` that can't be answered with a delta is a resync with the whole set. It is kept
    // like the set, for every such `since`, and goes with it.
    let resync = |since: i64| format!("/v1/sets/{set}?since={since}");
    let full = w.get(&resync(99_999), None).await;
    assert_eq!(full.body["full"], true, "{}", full.body);
    assert_eq!(full.body["set"]["name"], "Renamed");
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emote_sets SET name = 'Again' WHERE id = $1")
        .bind(w.db.row(&set).await)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let kept = w.get(&resync(88_888), None).await;
    assert_eq!(kept.body["since"], 88_888);
    assert_eq!(kept.body["set"], full.body["set"], "served from the entry");
    let r = w
        .gql(
            Some(&alice),
            "mutation($s: String!) { updateSet(id: $s, input: { name: \"Last\" }) { name } }",
            json!({ "s": set }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        w.get(&resync(99_999), None).await.body["set"]["name"],
        "Last"
    );

    feeder.abort();
    w.db.close().await;
}

/// A running feeder and the watermark it reached.
type Fed = (tokio::task::JoinHandle<()>, Arc<AtomicI64>);

/// An api instance's router with the read cache on, as the api binary runs it, and (`feed`) a
/// feeder keeping it current, with the watermark it reached.
fn instance(db: &TestDb, feed: bool) -> (Router, Option<Fed>) {
    let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
    let state = AppState::new(db.pool.clone(), auth)
        .with_cdn_url("https://cdn.example.test/")
        .with_read_cache(std::time::Duration::from_secs(60));
    let feeder = feed.then(|| {
        let fed = Arc::new(AtomicI64::new(0));
        let task = tokio::spawn({
            let (db, hub, fed) = (state.db.clone(), state.hub.clone(), fed.clone());
            async move {
                let mut feeder = Feeder::new(0).with_gap_wait(std::time::Duration::from_millis(50));
                loop {
                    while let Ok((_, true)) = feeder.tick(&db, &hub).await {}
                    fed.store(feeder.watermark(), Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
        });
        (task, fed)
    });
    (cyex_tv_api::app(state), feeder)
}

async fn status_on(app: &Router, uri: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Making a set private, renaming it or deleting it makes no client event, but every instance's
/// cached read of it goes: at once on the instance that made the change (it has no feeder here),
/// and on another instance as soon as its feeder hands over the `cache.forget` event.
#[tokio::test]
async fn set_privacy_rename_and_delete_drop_cached_reads_everywhere() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (here, _) = instance(&db, false);
    let (there, feeder) = instance(&db, true);
    let (feeder, fed) = feeder.unwrap();
    let w = World { db, app: here };
    let alice = w.user("161").await;
    let hidden = w.create_set(&alice, "Main", "CHANNEL").await;
    let renamed = w.create_set(&alice, "Second", "CHANNEL").await;
    let deleted = w.create_set(&alice, "Third", "CHANNEL").await;
    let last = {
        let mut conn = w.db.conn().await;
        outbox::latest_id(&mut conn).await.unwrap()
    };
    common::wait_until("the other feeder to hand over every event", || async {
        fed.load(Ordering::SeqCst) >= last
    })
    .await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    let uri = |set: &str| format!("/v1/sets/{set}");
    for set in [&hidden, &renamed, &deleted] {
        assert_eq!(w.get(&uri(set), None).await.status, StatusCode::OK);
        assert_eq!(status_on(&there, &uri(set)).await.0, StatusCode::OK);
    }

    let update = "mutation($id: String!, $input: UpdateSetInput!) { updateSet(id: $id, input: $input) { id } }";
    // Only staff hide a set now (every set is public, ADR 0017 amendment 2026/11/22).
    w.grant(&alice, "sets.edit_any").await;
    let r = w
        .gql(
            Some(&alice),
            update,
            json!({ "id": hidden, "input": { "visibility": "PRIVATE" } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(
            Some(&alice),
            update,
            json!({ "id": renamed, "input": { "name": "Renamed" } }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(
            Some(&alice),
            "mutation($id: String!) { deleteSet(id: $id) }",
            json!({ "id": deleted }),
        )
        .await;
    assert_eq!(r["data"]["deleteSet"], true, "{r}");

    // Here: at once, with no feeder.
    assert_eq!(
        w.get(&uri(&hidden), None).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(w.get(&uri(&renamed), None).await.body["name"], "Renamed");
    assert_eq!(
        w.get(&uri(&deleted), None).await.status,
        StatusCode::NOT_FOUND
    );
    // There: once its feeder has the event (the entries would last a minute otherwise).
    common::wait_until("the other instance to drop the private set", || async {
        status_on(&there, &uri(&hidden)).await.0 == StatusCode::NOT_FOUND
    })
    .await;
    common::wait_until("the other instance to show the new name", || async {
        status_on(&there, &uri(&renamed)).await.1["name"] == "Renamed"
    })
    .await;
    common::wait_until("the other instance to drop the deleted set", || async {
        status_on(&there, &uri(&deleted)).await.0 == StatusCode::NOT_FOUND
    })
    .await;
    // The internal event reaches no client topic.
    let forgets: Vec<_> = w
        .events()
        .await
        .into_iter()
        .filter(|e| e.event_type == outbox::CACHE_FORGET)
        .collect();
    assert_eq!(forgets.len(), 3, "{forgets:?}");
    assert!(forgets.iter().all(|e| e.topics == [outbox::INTERNAL_TOPIC]));
    feeder.abort();
    w.db.close().await;
}

/// An emote in no set, or only in a personal one, makes no event that names it to clients, and
/// still every instance drops its cached read when it changes or is merged.
#[tokio::test]
async fn a_changed_emote_without_a_set_drops_its_cached_reads_everywhere() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (here, _) = instance(&db, false);
    let (there, feeder) = instance(&db, true);
    let (feeder, fed) = feeder.unwrap();
    let w = World { db, app: here };
    let alice = w.user("171").await;
    let staff = w.user("172").await;
    w.grant(&staff, "emotes.edit_any").await;
    w.grant(&staff, "emotes.merge").await;
    let edited = w.emote(&alice, "Edited", EmoteState::Approved, false).await;
    let personal = w.emote(&alice, "Mine", EmoteState::Approved, false).await;
    let flagged = w
        .emote(&alice, "Flagged", EmoteState::Approved, false)
        .await;
    let source = w.emote(&alice, "Source", EmoteState::Approved, false).await;
    let last = {
        let mut conn = w.db.conn().await;
        let set = cyex_tv_db::sets::ensure_personal(&mut conn, alice.id)
            .await
            .unwrap();
        let slot = cyex_tv_db::sets::NewMember {
            emote_id: w.db.row(&personal).await,
            name: None,
            added_by: None,
        };
        cyex_tv_db::sets::add_member(&mut conn, set.id, slot)
            .await
            .unwrap();
        outbox::latest_id(&mut conn).await.unwrap()
    };
    common::wait_until("the other feeder to hand over every event", || async {
        fed.load(Ordering::SeqCst) >= last
    })
    .await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    let uri = |emote: &str| format!("/v1/emotes/{emote}");
    for emote in [&edited, &personal, &flagged, &source] {
        let (status, body) = status_on(&there, &uri(emote)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["flags"]["zero_width"], false, "{body}");
    }

    // One at a time: an `emote.updated` for one emote would drop the reads of them all.
    let update =
        "mutation($id: String!) { updateEmote(id: $id, input: { zeroWidth: true }) { id } }";
    let flags =
        "mutation($id: String!) { setEmoteFlags(id: $id, input: { zeroWidth: true }) { id } }";
    for (who, change, emote) in [
        (&alice, update, &edited),
        (&alice, update, &personal),
        (&staff, flags, &flagged),
    ] {
        let r = w.gql(Some(who), change, json!({ "id": emote })).await;
        assert!(r["errors"].is_null(), "{r}");
        common::wait_until("the other instance to show the change", || async {
            status_on(&there, &uri(emote)).await.1["flags"]["zero_width"] == true
        })
        .await;
    }
    let r = w
        .gql(
            Some(&staff),
            "mutation($id: String!, $into: String!) { mergeEmote(id: $id, intoId: $into) { moved } }",
            json!({ "id": source, "into": edited }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    common::wait_until("the other instance to send on to the target", || async {
        status_on(&there, &uri(&source)).await.0 == StatusCode::MOVED_PERMANENTLY
    })
    .await;
    // Once for each change.
    let forgets = w.events().await;
    let forgets = forgets
        .iter()
        .filter(|e| e.event_type == outbox::CACHE_FORGET);
    assert_eq!(forgets.count(), 4);
    feeder.abort();
    w.db.close().await;
}

#[tokio::test]
async fn channel_sets_pending_emotes_and_public_reads() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("101").await;

    let set = w.create_set(&alice, "  Main  ", "CHANNEL").await;
    let pending = w
        .emote(&alice, "alicePending", EmoteState::Pending, true)
        .await;
    let approved = w
        .emote(&alice, "aliceOk", EmoteState::Approved, false)
        .await;
    let r = w.add(&alice, &set, &pending, None).await;
    assert_eq!(r["data"]["addSetEmote"]["emote"]["state"], "PENDING", "{r}");
    let r = w.add(&alice, &set, &approved, Some("OK")).await;
    assert_eq!(r["data"]["addSetEmote"]["name"], "OK");

    // The owner sees both; the public read leaves out the private pending one.
    let mine = w
        .gql(
            Some(&alice),
            "{ mySets { id name capacity emotes { name } } }",
            json!({}),
        )
        .await;
    assert_eq!(mine["data"]["mySets"][0]["name"], "Main");
    assert_eq!(mine["data"]["mySets"][0]["capacity"], 1000);
    assert_eq!(
        mine["data"]["mySets"][0]["emotes"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let public = w.get(&format!("/v1/sets/{set}"), None).await;
    assert_eq!(public.status, StatusCode::OK);
    let names: Vec<&str> = public.body["emotes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["OK"]);
    assert_eq!(public.body["owner"]["display_name"], "user101");
    assert_eq!(
        public.headers["cache-control"],
        "public, max-age=30, stale-while-revalidate=60, stale-if-error=600"
    );
    assert_eq!(public.headers["vary"], "Accept-Encoding");

    // ETag round trip, then a change makes a new one.
    let etag = public.headers["etag"].to_str().unwrap().to_owned();
    let again = w.get(&format!("/v1/sets/{set}"), Some(&etag)).await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    assert_eq!(again.headers["etag"].to_str().unwrap(), etag);
    let mut conn = w.db.conn().await;
    emotes::set_state(&mut conn, w.db.row(&pending).await, EmoteState::Approved)
        .await
        .unwrap();
    drop(conn);
    let changed = w.get(&format!("/v1/sets/{set}"), Some(&etag)).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_eq!(changed.body["emotes"].as_array().unwrap().len(), 2);

    // Unknown or malformed IDs are 404 with the error body.
    for uri in ["/v1/sets/not-an-id", "/v1/sets/01HZZZZZZZZZZZZZZZZZZZZZZZ"] {
        let r = w.get(uri, None).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(r.body["error"], "not_found");
        // A public miss is kept by shared caches for a moment, like the set, only shorter.
        assert_eq!(
            r.headers["cache-control"], "public, max-age=30, stale-while-revalidate=60",
            "{uri}"
        );
        assert_eq!(r.headers["vary"], "Accept-Encoding", "{uri}");
        assert!(!r.headers.contains_key("etag"), "{uri}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn emote_modifiers_setting_and_table() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("211").await;
    let bob = w.user("212").await;

    // The table, for clients to follow.
    let r = w
        .gql(None, "{ emoteModifiers { code name moving } }", json!({}))
        .await;
    let table = r["data"]["emoteModifiers"].as_array().expect("table");
    assert_eq!(table.len(), 10, "{r}");
    assert_eq!(
        table[0],
        json!({ "code": "w", "name": "Wide", "moving": false })
    );
    assert_eq!(table[9]["code"], "rb");

    // Every channel starts with all of them, in GraphQL and the REST read.
    let read = "query($id: String!) { channel(platform: TWITCH, id: $id) { modifiers } }";
    let r = w.gql(None, read, json!({ "id": "211" })).await;
    assert_eq!(r["data"]["channel"]["modifiers"], "ALL", "{r}");
    let channel = w.get("/v1/channels/twitch/211", None).await;
    assert_eq!(channel.body["modifiers"], "all");

    let update = "mutation($id: String!, $m: EmoteModifierMode) { updateChannelSettings(platform: TWITCH, id: $id, input: { modifiers: $m }) { modifiers allowPersonalEmotes } }";
    let r = w
        .gql(Some(&alice), update, json!({ "id": "211", "m": "STILL" }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["modifiers"], "STILL",
        "{r}"
    );
    assert_eq!(
        r["data"]["updateChannelSettings"]["allowPersonalEmotes"],
        true
    );
    // The cached read is dropped at once.
    let channel = w.get("/v1/channels/twitch/211", None).await;
    assert_eq!(channel.body["modifiers"], "still");

    // Someone else's channel, and a value that isn't one.
    let r = w
        .gql(Some(&bob), update, json!({ "id": "211", "m": "OFF" }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(Some(&alice), update, json!({ "id": "211", "m": "SOME" }))
        .await;
    assert!(r["errors"].is_array(), "{r}");
    let r = w
        .gql(Some(&alice), update, json!({ "id": "211", "m": "OFF" }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["modifiers"], "OFF",
        "{r}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn channel_sets_start_shared_and_can_be_split_without_losing_either_set() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("245").await;
    let bob = w.user("246").await;
    let one = w.create_set(&alice, "One", "CHANNEL").await;
    let two = w.create_set(&alice, "Two", "CHANNEL").await;
    let update = "mutation($i: UpdateChannelSettingsInput!){ updateChannelSettings(platform: TWITCH,id: \"245\",input:$i){ activeSetId separateSets } }";
    let change = |i: Value| json!({"i":i});
    let r = w
        .gql(Some(&alice), update, change(json!({"activeSetId":one})))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["separateSets"], false,
        "{r}"
    );
    let mut db = w.db.conn().await;
    let linked = channels::upsert(&mut db, alice.id, Platform::Kick, "908", "alice")
        .await
        .unwrap();
    let first = linked.active_set_id.unwrap();
    let read = || async {
        channels::get(&mut *w.db.conn().await, linked.id)
            .await
            .unwrap()
            .unwrap()
    };
    let r = w
        .gql(Some(&alice), update, change(json!({"activeSetId":two})))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let second = read().await.active_set_id.unwrap();
    assert_ne!(first, second);
    let r = w
        .gql(Some(&bob), update, change(json!({"separateSets":true})))
        .await;
    assert_eq!(code(&r), "forbidden");
    let r = w
        .gql(
            Some(&alice),
            update,
            change(json!({"separateSets":true,"activeSetId":one})),
        )
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["separateSets"], true,
        "{r}"
    );
    assert_eq!(read().await.active_set_id, Some(second));
    let r = w
        .gql(Some(&alice), update, change(json!({"separateSets":false})))
        .await;
    assert_eq!(code(&r), "invalid_active_set");
    let r = w
        .gql(
            Some(&alice),
            update,
            change(json!({"separateSets":false,"activeSetId":one})),
        )
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["separateSets"], false,
        "{r}"
    );
    assert_eq!(read().await.active_set_id, Some(first));
    assert!(!read().await.separate_sets);
}

#[tokio::test]
async fn active_set_and_channel_reads() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("201").await;
    let bob = w.user("202").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let bobs = w.create_set(&bob, "Bob's", "CHANNEL").await;
    let personal = w.create_set(&alice, "Mine", "PERSONAL").await;

    let update = "mutation($id: String!, $s: String, $p: Boolean) { updateChannelSettings(platform: TWITCH, id: $id, input: { activeSetId: $s, allowPersonalEmotes: $p }) { activeSetId allowPersonalEmotes login } }";
    let r = w
        .gql(
            Some(&alice),
            update,
            json!({ "id": "201", "s": set, "p": false }),
        )
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        set.as_str(),
        "{r}"
    );
    assert_eq!(
        r["data"]["updateChannelSettings"]["allowPersonalEmotes"],
        false
    );

    // Someone else's set, a personal set, or someone else's channel.
    for (who, id, s, expected) in [
        (&alice, "201", bobs.as_str(), "invalid_active_set"),
        (&alice, "201", personal.as_str(), "invalid_active_set"),
        (&bob, "201", bobs.as_str(), "forbidden"),
        (&alice, "999", set.as_str(), "not_found"),
    ] {
        let r = w.gql(Some(who), update, json!({ "id": id, "s": s })).await;
        assert_eq!(code(&r), expected, "{r}");
    }

    let channel = w.get("/v1/channels/twitch/201", None).await;
    assert_eq!(channel.status, StatusCode::OK);
    assert_eq!(channel.body["active_set_id"], set.as_str());
    assert_eq!(channel.body["login"], "user201");
    assert_eq!(channel.body["allow_personal_emotes"], false);
    assert!(channel.headers.contains_key("etag"));
    // The channel pointer is the short one.
    assert_eq!(
        channel.headers["cache-control"],
        "public, max-age=10, stale-while-revalidate=30, stale-if-error=300"
    );
    let missing = w.get("/v1/channels/kick/201", None).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    // A channel not on cyex.tv: a public miss, no longer fresh than the channel pointer.
    assert_eq!(
        missing.headers["cache-control"],
        "public, max-age=10, stale-while-revalidate=30"
    );
    assert_eq!(missing.headers["vary"], "Accept-Encoding");
    assert_eq!(
        w.get("/v1/channels/youtube/201", None).await.status,
        StatusCode::BAD_REQUEST
    );

    let r = w
        .gql(
            None,
            r#"{ channelByLogin(platform: TWITCH, login: "USER201") { platformChannelId } }"#,
            json!({}),
        )
        .await;
    assert_eq!(r["data"]["channelByLogin"]["platformChannelId"], "201");

    // The change went out on the channel's topic.
    let events = w.events().await;
    let changed = events
        .iter()
        .find(|e| e.event_type == "channel.active_set_changed")
        .unwrap();
    assert_eq!(changed.topics, ["channel:twitch:201"]);

    // The active set can't be deleted until it is cleared.
    let delete = "mutation($id: String!) { deleteSet(id: $id) }";
    assert_eq!(
        code(&w.gql(Some(&alice), delete, json!({ "id": set })).await),
        "set_in_use"
    );
    let r = w
        .gql(Some(&alice), update, json!({ "id": "201", "s": "" }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        Value::Null
    );
    let r = w.gql(Some(&alice), delete, json!({ "id": set })).await;
    assert_eq!(r["data"]["deleteSet"], true);
    w.db.close().await;
}

#[tokio::test]
async fn member_rules_and_events() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("301").await;
    let bob = w.user("302").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let r = w
        .gql(
            Some(&alice),
            "mutation($id: String!, $s: String) { updateChannelSettings(platform: TWITCH, id: $id, input: { activeSetId: $s }) { activeSetId } }",
            json!({ "id": "301", "s": set }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    let bobs_pending = w
        .emote(&bob, "bobPending", EmoteState::Pending, false)
        .await;
    let bobs_private = w
        .emote(&bob, "bobPrivate", EmoteState::Approved, true)
        .await;
    let rejected = w.emote(&alice, "nope", EmoteState::Rejected, false).await;
    let ok = w.emote(&bob, "bobOk", EmoteState::Approved, false).await;

    // Someone else's emote that waits for review: unlisted, so any channel set takes it.
    let r = w.add(&alice, &set, &bobs_pending, None).await;
    assert_eq!(r["data"]["addSetEmote"]["emote"]["state"], "PENDING", "{r}");
    let r = w
        .gql(
            Some(&alice),
            "mutation($s: String!, $e: String!) { removeSetEmote(setId: $s, emoteId: $e) }",
            json!({ "s": set, "e": bobs_pending }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        code(&w.add(&alice, &set, &bobs_private, None).await),
        "emote_private"
    );
    assert_eq!(
        code(&w.add(&alice, &set, &rejected, None).await),
        "emote_unavailable"
    );
    assert_eq!(
        code(&w.add(&alice, &set, &ok, Some("two words")).await),
        "bad_name"
    );
    assert_eq!(code(&w.add(&bob, &set, &ok, None).await), "forbidden");

    let r = w.add(&alice, &set, &ok, None).await;
    assert_eq!(r["data"]["addSetEmote"]["name"], "bobOk");
    assert_eq!(
        code(&w.add(&alice, &set, &ok, None).await),
        "already_in_set"
    );

    let rename = "mutation($s: String!, $e: String!) { updateSetEmote(setId: $s, emoteId: $e, input: { name: \"Renamed\" }) { name } }";
    let r = w
        .gql(Some(&alice), rename, json!({ "s": set, "e": ok }))
        .await;
    assert_eq!(r["data"]["updateSetEmote"]["name"], "Renamed");

    let remove = "mutation($s: String!, $e: String!) { removeSetEmote(setId: $s, emoteId: $e) }";
    assert_eq!(
        w.gql(Some(&alice), remove, json!({ "s": set, "e": ok }))
            .await["data"]["removeSetEmote"],
        true
    );
    assert_eq!(
        w.gql(Some(&alice), remove, json!({ "s": set, "e": ok }))
            .await["data"]["removeSetEmote"],
        false
    );

    let kinds: Vec<(String, Vec<String>, Value)> = w
        .events()
        .await
        .into_iter()
        .filter(|e| e.event_type.starts_with("set."))
        .map(|e| (e.event_type, e.topics, e.payload["name"].clone()))
        .collect();
    let topics = vec![format!("set:{set}"), "channel:twitch:301".to_owned()];
    assert_eq!(
        kinds,
        [
            // A listed set's creation goes to its owner's user topics (ADR 0017).
            (
                "set.created".to_owned(),
                vec!["user:twitch:301".to_owned()],
                json!("Main")
            ),
            // The one waiting for review, added and taken out again (ADR 0092).
            (
                "set.emote_added".to_owned(),
                topics.clone(),
                json!("bobPending")
            ),
            (
                "set.emote_removed".to_owned(),
                topics.clone(),
                json!("bobPending")
            ),
            ("set.emote_added".to_owned(), topics.clone(), json!("bobOk")),
            (
                "set.emote_renamed".to_owned(),
                topics.clone(),
                json!("Renamed")
            ),
            ("set.emote_removed".to_owned(), topics, json!("Renamed")),
        ]
    );
    // Owners editing their own sets aren't audited as grants or permissions.
    assert!(w.audit_actions().await.is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn editors() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("401").await;
    let bob = w.user("402").await;
    let carol = w.user("403").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let emote = w
        .emote(&carol, "carolOk", EmoteState::Approved, false)
        .await;
    let bobs_pending = w
        .emote(&bob, "bobPending", EmoteState::Pending, false)
        .await;

    let add_editor =
        "mutation($s: String!, $a: String!) { addSetEditor(setId: $s, accountId: $a) }";
    let remove_editor =
        "mutation($s: String!, $a: String!) { removeSetEditor(setId: $s, accountId: $a) }";
    let bob_id = ids::to_text(bob.id);
    let carol_id = ids::to_text(carol.id);

    assert_eq!(
        code(
            &w.gql(Some(&bob), add_editor, json!({ "s": set, "a": bob_id }))
                .await
        ),
        "forbidden"
    );
    let r = w
        .gql(Some(&alice), add_editor, json!({ "s": set, "a": bob_id }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");
    assert_eq!(
        w.gql(Some(&alice), add_editor, json!({ "s": set, "a": bob_id }))
            .await["data"]["addSetEditor"],
        false
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&alice),
                add_editor,
                json!({ "s": set, "a": ids::to_text(alice.id) })
            )
            .await
        ),
        "already_owner"
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&alice),
                add_editor,
                json!({ "s": set, "a": ids::to_text(Uuid::nil()) })
            )
            .await
        ),
        "not_found"
    );

    // Bob edits; Carol can't. Bob can't add editors or delete the set.
    assert_eq!(
        w.add(&bob, &set, &emote, None).await["data"]["addSetEmote"]["name"],
        "carolOk"
    );
    assert_eq!(
        code(&w.add(&carol, &set, &emote, Some("x")).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(Some(&bob), add_editor, json!({ "s": set, "a": carol_id }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&bob),
                "mutation($id: String!) { deleteSet(id: $id) }",
                json!({ "id": set })
            )
            .await
        ),
        "forbidden"
    );
    // A private pending emote may only go in its owner's own sets, even through an editor.
    {
        // Private, so it stays hidden until it is approved (ADR 0092).
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
            .bind(w.db.row(&bobs_pending).await)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    assert_eq!(
        code(&w.add(&bob, &set, &bobs_pending, None).await),
        "not_approved"
    );

    // Bob sees the set among his.
    let mine = w.gql(Some(&bob), "{ mySets { id } }", json!({})).await;
    assert_eq!(mine["data"]["mySets"][0]["id"], set.as_str());

    // An editor may leave.
    let r = w
        .gql(Some(&bob), remove_editor, json!({ "s": set, "a": bob_id }))
        .await;
    assert_eq!(r["data"]["removeSetEditor"], true);
    assert_eq!(
        code(&w.add(&bob, &set, &emote, Some("again")).await),
        "forbidden"
    );

    // On the record of the set's owner, whoever did it.
    let written: Vec<String> = {
        let mut conn = w.db.conn().await;
        sqlx::query_scalar(
            "SELECT action FROM audit_log
              WHERE subject_account_id = $1 AND action LIKE 'set.editor%' ORDER BY id",
        )
        .bind(alice.id)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    };
    assert_eq!(written, ["set.editor_added", "set.editor_removed"]);
    w.db.close().await;
}

#[tokio::test]
async fn personal_sets_and_the_chatter_lookup() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("501").await;
    // A user with no personal set: left out of the lookup.
    let _bob = w.user("502").await;
    let personal = w.create_set(&alice, "Mine", "PERSONAL").await;
    let r = w
        .gql(
            Some(&alice),
            "mutation { createSet(input: { name: \"Again\", kind: PERSONAL }) { id } }",
            json!({}),
        )
        .await;
    assert_eq!(code(&r), "personal_set_exists");
    let r = w
        .gql(
            Some(&alice),
            "mutation { createSet(input: { name: \"G\", kind: GLOBAL }) { id } }",
            json!({}),
        )
        .await;
    assert_eq!(code(&r), "invalid_set_kind");

    let pending = w.emote(&alice, "mine0", EmoteState::Pending, false).await;
    assert_eq!(
        code(&w.add(&alice, &personal, &pending, None).await),
        "not_approved"
    );
    for i in 0..3 {
        let e = w
            .emote(
                &alice,
                &format!("mine{}", i + 1),
                EmoteState::Approved,
                false,
            )
            .await;
        let r = w.add(&alice, &personal, &e, None).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let fourth = w.emote(&alice, "mine4", EmoteState::Approved, false).await;
    let full = w.add(&alice, &personal, &fourth, None).await;
    assert_eq!(code(&full), "set_full");
    // The numbers a client can show: the set holds 3 of 3.
    assert_eq!(full["errors"][0]["extensions"]["limit"], 3, "{full}");
    assert_eq!(full["errors"][0]["extensions"]["current"], 3, "{full}");

    // Events for a personal set reach its owner's user topic.
    let events = w.events().await;
    assert!(
        events[0].topics.contains(&"user:twitch:501".to_owned()),
        "{:?}",
        events[0].topics
    );

    let lookup = |ids: Value| {
        Request::post("/v1/personal-sets/lookup")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({ "platform": "twitch", "user_ids": ids }).to_string(),
            ))
            .unwrap()
    };
    let r = w
        .send(lookup(json!(["501", "502", "501", "nope", "999"])))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let sets = r.body["sets"].as_array().unwrap();
    assert_eq!(sets.len(), 1, "{sets:?}");
    assert_eq!(sets[0]["platform_user_id"], "501");
    assert_eq!(sets[0]["set"]["emotes"].as_array().unwrap().len(), 3);

    let too_many: Vec<String> = (0..101).map(|i| i.to_string()).collect();
    let r = w.send(lookup(json!(too_many))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.body["error"], "too_many");

    let r = w
        .gql(None, r#"{ personalSets(platform: TWITCH, userIds: ["501", "502"]) { platformUserId set { kind } } personalSet(platform: TWITCH, id: "502") { id } }"#, json!({}))
        .await;
    assert_eq!(
        r["data"]["personalSets"],
        json!([{ "platformUserId": "501", "set": { "kind": "PERSONAL" } }])
    );
    assert_eq!(r["data"]["personalSet"], Value::Null);

    // A blocked account's personal set isn't looked up, as its badge and paint aren't.
    for (blocked, sets) in [(true, 0), (false, 1)] {
        let mut conn = w.db.conn().await;
        cyex_tv_db::accounts::set_blocked(&mut conn, alice.id, blocked)
            .await
            .unwrap();
        drop(conn);
        let r = w.send(lookup(json!(["501"]))).await;
        assert_eq!(r.body["sets"].as_array().unwrap().len(), sets, "{blocked}");
    }

    // A personal set can't be deleted, or renamed, by its owner.
    let delete = "mutation($id: String!) { deleteSet(id: $id) }";
    let r = w.gql(Some(&alice), delete, json!({ "id": personal })).await;
    assert_eq!(code(&r), "set_protected");
    let r = w
        .gql(
            Some(&alice),
            "mutation($id: String!) { updateSet(id: $id, input: { name: \"Other\" }) { name } }",
            json!({ "id": personal }),
        )
        .await;
    assert_eq!(code(&r), "set_protected", "{r}");

    // Nor is the default set, though it can be renamed.
    let default = {
        let mut conn = w.db.conn().await;
        cyex_tv_db::sets::create_default(&mut conn, alice.id, "alice")
            .await
            .unwrap()
            .id
    };
    let default_id = w.db.public(default).await;
    let r = w
        .gql(Some(&alice), delete, json!({ "id": default_id }))
        .await;
    assert_eq!(code(&r), "set_protected", "{r}");
    let r = w
        .gql(
            Some(&alice),
            "mutation($id: String!) { updateSet(id: $id, input: { name: \"Renamed\" }) { name } }",
            json!({ "id": default_id }),
        )
        .await;
    assert_eq!(r["data"]["updateSet"]["name"], "Renamed", "{r}");

    // Tags (ADR 0107): cleaned like an emote's, on a personal set too, replaced as a whole.
    let tag = "mutation($id: String!, $t: [String!]) { updateSet(id: $id, input: { tags: $t }) { name tags } }";
    for set in [&default_id, &personal] {
        let r = w
            .gql(
                Some(&alice),
                tag,
                json!({ "id": set, "t": [" Cats ", "art", "cats"] }),
            )
            .await;
        assert_eq!(
            r["data"]["updateSet"]["tags"],
            json!(["art", "cats"]),
            "{r}"
        );
    }
    let read = "query($id: String!) { set(id: $id) { tags } }";
    let r = w.gql(None, read, json!({ "id": default_id })).await;
    assert_eq!(r["data"]["set"]["tags"], json!(["art", "cats"]), "{r}");
    let r = w
        .gql(
            Some(&alice),
            tag,
            json!({ "id": default_id, "t": ["no spaces"] }),
        )
        .await;
    assert_eq!(code(&r), "bad_tag", "{r}");
    let many: Vec<String> = (0..11).map(|n| format!("t{n}")).collect();
    let r = w
        .gql(Some(&alice), tag, json!({ "id": default_id, "t": many }))
        .await;
    assert_eq!(code(&r), "too_many_tags", "{r}");
    let stranger = w.user("509").await;
    let r = w
        .gql(
            Some(&stranger),
            tag,
            json!({ "id": default_id, "t": ["mine"] }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(Some(&alice), tag, json!({ "id": default_id, "t": [] }))
        .await;
    assert_eq!(r["data"]["updateSet"]["tags"], json!([]), "{r}");

    // Staff with sets.edit_any delete both; the personal set comes back empty.
    let admin = w.user("503").await;
    w.grant(&admin, "sets.edit_any").await;
    let r = w
        .gql(Some(&admin), delete, json!({ "id": default_id }))
        .await;
    assert_eq!(r["data"]["deleteSet"], true, "{r}");
    let r = w.gql(Some(&admin), delete, json!({ "id": personal })).await;
    assert_eq!(r["data"]["deleteSet"], true, "{r}");
    // A fresh, empty "Personal" set takes its place (the chatter lookup skips empty ones).
    let fresh = {
        let mut conn = w.db.conn().await;
        let set = cyex_tv_db::sets::personal_for(&mut conn, alice.id)
            .await
            .unwrap()
            .expect("a new personal set");
        let members: i64 =
            sqlx::query_scalar("SELECT count(*) FROM emote_set_members WHERE set_id = $1")
                .bind(set.id)
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        (set.id, set.name, members)
    };
    assert_ne!(w.db.public(fresh.0).await, personal);
    assert_eq!(fresh.1, "Personal");
    assert_eq!(fresh.2, 0);
    w.db.close().await;
}

#[tokio::test]
async fn global_set_and_permissions() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("601").await;
    let mod_user = w.user("602").await;
    let emote = w
        .emote(&alice, "globalOne", EmoteState::Approved, false)
        .await;

    let r = w.get("/v1/sets/global", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["kind"], "global");
    assert_eq!(r.body["owner"], Value::Null);
    // The global set changes rarely: kept longer, and long past an outage.
    assert_eq!(
        r.headers["cache-control"],
        "public, max-age=300, stale-while-revalidate=600, stale-if-error=86400"
    );
    let global = r.body["id"].as_str().unwrap().to_owned();

    assert_eq!(
        code(&w.add(&mod_user, &global, &emote, None).await),
        "forbidden"
    );
    w.grant(&mod_user, "global_set.edit").await;
    let r = w.add(&mod_user, &global, &emote, None).await;
    assert_eq!(r["data"]["addSetEmote"]["name"], "globalOne", "{r}");
    let r = w
        .gql(None, "{ globalSet { emotes { name } } }", json!({}))
        .await;
    assert_eq!(
        r["data"]["globalSet"]["emotes"],
        json!([{ "name": "globalOne" }])
    );

    // Capacity: owners pick 1 to their set_capacity_max (1.000 by default); above needs
    // sets.edit_any (ADR 0017, amendment 2026/11/22).
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let capacity = "mutation($id: String!, $c: Int!) { updateSet(id: $id, input: { capacity: $c }) { capacity } }";
    assert_eq!(
        w.gql(Some(&alice), capacity, json!({ "id": set, "c": 500 }))
            .await["data"]["updateSet"]["capacity"],
        500
    );
    let over = w
        .gql(Some(&alice), capacity, json!({ "id": set, "c": 2000 }))
        .await;
    assert_eq!(code(&over), "capacity_over_limit");
    assert_eq!(over["errors"][0]["extensions"]["limit"], 1000, "{over}");
    assert_eq!(over["errors"][0]["extensions"]["current"], 2000, "{over}");
    assert_eq!(
        code(
            &w.gql(Some(&alice), capacity, json!({ "id": set, "c": 0 }))
                .await
        ),
        "bad_capacity"
    );
    w.add(&alice, &set, &emote, None).await;
    let other = w.emote(&alice, "second", EmoteState::Approved, false).await;
    w.add(&alice, &set, &other, None).await;
    assert_eq!(
        code(
            &w.gql(Some(&alice), capacity, json!({ "id": set, "c": 1 }))
                .await
        ),
        "capacity_too_low"
    );

    // A moderator with sets.edit_any can change anyone's set, and that is audited.
    w.grant(&mod_user, "sets.edit_any").await;
    let r = w
        .gql(Some(&mod_user), capacity, json!({ "id": set, "c": 5000 }))
        .await;
    assert_eq!(r["data"]["updateSet"]["capacity"], 5000, "{r}");
    assert_eq!(
        w.audit_actions().await,
        ["set.emote_added", "set.capacity_changed"]
    );
    w.db.close().await;
}

#[tokio::test]
async fn reads_without_a_session_hide_private_pending_emotes_from_everyone_but_reviewers() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("701").await;
    let reviewer = w.user("702").await;
    let stranger = w.user("703").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let pending = w.emote(&alice, "waiting", EmoteState::Pending, true).await;
    w.add(&alice, &set, &pending, None).await;
    w.grant(&reviewer, "emotes.review").await;

    let query = "query($id: String!) { set(id: $id) { emotes { name } } }";
    let count = |r: &Value| r["data"]["set"]["emotes"].as_array().unwrap().len();
    assert_eq!(count(&w.gql(None, query, json!({ "id": set })).await), 0);
    assert_eq!(
        count(&w.gql(Some(&stranger), query, json!({ "id": set })).await),
        0
    );
    assert_eq!(
        count(&w.gql(Some(&reviewer), query, json!({ "id": set })).await),
        1
    );
    assert_eq!(
        count(&w.gql(Some(&alice), query, json!({ "id": set })).await),
        1
    );
    w.db.close().await;
}

#[tokio::test]
async fn my_emotes_and_set_editors() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("801").await;
    let bob = w.user("802").await;
    let stranger = w.user("803").await;
    w.emote(&alice, "first", EmoteState::Approved, false).await;
    w.emote(&alice, "second", EmoteState::Pending, false).await;
    w.emote(&alice, "third", EmoteState::Rejected, false).await;
    w.emote(&bob, "bobs", EmoteState::Approved, false).await;

    // Every state, newest first, paged; only your own.
    let mine = "query($p: Int, $n: Int) { myEmotes(page: $p, perPage: $n) { total items { name state } } }";
    let r = w.gql(Some(&alice), mine, json!({ "p": 1, "n": 2 })).await;
    assert_eq!(r["data"]["myEmotes"]["total"], 3, "{r}");
    let names: Vec<&str> = r["data"]["myEmotes"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["third", "second"]);
    let r = w.gql(Some(&alice), mine, json!({ "p": 2, "n": 2 })).await;
    assert_eq!(r["data"]["myEmotes"]["items"][0]["name"], "first", "{r}");
    assert_eq!(code(&w.gql(None, mine, json!({})).await), "signed_out");

    // Editors: visible to the owner and the editors, not to anyone else.
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let add = "mutation($s: String!, $a: String!) { addSetEditor(setId: $s, accountId: $a) }";
    let r = w
        .gql(
            Some(&alice),
            add,
            json!({ "s": set, "a": ids::to_text(bob.id) }),
        )
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");
    let editors = "query($s: String!) { setEditors(setId: $s) { id displayName } }";
    for user in [&alice, &bob] {
        let r = w.gql(Some(user), editors, json!({ "s": set })).await;
        assert_eq!(
            r["data"]["setEditors"][0]["id"],
            w.db.public(bob.id).await,
            "{r}"
        );
        assert_eq!(r["data"]["setEditors"][0]["displayName"], "user802");
    }
    assert_eq!(
        code(&w.gql(Some(&stranger), editors, json!({ "s": set })).await),
        "forbidden"
    );
    w.db.close().await;
}

/// Everyone who follows a set or a channel asks again when it tells them something, so a write that
/// changes nothing tells them nothing.
#[tokio::test]
async fn writes_that_change_nothing_tell_nobody() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("951").await;
    let bob = w.user("952").await;
    let set = w.create_set(&alice, "Main", "CHANNEL").await;
    let emote = w.emote(&alice, "same", EmoteState::Approved, false).await;
    w.add(&alice, &set, &emote, None).await;
    let rename = "mutation($s: String!, $e: String!, $n: String!) {
        updateSetEmote(setId: $s, emoteId: $e, input: { name: $n }) { name emote { id } }
    }";
    let pick = "mutation($s: String!) {
        updateChannelSettings(platform: TWITCH, id: \"951\", input: {
            activeSetId: $s, allowPersonalEmotes: true
        }) { activeSetId }
    }";
    let add_editor =
        "mutation($s: String!, $a: String!) { addSetEditor(setId: $s, accountId: $a) }";
    let editor = json!({ "s": set, "a": ids::to_text(bob.id) });
    let r = w.gql(Some(&alice), pick, json!({ "s": set })).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(Some(&alice), add_editor, editor.clone()).await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");

    let state = || async {
        let mut conn = w.db.conn().await;
        sqlx::query_as::<_, (i64, i64, i64, i64)>(
            "SELECT (SELECT count(*) FROM events_outbox), (SELECT count(*) FROM audit_log),
                    (SELECT count(*) FROM notifications),
                    (SELECT version FROM emote_sets WHERE id = $1)::bigint",
        )
        .bind(w.db.row(&set).await)
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    };
    let before = state().await;
    let same = json!({ "s": set, "e": emote, "n": "same" });
    let r = w.gql(Some(&alice), rename, same).await;
    assert_eq!(
        r["data"]["updateSetEmote"],
        json!({ "name": "same", "emote": { "id": emote } }),
        "{r}"
    );
    let r = w.gql(Some(&alice), pick, json!({ "s": set })).await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        set.as_str(),
        "{r}"
    );
    let r = w.gql(Some(&alice), add_editor, editor).await;
    assert_eq!(r["data"]["addSetEditor"], false, "{r}");
    assert_eq!(state().await, before);

    // A real rename still does.
    let new = json!({ "s": set, "e": emote, "n": "other" });
    let r = w.gql(Some(&alice), rename, new).await;
    assert_eq!(r["data"]["updateSetEmote"]["name"], "other", "{r}");
    assert!(state().await.0 > before.0);
    w.db.close().await;
}

const MAKE: &str =
    "mutation($i: CreateSetInput!) { createSet(input: $i) { id isExtra capacity owner { id } } }";

/// Further personal sets (ADR 0120): staff with `sets.personal` make them for themselves and for
/// accounts they reach, nobody else does, and chat clients get them after the personal set.
#[tokio::test]
async fn extra_personal_sets_are_made_by_staff_only_and_reach_chat() {
    let Some(w) = World::new().await else { return };
    let plain = w.user("7001").await;
    let staff = w.user("7002").await;
    let senior = w.user("7003").await;
    w.grant(&staff, "sets.personal").await;
    {
        // `senior` holds a role above the staff one.
        let mut conn = w.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name: "Senior",
                description: None,
                position: 50,
                permissions: &[],
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, senior.id, role.id, None)
            .await
            .unwrap();
        for user in [&plain, &staff, &senior] {
            cyex_tv_db::sets::ensure_personal(&mut conn, user.id)
                .await
                .unwrap();
        }
    }
    let personal = |name: &str, owner: Option<&User>| json!({ "i": { "name": name, "kind": "PERSONAL", "ownerId": owner.map(|u| ids::to_text(u.id)) } });

    // Someone without the permission, asking the API directly: for themselves, and for others.
    let r = w.gql(Some(&plain), MAKE, personal("Mine", None)).await;
    assert_eq!(code(&r), "personal_set_exists", "{r}");
    let r = w
        .gql(Some(&plain), MAKE, personal("Yours", Some(&staff)))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    // Staff don't reach an account above theirs, and the permission makes no channel sets there.
    let r = w
        .gql(Some(&staff), MAKE, personal("Up", Some(&senior)))
        .await;
    assert!(matches!(code(&r), "forbidden" | "not_below_you"), "{r}");
    let r = w
        .gql(
            Some(&staff),
            MAKE,
            json!({ "i": { "name": "C", "kind": "CHANNEL", "ownerId": ids::to_text(plain.id) } }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    let r = w
        .gql(Some(&staff), MAKE, personal("Extra", Some(&plain)))
        .await;
    let extra = r["data"]["createSet"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    assert_eq!(r["data"]["createSet"]["isExtra"], true, "{r}");
    assert_eq!(r["data"]["createSet"]["capacity"], 3, "{r}");
    assert!(w.audit_actions().await.contains(&"set.created".to_owned()));

    // An emote waiting for review stays out of it, as out of the main one.
    let pending = w.emote(&plain, "waiting", EmoteState::Pending, false).await;
    assert_eq!(
        code(&w.add(&plain, &extra, &pending, None).await),
        "not_approved"
    );
    let one = w.emote(&plain, "one", EmoteState::Approved, false).await;
    assert!(w.add(&plain, &extra, &one, None).await["errors"].is_null());

    // Chat clients: the personal set answer stays as it was, the extra set comes with the others.
    const CHAT: &str = r#"{ chatterEmoteSets(platform: TWITCH, userIds: ["7001"]) {
        sets { platformUserId } eventHolders { platformUserId setIds } eventSets { id emotes { name } } }
        personalSet(platform: TWITCH, id: "7001") { id } }"#;
    let r = w.gql(None, CHAT, json!({})).await;
    assert_eq!(r["data"]["personalSet"], Value::Null, "{r}");
    assert_eq!(
        r["data"]["chatterEmoteSets"],
        json!({
            "sets": [],
            "eventHolders": [{ "platformUserId": "7001", "setIds": [extra] }],
            "eventSets": [{ "id": extra, "emotes": [{ "name": "one" }] }],
        }),
        "{r}"
    );
    let rest = w
        .send(
            Request::post("/v1/personal-sets/lookup")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "platform": "twitch", "user_ids": ["7001"] }).to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(rest.body["sets"], json!([]), "{}", rest.body);
    assert_eq!(
        rest.body["event_holders"][0]["set_ids"],
        json!([extra]),
        "{}",
        rest.body
    );

    // Its owner may rename and delete it, unlike their own personal set; chats are told.
    let r = w
        .gql(
            Some(&plain),
            "mutation($id: String!) { updateSet(id: $id, input: { name: \"Other\" }) { name } }",
            json!({ "id": extra }),
        )
        .await;
    assert_eq!(r["data"]["updateSet"]["name"], "Other", "{r}");
    let r = w
        .gql(
            Some(&plain),
            "mutation($id: String!) { deleteSet(id: $id) }",
            json!({ "id": extra }),
        )
        .await;
    assert_eq!(r["data"]["deleteSet"], true, "{r}");
    let told = w.events().await;
    assert!(
        told.iter()
            .rev()
            .take(3)
            .any(|e| e.event_type == "personal.updated"
                && e.topics.contains(&"user:twitch:7001".to_owned())),
        "{told:?}"
    );

    // At most ten for one account.
    for n in 0..10 {
        let r = w
            .gql(Some(&staff), MAKE, personal(&format!("Set {n}"), None))
            .await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let r = w.gql(Some(&staff), MAKE, personal("Eleven", None)).await;
    assert_eq!(code(&r), "limit_reached", "{r}");
    w.db.close().await;
}
