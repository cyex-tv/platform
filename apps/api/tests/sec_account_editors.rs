//! Account editors (ADR 0014): each flag gates its actions, an editor of one account can't touch
//! another (IDOR), no escalation through `editors`, removal and blocks take effect at once, the
//! limits hold. Through the real router against a real Postgres; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::limits::{Limits, Rates};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{audit, channels, editors, ids, outbox};
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_shared::ratelimit::Rate;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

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
}

fn code(response: &Value) -> &str {
    response["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const ADD: &str = "mutation($o: String, $a: String, $p: Platform, $l: String, $f: [EditorPermission!]!) {
    addAccountEditor(input: { ownerId: $o, accountId: $a, platform: $p, login: $l, permissions: $f }) {
        account { id } permissions grantedBy { id }
    }
}";
const UPDATE: &str = "mutation($o: String, $a: String!, $f: [EditorPermission!]!) {
    updateAccountEditor(ownerId: $o, accountId: $a, permissions: $f) { account { id } permissions }
}";
const REMOVE: &str =
    "mutation($o: String, $a: String!) { removeAccountEditor(ownerId: $o, accountId: $a) }";
const LIST: &str =
    "query($o: String) { accountEditors(accountId: $o) { account { id } permissions } }";
const ADD_EMOTE: &str = "mutation($s: String!, $e: String!, $n: String) {
    addSetEmote(setId: $s, emoteId: $e, input: { name: $n }) { name }
}";
const RENAME_EMOTE: &str = "mutation($s: String!, $e: String!, $n: String!) {
    updateSetEmote(setId: $s, emoteId: $e, input: { name: $n }) { name }
}";
const REMOVE_EMOTE: &str =
    "mutation($s: String!, $e: String!) { removeSetEmote(setId: $s, emoteId: $e) }";
const CREATE_SET: &str = "mutation($n: String!, $o: String) {
    createSet(input: { name: $n, kind: CHANNEL, ownerId: $o }) { id owner { id } }
}";
const RENAME_SET: &str =
    "mutation($id: String!, $n: String!) { updateSet(id: $id, input: { name: $n }) { name } }";
const DELETE_SET: &str = "mutation($id: String!) { deleteSet(id: $id) }";
const CHANNEL: &str = "mutation($c: String!, $s: String, $p: Boolean) {
    updateChannelSettings(platform: TWITCH, id: $c, input: { activeSetId: $s, allowPersonalEmotes: $p }) {
        activeSetId allowPersonalEmotes
    }
}";
const ADD_SET_EDITOR: &str =
    "mutation($s: String!, $a: String!) { addSetEditor(setId: $s, accountId: $a) }";
const ADD_HOOK: &str = "mutation($c: String!) {
    createWebhook(platform: TWITCH, id: $c, input: {
        url: \"https://hooks.example.com/bob\", events: [SET_EMOTE_ADDED]
    }) { webhook { id } }
}";
const EDITABLE: &str = "query($c: String!) {
    channelEditableSets(platform: TWITCH, id: $c) { role sets { access set { id } } }
}";
const EDIT_ACCESS: &str = "query($c: String!, $u: String!) {
    channelEditAccess(platform: TWITCH, id: $c, userId: $u) { canEditActiveSet }
}";
const ACTIVATABLE: &str = "query($c: String!) {
    channelActivatableSets(platform: TWITCH, id: $c) { sets { id } }
}";

impl World {
    async fn new() -> Option<Self> {
        Self::with_rates(Rates::default()).await
    }

