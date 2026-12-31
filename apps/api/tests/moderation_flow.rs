//! Emote reads, edits, deletion and the review gate, through the real router against a real
//! Postgres. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{audit, roles, sets};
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
    state: AppState,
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
        let state = AppState::new(db.pool.clone(), auth);
        Some(Self {
            app: cyex_tv_api::app(state.clone()),
            state,
            db,
        })
    }

    async fn user(&self, twitch_id: &str, permission: Option<&str>) -> User {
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
        if let Some(permission) = permission {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("{permission} {twitch_id}"),
                    description: None,
                    position: 1,
                    permissions: &[permission],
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

    async fn pending(&self, owner: &User, name: &str) -> String {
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
        self.db.public(emote.id).await
    }

    /// A channel set of `owner` holding `emote`.
    async fn set_with(&self, owner: &User, emote: &str) -> String {
        let mut conn = self.db.conn().await;
        let set = sets::create(&mut conn, owner.id, "Main", SetKind::Channel)
            .await
            .unwrap();
        sets::add_member(
            &mut conn,
            set.id,
            sets::NewMember {
                emote_id: self.db.row(emote).await,
                name: None,
                added_by: Some(owner.id),
            },
        )
        .await
        .unwrap();
        self.db.public(set.id).await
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
        let response = self
            .app
            .clone()
            .oneshot(
                request
                    .body(Body::from(
                        json!({ "query": query, "variables": variables }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn rest(&self, uri: &str) -> (StatusCode, Value) {
        let response = self
            .app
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

    async fn event_types(&self) -> Vec<String> {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT type FROM events_outbox ORDER BY id")
            .fetch_all(&mut *conn)
            .await
            .unwrap()
    }

    async fn audit(&self) -> Vec<audit::Entry> {
        let mut conn = self.db.conn().await;
        let mut out = audit::list(&mut conn, &audit::Filter::default(), 100)
            .await
            .unwrap();
        out.reverse();
        out
    }
}

const EMOTE: &str = "query($id: String!) { emote(id: $id) { id name state tags } }";

#[tokio::test]
async fn pending_emotes_open_by_link_unless_private() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("1", None).await;
    let stranger = w.user("2", None).await;
    let reviewer = w.user("3", Some("emotes.review")).await;
    let id = w.pending(&owner, "waiting").await;

    // Waiting for review and not private: unlisted, so the link opens for anyone and any channel
    // set takes it, with the set's watchers told (ADR 0092).
    for who in [None, Some(&stranger), Some(&owner)] {
        let r = w.gql(who, EMOTE, json!({ "id": id })).await;
        assert_eq!(r["data"]["emote"]["state"], "PENDING", "{r}");
    }
    let (status, _) = w.rest(&format!("/v1/emotes/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    let set = w.set_with(&stranger, &id).await;
    let (_, body) = w.rest(&format!("/v1/sets/{set}")).await;
    assert_eq!(body["emotes"][0]["name"], "waiting", "{body}");
    // The uploader's profile lists it; the search doesn't.
    let find = "query($o: String) { searchEmotes(query: \"waiting\", owner: $o) { total } }";
    let o = w.db.public(owner.id).await;
    let r = w.gql(None, find, json!({ "o": o })).await;
    assert_eq!(r["data"]["searchEmotes"]["total"], 1, "{r}");
    let r = w.gql(None, find, json!({ "o": null })).await;
    assert_eq!(r["data"]["searchEmotes"]["total"], 0, "{r}");
    // Rejected: its listing is denied, and nothing else changes for the people using it (ADR 0113).
    let other = w.pending(&owner, "refused").await;
    let holder = w.set_with(&stranger, &other).await;
    let before = w.event_types().await.len();
    let r = w
        .gql(
            Some(&reviewer),
            "mutation($id: String!) { rejectEmote(id: $id, reason: \"No\") { state } }",
            json!({ "id": other }),
        )
        .await;
    assert_eq!(r["data"]["rejectEmote"]["state"], "APPROVED", "{r}");
    let heard = w.event_types().await;
    assert_eq!(heard[before..], ["emote.updated"]);
    let (_, body) = w.rest(&format!("/v1/sets/{holder}")).await;
    assert_eq!(body["emotes"][0]["name"], "refused", "{body}");
    let (status, _) = w.rest(&format!("/v1/emotes/{other}")).await;
    assert_eq!(status, StatusCode::OK);
    // By link for anyone, on the uploader's profile, and in a stranger's set again; never found.
    let r = w.gql(None, EMOTE, json!({ "id": other })).await;
    assert_eq!(r["data"]["emote"]["state"], "APPROVED", "{r}");
    let again = w.set_with(&stranger, &other).await;
    let (_, body) = w.rest(&format!("/v1/sets/{again}")).await;
    assert_eq!(body["emotes"][0]["name"], "refused", "{body}");
    let find = "query($o: String) { searchEmotes(query: \"refused\", owner: $o) { total } }";
    let r = w.gql(None, find, json!({ "o": o })).await;
    assert_eq!(r["data"]["searchEmotes"]["total"], 1, "{r}");
    let r = w.gql(None, find, json!({ "o": null })).await;
    assert_eq!(r["data"]["searchEmotes"]["total"], 0, "{r}");

    {
        // Private, so it stays hidden until it is approved (ADR 0092).
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
            .bind(w.db.row(&id).await)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    for who in [None, Some(&stranger)] {
        assert_eq!(
            w.gql(who, EMOTE, json!({ "id": id })).await["data"]["emote"],
            Value::Null
        );
    }
    for who in [&owner, &reviewer] {
        let r = w.gql(Some(who), EMOTE, json!({ "id": id })).await;
        assert_eq!(r["data"]["emote"]["state"], "PENDING", "{r}");
    }
    let (status, body) = w.rest(&format!("/v1/emotes/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
    w.db.close().await;
}

#[tokio::test]
async fn the_review_queue_and_approval() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("10", None).await;
    let reviewer = w.user("11", Some("emotes.review")).await;
    let first = w.pending(&owner, "first").await;
    let second = w.pending(&owner, "second").await;
    let third = w.pending(&owner, "third").await;
    let set = w.set_with(&owner, &first).await;

    let queue = "query($p: Int, $n: Int) { reviewQueue(page: $p, perPage: $n, order: OLDEST) { total items { name } } }";
    assert_eq!(
        code(&w.gql(Some(&owner), queue, json!({})).await),
        "forbidden"
    );
    let r = w.gql(Some(&reviewer), queue, json!({ "n": 2 })).await;
    assert_eq!(r["data"]["reviewQueue"]["total"], 3);
    assert_eq!(
        r["data"]["reviewQueue"]["items"],
        json!([{ "name": "first" }, { "name": "second" }])
    );
    let r = w
        .gql(Some(&reviewer), queue, json!({ "n": 2, "p": 2 }))
        .await;
    assert_eq!(
        r["data"]["reviewQueue"]["items"],
        json!([{ "name": "third" }])
    );

    let approve = "mutation($id: String!) { approveEmote(id: $id) { state } }";
    let reject =
        "mutation($id: String!, $r: String!) { rejectEmote(id: $id, reason: $r) { state } }";
    assert_eq!(
        code(&w.gql(Some(&owner), approve, json!({ "id": first })).await),
        "forbidden"
    );
    assert_eq!(
        w.gql(Some(&reviewer), approve, json!({ "id": first }))
            .await["data"]["approveEmote"]["state"],
        "APPROVED"
    );
    assert_eq!(
        code(
            &w.gql(Some(&reviewer), approve, json!({ "id": first }))
                .await
        ),
        "not_pending"
    );
    assert_eq!(
        code(
            &w.gql(
                Some(&reviewer),
                reject,
                json!({ "id": second, "r": "a".repeat(501) })
            )
            .await
        ),
        "bad_reason"
    );
    assert_eq!(
        w.gql(
            Some(&reviewer),
            reject,
            json!({ "id": second, "r": "Blurry" })
        )
        .await["data"]["rejectEmote"]["state"],
        "APPROVED"
    );
    assert_eq!(
        code(
            &w.gql(Some(&reviewer), approve, json!({ "id": second }))
                .await
        ),
        "not_pending"
    );
    let _ = third;

    // Approved: public now, and the set that held it heard about it.
    let (status, body) = w.rest(&format!("/v1/emotes/{first}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "first");
    let (_, set_body) = w.rest(&format!("/v1/sets/{set}")).await;
    assert_eq!(set_body["emotes"][0]["name"], "first");
    // The rejected one was in no set: nobody to tell.
    assert_eq!(w.event_types().await, ["emote.updated"]);

    // Both reviews are audited, with the reason.
    let entries = w.audit().await;
    let actions: Vec<&str> = entries.iter().map(|e| e.action.as_str()).collect();
    assert_eq!(actions, ["emote.approved", "emote.approved"]);
    assert_eq!(
        entries[1].after_json.as_ref().unwrap()["public_listing"],
        "denied"
    );
    assert_eq!(entries[1].after_json.as_ref().unwrap()["reason"], "Blurry");
    assert_eq!(entries[1].actor_account_id, Some(reviewer.id));
    let mut conn = w.db.conn().await;
    let stored: Option<String> =
        sqlx::query_scalar("SELECT review_reason FROM emotes WHERE id = $1")
            .bind(w.db.row(&second).await)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(stored.as_deref(), Some("Blurry"));
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn owners_edit_and_delete_their_emotes() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("20", None).await;
    let stranger = w.user("21", None).await;
    let editor = w.user("22", Some("emotes.edit_any")).await;
    let id = w.pending(&owner, "mine").await;
    let set = w.set_with(&owner, &id).await;

    let update = "mutation($id: String!, $n: String, $t: [String!], $nsfw: Boolean) { updateEmote(id: $id, input: { name: $n, tags: $t, nsfw: $nsfw }) { name tags flags { nsfw } } }";
    let r = w
        .gql(
            Some(&owner),
            update,
            json!({ "id": id, "n": "Mine2", "t": ["Pog", "pog", "funny"] }),
        )
        .await;
    assert_eq!(r["data"]["updateEmote"]["name"], "Mine2", "{r}");
    assert_eq!(r["data"]["updateEmote"]["tags"], json!(["funny", "pog"]));
    assert_eq!(
        code(
            &w.gql(
                Some(&owner),
                update,
                json!({ "id": id, "t": ["two words"] })
            )
            .await
        ),
        "bad_tag"
    );
    assert_eq!(
        code(
            &w.gql(Some(&owner), update, json!({ "id": id, "n": "has space" }))
                .await
        ),
        "bad_name"
    );
    assert_eq!(
        code(
            &w.gql(Some(&stranger), update, json!({ "id": id, "n": "x" }))
                .await
        ),
        "forbidden"
    );

    // NSFW emotes aren't allowed (ADR 0020, amendment 2026/11/22): `nsfw: true` is refused for
    // everyone, `nsfw: false` is taken and changes nothing.
    for who in [&owner, &editor] {
        assert_eq!(
            code(
                &w.gql(Some(who), update, json!({ "id": id, "nsfw": true }))
                    .await
            ),
            "nsfw_not_allowed"
        );
    }
    let r = w
        .gql(Some(&owner), update, json!({ "id": id, "nsfw": false }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["flags"]["nsfw"], false, "{r}");
    // The owner's own rename and retag are audited as theirs (owner, 2026/11/30), so the emote's
    // Activity shows them; refused edits and the `nsfw: false` that changed nothing write nothing.
    let entries = w.audit().await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].action, "emote.updated");
    assert_eq!(entries[0].actor_account_id, Some(owner.id));
    assert_eq!(entries[0].before_json.as_ref().unwrap()["name"], "mine");
    assert_eq!(entries[0].after_json.as_ref().unwrap()["name"], "Mine2");
    assert_eq!(
        entries[0].after_json.as_ref().unwrap()["tags"],
        json!(["funny", "pog"])
    );

    // A moderator's edit goes in the audit log too, as theirs.
    let r = w
        .gql(Some(&editor), update, json!({ "id": id, "n": "Mine3" }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["name"], "Mine3", "{r}");
    let entries = w.audit().await;
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(entries[1].action, "emote.updated");
    assert_eq!(entries[1].actor_account_id, Some(editor.id));
    assert_eq!(entries[1].before_json.as_ref().unwrap()["nsfw"], false);
    assert_eq!(entries[1].after_json.as_ref().unwrap()["name"], "Mine3");
    assert_eq!(
        entries[1].after_json.as_ref().unwrap()["tags"],
        json!(["funny", "pog"])
    );

    // Deleting: only the owner; it leaves every set.
    let delete = "mutation($id: String!) { deleteEmote(id: $id) }";
    assert_eq!(
        code(&w.gql(Some(&stranger), delete, json!({ "id": id })).await),
        "forbidden"
    );
    assert_eq!(
        w.gql(Some(&owner), delete, json!({ "id": id })).await["data"]["deleteEmote"],
        true
    );
    assert_eq!(
        w.gql(Some(&owner), delete, json!({ "id": id })).await["data"]["deleteEmote"],
        false
    );
    // The owner's own deletion is audited once, as theirs, via owner.
    let entries = w.audit().await;
    assert_eq!(entries.len(), 3, "{entries:?}");
    assert_eq!(entries[2].action, "emote.deleted");
    assert_eq!(entries[2].actor_account_id, Some(owner.id));
    assert_eq!(entries[2].after_json.as_ref().unwrap()["via"], "owner");
    assert_eq!(entries[2].before_json.as_ref().unwrap()["name"], "Mine3");
    assert_eq!(
        w.gql(Some(&owner), EMOTE, json!({ "id": id })).await["data"]["emote"],
        Value::Null
    );
    let r = w
        .gql(
            Some(&owner),
            "query($id: String!) { set(id: $id) { emotes { name } } }",
            json!({ "id": set }),
        )
        .await;
    assert_eq!(r["data"]["set"]["emotes"], json!([]));
    // Open to everyone while it waited (ADR 0092), so the set's watchers heard the renames and
    // that it left. Cached reads of the emote itself are dropped with it.
    let mut heard = w.event_types().await;
    heard.dedup();
    assert_eq!(
        heard,
        ["emote.updated", "set.emote_removed", "cache.forget"]
    );
    w.db.close().await;
}

/// A verdict that names what the reviewer saw holds only while the emote still has that name.
#[tokio::test]
async fn a_verdict_on_an_emote_renamed_meanwhile_is_refused() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("40", None).await;
    let reviewer = w.user("41", Some("emotes.review")).await;
    let one = w.pending(&owner, "nice").await;
    let two = w.pending(&owner, "fine").await;
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emotes SET name = 'notNice' WHERE id = $1")
        .bind(w.db.row(&one).await)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);

    let approve =
        "mutation($id: String!, $n: String) { approveEmote(id: $id, seenName: $n) { state } }";
    let r = w
        .gql(Some(&reviewer), approve, json!({ "id": one, "n": "nice" }))
        .await;
    assert_eq!(code(&r), "not_pending", "{r}");
    let reject =
        "mutation($id: String!, $n: String) { rejectEmote(id: $id, seenName: $n) { state } }";
    let r = w
        .gql(Some(&reviewer), reject, json!({ "id": one, "n": "nice" }))
        .await;
    assert_eq!(code(&r), "not_pending", "{r}");
    // In a batch only that one is left alone, whichever batch it is.
    let seen = json!([{ "id": one, "name": "nice" }, { "id": two, "name": "fine" }]);
    let both = "mutation($ids: [String!]!, $s: [SeenEmote!]) { reviewApprovals(ids: $ids, input: { personalUse: APPROVE, publicListing: APPROVE }, seen: $s) { done failed { id code } } }";
    let staff = w.user("42", Some("emotes.review")).await;
    let r = w
        .gql(
            Some(&staff),
            "mutation($ids: [String!]!, $s: [SeenEmote!]) { reviewEmotes(ids: $ids, verdict: APPROVE, seen: $s) { done failed { id code } } }",
            json!({ "ids": [one, two], "s": seen }),
        )
        .await;
    assert_eq!(
        r["data"]["reviewEmotes"]["done"].as_array().unwrap().len(),
        1,
        "{r}"
    );
    assert_eq!(
        r["data"]["reviewEmotes"]["failed"][0]["code"],
        "not_pending"
    );
    // Without a permission nothing is said about names either.
    let r = w
        .gql(
            Some(&owner),
            both,
            json!({ "ids": [one], "s": [{ "id": one, "name": "nice" }] }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    // With the name as it is now, or without one as before, the verdict holds.
    let r = w
        .gql(
            Some(&reviewer),
            approve,
            json!({ "id": one, "n": "notNice" }),
        )
        .await;
    assert_eq!(r["data"]["approveEmote"]["state"], "APPROVED", "{r}");
    w.db.close().await;
}

/// The tags are listed with the emote, so a verdict can name the ones the reviewer saw too.
#[tokio::test]
async fn a_verdict_on_an_emote_tagged_anew_meanwhile_is_refused() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("43", None).await;
    let reviewer = w.user("44", Some("emotes.review")).await;
    let id = w.pending(&owner, "nice").await;
    let r = w
        .gql(
            Some(&owner),
            "mutation($id: String!, $t: [String!]) { updateEmote(id: $id, input: { tags: $t }) { tags } }",
            json!({ "id": id, "t": ["cat", "wave"] }),
        )
        .await;
    assert_eq!(
        r["data"]["updateEmote"]["tags"],
        json!(["cat", "wave"]),
        "{r}"
    );

    let approve = "mutation($id: String!, $t: [String!]) { approveEmote(id: $id, seenName: \"nice\", seenTags: $t) { state } }";
    let reject = "mutation($id: String!, $t: [String!]) { rejectEmote(id: $id, seenName: \"nice\", seenTags: $t) { state } }";
    let old = json!({ "id": id, "t": ["cat"] });
    for verdict in [approve, reject] {
        let r = w.gql(Some(&reviewer), verdict, old.clone()).await;
        assert_eq!(code(&r), "not_pending", "{r}");
    }
    let seen = json!({ "ids": [id], "s": [{ "id": id, "name": "nice", "tags": [] }] });
    for (verdict, name) in [
        (
            "mutation($ids: [String!]!, $s: [SeenEmote!]) { reviewEmotes(ids: $ids, verdict: APPROVE, seen: $s) { failed { code } } }",
            "reviewEmotes",
        ),
        (
            "mutation($ids: [String!]!, $s: [SeenEmote!]) { reviewApprovals(ids: $ids, input: { publicListing: APPROVE }, seen: $s) { failed { code } } }",
            "reviewApprovals",
        ),
    ] {
        let r = w.gql(Some(&reviewer), verdict, seen.clone()).await;
        assert_eq!(r["data"][name]["failed"][0]["code"], "not_pending", "{r}");
    }
    // The tags as they are now, in whatever order.
    let now = json!({ "id": id, "t": ["wave", "cat"] });
    let r = w.gql(Some(&reviewer), approve, now).await;
    assert_eq!(r["data"]["approveEmote"]["state"], "APPROVED", "{r}");
    w.db.close().await;
}

/// Every edit is told to the sets holding the emote, so an account makes only so many an hour.
#[tokio::test]
async fn emote_edits_are_limited_per_account() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("60", None).await;
    let other = w.user("61", None).await;
    let busy = w.pending(&owner, "busy").await;
    let calm = w.pending(&other, "calm").await;
    let key = owner.id.to_string();
    for _ in 0..cyex_tv_api::limits::EMOTE_EDITS_PER_HOUR {
        assert!(w.state.limits.emote_edits.check(&key).is_ok());
    }
    let update =
        "mutation($id: String!) { updateEmote(id: $id, input: { zeroWidth: true }) { id } }";
    let r = w.gql(Some(&owner), update, json!({ "id": busy })).await;
    assert_eq!(code(&r), "rate_limited", "{r}");
    let r = w.gql(Some(&other), update, json!({ "id": calm })).await;
    assert!(r["errors"].is_null(), "{r}");
    w.db.close().await;
}

/// `updateEmote` by staff tells the owner about a changed visibility, as `setEmoteFlags` does, and
/// an edit that changes nothing writes and announces nothing.
#[tokio::test]
async fn staff_edits_tell_the_owner_and_empty_edits_nobody() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("50", None).await;
    let staff = w.user("51", Some("emotes.edit_any")).await;
    let id = w.pending(&owner, "shown").await;
    let mut conn = w.db.conn().await;
    emotes::set_state(&mut conn, w.db.row(&id).await, EmoteState::Approved)
        .await
        .unwrap();
    drop(conn);
    w.set_with(&owner, &id).await;
    let before = w.event_types().await.len();
    let update = "mutation($id: String!, $i: UpdateEmoteInput!) { updateEmote(id: $id, input: $i) { name visibility } }";
    let same = json!({ "name": "shown", "visibility": "PUBLIC", "zeroWidth": false, "tags": [] });
    for who in [&owner, &staff] {
        let r = w
            .gql(Some(who), update, json!({ "id": id, "i": same }))
            .await;
        assert_eq!(r["data"]["updateEmote"]["visibility"], "PUBLIC", "{r}");
    }
    assert_eq!(w.event_types().await.len(), before);
    assert!(w.audit().await.is_empty());

    let r = w
        .gql(
            Some(&staff),
            update,
            json!({ "id": id, "i": { "visibility": "PRIVATE" } }),
        )
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "PRIVATE", "{r}");
    let r = w
        .gql(
            Some(&owner),
            "{ myNotifications { kind payload } }",
            json!({}),
        )
        .await;
    let notes = r["data"]["myNotifications"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{r}");
    assert_eq!(notes[0]["kind"], "emote.visibility_changed");
    let payload: Value = serde_json::from_str(notes[0]["payload"].as_str().unwrap()).unwrap();
    assert_eq!(payload["visibility"], "private");
    assert_eq!(payload["was"], "public");

    // What staff hid only staff show again, and the owner hears of that too.
    let shown = json!({ "id": id, "i": { "visibility": "PUBLIC" } });
    let r = w.gql(Some(&owner), update, shown.clone()).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&staff), update, shown.clone()).await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "PUBLIC", "{r}");
    let kinds = "{ myNotifications { kind } }";
    let r = w.gql(Some(&owner), kinds, json!({})).await;
    assert_eq!(r["data"]["myNotifications"].as_array().unwrap().len(), 2);

    // The owner's own change is no news to them.
    let hidden = json!({ "id": id, "i": { "visibility": "PRIVATE" } });
    for (input, now) in [(hidden, "PRIVATE"), (shown, "PUBLIC")] {
        let r = w.gql(Some(&owner), update, input).await;
        assert_eq!(r["data"]["updateEmote"]["visibility"], now, "{r}");
    }
    let r = w.gql(Some(&owner), kinds, json!({})).await;
    assert_eq!(r["data"]["myNotifications"].as_array().unwrap().len(), 2);
    w.db.close().await;
}

/// Unlisted is a moderator's call (ADR 0020, amendment 2026/11/22): owners choose private or
/// not only, and can't list an emote themselves; staff approve or deny its listing (ADR 0039).
#[tokio::test]
async fn only_staff_take_an_emote_off_the_listings() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("30", None).await;
    let staff = w.user("31", Some("emotes.flags")).await;
    let id = w.pending(&owner, "listMe").await;
    let set = "mutation($id: String!, $v: EmoteVisibility, $z: Boolean) { updateEmote(id: $id, input: { visibility: $v, zeroWidth: $z }) { visibility flags { private zeroWidth } } }";

    // The owner: private and back are fine, unlisted is not. ADR 0039: PUBLIC means "not
    // private"; the emote is still pending, so it reads UNLISTED until its listing is approved.
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "v": "PRIVATE" }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "PRIVATE", "{r}");
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "v": "PUBLIC" }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "UNLISTED", "{r}");
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "v": "UNLISTED" }))
        .await;
    assert_eq!(code(&r), "bad_visibility", "{r}");

    // Review approves the listing: it is public now.
    let mut conn = w.db.conn().await;
    emotes::set_state(&mut conn, w.db.row(&id).await, EmoteState::Approved)
        .await
        .unwrap();
    drop(conn);

    // Staff unlist it (the listing is denied); the owner can't list it again, but nothing they
    // ask for as "not private" is an error any more, and other changes work.
    let flags = "mutation($id: String!) { setEmoteFlags(id: $id, input: { visibility: UNLISTED }) { visibility } }";
    let r = w.gql(Some(&staff), flags, json!({ "id": id })).await;
    assert_eq!(r["data"]["setEmoteFlags"]["visibility"], "UNLISTED", "{r}");
    // ADR 0039: PUBLIC from the owner is "not private"; the listing stays denied.
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "v": "PUBLIC" }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "UNLISTED", "{r}");
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "v": "PRIVATE" }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "PRIVATE", "{r}");
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "v": "PUBLIC" }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "UNLISTED", "{r}");
    let r = w
        .gql(
            Some(&owner),
            set,
            json!({ "id": id, "v": "UNLISTED", "z": true }),
        )
        .await;
    assert_eq!(code(&r), "bad_visibility", "{r}");
    let r = w
        .gql(Some(&owner), set, json!({ "id": id, "z": true }))
        .await;
    assert_eq!(r["data"]["updateEmote"]["visibility"], "UNLISTED", "{r}");
    assert_eq!(r["data"]["updateEmote"]["flags"]["zeroWidth"], true);

    // Staff list it again (approve the listing).
    let list = "mutation($id: String!) { setEmoteFlags(id: $id, input: { visibility: PUBLIC }) { visibility } }";
    let r = w.gql(Some(&staff), list, json!({ "id": id })).await;
    assert_eq!(r["data"]["setEmoteFlags"]["visibility"], "PUBLIC", "{r}");
}
