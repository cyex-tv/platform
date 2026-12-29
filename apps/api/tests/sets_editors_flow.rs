//! Account editors limited to some sets, the new editor flags, the 50-editor limit, the public
//! editor list and default sets (ADR 0014 and 0017, amended 2026/11/19). Through the real router
//! against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it) and skips
//! otherwise.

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
use cyex_tv_db::{audit, channels, editors, ids, sets};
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

fn ok(response: &Value) {
    assert!(response["errors"].is_null(), "{response}");
}

const ADD: &str = "mutation($o: String, $a: String, $f: [EditorPermission!]!, $s: [String!]) {
    addAccountEditor(input: { ownerId: $o, accountId: $a, permissions: $f, setIds: $s }) {
        account { id } permissions allSets setIds
    }
}";
const UPDATE: &str = "mutation($o: String, $a: String!, $f: [EditorPermission!]!, $s: [String!]) {
    updateAccountEditor(ownerId: $o, accountId: $a, permissions: $f, setIds: $s) {
        account { id } permissions allSets setIds
    }
}";
const REMOVE: &str =
    "mutation($o: String, $a: String!) { removeAccountEditor(ownerId: $o, accountId: $a) }";
const ADD_EMOTE: &str =
    "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name } }";
const CREATE_SET: &str = "mutation($n: String!, $o: String) {
    createSet(input: { name: $n, kind: CHANNEL, ownerId: $o }) { id }
}";
const RENAME_SET: &str =
    "mutation($id: String!, $n: String!) { updateSet(id: $id, input: { name: $n }) { name } }";
const PRIVATE_SET: &str =
    "mutation($id: String!) { updateSet(id: $id, input: { visibility: PRIVATE }) { id } }";
const DELETE_SET: &str = "mutation($id: String!) { deleteSet(id: $id) }";
const CLONE_SET: &str =
    "mutation($id: String!, $o: String) { cloneSet(id: $id, ownerId: $o) { set { id } } }";