    async fn with_rates(rates: Rates) -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth).with_limits(Limits::new(rates, false));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user `user<id>` with a channel and a site session.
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
            twitch_id: twitch_id.to_owned(),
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

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        let request = Request::post("/v1/gql")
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
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn set(&self, owner: &User, name: &str) -> String {
        let r = self
            .gql(owner, CREATE_SET, json!({ "n": name, "o": null }))
            .await;
        r["data"]["createSet"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_owned()
    }

    /// `by` makes `who` an editor of `owner` (or of their own account when `owner` is `None`).
    async fn add(&self, by: &User, owner: Option<&User>, who: &User, flags: &[&str]) -> Value {
        self.gql(
            by,
            ADD,
            json!({ "o": owner.map(User::tid), "a": who.tid(), "f": flags }),
        )
        .await
    }

    async fn add_emote(&self, by: &User, set: &str, emote: &str, alias: Option<&str>) -> Value {
        self.gql(by, ADD_EMOTE, json!({ "s": set, "e": emote, "n": alias }))
            .await
    }

    async fn audit_rows(&self) -> Vec<audit::Entry> {
        let mut conn = self.db.conn().await;
        let mut rows = audit::list(&mut conn, &audit::Filter::default(), 100)
            .await
            .unwrap();
        rows.reverse();
        rows
    }

    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// What `who` was told, oldest first: the kinds and payloads.
    async fn notes(&self, who: &User) -> Vec<(String, Value)> {
        let mut conn = self.db.conn().await;
        sqlx::query_as("SELECT kind, payload FROM notifications WHERE account_id = $1 ORDER BY id")
            .bind(who.id)
            .fetch_all(&mut *conn)
            .await
            .unwrap()
    }

    /// The set `owner`'s channel shows.
    async fn shown(&self, owner: &User) -> Option<Uuid> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT active_set_id FROM channels WHERE account_id = $1")
            .bind(owner.id)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    /// Why `owner`'s channel's only webhook is off; `None` while it is on.
    async fn hook_off(&self, owner: &User) -> Option<String> {
        let mut conn = self.db.conn().await;
        let (enabled, why): (bool, Option<String>) = sqlx::query_as(
            "SELECT w.enabled, w.disabled_reason FROM webhooks w
               JOIN channels c ON c.id = w.channel_id WHERE c.account_id = $1",
        )
        .bind(owner.id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(enabled, why.is_none());
        why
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
}

#[tokio::test]
async fn each_flag_gates_its_actions() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1001").await;
    let bob = w.user("1002").await;
    let carol = w.user("1003").await;
    let set = w.set(&alice, "Main").await;
    let ok = w
        .emote(&alice, "aliceOk", EmoteState::Approved, false)
        .await;
    let pending = w
        .emote(&alice, "alicePending", EmoteState::Pending, false)
        .await;
    let private = w
        .emote(&alice, "alicePriv", EmoteState::Approved, true)
        .await;
    let carols_private = w
        .emote(&carol, "carolPriv", EmoteState::Approved, true)
        .await;

    // Nothing before a grant.
    assert_eq!(code(&w.add_emote(&bob, &set, &ok, None).await), "forbidden");

    let r = w.add(&alice, None, &bob, &["EMOTES"]).await;
    assert_eq!(
        r["data"]["addAccountEditor"]["permissions"],
        json!(["EMOTES"]),
        "{r}"
    );
    assert_eq!(
        r["data"]["addAccountEditor"]["grantedBy"]["id"],
        w.db.public(alice.id).await.as_str()
    );

    // `emotes`: add, alias, rename, remove; the owner's pending and private emotes too.
    let r = w.add_emote(&bob, &set, &ok, Some("okAlias")).await;
    assert_eq!(r["data"]["addSetEmote"]["name"], "okAlias", "{r}");
    let r = w
        .gql(
            &bob,
            RENAME_EMOTE,
            json!({ "s": set, "e": ok, "n": "okRenamed" }),
        )
        .await;
    assert_eq!(r["data"]["updateSetEmote"]["name"], "okRenamed", "{r}");
    let r = w.add_emote(&bob, &set, &pending, None).await;
    assert_eq!(r["data"]["addSetEmote"]["name"], "alicePending", "{r}");
    let r = w.add_emote(&bob, &set, &private, None).await;
    assert_eq!(r["data"]["addSetEmote"]["name"], "alicePriv", "{r}");
    // Nobody else's private emotes: not a third account's.
    assert_eq!(
        code(&w.add_emote(&bob, &set, &carols_private, None).await),
        "emote_private"
    );
    let r = w
        .gql(&bob, REMOVE_EMOTE, json!({ "s": set, "e": private }))
        .await;
    assert_eq!(r["data"]["removeSetEmote"], true, "{r}");

    // The editor sees the owner's sets, pending emotes included, labelled with the owner.
    let r = w
        .gql(
            &bob,
            "{ editorSets { id owner { id } emotes { name } } }",
            json!({}),
        )
        .await;
    assert_eq!(r["data"]["editorSets"][0]["id"], set.as_str(), "{r}");
    assert_eq!(
        r["data"]["editorSets"][0]["owner"]["id"],
        w.db.public(alice.id).await.as_str()
    );
    let names: Vec<&str> = r["data"]["editorSets"][0]["emotes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"alicePending"), "{r}");
    let r = w
        .gql(
            &bob,
            "{ editorOf { account { id } permissions } editorChannels { login } }",
            json!({}),
        )
        .await;
    assert_eq!(
        r["data"]["editorOf"][0]["account"]["id"],
        w.db.public(alice.id).await.as_str(),
        "{r}"
    );
    assert_eq!(r["data"]["editorChannels"][0]["login"], "user1001");

    // Without `sets`: no set or channel changes, no editors.
    assert_eq!(
        code(
            &w.gql(&bob, RENAME_SET, json!({ "id": set, "n": "Mine" }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, CREATE_SET, json!({ "n": "New", "o": alice.tid() }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(&bob, DELETE_SET, json!({ "id": set })).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                &bob,
                CHANNEL,
                json!({ "c": alice.twitch_id, "s": set, "p": null })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(&bob, LIST, json!({ "o": alice.tid() })).await),
        "forbidden"
    );

    // `sets`: make a set for the owner, rename it, make it active, change settings, delete one.
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["EMOTES", "SETS"] }),
        )
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["permissions"],
        json!(["EMOTES", "SETS"]),
        "{r}"
    );
    let r = w
        .gql(
            &bob,
            CREATE_SET,
            json!({ "n": "Made by Bob", "o": alice.tid() }),
        )
        .await;
    assert_eq!(
        r["data"]["createSet"]["owner"]["id"],
        w.db.public(alice.id).await.as_str(),
        "{r}"
    );
    let made = r["data"]["createSet"]["id"].as_str().unwrap().to_owned();
    let r = w
        .gql(&bob, RENAME_SET, json!({ "id": made, "n": "Second" }))
        .await;
    assert_eq!(r["data"]["updateSet"]["name"], "Second", "{r}");
    let r = w
        .gql(
            &bob,
            CHANNEL,
            json!({ "c": alice.twitch_id, "s": set, "p": null }),
        )
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        set.as_str(),
        "{r}"
    );
    // Channel settings are `channels`, not `sets` (ADR 0014, amendment 2026/11/22).
    assert_eq!(
        code(
            &w.gql(
                &bob,
                CHANNEL,
                json!({ "c": alice.twitch_id, "s": null, "p": false })
            )
            .await
        ),
        "forbidden"
    );
    // The editor's own channel set may be made active too (ADR 0048); then back to the owner's.
    let bobs_set = w.set(&bob, "Bob's").await;
    let r = w
        .gql(
            &bob,
            CHANNEL,
            json!({ "c": alice.twitch_id, "s": bobs_set, "p": null }),
        )
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        bobs_set.as_str(),
        "{r}"
    );
    let r = w
        .gql(
            &bob,
            CHANNEL,
            json!({ "c": alice.twitch_id, "s": set, "p": null }),
        )
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        set.as_str(),
        "{r}"
    );
    // A third account's set is not: Bob doesn't manage Carol's sets.
    let carols_set = w.set(&carol, "Carol's").await;
    assert_eq!(
        code(
            &w.gql(
                &bob,
                CHANNEL,
                json!({ "c": alice.twitch_id, "s": carols_set, "p": null })
            )
            .await
        ),
        "invalid_active_set"
    );
    let r = w.gql(&bob, DELETE_SET, json!({ "id": made })).await;
    assert_eq!(r["data"]["deleteSet"], true, "{r}");

    // Editor changes on the active set publish the usual events to the channel.
    w.add_emote(&bob, &set, &private, None).await;
    let added = w
        .events()
        .await
        .into_iter()
        .rev()
        .find(|e| e.event_type == "set.emote_added")
        .unwrap();
    assert!(
        added
            .topics
            .contains(&outbox::channel_topic(Platform::Twitch, &alice.twitch_id)),
        "{:?}",
        added.topics
    );

    // Everything done through the grant is audited, and says so.
    let rows = w.audit_rows().await;
    let actions: Vec<&str> = rows.iter().map(|e| e.action.as_str()).collect();
    for action in [
        "account.editor_added",
        "set.emote_added",
        "set.emote_updated",
        "set.emote_removed",
        "account.editor_updated",
        "set.created",
        "set.renamed",
        "channel.settings_changed",
        "set.deleted",
    ] {
        assert!(
            actions.contains(&action),
            "{action} missing from {actions:?}"
        );
    }
    let via = rows.iter().find(|e| e.action == "set.emote_added").unwrap();
    assert_eq!(via.actor_account_id, Some(bob.id));
    assert_eq!(via.after_json.as_ref().unwrap()["via"], "account_editor");
    w.db.close().await;
}

