//! Role permissions that act on anyone's account (ADR 0010, amendment 2026/11/19, round 2):
//! `emotes.edit_any` edits anyone's emote (name, tags, flags, visibility), `emotes.delete_any`
//! deletes it, `editors.manage_any` adds, changes and removes anyone's account editors. Each is
//! refused without the permission, works with it, and is audited as a staff action. Through the
//! real router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets
//! it) and skips otherwise.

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
use cyex_tv_db::{audit, channels, ids, roles, sets};
use cyex_tv_shared::model::{EmoteState, Platform, SetKind};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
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

const UPDATE_EMOTE: &str = "mutation($id: String!, $input: UpdateEmoteInput!) {
    updateEmote(id: $id, input: $input) { name tags flags { zeroWidth nsfw } visibility }
}";
const DELETE_EMOTE: &str = "mutation($id: String!) { deleteEmote(id: $id) }";
const ACCOUNT_EMOTES: &str =
    "query($a: String!) { accountEmotes(accountId: $a) { total items { id } } }";
const ADD: &str = "mutation($o: String, $a: String, $f: [EditorPermission!]!) {
    addAccountEditor(input: { ownerId: $o, accountId: $a, permissions: $f }) { account { id } permissions }
}";
const UPDATE: &str = "mutation($o: String, $a: String!, $f: [EditorPermission!]!) {
    updateAccountEditor(ownerId: $o, accountId: $a, permissions: $f) { account { id } permissions }
}";
const REMOVE: &str =
    "mutation($o: String, $a: String!) { removeAccountEditor(ownerId: $o, accountId: $a) }";
const LIST: &str =
    "query($o: String) { accountEditors(accountId: $o) { account { id } permissions } }";

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth);
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user `user<id>` with a site session, holding `permissions` through one role.
    async fn user(&self, twitch_id: &str, permissions: &[&str]) -> User {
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
        if !permissions.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("staff {twitch_id}"),
                    description: None,
                    position: 1,
                    permissions,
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

    /// An approved emote of `owner`, in one of their channel sets.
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
        let set = sets::create(&mut conn, owner.id, "Main", SetKind::Channel)
            .await
            .unwrap();
        sets::add_member(
            &mut conn,
            set.id,
            sets::NewMember {
                emote_id: emote.id,
                name: None,
                added_by: Some(owner.id),
            },
        )
        .await
        .unwrap();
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

    async fn audit_rows(&self, action: &str) -> Vec<audit::Entry> {
        let mut conn = self.db.conn().await;
        audit::list(&mut conn, &audit::Filter::default(), 200)
            .await
            .unwrap()
            .into_iter()
            .filter(|e| e.action == action)
            .collect()
    }

    async fn exists(&self, emote: &str) -> bool {
        let mut conn = self.db.conn().await;
        emotes::get(&mut conn, self.db.row(emote).await)
            .await
            .unwrap()
            .is_some()
    }
}