const CHANNEL: &str = "mutation($c: String!, $s: String) {
    updateChannelSettings(platform: TWITCH, id: $c, input: { activeSetId: $s }) { activeSetId }
}";
const SET: &str = "query($id: String!) { set(id: $id) { id } }";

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

    async fn emote(&self, owner: &User, name: &str) -> String {
        let mut conn = self.db.conn().await;
        let emote = emotes::create(
            &mut conn,
            &NewEmote {
                owner_account_id: owner.id,
                name,
                ..NewEmote::default()
            },
        )
        .await
        .unwrap();
        emotes::set_state(&mut conn, emote.id, EmoteState::Approved)
            .await
            .unwrap();
        self.db.public(emote.id).await
    }

    async fn send(&self, token: Option<&str>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql").header("content-type", "application/json");
        if let Some(token) = token {
            request = request
                .header(
                    "cookie",
                    format!("{}={token}", cyex_tv_auth::cookies::SESSION),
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

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        self.send(Some(&user.token), query, variables).await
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

    async fn add(
        &self,
        by: &User,
        owner: Option<&User>,
        who: &User,
        flags: &[&str],
        only: &[&str],
    ) -> Value {
        self.gql(
            by,
            ADD,
            json!({ "o": owner.map(User::tid), "a": who.tid(), "f": flags, "s": only }),
        )
        .await
    }
}

#[tokio::test]
async fn an_editor_limited_to_some_sets_works_on_those_only() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2001").await;
    let bob = w.user("2002").await;
    let a = w.set(&alice, "Main").await;
    let b = w.set(&alice, "Subs").await;
    let emote = w.emote(&alice, "aliceOk").await;

    let r = w
        .add(&alice, None, &bob, &["EMOTES", "SETS"], &[a.as_str()])
        .await;
    ok(&r);
    let grant = &r["data"]["addAccountEditor"];
    assert_eq!(grant["allSets"], false, "{r}");
    assert_eq!(grant["setIds"], json!([a]), "{r}");
    assert_eq!(grant["permissions"], json!(["EMOTES", "SETS"]), "{r}");

    // Inside the list: emotes, rename, the channel's active set.
    ok(&w.gql(&bob, ADD_EMOTE, json!({ "s": a, "e": emote })).await);
    ok(&w
        .gql(&bob, RENAME_SET, json!({ "id": a, "n": "Main 2" }))
        .await);
    let r = w
        .gql(&bob, CHANNEL, json!({ "c": alice.twitch_id, "s": a }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        a.as_str(),
        "{r}"
    );

    // Outside it: every set mutation is refused, and the set can't be shown on the channel.
    for (query, vars) in [
        (ADD_EMOTE, json!({ "s": b, "e": emote })),
        (RENAME_SET, json!({ "id": b, "n": "Nope" })),
        (DELETE_SET, json!({ "id": b })),
        (PRIVATE_SET, json!({ "id": b })),
    ] {
        assert_eq!(
            code(&w.gql(&bob, query, vars).await),
            "forbidden",
            "{query}"
        );
    }
    assert_eq!(
        code(
            &w.gql(&bob, CHANNEL, json!({ "c": alice.twitch_id, "s": b }))
                .await
        ),
        "forbidden"
    );
    // A limited editor can't make new sets for the owner, by hand or by copying.
    assert_eq!(
        code(
            &w.gql(&bob, CREATE_SET, json!({ "n": "New", "o": alice.tid() }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&bob, CLONE_SET, json!({ "id": a, "o": alice.tid() }))
                .await
        ),
        "forbidden"
    );
    // editorSets lists only the covered set; a private set outside the list is invisible.
    let r = w.gql(&bob, "{ editorSets { id } }", json!({})).await;
    assert_eq!(r["data"]["editorSets"], json!([{ "id": a }]), "{r}");
    // Only staff hide sets now; one staff hid is still invisible outside the list.
    assert_eq!(
        code(&w.gql(&alice, PRIVATE_SET, json!({ "id": b })).await),
        "bad_visibility"
    );
    w.db.hide_set(&b, "PRIVATE").await;
    let r = w.gql(&bob, SET, json!({ "id": b })).await;
    assert_eq!(r["data"]["set"], Value::Null, "{r}");
    let r = w
        .gql(&bob, "{ editorOf { allSets setIds } }", json!({}))
        .await;
    assert_eq!(r["data"]["editorOf"][0]["setIds"], json!([a]), "{r}");

    // Opening the grant to every set lets them in at once, new sets included.
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["EMOTES", "SETS"], "s": [] }),
        )
        .await;
    assert_eq!(r["data"]["updateAccountEditor"]["allSets"], true, "{r}");
    ok(&w.gql(&bob, ADD_EMOTE, json!({ "s": b, "e": emote })).await);
    ok(&w
        .gql(&bob, CREATE_SET, json!({ "n": "New", "o": alice.tid() }))
        .await);

    // Leaving `setIds` out keeps the scope; limiting again takes access away at once.
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["EMOTES"], "s": [b] }),
        )
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["setIds"],
        json!([b]),
        "{r}"
    );
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["EMOTES", "SETS"], "s": null }),
        )
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["setIds"],
        json!([b]),
        "{r}"
    );
    assert_eq!(
        code(
            &w.gql(&bob, RENAME_SET, json!({ "id": a, "n": "Gone" }))
                .await
        ),
        "forbidden"
    );

    // Sets that aren't the owner's are refused.
    let theirs = w.set(&bob, "Bob's").await;
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["EMOTES"], "s": [theirs] }),
        )
        .await;
    assert_eq!(code(&r), "bad_set", "{r}");
    let r = w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["EMOTES"], "s": ["nonsense"] }),
        )
        .await;
    assert_eq!(code(&r), "bad_set", "{r}");

    // Deleting a listed set takes it off the list.
    ok(&w.gql(&alice, DELETE_SET, json!({ "id": b })).await);
    let r = w
        .gql(&bob, "{ editorOf { allSets setIds } }", json!({}))
        .await;
    assert_eq!(r["data"]["editorOf"][0]["allSets"], false, "{r}");
    assert_eq!(r["data"]["editorOf"][0]["setIds"], json!([]), "{r}");

    // Every change is audited with the scope before and after.
    let mut conn = w.db.conn().await;
    let rows = audit::list(&mut conn, &audit::Filter::default(), 100)
        .await
        .unwrap();
    let added = rows
        .iter()
        .find(|e| e.action == "account.editor_added")
        .expect("an add row");
    let after = added.after_json.as_ref().unwrap();
    assert_eq!(after["all_sets"], false);
    assert_eq!(after["set_ids"], json!([ids::to_text(w.db.row(&a).await)]));
    assert!(
        rows.iter()
            .filter(|e| e.action == "account.editor_updated")
            .count()
            >= 3
    );
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn a_set_names_who_added_each_emote_to_anyone() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2101").await;
    let bob = w.user("2102").await;
    let set = w.set(&alice, "Main").await;
    let own = w.emote(&alice, "byOwner").await;
    let theirs = w.emote(&alice, "byEditor").await;
    ok(&w.add(&alice, None, &bob, &["EMOTES"], &[]).await);
    ok(&w
        .gql(&alice, ADD_EMOTE, json!({ "s": set, "e": own }))
        .await);
    ok(&w
        .gql(&bob, ADD_EMOTE, json!({ "s": set, "e": theirs }))
        .await);

    // REST, without a token.
    let request = Request::get(format!("/v1/sets/{set}"))
        .body(Body::empty())
        .unwrap();
    let response = w.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let emotes = body["set"]["emotes"]
        .as_array()
        .or_else(|| body["emotes"].as_array())
        .unwrap_or_else(|| panic!("{body}"));
    let adder = |name: &str| {
        let e = emotes
            .iter()
            .find(|e| e["name"] == name)
            .unwrap_or_else(|| panic!("{body}"));
        assert_eq!(e["added_by_user"]["id"], e["added_by"], "{body}");
        e["added_by_user"]["display_name"].clone()
    };
    assert_eq!(adder("byOwner"), "user2101");
    assert_eq!(adder("byEditor"), "user2102");

    // GraphQL, without a token.
    let r = w
        .send(
            None,
            "query($id: String!) { set(id: $id) { emotes { name addedByUser { displayName } } } }",
            json!({ "id": set }),
        )
        .await;
    let mut names: Vec<(String, String)> = r["data"]["set"]["emotes"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .map(|e| {
            (
                e["name"].as_str().unwrap().to_owned(),
                e["addedByUser"]["displayName"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            ("byEditor".to_owned(), "user2102".to_owned()),
            ("byOwner".to_owned(), "user2101".to_owned())
        ]
    );
}

#[tokio::test]
async fn a_limited_manager_grants_within_their_sets_only() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2101").await;
    let carol = w.user("2102").await;
    let dave = w.user("2103").await;
    let erin = w.user("2104").await;
    let a = w.set(&alice, "Main").await;
    let b = w.set(&alice, "Subs").await;
    ok(&w
        .add(&alice, None, &carol, &["EMOTES", "EDITORS"], &[a.as_str()])
        .await);
    ok(&w.add(&alice, None, &erin, &["EMOTES"], &[]).await);

    // Every set, or a set carol doesn't have, is more than she holds.
    let r = w.add(&carol, Some(&alice), &dave, &["EMOTES"], &[]).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .add(
            &carol,
            Some(&alice),
            &dave,
            &["EMOTES"],
            &[a.as_str(), b.as_str()],
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .add(&carol, Some(&alice), &dave, &["EMOTES"], &[a.as_str()])
        .await;
    ok(&r);
    // Erin works on every set, so carol can't change or remove her.
    let r = w
        .gql(
            &carol,
            UPDATE,
            json!({ "o": alice.tid(), "a": erin.tid(), "f": ["EMOTES"], "s": [a] }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(&carol, REMOVE, json!({ "o": alice.tid(), "a": erin.tid() }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    // Dave is inside carol's sets: she can.
    ok(&w
        .gql(&carol, REMOVE, json!({ "o": alice.tid(), "a": dave.tid() }))
        .await);
    w.db.close().await;
}

#[tokio::test]
async fn the_new_flags_are_stored_and_channels_gates_channel_settings() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2201").await;
    let bob = w.user("2202").await;
    let carol = w.user("2203").await;
    let a = w.set(&alice, "Main").await;

    let reserved = [
        "EMOTE_UPLOAD",
        "EMOTE_MANAGE",
        "BILLING_PAYMENT",
        "BILLING_SUBSCRIPTION",
    ];
    let r = w.add(&alice, None, &bob, &reserved, &[]).await;
    assert_eq!(
        r["data"]["addAccountEditor"]["permissions"],
        json!(reserved),
        "{r}"
    );
    // They grant nothing yet.
    assert_eq!(
        code(
            &w.gql(&bob, CHANNEL, json!({ "c": alice.twitch_id, "s": a }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(&w.gql(&bob, RENAME_SET, json!({ "id": a, "n": "x" })).await),
        "forbidden"
    );

    // `channels` alone: the channel's settings, not the sets.
    let r = w
        .gql(&alice, UPDATE, json!({ "a": bob.tid(), "f": ["CHANNELS"] }))
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["permissions"],
        json!(["CHANNELS"]),
        "{r}"
    );
    let r = w
        .gql(&bob, CHANNEL, json!({ "c": alice.twitch_id, "s": a }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        a.as_str(),
        "{r}"
    );
    assert_eq!(
        code(&w.gql(&bob, RENAME_SET, json!({ "id": a, "n": "x" })).await),
        "forbidden"
    );

    // `sets` picks the active set too, and is listed as stored (no `channels` added).
    let r = w.add(&alice, None, &carol, &["SETS"], &[]).await;
    assert_eq!(
        r["data"]["addAccountEditor"]["permissions"],
        json!(["SETS"]),
        "{r}"
    );
    let r = w
        .gql(&carol, CHANNEL, json!({ "c": alice.twitch_id, "s": a }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        a.as_str(),
        "{r}"
    );

    // `sets` and `channels` are separate (amendment 2026/11/22): an editor with `sets` and
    // `editors` hands out `sets` but not `channels`, and one with `channels` and `editors` can't
    // hand out `sets`.
    let dave = w.user("2204").await;
    ok(&w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": carol.tid(), "f": ["SETS", "EDITORS"] }),
        )
        .await);
    let r = w.add(&carol, Some(&alice), &dave, &["CHANNELS"], &[]).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    ok(&w.add(&carol, Some(&alice), &dave, &["SETS"], &[]).await);
    ok(&w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": carol.tid(), "f": ["CHANNELS", "EDITORS"] }),
        )
        .await);
    let erin = w.user("2205").await;
    let r = w.add(&carol, Some(&alice), &erin, &["SETS"], &[]).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    w.db.close().await;
}

const SCHEDULES: &str = "query($c: String!) {
    channelSetSchedules(platform: TWITCH, id: $c) { schedules { id } }
}";
const ADD_SCHEDULE: &str = "mutation($c: String!, $s: String!) {
    addSetSchedule(platform: TWITCH, id: $c, input: {
        setId: $s, kind: WEEKLY, timeZone: \"Europe/Berlin\", days: [1], startTime: \"23:00\", endTime: \"23:30\"
    }) { schedules { id } }
}";
const REMOVE_SCHEDULE: &str = "mutation($c: String!, $id: String!) {
    removeSetSchedule(platform: TWITCH, id: $c, scheduleId: $id) { schedules { id } }
}";

/// Set schedules have their own flag (ADR 0014, amendment 2026/12/22): `schedules` adds and
/// removes them; `sets` and `channels` only read them and still pick the active set by hand;
/// `channels` doesn't bring `schedules`, so a manager without it can't grant it.
#[tokio::test]
async fn schedules_need_their_own_permission() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2301").await;
    let bob = w.user("2302").await;
    let carol = w.user("2303").await;
    let dave = w.user("2304").await;
    let a = w.set(&alice, "Main").await;
    let winter = w.set(&alice, "Winter").await;
    let add = json!({ "c": alice.twitch_id, "s": winter });

    // `channels` (and `sets`): read the schedules and pick a set by hand, nothing more.
    let r = w.add(&alice, None, &bob, &["CHANNELS", "SETS"], &[]).await;
    assert_eq!(
        r["data"]["addAccountEditor"]["permissions"],
        json!(["SETS", "CHANNELS"]),
        "{r}"
    );
    ok(&w
        .gql(&bob, SCHEDULES, json!({ "c": alice.twitch_id }))
        .await);
    let r = w.gql(&bob, ADD_SCHEDULE, add.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(&bob, CHANNEL, json!({ "c": alice.twitch_id, "s": winter }))
        .await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        winter.as_str(),
        "{r}"
    );

    // `schedules` alone: add and remove them, but not pick a set by hand.
    let r = w.add(&alice, None, &carol, &["SCHEDULES"], &[]).await;
    assert_eq!(
        r["data"]["addAccountEditor"]["permissions"],
        json!(["SCHEDULES"]),
        "{r}"
    );
    let r = w.gql(&carol, ADD_SCHEDULE, add.clone()).await;
    let id = r["data"]["addSetSchedule"]["schedules"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let r = w
        .gql(
            &bob,
            REMOVE_SCHEDULE,
            json!({ "c": alice.twitch_id, "id": id }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    ok(&w
        .gql(
            &carol,
            REMOVE_SCHEDULE,
            json!({ "c": alice.twitch_id, "id": id }),
        )
        .await);
    let r = w
        .gql(&carol, CHANNEL, json!({ "c": alice.twitch_id, "s": a }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // `schedules` on one set only: another set's schedule stays out of reach.
    let r = w.gql(&alice, ADD_SCHEDULE, add.clone()).await;
    let id = r["data"]["addSetSchedule"]["schedules"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();
    let frank = w.user("2306").await;
    ok(&w.add(&alice, None, &frank, &["SCHEDULES"], &[&a]).await);
    let gone = json!({ "c": alice.twitch_id, "id": id });
    let r = w.gql(&frank, REMOVE_SCHEDULE, gone.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    ok(&w.gql(&alice, REMOVE_SCHEDULE, gone).await);

    // Neither: nothing.
    let r = w.add(&alice, None, &dave, &["PROFILE"], &[]).await;
    ok(&r);
    let r = w
        .gql(&dave, SCHEDULES, json!({ "c": alice.twitch_id }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // No escalation: `channels` and `editors` can't hand out `schedules`.
    ok(&w
        .gql(
            &alice,
            UPDATE,
            json!({ "a": bob.tid(), "f": ["CHANNELS", "EDITORS"] }),
        )
        .await);
    let erin = w.user("2305").await;
    let r = w.add(&bob, Some(&alice), &erin, &["SCHEDULES"], &[]).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    ok(&w.add(&bob, Some(&alice), &erin, &["CHANNELS"], &[]).await);
    w.db.close().await;
}

/// The migration writes `schedules` down on every grant that could change schedules before
/// (`channels` or `sets`), so nobody loses it; other grants stay as they were. Twice changes
/// nothing.
#[tokio::test]
async fn the_schedules_migration_keeps_what_editors_could_do() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2311").await;
    let grants: [(&str, &[&str]); 4] = [
        ("2312", &["channels"]),
        ("2313", &["sets"]),
        ("2314", &["emotes", "profile"]),
        ("2315", &["channels", "schedules"]),
    ];
    let mut editors_of = Vec::new();
    for (twitch_id, _) in grants {
        editors_of.push(w.user(twitch_id).await.id);
    }
    let mut conn = w.db.conn().await;
    for (editor, (_, flags)) in editors_of.iter().zip(grants) {
        let flags: Vec<String> = flags.iter().map(|f| (*f).to_owned()).collect();
        editors::add(&mut conn, alice.id, *editor, &flags, Some(alice.id))
            .await
            .unwrap();
    }
    let sql = include_str!(
        "../../../crates/db/migrations/20270227000201_schedules_editor_permission.sql"
    );
    for _ in 0..2 {
        sqlx::raw_sql(sql).execute(&mut *conn).await.unwrap();
    }
    let mut after = Vec::new();
    for editor in editors_of {
        after.push(
            sqlx::query_scalar::<_, Vec<String>>(
                "SELECT permissions FROM account_editors WHERE account_id = $1 AND editor_id = $2",
            )
            .bind(alice.id)
            .bind(editor)
            .fetch_one(&mut *conn)
            .await
            .unwrap(),
        );
    }
    assert_eq!(
        after,
        [
            vec!["channels", "schedules"],
            vec!["sets", "schedules"],
            vec!["emotes", "profile"],
            vec!["channels", "schedules"],
        ]
    );
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn at_most_fifty_editors() {
    let Some(w) = World::with_rates(Rates {
        editors: Rate::per_hour(60),
        ..Rates::default()
    })
    .await
    else {
        return;
    };
    let alice = w.user("2301").await;
    for n in 0..50 {
        let editor = w.user(&format!("24{n:02}")).await;
        let r = w.add(&alice, None, &editor, &["EMOTES"], &[]).await;
        assert!(r["errors"].is_null(), "{n}: {r}");
    }
    let extra = w.user("2500").await;
    let r = w.add(&alice, None, &extra, &["EMOTES"], &[]).await;
    assert_eq!(code(&r), "too_many_editors", "{r}");
    assert_eq!(r["errors"][0]["extensions"]["limit"], 50, "{r}");
    assert_eq!(r["errors"][0]["extensions"]["current"], 50, "{r}");
    let message = r["errors"][0]["message"].as_str().unwrap_or_default();
    assert!(message.contains("50 editors"), "{message}");
    w.db.close().await;
}

#[tokio::test]
async fn anyone_sees_who_edits_an_account_but_not_what_they_may_do() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2601").await;
    let bob = w.user("2602").await;
    ok(&w
        .add(&alice, None, &bob, &["EMOTES", "BILLING_PAYMENT"], &[])
        .await);
    let r = w
        .send(
            None,
            "query($a: String!) { accountProfile(accountId: $a) { editors { id displayName } } }",
            json!({ "a": alice.tid() }),
        )
        .await;
    assert_eq!(
        r["data"]["accountProfile"]["editors"],
        json!([{ "id": w.db.public(bob.id).await, "displayName": "user2602" }]),
        "{r}"
    );
    // The flags aren't readable without the editors permission.
    let r = w
        .send(
            None,
            "query($a: String) { accountEditors(accountId: $a) { permissions } }",
            json!({ "a": alice.tid() }),
        )
        .await;
    assert!(!r["errors"].is_null(), "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn default_sets_are_backfilled_once_for_accounts_without_one() {
    let Some(w) = World::new().await else { return };
    let mut conn = w.db.conn().await;
    let sign = |id: &'static str, name: &'static str| Profile {
        platform: Platform::Twitch,
        platform_user_id: id,
        login: name,
        display_name: name,
        avatar: None,
    };
    let plain = accounts::sign_in(&mut conn, sign("2701", "Plain"))
        .await
        .unwrap()
        .account
        .id;
    let has_one = accounts::sign_in(&mut conn, sign("2702", "HasOne"))
        .await
        .unwrap()
        .account
        .id;
    let gone = accounts::sign_in(&mut conn, sign("2703", "Gone"))
        .await
        .unwrap()
        .account
        .id;
    sets::create_default(&mut conn, has_one, "hasone")
        .await
        .unwrap();
    sqlx::query("UPDATE accounts SET deleted_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&mut *conn)
        .await
        .unwrap();

    let backfill = include_str!("../../../crates/db/migrations/20261207000011_default_sets.sql");
    for _ in 0..2 {
        sqlx::raw_sql(backfill).execute(&mut *conn).await.unwrap();
    }

    let plain_sets = sets::list_for_owner(&mut conn, plain).await.unwrap();
    assert_eq!(plain_sets.len(), 1, "{plain_sets:?}");
    assert_eq!(plain_sets[0].name, "Plain");
    assert_eq!(plain_sets[0].kind, cyex_tv_shared::model::SetKind::Channel);
    assert_eq!(
        plain_sets[0].visibility,
        cyex_tv_shared::model::SetVisibility::Listed
    );
    // A set of that name (any case) already counts.
    assert_eq!(
        sets::list_for_owner(&mut conn, has_one)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        sets::list_for_owner(&mut conn, gone)
            .await
            .unwrap()
            .is_empty()
    );

    // Its ID sorts with the account's creation: before sets made later.
    let later = sets::create_with(
        &mut conn,
        plain,
        "Later",
        cyex_tv_shared::model::SetKind::Channel,
        None,
    )
    .await
    .unwrap();
    let ordered = sets::list_for_owner(&mut conn, plain).await.unwrap();
    assert_eq!(ordered[0].name, "Plain");
    assert_eq!(ordered[1].id, later.id);

    // A new account's default set is cut to the 100 characters a set name may have.
    let long = "x".repeat(150);
    let made = sets::create_default(&mut conn, plain, &long).await.unwrap();
    assert_eq!(made.name.chars().count(), 100);
    // It is marked as the account's default set, which can't be deleted.
    assert!(made.is_default);
    assert!(!later.is_default);
    drop(conn);
    w.db.close().await;
}

/// A set staff hid is one no channel switches to: not newly scheduled, not by a schedule there is,
/// and not on the way back from one.
#[tokio::test]
async fn schedules_leave_out_sets_staff_hid() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("2901").await;
    let main = w.set(&alice, "Main").await;
    let night = w.set(&alice, "Night").await;
    let hidden = w.set(&alice, "Hidden").await;
    let c = json!({ "c": alice.twitch_id });
    w.db.hide_set(&hidden, "PRIVATE").await;
    let r = w
        .gql(
            &alice,
            ADD_SCHEDULE,
            json!({ "c": alice.twitch_id, "s": hidden }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    ok(&w
        .gql(&alice, CHANNEL, json!({ "c": alice.twitch_id, "s": main }))
        .await);

    // Night runs from an hour ago for two hours, in the zone it is given.
    let at = |hours: i64| {
        (chrono::Utc::now() + Duration::hours(hours))
            .format("%Y-%m-%dT%H:%M")
            .to_string()
    };
    let once = "mutation($c: String!, $s: String!, $from: String!, $to: String!) {
        addSetSchedule(platform: TWITCH, id: $c, input: {
            setId: $s, kind: ONCE, timeZone: \"UTC\", startsAt: $from, endsAt: $to
        }) { activeSetId returnSetId schedules { id } }
    }";
    let r = w
        .gql(
            &alice,
            once,
            json!({ "c": alice.twitch_id, "s": night, "from": at(-1), "to": at(1) }),
        )
        .await;
    ok(&r);
    let read = "query($c: String!) {
        channelSetSchedules(platform: TWITCH, id: $c) { activeSetId runningId schedules { id } }
    }";
    let r = w.gql(&alice, read, c.clone()).await;
    let running = &r["data"]["channelSetSchedules"];
    assert_eq!(running["activeSetId"], night.as_str(), "{r}");
    assert!(running["runningId"].is_string(), "{r}");

    // Both are hidden while it runs: it ends, and the channel shows no set.
    w.db.hide_set(&night, "PRIVATE").await;
    w.db.hide_set(&main, "PRIVATE").await;
    let r = w.gql(&alice, read, c).await;
    let after = &r["data"]["channelSetSchedules"];
    assert!(after["activeSetId"].is_null(), "{r}");
    assert!(after["runningId"].is_null(), "{r}");
    assert_eq!(after["schedules"], json!([]), "{r}");
    w.db.close().await;
}