#[tokio::test]
async fn an_editor_of_one_account_cant_touch_another() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1101").await;
    let bob = w.user("1102").await;
    let carol = w.user("1103").await;
    let dave = w.user("1104").await;
    let all = ["EMOTES", "SETS", "EDITORS", "PROFILE"];
    let carols_set = w.set(&carol, "Carol's").await;
    let alices_set = w.set(&alice, "Alice's").await;
    let emote = w
        .emote(&carol, "carolOk", EmoteState::Approved, false)
        .await;

    assert!(w.add(&alice, None, &bob, &all).await["errors"].is_null());
    assert!(w.add(&carol, None, &dave, &["EMOTES"]).await["errors"].is_null());

    // Bob holds everything on Alice and nothing on Carol.
    assert_eq!(
        code(&w.add_emote(&bob, &carols_set, &emote, None).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, RENAME_SET, json!({ "id": carols_set, "n": "x" }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(&bob, DELETE_SET, json!({ "id": carols_set })).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, CREATE_SET, json!({ "n": "x", "o": carol.tid() }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                &bob,
                CHANNEL,
                json!({ "c": carol.twitch_id, "s": null, "p": false })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(&bob, LIST, json!({ "o": carol.tid() })).await),
        "forbidden"
    );
    assert_eq!(
        code(&w.add(&bob, Some(&carol), &bob, &["EMOTES"]).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                &bob,
                UPDATE,
                json!({ "o": carol.tid(), "a": dave.tid(), "f": all })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, REMOVE, json!({ "o": carol.tid(), "a": dave.tid() }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                &bob,
                ADD_SET_EDITOR,
                json!({ "s": carols_set, "a": bob.tid() })
            )
            .await
        ),
        "forbidden"
    );

    // Grants aren't passed on: Carol's editor Dave gets nothing on Alice through anyone.
    assert!(w.add(&bob, None, &dave, &all).await["errors"].is_null());
    assert_eq!(
        code(&w.add_emote(&dave, &alices_set, &emote, None).await),
        "forbidden"
    );
    assert_eq!(
        code(&w.add_emote(&carol, &alices_set, &emote, None).await),
        "forbidden"
    );

    // Carol's grant to Dave is untouched.
    let mut conn = w.db.conn().await;
    assert_eq!(
        editors::permissions_of(&mut conn, carol.id, dave.id)
            .await
            .unwrap(),
        Some(vec!["emotes".to_owned()])
    );
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn the_editors_flag_cant_escalate_or_touch_the_owner() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1201").await;
    let bob = w.user("1202").await;
    let carol = w.user("1203").await;
    let dave = w.user("1204").await;
    let erin = w.user("1205").await;
    let set = w.set(&alice, "Main").await;

    assert!(w.add(&alice, None, &bob, &["EMOTES", "EDITORS"]).await["errors"].is_null());
    assert!(w.add(&alice, None, &dave, &["EMOTES", "SETS"]).await["errors"].is_null());

    // Bob can't grant a flag he lacks, alone or alongside ones he has.
    assert_eq!(
        code(&w.add(&bob, Some(&alice), &carol, &["SETS"]).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.add(&bob, Some(&alice), &carol, &["EMOTES", "PROFILE"])
                .await
        ),
        "forbidden"
    );
    let r = w
        .add(&bob, Some(&alice), &carol, &["EMOTES", "EDITORS"])
        .await;
    assert_eq!(
        r["data"]["addAccountEditor"]["grantedBy"]["id"],
        w.db.public(bob.id).await.as_str(),
        "{r}"
    );
    // ...nor raise an editor, himself included, above his own flags.
    assert_eq!(
        code(
            &w.gql(
                &bob,
                UPDATE,
                json!({ "o": alice.tid(), "a": carol.tid(), "f": ["SETS"] })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                &bob,
                UPDATE,
                json!({ "o": alice.tid(), "a": bob.tid(), "f": ["EMOTES", "EDITORS", "SETS"] })
            )
            .await
        ),
        "forbidden"
    );
    // Dave holds `sets`, which Bob doesn't: Bob can't change or remove him.
    assert_eq!(
        code(
            &w.gql(
                &bob,
                UPDATE,
                json!({ "o": alice.tid(), "a": dave.tid(), "f": ["EMOTES"] })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, REMOVE, json!({ "o": alice.tid(), "a": dave.tid() }))
                .await
        ),
        "forbidden"
    );
    // He can lower and remove editors within his own flags.
    let r = w
        .gql(
            &bob,
            UPDATE,
            json!({ "o": alice.tid(), "a": carol.tid(), "f": ["EMOTES"] }),
        )
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["permissions"],
        json!(["EMOTES"]),
        "{r}"
    );
    let r = w
        .gql(&bob, REMOVE, json!({ "o": alice.tid(), "a": carol.tid() }))
        .await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");

    // The owner can't be added, changed or removed.
    assert_eq!(
        code(&w.add(&bob, Some(&alice), &alice, &["EMOTES"]).await),
        "already_owner"
    );
    assert_eq!(
        code(
            &w.gql(
                &bob,
                UPDATE,
                json!({ "o": alice.tid(), "a": alice.tid(), "f": ["EMOTES"] })
            )
            .await
        ),
        "not_found"
    );
    let r = w
        .gql(&bob, REMOVE, json!({ "o": alice.tid(), "a": alice.tid() }))
        .await;
    assert_eq!(r["data"]["removeAccountEditor"], false, "{r}");
    assert!(w.add(&alice, None, &erin, &["EDITORS"]).await["errors"].is_null());

    // Bob lists Alice's editors (he holds `editors`); Dave, without it, can't.
    let r = w.gql(&bob, LIST, json!({ "o": alice.tid() })).await;
    assert_eq!(
        r["data"]["accountEditors"].as_array().unwrap().len(),
        3,
        "{r}"
    );
    assert_eq!(
        code(&w.gql(&dave, LIST, json!({ "o": alice.tid() })).await),
        "forbidden"
    );

    // Per-set editors: `editors` and `emotes` together, since a set editor changes emotes.
    let r = w
        .gql(&bob, ADD_SET_EDITOR, json!({ "s": set, "a": carol.tid() }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");
    assert_eq!(
        code(
            &w.gql(&erin, ADD_SET_EDITOR, json!({ "s": set, "a": dave.tid() }))
                .await
        ),
        "forbidden"
    );
    // Erin, with `editors` only, can't hand herself `emotes` either.
    assert_eq!(
        code(&w.add(&erin, Some(&alice), &carol, &["EMOTES"]).await),
        "forbidden"
    );

    // An empty grant is refused.
    assert_eq!(
        code(&w.add(&alice, None, &carol, &[]).await),
        "no_permissions"
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_removed_editor_loses_access_at_once_and_editors_can_leave() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1301").await;
    let bob = w.user("1302").await;
    let carol = w.user("1303").await;
    let set = w.set(&alice, "Main").await;
    let one = w.emote(&alice, "one", EmoteState::Approved, false).await;
    let two = w.emote(&alice, "two", EmoteState::Approved, false).await;

    assert!(w.add(&alice, None, &bob, &["EMOTES", "SETS"]).await["errors"].is_null());
    assert!(w.add(&alice, None, &carol, &["EMOTES"]).await["errors"].is_null());
    assert!(w.add_emote(&bob, &set, &one, None).await["errors"].is_null());

    let r = w.gql(&alice, REMOVE, json!({ "a": bob.tid() })).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    assert_eq!(
        code(&w.add_emote(&bob, &set, &two, None).await),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, RENAME_SET, json!({ "id": set, "n": "x" }))
                .await
        ),
        "forbidden"
    );
    let r = w
        .gql(
            &bob,
            "{ editorOf { account { id } } editorSets { id } }",
            json!({}),
        )
        .await;
    assert_eq!(r["data"]["editorOf"], json!([]), "{r}");
    assert_eq!(r["data"]["editorSets"], json!([]));

    // Lowering takes effect at once too.
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": carol.tid(), "f": ["PROFILE"] }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(
        code(&w.add_emote(&carol, &set, &two, None).await),
        "forbidden"
    );

    // Carol leaves on her own.
    let r = w
        .gql(
            &carol,
            REMOVE,
            json!({ "o": alice.tid(), "a": carol.tid() }),
        )
        .await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    let r = w.gql(&alice, LIST, json!({})).await;
    assert_eq!(r["data"]["accountEditors"], json!([]), "{r}");

    let actions: Vec<String> = w.audit_rows().await.into_iter().map(|e| e.action).collect();
    assert_eq!(
        actions
            .iter()
            .filter(|a| a.as_str() == "account.editor_removed")
            .count(),
        2,
        "{actions:?}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn blocked_accounts_cant_be_or_use_editors() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1401").await;
    let bob = w.user("1402").await;
    let carol = w.user("1403").await;
    let set = w.set(&alice, "Main").await;
    let emote = w.emote(&alice, "ok", EmoteState::Approved, false).await;

    // Adding by login works, case-insensitively and with an @.
    let r = w
        .gql(
            &alice,
            ADD,
            json!({ "p": "TWITCH", "l": "@USER1402", "f": ["EMOTES"] }),
        )
        .await;
    assert_eq!(
        r["data"]["addAccountEditor"]["account"]["id"],
        w.db.public(bob.id).await.as_str(),
        "{r}"
    );
    let r = w
        .gql(
            &alice,
            ADD,
            json!({ "p": "KICK", "l": "user1403", "f": ["EMOTES"] }),
        )
        .await;
    assert_eq!(code(&r), "not_found", "{r}");
    assert_eq!(
        code(&w.gql(&alice, ADD, json!({ "f": ["EMOTES"] })).await),
        "bad_editor"
    );

    // A blocked account can't be added, by ID or by login.
    let mut conn = w.db.conn().await;
    accounts::set_blocked(&mut conn, carol.id, true)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        code(&w.add(&alice, None, &carol, &["EMOTES"]).await),
        "not_found"
    );
    assert_eq!(
        code(
            &w.gql(
                &alice,
                ADD,
                json!({ "p": "TWITCH", "l": "user1403", "f": ["EMOTES"] })
            )
            .await
        ),
        "not_found"
    );

    // A blocked editor's grant counts for nothing, but stays listed for the owner to remove.
    let mut conn = w.db.conn().await;
    accounts::set_blocked(&mut conn, bob.id, true)
        .await
        .unwrap();
    assert_eq!(
        editors::permissions_of(&mut conn, alice.id, bob.id)
            .await
            .unwrap(),
        None
    );
    drop(conn);
    let r = w.add_emote(&bob, &set, &emote, None).await;
    assert!(r["data"]["addSetEmote"].is_null(), "{r}");
    let r = w.gql(&alice, LIST, json!({})).await;
    assert_eq!(
        r["data"]["accountEditors"][0]["account"]["id"],
        w.db.public(bob.id).await.as_str(),
        "{r}"
    );

    // Grants on a blocked owner count for nothing either, and their sets are hidden (ADR 0017).
    let mut conn = w.db.conn().await;
    accounts::set_blocked(&mut conn, bob.id, false)
        .await
        .unwrap();
    accounts::set_blocked(&mut conn, alice.id, true)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        code(&w.add_emote(&bob, &set, &emote, None).await),
        "not_found"
    );
    let r = w
        .gql(&bob, "{ editorOf { account { id } } }", json!({}))
        .await;
    assert_eq!(r["data"]["editorOf"], json!([]), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn editor_changes_are_rate_limited() {
    // The 50-editor limit is `sets_editors_flow::at_most_fifty_editors`.
    let Some(w) = World::with_rates(Rates {
        editors: Rate::per_hour(24),
        ..Rates::default()
    })
    .await
    else {
        return;
    };
    let alice = w.user("1501").await;
    for n in 0..20 {
        let editor = w.user(&format!("16{n:02}")).await;
        let r = w.add(&alice, None, &editor, &["EMOTES"]).await;
        assert!(r["errors"].is_null(), "{n}: {r}");
        if n == 0 {
            assert_eq!(
                code(&w.add(&alice, None, &editor, &["SETS"]).await),
                "already_editor"
            );
        }
    }
    let extra = w.user("1700").await;
    let r = w.add(&alice, None, &extra, &["EMOTES"]).await;
    assert!(r["errors"].is_null(), "the 21st editor fits now: {r}");
    // 24 changes so far; the 25th within the hour is refused.
    w.add(&alice, None, &extra, &["EMOTES"]).await;
    w.add(&alice, None, &extra, &["EMOTES"]).await;
    assert_eq!(
        code(&w.add(&alice, None, &extra, &["EMOTES"]).await),
        "rate_limited"
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_grant_without_set_flags_lists_no_sets() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1101").await;
    let bob = w.user("1102").await;
    let set = w.set(&alice, "Main").await;

    let r = w.add(&alice, None, &bob, &["PROFILE"]).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&bob, "{ editorSets { id } }", json!({})).await;
    assert_eq!(r["data"]["editorSets"], json!([]), "{r}");

    // With a flag that works on sets, they're listed.
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["PROFILE", "EMOTES"] }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&bob, "{ editorSets { id } }", json!({})).await;
    let listed = r["data"]["editorSets"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(listed.iter().any(|s| s["id"] == set.as_str()), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn editor_changes_wait_for_the_owner_row() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1111").await;
    let bob = w.user("1112").await;

    // Another change to alice's editors holds her row. The same lock the API takes: writes that
    // only reference the account (the grant's own foreign key) don't wait for it, so only the
    // API's lock makes this wait.
    let mut held = w.db.conn().await;
    sqlx::query("BEGIN").execute(&mut *held).await.unwrap();
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(alice.id)
        .execute(&mut *held)
        .await
        .unwrap();

    let r = {
        let add = w.add(&alice, None, &bob, &["EMOTES"]);
        tokio::pin!(add);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(500), &mut add)
                .await
                .is_err(),
            "the change waits for the lock"
        );
        sqlx::query("ROLLBACK").execute(&mut *held).await.unwrap();
        add.await
    };
    assert_eq!(
        r["data"]["addAccountEditor"]["account"]["id"],
        w.db.public(bob.id).await.as_str(),
        "{r}"
    );
    drop(held);
    w.db.close().await;
}

