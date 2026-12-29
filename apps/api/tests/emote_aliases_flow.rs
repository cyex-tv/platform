//! Emote aliases and name scripts (ADR 0071): an emote can be in a set several times under
//! different names, each slot counts against the capacity, renames and removals name the slot
//! (`member_ambiguous` without it when there are several), deltas report slots by name
//! (`removedNames`), and staff with `names.settings` switch scripts off for new names.
//! Through the real router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set
//! (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::limits::{Limits, Rates};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, cookies, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::roles;
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_shared::permissions;
use cyex_tv_shared::ratelimit::Rate;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";

struct User {
    id: Uuid,
    token: String,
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

const CREATE_SET: &str =
    "mutation($n: String!, $k: SetKind!) { createSet(input: { name: $n, kind: $k }) { id } }";
const ADD: &str = "mutation($s: String!, $e: String!, $i: AddSetEmoteInput) { addSetEmote(setId: $s, emoteId: $e, input: $i) { name } }";

impl World {
    async fn new() -> Option<Self> {
        Self::with(|state| state).await
    }

    /// A world whose app state `tune` adjusts.
    async fn with(tune: impl FnOnce(AppState) -> AppState) -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test")
            .with_store(Store::memory());
        Some(Self {
            app: cyex_tv_api::app(tune(state)),
            db,
        })
    }

    /// A Twitch user named `login` with a website session and the given permissions (one role).
    async fn user(&self, twitch_id: &str, login: &str, perms: &[&str]) -> User {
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
        if !perms.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("staff {twitch_id}"),
                    description: None,
                    position: 1,
                    permissions: perms,
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::assign(&mut conn, signed.account.id, role.id, None)
                .await
                .unwrap();
        }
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

    /// An emote of `owner` in `state` (both approvals follow it), by its public ID.
    async fn emote_in(&self, owner: &User, name: &str, state: EmoteState) -> String {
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
        if state != EmoteState::Pending {
            emotes::set_state(&mut conn, e.id, state).await.unwrap();
        }
        drop(conn);
        self.db.public(e.id).await
    }