#[tokio::test]
async fn edit_any_and_delete_any_work_on_anyones_emotes_and_are_audited() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7001", &[]).await;
    let nobody = w.user("7002", &[]).await;
    let editor = w.user("7003", &["emotes.edit_any"]).await;
    let deleter = w.user("7004", &["emotes.delete_any"]).await;
    let emote = w.emote(&owner, "ownersEmote").await;
    let change = json!({ "id": emote, "input": {
        "name": "staffRenamed", "tags": ["calm"], "zeroWidth": true, "visibility": "UNLISTED"
    } });

    // Deny: neither an unrelated account nor a deleter-only role may edit; nobody may delete or list.
    for who in [&nobody, &deleter] {
        assert_eq!(
            code(&w.gql(who, UPDATE_EMOTE, change.clone()).await),
            "forbidden"
        );
    }
    for who in [&nobody, &editor] {
        assert_eq!(
            code(&w.gql(who, DELETE_EMOTE, json!({ "id": emote })).await),
            "forbidden"
        );
    }
    assert_eq!(
        code(
            &w.gql(&nobody, ACCOUNT_EMOTES, json!({ "a": owner.tid() }))
                .await
        ),
        "forbidden"
    );
    assert!(w.exists(&emote).await);

    // Allow: edit_any changes name, tags, flags and visibility, and stays approved.
    let r = w.gql(&editor, UPDATE_EMOTE, change).await;
    let e = &r["data"]["updateEmote"];
    assert_eq!(e["name"], "staffRenamed", "{r}");
    assert_eq!(e["tags"], json!(["calm"]));
    assert_eq!(e["flags"], json!({ "zeroWidth": true, "nsfw": false }));
    // Staff may take it off the listings (unlisted is a moderator's call, ADR 0020).
    assert_eq!(e["visibility"], "UNLISTED");
    let updated = w.audit_rows("emote.updated").await;
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].actor_account_id, Some(editor.id));

    // Both may find the account's emotes on the admin dashboard.
    for who in [&editor, &deleter] {
        let r = w
            .gql(who, ACCOUNT_EMOTES, json!({ "a": owner.tid() }))
            .await;
        assert_eq!(r["data"]["accountEmotes"]["total"], 1, "{r}");
    }

    // Allow: delete_any deletes it; audited with the emote as it was and the permission used.
    let r = w.gql(&deleter, DELETE_EMOTE, json!({ "id": emote })).await;
    assert_eq!(r["data"]["deleteEmote"], true, "{r}");
    assert!(!w.exists(&emote).await);
    let deleted = w.audit_rows("emote.deleted").await;
    assert_eq!(deleted.len(), 1);
    assert_eq!(deleted[0].actor_account_id, Some(deleter.id));
    assert_eq!(deleted[0].target_id, ids::to_text(w.db.row(&emote).await));
    let before = deleted[0].before_json.as_ref().unwrap();
    assert_eq!(before["name"], "staffRenamed");
    assert_eq!(before["owner_id"], owner.tid().as_str());
    assert_eq!(
        deleted[0].after_json.as_ref().unwrap()["via"],
        "emotes.delete_any"
    );

    // The owner deleting their own emote is no staff action, but it is audited too (owner
    // decision 2026/11/30: the emote page's Activity shows owner changes), marked `via: owner`.
    let own = w.emote(&owner, "ownDelete").await;
    let r = w.gql(&owner, DELETE_EMOTE, json!({ "id": own })).await;
    assert_eq!(r["data"]["deleteEmote"], true, "{r}");
    let deleted = w.audit_rows("emote.deleted").await;
    assert_eq!(deleted.len(), 2);
    let by_owner = deleted
        .iter()
        .find(|row| row.actor_account_id == Some(owner.id))
        .expect("the owner's deletion is audited");
    assert_eq!(by_owner.after_json.as_ref().unwrap()["via"], "owner");
    w.db.close().await;
}