/// Active sets across accounts (ADR 0048): an account editor of the channel owner may make a
/// channel set of an account whose sets they manage the channel's active set (their own, or one
/// of an account they edit with `SETS` covering it), and nothing else. `channelActivatableSets`
/// lists exactly those, grouped and ordered; the channel's reads, events and private sets follow.
#[tokio::test]
async fn a_channel_can_show_a_set_of_another_account_you_manage() {
    let Some(w) = World::new().await else { return };
    let olive = w.user("1401").await;
    let ed = w.user("1402").await;
    let ann = w.user("1403").await;
    let bea = w.user("1404").await;
    let cat = w.user("1405").await;
    let dan = w.user("1406").await;
    let o1 = w.set(&olive, "Olive one").await;
    let e1 = w.set(&ed, "Ed one").await;
    let e2 = w.set(&ed, "Ed two").await;
    let a1 = w.set(&ann, "Ann one").await;
    let b1 = w.set(&bea, "Bea one").await;
    let b2 = w.set(&bea, "Bea two").await;
    let c1 = w.set(&cat, "Cat one").await;

    // Ed edits Olive (sets), Bea (sets, one set only; granted before Ann), Ann (sets and
    // emotes), Cat (emotes only) and Dan (sets, but Dan has no channel set).
    let r = w.add(&olive, None, &ed, &["SETS"]).await;
    assert!(r["errors"].is_null(), "{r}");
    let scoped = "mutation($a: String!, $s: String!) {
        addAccountEditor(input: { accountId: $a, permissions: [SETS], setIds: [$s] }) { allSets }
    }";
    let r = w.gql(&bea, scoped, json!({ "a": ed.tid(), "s": b1 })).await;
    assert_eq!(r["data"]["addAccountEditor"]["allSets"], false, "{r}");
    for (owner, flags) in [
        (&ann, &["SETS", "EMOTES"][..]),
        (&cat, &["EMOTES"][..]),
        (&dan, &["SETS"][..]),
    ] {
        let r = w.add(owner, None, &ed, flags).await;
        assert!(r["errors"].is_null(), "{r}");
    }

    // The picker: Olive's sets, Ed's own, then the accounts Ed edits with SETS by name, each
    // with the sets the grant covers; Cat (no SETS) and Dan (no sets) are left out.
    let list = "query($c: String!) {
        channelActivatableSets(platform: TWITCH, id: $c) { account { id } sets { id kind } }
    }";
    let groups = |r: &Value| -> Vec<(String, Vec<String>)> {
        r["data"]["channelActivatableSets"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|g| {
                (
                    g["account"]["id"].as_str().unwrap().to_owned(),
                    g["sets"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| s["id"].as_str().unwrap().to_owned())
                        .collect(),
                )
            })
            .collect()
    };
    let r = w.gql(&ed, list, json!({ "c": olive.twitch_id })).await;
    assert_eq!(
        groups(&r),
        vec![
            (w.db.public(olive.id).await, vec![o1.clone()]),
            (w.db.public(ed.id).await, vec![e1.clone(), e2.clone()]),
            (w.db.public(ann.id).await, vec![a1.clone()]),
            (w.db.public(bea.id).await, vec![b1.clone()]),
        ],
        "{r}"
    );
    // The owner sees their own; someone with no right on the channel sees nothing.
    let r = w.gql(&olive, list, json!({ "c": olive.twitch_id })).await;
    assert_eq!(
        groups(&r),
        vec![(w.db.public(olive.id).await, vec![o1.clone()])],
        "{r}"
    );
    let r = w.gql(&cat, list, json!({ "c": olive.twitch_id })).await;
    assert!(groups(&r).is_empty(), "{r}");

    // The mutation agrees with the picker.
    let pick = |s: &str| json!({ "c": olive.twitch_id, "s": s, "p": null });
    for (set, expected) in [
        (&e2, ""),
        (&b1, ""),
        (&b2, "forbidden"),
        (&c1, "invalid_active_set"),
        (&o1, ""),
    ] {
        let r = w.gql(&ed, CHANNEL, pick(set)).await;
        assert_eq!(code(&r), expected, "{set}: {r}");
    }
    // Cat edits nothing of Olive: still refused for the channel itself.
    assert_eq!(code(&w.gql(&cat, CHANNEL, pick(&c1)).await), "forbidden");

    // Ann's set, private and on Olive's channel (staff who see hidden sets may put one there): the
    // channel serves it. Nobody else can put a hidden one on a channel.
    let r = w.gql(&ed, CHANNEL, pick(&a1)).await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        a1.as_str(),
        "{r}"
    );
    w.db.hide_set(&a1, "PRIVATE").await;
    w.db.hide_set(&e1, "PRIVATE").await;
    assert_eq!(code(&w.gql(&ed, CHANNEL, pick(&e1)).await), "forbidden");
    let topic = outbox::channel_topic(Platform::Twitch, &olive.twitch_id);
    let changed = w
        .events()
        .await
        .into_iter()
        .rev()
        .find(|e| e.event_type == "channel.active_set_changed")
        .unwrap();
    assert_eq!(changed.topics, std::slice::from_ref(&topic));
    assert_eq!(changed.set_id, Some(w.db.row(&a1).await));
    let (status, channel) = w
        .get(&format!("/v1/channels/twitch/{}", olive.twitch_id))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(channel["active_set_id"], a1.as_str(), "{channel}");
    let (status, set) = w.get(&format!("/v1/sets/{a1}")).await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(set["owner"]["id"], w.db.public(ann.id).await.as_str());

    // Ann's changes to it reach Olive's channel.
    let pog = w.emote(&ann, "annPog", EmoteState::Approved, false).await;
    let r = w.add_emote(&ann, &a1, &pog, None).await;
    assert!(r["errors"].is_null(), "{r}");
    let added = w
        .events()
        .await
        .into_iter()
        .rev()
        .find(|e| e.event_type == "set.emote_added")
        .unwrap();
    assert!(added.topics.contains(&topic), "{:?}", added.topics);

    // Ed edits Ann's emotes too, so the channel's active set takes Ed's changes.
    let r = w
        .gql(
            &ed,
            "query($c: String!) { channelEditableSets(platform: TWITCH, id: $c) { canEditActiveSet role } }",
            json!({ "c": olive.twitch_id }),
        )
        .await;
    assert_eq!(
        r["data"]["channelEditableSets"],
        json!({ "canEditActiveSet": true, "role": "ACCOUNT_EDITOR" }),
        "{r}"
    );

    // Ann can't delete it while Olive's channel shows it.
    assert_eq!(
        code(&w.gql(&ann, DELETE_SET, json!({ "id": a1 })).await),
        "set_in_use"
    );
    w.db.close().await;
}