    async fn approved(&self, owner: &User, name: &str) -> String {
        self.emote_in(owner, name, EmoteState::Approved).await
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", SITE);
        if let Some(user) = user {
            request = request.header("cookie", format!("{}={}", cookies::SESSION, user.token));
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

    async fn ok(&self, user: &User, query: &str, variables: Value) -> Value {
        let body = self.gql(Some(user), query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }
}

const UPDATE: &str = "mutation($s: String!, $e: String!, $n: String, $i: UpdateSetEmoteInput!) { updateSetEmote(setId: $s, emoteId: $e, name: $n, input: $i) { name zeroWidth } }";
const REMOVE: &str = "mutation($s: String!, $e: String!, $n: String) { removeSetEmote(setId: $s, emoteId: $e, name: $n) }";
const SET: &str =
    "query($id: String!) { set(id: $id) { version capacity emotes { name emote { id name } } } }";
const CHANGES: &str = "query($id: String!, $since: Int!) { setChanges(id: $id, since: $since) { full added { name emote { id } } renamed { name emote { id } } removedIds removedNames } }";
const HISTORY: &str = "query($s:String!) { setHistory(setId:$s) { version actions { action name nextName actorName } snapshots { at total added removed unavailable } } }";
const RESTORE: &str = "mutation($s:String!, $v:String!, $at:String!) { restoreSetSnapshot(setId:$s,expectedVersion:$v,at:$at) }";
const RULES: &str = "{ nameRules { scripts { id name enabled } symbols updatedBy { id } } }";
const SET_SCRIPTS: &str = "mutation($b: [String!]!) { setNameScripts(blocked: $b) { scripts { id enabled } updatedBy { id } } }";
const RENAME_EMOTE: &str =
    "mutation($id: String!, $n: String!) { updateEmote(id: $id, input: { name: $n }) { name } }";

impl World {
    async fn set_of(&self, user: &User, name: &str) -> String {
        self.ok(user, CREATE_SET, json!({ "n": name, "k": "CHANNEL" }))
            .await["createSet"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn add(&self, user: &User, set: &str, emote: &str, name: Option<&str>) -> Value {
        self.gql(
            Some(user),
            ADD,
            json!({ "s": set, "e": emote, "i": { "name": name } }),
        )
        .await
    }

    async fn names(&self, user: &User, set: &str) -> Vec<(String, String)> {
        let data = self.ok(user, SET, json!({ "id": set })).await;
        data["set"]["emotes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["name"].as_str().unwrap().to_owned(),
                    m["emote"]["id"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }

    /// A week without an edit of `set`: the next one is its first of the day, and the snapshots
    /// show it as it is now.
    async fn a_week_later(&self, set: &str) {
        sqlx::query("UPDATE set_history_start SET started_at=set_midnight()-interval '8 days'")
            .execute(&self.db.pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE emote_sets SET created_at=set_midnight()-interval '8 days' WHERE id=$1",
        )
        .bind(self.db.row(set).await)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    async fn version(&self, user: &User, set: &str) -> i64 {
        self.ok(user, SET, json!({ "id": set })).await["set"]["version"]
            .as_i64()
            .unwrap()
    }
}

#[tokio::test]
async fn midnight_history_restores_aliases_and_rejects_stale_previews() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1001", "alice", &[]).await;
    let other = w.user("1002", "bob", &[]).await;
    let emote = w.approved(&owner, "Wave").await;
    let set = w.set_of(&owner, "Main").await;
    let (history, restore) = (HISTORY, RESTORE);
    let vars = json!({"s":set});
    assert!(
        w.ok(&owner, history, vars.clone()).await["setHistory"]["snapshots"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        code(&w.gql(Some(&other), history, vars.clone()).await),
        "forbidden"
    );
    assert!(w.add(&owner, &set, &emote, Some("Hello")).await["errors"].is_null());
    w.a_week_later(&set).await;
    assert!(w.add(&owner, &set, &emote, Some("Hi")).await["errors"].is_null());
    let data = w.ok(&owner, history, vars.clone()).await;
    let h = &data["setHistory"];
    assert_eq!(h["actions"][0]["actorName"], "alice");
    assert_eq!(h["actions"][0]["name"], "Hi");
    let dates = h["snapshots"].as_array().unwrap();
    assert_eq!(dates.len(), 7);
    assert!(dates.iter().all(|s| s["total"] == 1
        && s["removed"] == 1
        && s["at"].as_str().unwrap().ends_with("T23:00:00.000Z")));
    let mut request = json!({"s":set,"v":h["version"],"at":dates[6]["at"]});
    assert!(w.add(&owner, &set, &emote, Some("Howdy")).await["errors"].is_null());
    assert_eq!(
        code(&w.gql(Some(&owner), restore, request.clone()).await),
        "slot_changed"
    );
    request["v"] = w.ok(&owner, history, vars.clone()).await["setHistory"]["version"].clone();
    assert_eq!(
        w.ok(&owner, restore, request).await["restoreSetSnapshot"],
        true
    );
    assert_eq!(
        w.names(&owner, &set).await,
        vec![("Hello".to_owned(), emote)]
    );
    assert_eq!(
        w.ok(&owner, history, vars).await["setHistory"]["actions"][0]["action"],
        "restored"
    );
}

/// A refused emote is hidden wherever it still has slots: the delta names all of them as gone, also
/// when the change log names only the emote.
#[tokio::test]
async fn a_hidden_emote_takes_all_its_names_out_of_the_set() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1001", "alice", &[]).await;
    let emote = w.emote_in(&owner, "Fresh", EmoteState::Pending).await;
    let set = w.set_of(&owner, "Main").await;
    for name in ["Fresh", "Other"] {
        let r = w.add(&owner, &set, &emote, Some(name)).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let since = w.version(&owner, &set).await;
    let row = w.db.row(&emote).await;
    {
        let mut conn = w.db.conn().await;
        emotes::set_state(&mut conn, row, EmoteState::Rejected)
            .await
            .unwrap();
        sqlx::query("UPDATE emote_set_changes SET name = NULL WHERE kind = 'emote'")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let vars = json!({ "id": set, "since": since });
    let delta = w.ok(&owner, CHANGES, vars).await["setChanges"].clone();
    assert_eq!(delta["removedIds"], json!([emote]), "{delta}");
    assert_eq!(delta["removedNames"], json!(["Fresh", "Other"]), "{delta}");
    w.db.close().await;
}

#[tokio::test]
async fn a_restore_leaves_out_what_is_not_allowed_any_more_and_says_how_many() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1001", "alice", &[]).await;
    let other = w.user("1002", "bob", &[]).await;
    let keep = w.approved(&owner, "Keep").await;
    let gone = w.approved(&owner, "Gone").await;
    let bobs = w.approved(&other, "Bobs").await;
    let new = w.approved(&owner, "New").await;
    let set = w.set_of(&owner, "Main").await;
    for emote in [&keep, &gone, &bobs] {
        let r = w.add(&owner, &set, emote, None).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    w.a_week_later(&set).await;
    for emote in [&keep, &gone, &bobs] {
        w.ok(&owner, REMOVE, json!({ "s": set, "e": emote })).await;
    }
    let r = w.add(&owner, &set, &new, None).await;
    assert!(r["errors"].is_null(), "{r}");
    // One is taken down since, and Bob made his private.
    {
        let gone = w.db.row(&gone).await;
        let bobs = w.db.row(&bobs).await;
        let mut conn = w.db.conn().await;
        emotes::set_state(&mut conn, gone, EmoteState::TakenDown)
            .await
            .unwrap();
        sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
            .bind(bobs)
            .execute(&mut *conn)
            .await
            .unwrap();
    }

    let vars = json!({ "s": set });
    let h = w.ok(&owner, HISTORY, vars.clone()).await["setHistory"].clone();
    let snapshot = &h["snapshots"][0];
    assert_eq!(snapshot["total"], 3, "{h}");
    assert_eq!(snapshot["added"], 1, "{h}");
    assert_eq!(snapshot["removed"], 1, "{h}");
    assert_eq!(snapshot["unavailable"], 2, "{h}");
    let events = "SELECT count(*) FROM events_outbox";
    let before = w.count(events).await;
    let restore = json!({ "s": set, "v": h["version"], "at": snapshot["at"] });
    let r = w.ok(&owner, RESTORE, restore).await;
    assert_eq!(r["restoreSetSnapshot"], true, "{r}");
    assert_eq!(
        w.names(&owner, &set).await,
        vec![("Keep".to_owned(), keep.clone())]
    );
    // One event for the whole set, not one per emote.
    assert_eq!(w.count(events).await - before, 1);

    let h = w.ok(&owner, HISTORY, vars).await["setHistory"].clone();
    assert_eq!(h["actions"][0]["action"], "restored", "{h}");
    assert_eq!(h["actions"][0]["nextName"], "2 left out", "{h}");
    let snapshot = &h["snapshots"][0];
    assert_eq!(snapshot["added"], 0, "{h}");
    assert_eq!(snapshot["removed"], 0, "{h}");
    // What is left out is no reason to restore again.
    let restore = json!({ "s": set, "v": h["version"], "at": snapshot["at"] });
    let r = w.ok(&owner, RESTORE, restore).await;
    assert_eq!(r["restoreSetSnapshot"], false, "{r}");
    w.db.close().await;
}

/// A restore doesn't wait for whoever is changing the set right now.
#[tokio::test]
async fn a_restore_of_a_set_being_changed_answers_at_once() {
    let Some(w) = World::new().await else {
        return;
    };
    let owner = w.user("1001", "alice", &[]).await;
    let set = w.set_of(&owner, "Main").await;
    let mut holder = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *holder).await.unwrap();
    sqlx::query("SELECT 1 FROM emote_sets WHERE id = $1 FOR UPDATE")
        .bind(w.db.row(&set).await)
        .execute(&mut *tx)
        .await
        .unwrap();
    let vars = json!({ "s": set, "v": "0", "at": "2026-12-01T23:00:00.000Z" });
    let answer = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        w.gql(Some(&owner), RESTORE, vars),
    )
    .await
    .expect("the restore waited for the lock");
    assert_eq!(code(&answer), "slot_changed", "{answer}");
    tx.rollback().await.unwrap();
    drop(holder);
    w.db.close().await;
}

#[tokio::test]
async fn a_restore_counts_as_ten_set_edits() {
    let rates = Rates {
        set_edits: Rate::per_hour(19),
        ..Rates::default()
    };
    let Some(w) = World::with(|state| state.with_limits(Limits::new(rates, false))).await else {
        return;
    };
    let owner = w.user("1001", "alice", &[]).await;
    let set = w.set_of(&owner, "Main").await;
    let vars = json!({ "s": set, "v": "1000", "at": "2026-12-01T23:00:00.000Z" });
    let r = w.gql(Some(&owner), RESTORE, vars.clone()).await;
    assert_eq!(code(&r), "slot_changed", "{r}");
    let r = w.gql(Some(&owner), RESTORE, vars).await;
    assert_eq!(code(&r), "rate_limited", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn one_emote_takes_several_named_slots() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1001", "alice", &[]).await;
    let kekw = w.approved(&alice, "KEKW").await;
    let other = w.approved(&alice, "Other").await;
    let set = w.set_of(&alice, "Main").await;

    assert!(w.add(&alice, &set, &kekw, None).await["errors"].is_null());
    // The same emote under its own name again: already in the set.
    assert_eq!(
        code(&w.add(&alice, &set, &kekw, None).await),
        "already_in_set"
    );
    // Under another name: a second slot.
    let body = w.add(&alice, &set, &kekw, Some("LUL")).await;
    assert_eq!(body["data"]["addSetEmote"]["name"], "LUL", "{body}");
    // Another emote can't take a name in use.
    assert_eq!(
        code(&w.add(&alice, &set, &other, Some("LUL")).await),
        "name_taken"
    );
    // Names are checked: emoji are refused.
    assert_eq!(
        code(&w.add(&alice, &set, &other, Some("Other😀")).await),
        "bad_name"
    );
    let names = w.names(&alice, &set).await;
    assert_eq!(
        names,
        [
            ("KEKW".to_owned(), kekw.clone()),
            ("LUL".to_owned(), kekw.clone())
        ]
    );

    // Without naming the slot, renames and removals are ambiguous.
    let body = w
        .gql(
            Some(&alice),
            UPDATE,
            json!({ "s": set, "e": kekw, "i": { "name": "X" } }),
        )
        .await;
    assert_eq!(code(&body), "member_ambiguous");
    let body = w
        .gql(Some(&alice), REMOVE, json!({ "s": set, "e": kekw }))
        .await;
    assert_eq!(code(&body), "member_ambiguous");

    // Renaming one slot leaves the other.
    let since = w.version(&alice, &set).await;
    let data = w
        .ok(
            &alice,
            UPDATE,
            json!({ "s": set, "e": kekw, "n": "LUL", "i": { "name": "OMEGALUL" } }),
        )
        .await;
    assert_eq!(data["updateSetEmote"]["name"], "OMEGALUL");
    let delta = w
        .ok(&alice, CHANGES, json!({ "id": set, "since": since }))
        .await["setChanges"]
        .clone();
    assert_eq!(delta["full"], false, "{delta}");
    assert_eq!(delta["renamed"][0]["name"], "OMEGALUL", "{delta}");
    assert_eq!(delta["renamed"].as_array().unwrap().len(), 1, "{delta}");
    assert_eq!(delta["removedNames"], json!(["LUL"]), "{delta}");
    assert_eq!(delta["removedIds"], json!([]), "{delta}");

    // Removing one slot keeps the emote in the set; removing the last reports it gone.
    let since = w.version(&alice, &set).await;
    let data = w
        .ok(
            &alice,
            REMOVE,
            json!({ "s": set, "e": kekw, "n": "OMEGALUL" }),
        )
        .await;
    assert_eq!(data["removeSetEmote"], true);
    let delta = w
        .ok(&alice, CHANGES, json!({ "id": set, "since": since }))
        .await["setChanges"]
        .clone();
    assert_eq!(delta["removedNames"], json!(["OMEGALUL"]), "{delta}");
    assert_eq!(delta["removedIds"], json!([]), "{delta}");
    // With one slot left, the old calls without a name work as before.
    let data = w.ok(&alice, REMOVE, json!({ "s": set, "e": kekw })).await;
    assert_eq!(data["removeSetEmote"], true);
    let delta = w
        .ok(&alice, CHANGES, json!({ "id": set, "since": since }))
        .await["setChanges"]
        .clone();
    assert_eq!(delta["removedIds"], json!([kekw]), "{delta}");
    let data = w
        .ok(&alice, REMOVE, json!({ "s": set, "e": kekw, "n": "KEKW" }))
        .await;
    assert_eq!(data["removeSetEmote"], false);
    w.db.close().await;
}

#[tokio::test]
async fn adding_under_new_names_counts_against_the_capacity() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1002", "alice2", &[]).await;
    let kekw = w.approved(&alice, "KEKW").await;
    let set = w.set_of(&alice, "Small").await;
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emote_sets SET capacity = 2 WHERE name = 'Small'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert!(w.add(&alice, &set, &kekw, None).await["errors"].is_null());
    assert!(w.add(&alice, &set, &kekw, Some("A")).await["errors"].is_null());
    assert_eq!(
        code(&w.add(&alice, &set, &kekw, Some("B")).await),
        "set_full"
    );
    let other = w.approved(&alice, "Other").await;
    assert_eq!(
        code(&w.add(&alice, &set, &other, Some("A")).await),
        "name_taken"
    );
    let change = |keep: Option<&str>| json!({"s": set, "e": other, "i": {"name": "A", "replaceEmoteId": kekw, "keepAs": keep}});
    let before = w.names(&alice, &set).await;
    let version = w.version(&alice, &set).await;
    assert_eq!(
        code(&w.gql(Some(&alice), ADD, change(Some("Kept"))).await),
        "set_full"
    );
    assert_eq!(w.names(&alice, &set).await, before);
    assert_eq!(w.version(&alice, &set).await, version);
    w.ok(&alice, ADD, change(None)).await;
    let members = w.names(&alice, &set).await;
    assert!(members.contains(&("A".into(), other.clone())));
    assert!(members.contains(&("KEKW".into(), kekw.clone())));
    assert_eq!(
        code(&w.gql(Some(&alice), ADD, change(None)).await),
        "slot_changed"
    );
    w.ok(&alice, REMOVE, json!({"s": set, "e": kekw, "n": "KEKW"}))
        .await;
    w.ok(
        &alice,
        ADD,
        json!({"s": set, "e": kekw, "i": {"name": "A", "replaceEmoteId": other, "keepAs": "Kept"}}),
    )
    .await;
    let members = w.names(&alice, &set).await;
    assert!(members.contains(&("A".into(), kekw)));
    assert!(members.contains(&("Kept".into(), other)));
    w.db.close().await;
}

const ZW_SET: &str = "query($id: String!) { set(id: $id) { version emotes { name zeroWidth emote { flags { zeroWidth } } } } }";
const ZW_EMOTE: &str = "mutation($id: String!) { updateEmote(id: $id, input: { zeroWidth: true }) { flags { zeroWidth } } }";

/// Zero-width is the emote's own flag (ADR 0071, addendum): a slot reports it, a set can't set it,
/// and a change of the emote's flag bumps the sets holding it.
#[tokio::test]
async fn zero_width_is_the_emotes_own_flag() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1003", "alice3", &[]).await;
    let kekw = w.approved(&alice, "KEKW").await;
    let set = w.set_of(&alice, "Main").await;
    let flags = |set: &Value| -> Vec<(String, bool)> {
        set["emotes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                assert_eq!(m["zeroWidth"], m["emote"]["flags"]["zeroWidth"], "{m}");
                (
                    m["name"].as_str().unwrap().to_owned(),
                    m["zeroWidth"].as_bool().unwrap(),
                )
            })
            .collect()
    };

    // The input's zeroWidth is ignored on add.
    let body = w
        .gql(
            Some(&alice),
            ADD,
            json!({ "s": set, "e": kekw, "i": { "zeroWidth": true } }),
        )
        .await;
    assert!(body["errors"].is_null(), "{body}");
    assert!(w.add(&alice, &set, &kekw, Some("LUL")).await["errors"].is_null());
    let read = w.ok(&alice, ZW_SET, json!({ "id": set })).await["set"].clone();
    assert_eq!(
        flags(&read),
        [("KEKW".to_owned(), false), ("LUL".to_owned(), false)]
    );

    // An update that only sends zeroWidth changes nothing and answers with the slot.
    let version = read["version"].as_i64().unwrap();
    let data = w
        .ok(
            &alice,
            UPDATE,
            json!({ "s": set, "e": kekw, "n": "LUL", "i": { "zeroWidth": true } }),
        )
        .await;
    assert_eq!(
        data["updateSetEmote"],
        json!({ "name": "LUL", "zeroWidth": false })
    );
    assert_eq!(w.version(&alice, &set).await, version);

    // The emote's own flag changes: every slot follows, and the set's version moves on.
    let data = w.ok(&alice, ZW_EMOTE, json!({ "id": kekw })).await;
    assert_eq!(data["updateEmote"]["flags"]["zeroWidth"], true);
    let read = w.ok(&alice, ZW_SET, json!({ "id": set })).await["set"].clone();
    assert!(read["version"].as_i64().unwrap() > version, "{read}");
    assert_eq!(
        flags(&read),
        [("KEKW".to_owned(), true), ("LUL".to_owned(), true)]
    );
    w.db.close().await;
}

#[tokio::test]
async fn staff_switch_scripts_off_for_new_names_only() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .user("1003", "staff", &[permissions::NAMES_SETTINGS])
        .await;
    let alice = w.user("1004", "alice3", &[]).await;
    let emote = w.approved(&alice, "Привет").await;
    let set = w.set_of(&alice, "Main").await;

    // Everyone reads the rules; every script is on.
    let rules = w.gql(None, RULES, json!({})).await;
    let scripts = rules["data"]["nameRules"]["scripts"]
        .as_array()
        .unwrap()
        .clone();
    assert!(scripts.iter().all(|s| s["enabled"] == true), "{rules}");
    assert_eq!(rules["data"]["nameRules"]["symbols"], "_-.:;!?'()<>=+*&#^~");

    // Without the permission: forbidden. All off: refused.
    let body = w
        .gql(Some(&alice), SET_SCRIPTS, json!({ "b": ["cyrillic"] }))
        .await;
    assert_eq!(code(&body), "forbidden", "{body}");
    let all: Vec<&str> = scripts.iter().map(|s| s["id"].as_str().unwrap()).collect();
    let body = w.gql(Some(&staff), SET_SCRIPTS, json!({ "b": all })).await;
    assert_eq!(code(&body), "bad_name_scripts", "{body}");
    let body = w
        .gql(Some(&staff), SET_SCRIPTS, json!({ "b": ["klingon"] }))
        .await;
    assert_eq!(code(&body), "bad_name_scripts", "{body}");

    let data = w
        .ok(&staff, SET_SCRIPTS, json!({ "b": ["cyrillic"] }))
        .await;
    let off = data["setNameScripts"]["scripts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "cyrillic")
        .unwrap()
        .clone();
    assert_eq!(off["enabled"], false);
    assert!(data["setNameScripts"]["updatedBy"]["id"].is_string());
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'names.scripts_changed'")
            .await,
        1
    );

    // New names in Cyrillic are refused with the script named; existing ones stay usable.
    let body = w.add(&alice, &set, &emote, Some("Пока")).await;
    assert_eq!(code(&body), "name_script_off", "{body}");
    assert!(
        body["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Cyrillic"),
        "{body}"
    );
    assert!(w.add(&alice, &set, &emote, None).await["errors"].is_null());
    assert!(w.add(&alice, &set, &emote, Some("Hello")).await["errors"].is_null());
    let body = w
        .gql(
            Some(&alice),
            RENAME_EMOTE,
            json!({ "id": emote, "n": "Мир" }),
        )
        .await;
    assert_eq!(code(&body), "name_script_off", "{body}");

    // Switched back on, it works again at once.
    w.ok(&staff, SET_SCRIPTS, json!({ "b": [] })).await;
    assert!(w.add(&alice, &set, &emote, Some("Пока")).await["errors"].is_null());
    w.db.close().await;
}