#[tokio::test]
async fn editors_manage_any_manages_anyones_editors_and_is_audited() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7101", &[]).await;
    let helper = w.user("7102", &[]).await;
    let nobody = w.user("7103", &[]).await;
    let viewer = w.user("7104", &["users.view", "emotes.edit_any"]).await;
    let staff = w.user("7105", &["editors.manage_any"]).await;
    let o = owner.tid();

    // The owner's own editor: the starting point.
    let r = w
        .gql(
            &owner,
            ADD,
            json!({ "o": null, "a": helper.tid(), "f": ["EMOTES", "EDITORS"] }),
        )
        .await;
    assert_eq!(
        r["data"]["addAccountEditor"]["account"]["id"],
        w.db.public(helper.id).await.as_str(),
        "{r}"
    );

    // Deny: without editors.manage_any (other staff permissions don't count) nothing goes through.
    for who in [&nobody, &viewer] {
        assert_eq!(
            code(&w.gql(who, LIST, json!({ "o": o })).await),
            "forbidden"
        );
        assert_eq!(
            code(
                &w.gql(
                    who,
                    ADD,
                    json!({ "o": o, "a": nobody.tid(), "f": ["EMOTES"] })
                )
                .await
            ),
            "forbidden"
        );
        assert_eq!(
            code(
                &w.gql(
                    who,
                    UPDATE,
                    json!({ "o": o, "a": helper.tid(), "f": ["EMOTES"] })
                )
                .await
            ),
            "forbidden"
        );
        assert_eq!(
            code(
                &w.gql(who, REMOVE, json!({ "o": o, "a": helper.tid() }))
                    .await
            ),
            "forbidden"
        );
    }
    assert_eq!(w.audit_rows("account.editor_updated").await.len(), 0);

    // accounts.view_private reads the list, with each editor's permissions, and changes nothing.
    let reader = w.user("7106", &["accounts.view_private"]).await;
    let r = w.gql(&reader, LIST, json!({ "o": o })).await;
    let perms = r["data"]["accountEditors"][0]["permissions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(perms.contains(&json!("EDITORS")) && perms.len() == 2, "{r}");
    assert_eq!(
        code(
            &w.gql(
                &reader,
                ADD,
                json!({ "o": o, "a": nobody.tid(), "f": ["EMOTES"] })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(&reader, REMOVE, json!({ "o": o, "a": helper.tid() }))
                .await
        ),
        "forbidden"
    );

    // Allow: list, add (every flag, as the owner could), change and remove on the owner's behalf.
    let r = w.gql(&staff, LIST, json!({ "o": o })).await;
    assert_eq!(
        r["data"]["accountEditors"].as_array().unwrap().len(),
        1,
        "{r}"
    );
    let r = w
        .gql(
            &staff,
            ADD,
            json!({ "o": o, "a": nobody.tid(), "f": ["SETS", "PROFILE", "EDITORS"] }),
        )
        .await;
    assert_eq!(
        r["data"]["addAccountEditor"]["account"]["id"],
        w.db.public(nobody.id).await.as_str(),
        "{r}"
    );
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "o": o, "a": helper.tid(), "f": ["EMOTES"] }),
        )
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["permissions"],
        json!(["EMOTES"]),
        "{r}"
    );
    let r = w
        .gql(&staff, REMOVE, json!({ "o": o, "a": helper.tid() }))
        .await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    let r = w.gql(&owner, LIST, json!({ "o": null })).await;
    let left: Vec<&str> = r["data"]["accountEditors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["account"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(left, [w.db.public(nobody.id).await.as_str()]);

    // Each change is audited on the owner's account, by the staff member, marked with the permission.
    for action in [
        "account.editor_added",
        "account.editor_updated",
        "account.editor_removed",
    ] {
        let rows: Vec<_> = w
            .audit_rows(action)
            .await
            .into_iter()
            .filter(|e| e.actor_account_id == Some(staff.id))
            .collect();
        assert_eq!(rows.len(), 1, "{action}");
        assert_eq!(rows[0].target_id, o);
        assert_eq!(
            rows[0].after_json.as_ref().unwrap()["via"],
            "editors.manage_any",
            "{action}"
        );
    }
    // The owner's own change carries no such mark.
    let own = w.audit_rows("account.editor_added").await;
    let own = own
        .iter()
        .find(|e| e.actor_account_id == Some(owner.id))
        .unwrap();
    assert!(own.after_json.as_ref().unwrap().get("via").is_none());

    // An account that doesn't exist is not found, not created.
    let ghost = ids::to_text(Uuid::from_u128(0x0123_4567_89ab_cdef));
    assert_eq!(
        code(
            &w.gql(
                &staff,
                ADD,
                json!({ "o": ghost, "a": nobody.tid(), "f": ["EMOTES"] })
            )
            .await
        ),
        "not_found"
    );
    w.db.close().await;
}