/// Bob put his own set on Alice's channel, made a webhook there and let Carol edit one of her sets.
/// All of it rested on his place, so it ends when Alice takes the place away.
#[tokio::test]
async fn what_rested_on_an_editors_place_ends_with_it() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1801").await;
    let bob = w.user("1802").await;
    let carol = w.user("1803").await;
    let main = w.set(&alice, "Main").await;
    let bobs = w.set(&bob, "Bob's").await;
    let emote = w
        .emote(&carol, "carolOk", EmoteState::Approved, false)
        .await;
    let c = json!({ "c": alice.twitch_id });
    let r = w
        .add(&alice, None, &bob, &["EMOTES", "EDITORS", "CHANNELS"])
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let show = json!({ "c": alice.twitch_id, "s": bobs, "p": null });
    let r = w.gql(&bob, CHANNEL, show).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&bob, ADD_HOOK, c.clone()).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(&bob, ADD_SET_EDITOR, json!({ "s": main, "a": carol.tid() }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");
    // A set schedule is running, and the channel would go back to Bob's set after it.
    let mut conn = w.db.conn().await;
    sqlx::query(
        "INSERT INTO set_schedule_state (channel_id, running_id, running_from, normal_set_id)
         SELECT id, $2, now(), $3 FROM channels WHERE account_id = $1",
    )
    .bind(alice.id)
    .bind(ids::new_id())
    .bind(w.db.row(&bobs).await)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(w.shown(&alice).await, Some(w.db.row(&bobs).await));
    assert_eq!(w.hook_off(&alice).await, None);

    let r = w.gql(&alice, REMOVE, json!({ "a": bob.tid() })).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");

    assert_eq!(w.shown(&alice).await, None);
    let mut conn = w.db.conn().await;
    let back_to: Option<Uuid> = sqlx::query_scalar("SELECT normal_set_id FROM set_schedule_state")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(back_to, None);
    assert_eq!(w.hook_off(&alice).await.as_deref(), Some("editor_removed"));
    let r = w.add_emote(&carol, &main, &emote, None).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // Clients hear that the channel shows no set.
    let events = w.events().await;
    let told = events
        .iter()
        .rfind(|e| e.event_type == "channel.active_set_changed")
        .unwrap();
    assert_eq!(told.set_id, None);
    assert_eq!(
        told.topics,
        [outbox::channel_topic(Platform::Twitch, &alice.twitch_id)]
    );

    // Alice hears what else ended, though she removed him herself.
    let notes = w.notes(&alice).await;
    let removed = notes.iter().rfind(|(k, _)| k == "editor.removed").unwrap();
    assert_eq!(
        removed.1["ended"],
        json!({ "channels": ["user1801"], "webhooks": 1, "set_editors": 1 }),
        "{notes:?}"
    );
    let off = notes
        .iter()
        .rfind(|(k, _)| k == "webhook.disabled")
        .unwrap();
    assert_eq!(off.1["reason"], "editor_removed", "{off:?}");
    // And each part is on record as hers.
    let rows = w.audit_rows().await;
    for action in [
        "channel.settings_changed",
        "channel.webhook_updated",
        "set.editor_removed",
    ] {
        let row = rows.iter().rfind(|e| e.action == action).unwrap();
        assert_eq!(row.actor_account_id, Some(alice.id), "{action}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn a_narrower_place_keeps_what_it_still_covers() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1811").await;
    let bob = w.user("1812").await;
    let bobs = w.set(&bob, "Bob's").await;
    let r = w.add(&alice, None, &bob, &["SETS", "CHANNELS"]).await;
    assert!(r["errors"].is_null(), "{r}");
    let show = json!({ "c": alice.twitch_id, "s": bobs, "p": null });
    let r = w.gql(&bob, CHANNEL, show).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.gql(&bob, ADD_HOOK, json!({ "c": alice.twitch_id })).await;
    assert!(r["errors"].is_null(), "{r}");

    // Without `channels` the webhook goes; `sets` still picks the channel's set.
    let narrow = json!({ "a": bob.tid(), "f": ["SETS"] });
    let r = w.gql(&alice, UPDATE, narrow).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.hook_off(&alice).await.as_deref(), Some("editor_removed"));
    assert_eq!(w.shown(&alice).await, Some(w.db.row(&bobs).await));
    // Without either, his set goes too.
    let narrower = json!({ "a": bob.tid(), "f": ["EMOTES"] });
    let r = w.gql(&alice, UPDATE, narrower).await;
    assert!(r["errors"].is_null(), "{r}");
    assert_eq!(w.shown(&alice).await, None);

    let ended: Vec<Value> = w
        .notes(&alice)
        .await
        .into_iter()
        .filter(|(k, _)| k == "editor.changed")
        .map(|(_, p)| p["ended"].clone())
        .collect();
    assert_eq!(
        ended,
        [
            json!({ "channels": [], "webhooks": 1, "set_editors": 0 }),
            json!({ "channels": ["user1811"], "webhooks": 0, "set_editors": 0 }),
        ]
    );
    w.db.close().await;
}

/// Dave's set is on Alice's channel because Bob manages it. Carol manages it as well and may pick
/// Alice's active set, so it stays until she goes too.
#[tokio::test]
async fn a_third_accounts_set_stays_while_another_editor_manages_it() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1821").await;
    let bob = w.user("1822").await;
    let carol = w.user("1823").await;
    let dave = w.user("1824").await;
    let daves = w.set(&dave, "Dave's").await;
    for owner in [&alice, &dave] {
        for editor in [&bob, &carol] {
            let r = w.add(owner, None, editor, &["SETS"]).await;
            assert!(r["errors"].is_null(), "{r}");
        }
    }
    let show = json!({ "c": alice.twitch_id, "s": daves, "p": null });
    let r = w.gql(&bob, CHANNEL, show).await;
    assert!(r["errors"].is_null(), "{r}");

    let r = w.gql(&alice, REMOVE, json!({ "a": bob.tid() })).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    assert_eq!(w.shown(&alice).await, Some(w.db.row(&daves).await));
    let r = w.gql(&alice, REMOVE, json!({ "a": carol.tid() })).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    assert_eq!(w.shown(&alice).await, None);
    w.db.close().await;
}

/// Ed manages Dan's sets, put one on Alice's channel and then left Dan. It is there through his
/// place at Alice's all the same, so it goes with that one.
#[tokio::test]
async fn a_third_accounts_set_goes_with_the_editor_who_left_its_owner_first() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1871").await;
    let ed = w.user("1872").await;
    let dan = w.user("1873").await;
    let dans = w.set(&dan, "Dan's").await;
    for owner in [&alice, &dan] {
        let r = w.add(owner, None, &ed, &["SETS"]).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let show = json!({ "c": alice.twitch_id, "s": dans, "p": null });
    let r = w.gql(&ed, CHANNEL, show).await;
    assert!(r["errors"].is_null(), "{r}");
    let leave = json!({ "o": dan.tid(), "a": ed.tid() });
    let r = w.gql(&ed, REMOVE, leave).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    assert_eq!(w.shown(&alice).await, Some(w.db.row(&dans).await));

    let r = w.gql(&alice, REMOVE, json!({ "a": ed.tid() })).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    assert_eq!(w.shown(&alice).await, None);
    w.db.close().await;
}

/// Bob may pick Alice's active set, and Fay, another editor of hers, lets him edit one set. More
/// permissions from Alice take nothing of that away.
#[tokio::test]
async fn a_place_that_only_grows_ends_nothing() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1881").await;
    let bob = w.user("1882").await;
    let fay = w.user("1883").await;
    let main = w.set(&alice, "Main").await;
    let emote = w.emote(&bob, "bobOk", EmoteState::Approved, false).await;
    let r = w.add(&alice, None, &bob, &["SETS"]).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.add(&alice, None, &fay, &["EMOTES", "EDITORS"]).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(&fay, ADD_SET_EDITOR, json!({ "s": main, "a": bob.tid() }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");

    let more = json!({ "a": bob.tid(), "f": ["SETS", "PROFILE"] });
    let r = w.gql(&alice, UPDATE, more).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w.add_emote(&bob, &main, &emote, None).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

/// What the places left behind that were taken away before they took anything along: the migration
/// ends it once, and leaves alone what rests on a place somebody still has.
#[tokio::test]
async fn what_past_editors_left_behind_ends_once() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1891").await;
    let bob = w.user("1892").await;
    let carol = w.user("1893").await;
    let dora = w.user("1894").await;
    let erin = w.user("1895").await;
    let zoe = w.user("1896").await;
    let main = w.set(&alice, "Main").await;
    let bobs = w.set(&bob, "Bob's").await;
    for (owner, editor, flags) in [
        (&alice, &bob, &["EMOTES", "EDITORS", "CHANNELS"][..]),
        (&alice, &dora, &["EMOTES", "EDITORS"][..]),
        (&zoe, &bob, &["SETS"][..]),
    ] {
        let r = w.add(owner, None, editor, flags).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    // Bob's set is on two channels, he and Dora each let someone edit Alice's set, and he changed
    // where her webhook goes.
    for owner in [&alice, &zoe] {
        let show = json!({ "c": owner.twitch_id, "s": bobs, "p": null });
        let r = w.gql(&bob, CHANNEL, show).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    for (by, who) in [(&bob, &carol), (&dora, &erin)] {
        let r = w
            .gql(by, ADD_SET_EDITOR, json!({ "s": main, "a": who.tid() }))
            .await;
        assert_eq!(r["data"]["addSetEditor"], true, "{r}");
    }
    let r = w
        .gql(&alice, ADD_HOOK, json!({ "c": alice.twitch_id }))
        .await;
    let hook = r["data"]["createWebhook"]["webhook"]["id"].clone();
    let r = w
        .gql(
            &bob,
            "mutation($id: String!) {
                updateWebhook(id: $id, input: { url: \"https://hooks.example.com/other\" }) { id }
            }",
            json!({ "id": hook }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    // As it was before: his place goes alone, and the webhook counts as hers.
    let mut conn = w.db.conn().await;
    sqlx::query("DELETE FROM account_editors WHERE account_id = $1 AND editor_id = $2")
        .bind(alice.id)
        .bind(bob.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("UPDATE webhooks SET created_by = $1")
        .bind(alice.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    let migration =
        include_str!("../../../crates/db/migrations/20270322000108_what_past_editors_left.sql");
    for _ in 0..2 {
        sqlx::raw_sql(migration).execute(&mut *conn).await.unwrap();
    }
    let editors: Vec<Uuid> = sqlx::query_scalar("SELECT account_id FROM set_editors")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    let hook_of: Option<Uuid> = sqlx::query_scalar("SELECT created_by FROM webhooks")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    drop(conn);

    assert_eq!(editors, [erin.id]);
    assert_eq!(hook_of, Some(bob.id));
    assert_eq!(w.shown(&alice).await, None);
    assert_eq!(w.shown(&zoe).await, Some(w.db.row(&bobs).await));
    let told: Vec<Value> = w
        .notes(&alice)
        .await
        .into_iter()
        .filter(|(kind, _)| kind == "channel.active_set_changed")
        .map(|(_, payload)| payload)
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["set_name"], "Bob's");
    assert_eq!(told[0]["reason"], "editor_removed");
    w.db.close().await;
}

#[tokio::test]
async fn a_set_has_at_most_fifty_editors() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1831").await;
    let bob = w.user("1832").await;
    let set = w.set(&alice, "Main").await;
    let mut conn = w.db.conn().await;
    sqlx::query(
        "WITH made AS (INSERT INTO accounts (id)
                       SELECT gen_random_uuid() FROM generate_series(1, 49) RETURNING id)
         INSERT INTO set_editors (set_id, account_id) SELECT $1, id FROM made",
    )
    .bind(w.db.row(&set).await)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    let r = w
        .gql(&alice, ADD_SET_EDITOR, json!({ "s": set, "a": bob.tid() }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "the 50th: {r}");
    let carol = w.user("1833").await;
    let r = w
        .gql(
            &alice,
            ADD_SET_EDITOR,
            json!({ "s": set, "a": carol.tid() }),
        )
        .await;
    assert_eq!(code(&r), "too_many_editors", "{r}");
    assert_eq!(r["errors"][0]["extensions"]["limit"], 50, "{r}");
    // One who is an editor already is still answered as before.
    let r = w
        .gql(&alice, ADD_SET_EDITOR, json!({ "s": set, "a": bob.tid() }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], false, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_set_staff_hid_stays_off_channels() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1841").await;
    let main = w.set(&alice, "Main").await;
    let hidden = w.set(&alice, "Hidden").await;
    w.db.hide_set(&hidden, "PRIVATE").await;

    let pick = |s: &str| json!({ "c": alice.twitch_id, "s": s, "p": null });
    let r = w.gql(&alice, CHANNEL, pick(&hidden)).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(&alice, CHANNEL, pick(&main)).await;
    assert!(r["errors"].is_null(), "{r}");
    // The picker doesn't offer it either.
    let r = w
        .gql(&alice, ACTIVATABLE, json!({ "c": alice.twitch_id }))
        .await;
    assert_eq!(
        r["data"]["channelActivatableSets"],
        json!([{ "sets": [{ "id": main }] }]),
        "{r}"
    );
    w.db.close().await;
}

/// As `channel` answers it (ADR 0017, amendment 2026/12/25): absent for everyone but staff.
#[tokio::test]
async fn a_blocked_accounts_channel_reads_as_absent() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1851").await;
    let bob = w.user("1852").await;
    let staff = w.user("1853").await;
    let set = w.set(&alice, "Main").await;
    let c = json!({ "c": alice.twitch_id });
    let r = w.gql(&bob, EDITABLE, c.clone()).await;
    assert_eq!(
        r["data"]["channelEditableSets"],
        json!({ "role": null, "sets": [] }),
        "{r}"
    );

    let mut conn = w.db.conn().await;
    let role = cyex_tv_db::roles::create(
        &mut conn,
        &cyex_tv_db::roles::NewRole {
            name: "Set staff",
            description: None,
            position: 10,
            permissions: &["sets.edit_entries"],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::assign(&mut conn, staff.id, role.id, None)
        .await
        .unwrap();
    accounts::set_blocked(&mut conn, alice.id, true)
        .await
        .unwrap();
    drop(conn);
    let r = w.gql(&bob, EDITABLE, c.clone()).await;
    assert!(r["errors"].is_null(), "{r}");
    assert!(r["data"]["channelEditableSets"].is_null(), "{r}");
    let r = w
        .gql(
            &bob,
            EDIT_ACCESS,
            json!({ "c": alice.twitch_id, "u": alice.twitch_id }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");
    assert!(r["data"]["channelEditAccess"].is_null(), "{r}");
    let r = w.gql(&staff, EDITABLE, c).await;
    assert_eq!(
        r["data"]["channelEditableSets"]["sets"],
        json!([{ "access": "STAFF", "set": { "id": set } }]),
        "{r}"
    );
    w.db.close().await;
}

/// A login we learned over a day ago is only taken once the platform confirms who has it. No
/// platform is set up here, so nobody is added on a guess; the account's ID always works.
#[tokio::test]
async fn an_old_login_is_not_guessed_at() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1861").await;
    let bob = w.user("1862").await;
    let by_login = json!({ "p": "TWITCH", "l": "user1862", "f": ["EMOTES"] });
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE identities SET refreshed_at = now() - interval '25 hours'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let r = w.gql(&alice, ADD, by_login).await;
    assert_eq!(code(&r), "unavailable", "{r}");
    let r = w.add(&alice, None, &bob, &["EMOTES"]).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}