/// `channels.manage_any` (ADR 0048): staff pick any of the channel owner's channel sets as its
/// active set, audited as a staff action, and never a third account's set; without it nothing.
/// `channelActivatableSets` lists the owner's sets for them.
#[tokio::test]
async fn channels_manage_any_picks_the_owners_sets_only() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7201", &[]).await;
    let third = w.user("7202", &[]).await;
    let nobody = w.user("7203", &["editors.manage_any"]).await;
    let staff = w.user("7204", &["channels.manage_any"]).await;
    let (owners, thirds) = {
        let mut conn = w.db.conn().await;
        channels::upsert(&mut conn, owner.id, Platform::Twitch, "7201", "user7201")
            .await
            .unwrap();
        let owners = sets::create(&mut conn, owner.id, "Owner's", SetKind::Channel)
            .await
            .unwrap();
        let thirds = sets::create(&mut conn, third.id, "Third's", SetKind::Channel)
            .await
            .unwrap();
        (owners.id, thirds.id)
    };
    let (owners, thirds) = (w.db.public(owners).await, w.db.public(thirds).await);
    let pick = "mutation($s: String) {
        updateChannelSettings(platform: TWITCH, id: \"7201\", input: { activeSetId: $s }) { activeSetId }
    }";
    let list =
        "{ channelActivatableSets(platform: TWITCH, id: \"7201\") { account { id } sets { id } } }";

    // Without the permission (another staff one doesn't count): refused, and nothing listed.
    assert_eq!(
        code(&w.gql(&nobody, pick, json!({ "s": owners })).await),
        "forbidden"
    );
    let r = w.gql(&nobody, list, json!({})).await;
    assert_eq!(r["data"]["channelActivatableSets"], json!([]), "{r}");

    // With it: the owner's set, audited with the permission (left out of the owner's feed).
    let r = w.gql(&staff, pick, json!({ "s": owners })).await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        owners.as_str(),
        "{r}"
    );
    let rows = w.audit_rows("channel.settings_changed").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].actor_account_id, Some(staff.id));
    assert_eq!(
        rows[0].after_json.as_ref().unwrap()["via"],
        "channels.manage_any"
    );
    // Never a third account's set.
    assert_eq!(
        code(&w.gql(&staff, pick, json!({ "s": thirds })).await),
        "invalid_active_set"
    );
    // Nor the channel's other settings.
    assert_eq!(
        code(
            &w.gql(
                &staff,
                "mutation { updateChannelSettings(platform: TWITCH, id: \"7201\", input: { allowPersonalEmotes: false }) { login } }",
                json!({}),
            )
            .await
        ),
        "forbidden"
    );
    // The picker lists the owner's sets (the staff account has none of its own).
    let r = w.gql(&staff, list, json!({})).await;
    assert_eq!(
        r["data"]["channelActivatableSets"],
        json!([{ "account": { "id": w.db.public(owner.id).await }, "sets": [{ "id": owners }] }]),
        "{r}"
    );
    w.db.close().await;
}

/// The billing permissions open the customer's payment portal. Only the account's owner gives those
/// away; an editor the owner gave them to keeps them through staff changes.
#[tokio::test]
async fn staff_give_every_editor_permission_but_billing() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7301", &[]).await;
    let helper = w.user("7302", &[]).await;
    let staff = w.user("7303", &["editors.manage_any"]).await;
    let (o, a) = (owner.tid(), helper.tid());

    for flags in [
        json!(["BILLING_PAYMENT", "BILLING_SUBSCRIPTION"]),
        json!(["EMOTES", "BILLING_SUBSCRIPTION"]),
    ] {
        let r = w
            .gql(&staff, ADD, json!({ "o": o, "a": a, "f": flags }))
            .await;
        assert_eq!(code(&r), "forbidden", "{r}");
    }
    let billing = json!(["EMOTES", "BILLING_PAYMENT"]);
    let r = w
        .gql(&owner, ADD, json!({ "o": null, "a": a, "f": billing }))
        .await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(
            &staff,
            UPDATE,
            json!({ "o": o, "a": a, "f": ["EMOTES", "SETS", "BILLING_PAYMENT"] }),
        )
        .await;
    assert_eq!(
        r["data"]["updateAccountEditor"]["permissions"],
        json!(["EMOTES", "SETS", "BILLING_PAYMENT"]),
        "{r}"
    );
    let more = json!(["EMOTES", "BILLING_PAYMENT", "BILLING_SUBSCRIPTION"]);
    let r = w
        .gql(&staff, UPDATE, json!({ "o": o, "a": a, "f": more }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(&staff, REMOVE, json!({ "o": o, "a": a })).await;
    assert_eq!(r["data"]["removeAccountEditor"], true, "{r}");
    w.db.close().await;
}

/// `sets.edit_any` edits any set for as long as someone holds it. An editor added with it would
/// stay when it goes.
#[tokio::test]
async fn staff_add_no_editors_to_other_peoples_sets() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7311", &[]).await;
    let staff = w.user("7312", &["sets.edit_any"]).await;
    let set = {
        let mut conn = w.db.conn().await;
        let set = sets::create(&mut conn, owner.id, "Main", SetKind::Channel)
            .await
            .unwrap();
        drop(conn);
        w.db.public(set.id).await
    };
    let add = "mutation($s: String!, $a: String!) { addSetEditor(setId: $s, accountId: $a) }";
    let r = w
        .gql(&staff, add, json!({ "s": set, "a": staff.tid() }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(&owner, add, json!({ "s": set, "a": staff.tid() }))
        .await;
    assert_eq!(r["data"]["addSetEditor"], true, "{r}");
    // Taking one off again is fine.
    let r = w
        .gql(
            &staff,
            "mutation($s: String!, $a: String!) { removeSetEditor(setId: $s, accountId: $a) }",
            json!({ "s": set, "a": staff.tid() }),
        )
        .await;
    assert_eq!(r["data"]["removeSetEditor"], true, "{r}");
    w.db.close().await;
}

/// `channels.manage_any` picks among the channel owner's sets: not a set of the staff member's own,
/// which they could change as they like. The owner hears of a pick.
#[tokio::test]
async fn staff_put_none_of_their_own_sets_on_a_channel_and_a_pick_is_told() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7331", &[]).await;
    let staff = w.user("7332", &["channels.manage_any"]).await;
    let mut conn = w.db.conn().await;
    channels::upsert(&mut conn, owner.id, Platform::Twitch, "7331", "user7331")
        .await
        .unwrap();
    let owners = sets::create(&mut conn, owner.id, "Owner's", SetKind::Channel)
        .await
        .unwrap()
        .id;
    let own = sets::create(&mut conn, staff.id, "Staff's", SetKind::Channel)
        .await
        .unwrap()
        .id;
    drop(conn);
    let (owners, own) = (w.db.public(owners).await, w.db.public(own).await);
    let pick = "mutation($s: String) {
        updateChannelSettings(platform: TWITCH, id: \"7331\", input: { activeSetId: $s }) { activeSetId }
    }";

    let r = w.gql(&staff, pick, json!({ "s": own })).await;
    assert_eq!(code(&r), "invalid_active_set", "{r}");
    let r = w
        .gql(
            &staff,
            "{ channelActivatableSets(platform: TWITCH, id: \"7331\") { sets { id } } }",
            json!({}),
        )
        .await;
    assert_eq!(
        r["data"]["channelActivatableSets"],
        json!([{ "sets": [{ "id": owners }] }]),
        "{r}"
    );
    for set in [owners.as_str(), ""] {
        let r = w.gql(&staff, pick, json!({ "s": set })).await;
        assert!(r["errors"].is_null(), "{r}");
    }

    let mut conn = w.db.conn().await;
    let told: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT payload ->> 'set_name', payload ->> 'reason' FROM notifications
          WHERE account_id = $1 AND kind = 'channel.active_set_changed'
          ORDER BY created_at, id",
    )
    .bind(owner.id)
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(told, [(Some("Owner's".to_owned()), None), (None, None)]);
    drop(conn);
    w.db.close().await;
}

/// Staff who see hidden sets may still put one on its owner's channel.
#[tokio::test]
async fn staff_who_see_hidden_sets_may_show_one() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("7321", &[]).await;
    let picks = w.user("7322", &["channels.manage_any"]).await;
    let sees = w
        .user("7323", &["channels.manage_any", "sets.view_hidden"])
        .await;
    let set = {
        let mut conn = w.db.conn().await;
        channels::upsert(&mut conn, owner.id, Platform::Twitch, "7321", "user7321")
            .await
            .unwrap();
        let set = sets::create(&mut conn, owner.id, "Main", SetKind::Channel)
            .await
            .unwrap();
        drop(conn);
        w.db.public(set.id).await
    };
    w.db.hide_set(&set, "PRIVATE").await;
    let pick = "mutation($s: String) {
        updateChannelSettings(platform: TWITCH, id: \"7321\", input: { activeSetId: $s }) { activeSetId }
    }";
    let r = w.gql(&picks, pick, json!({ "s": set })).await;
    assert_eq!(code(&r), "not_found", "{r}");
    let r = w.gql(&sees, pick, json!({ "s": set })).await;
    assert_eq!(
        r["data"]["updateChannelSettings"]["activeSetId"],
        set.as_str(),
        "{r}"
    );
    w.db.close().await;
}
