//! The emote page's reads (owner request 2026/11/30): `emoteChannelUses` (the channels using an
//! emote with their set, the emote's name there and when it was added; listed sets only),
//! `emoteLifecycle` (what happened to the emote itself, never set changes; staff unnamed to the
//! public) and deleted emotes for staff with `emotes.view_deleted` (their page with when and by
//! whom, and search and the header search with `includeDeleted`; `forbidden` for anyone else, and
//! never mixed in by default). Through the real router against a real Postgres; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, cookies, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{channels, roles};
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";

const CREATE_SET: &str =
    "mutation($n: String!) { createSet(input: { name: $n, kind: CHANNEL }) { id } }";
const ADD: &str = "mutation($s: String!, $e: String!, $n: String) { addSetEmote(setId: $s, emoteId: $e, input: { name: $n }) { name } }";
const ACTIVE: &str = "mutation($c: String!, $s: String) { updateChannelSettings(platform: TWITCH, id: $c, input: { activeSetId: $s }) { activeSetId } }";
const USES: &str = "query($id: String!) { emoteChannelUses(id: $id) { setId setName alias addedAt channel { login account { id } } } }";
const LIFE: &str = "query($id: String!) { emoteLifecycle(emoteId: $id) { next entries { kind detail previous actor { id } } } }";
const UPDATE: &str =
    "mutation($id: String!, $n: String!) { updateEmote(id: $id, input: { name: $n }) { name } }";
const DELETE: &str = "mutation($id: String!) { deleteEmote(id: $id) }";
const EMOTE: &str =
    "query($id: String!) { emote(id: $id) { id name deleted { at by { id displayName } } } }";
const SEARCH: &str = "query($q: String!, $d: Boolean) { searchEmotes(query: $q, includeDeleted: $d) { total items { id deleted { at } } } }";
const QUICK: &str = "query($q: String!, $d: Boolean) { quickSearch(query: $q, includeDeleted: $d) { emotes { id deleted { at } } } }";

struct User {
    id: Uuid,
    twitch_id: String,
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

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test")
            .with_store(Store::memory());
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user named `login` with a channel, a website session and the given permissions (one role).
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
        channels::upsert(
            &mut conn,
            signed.account.id,
            Platform::Twitch,
            twitch_id,
            login,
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
            twitch_id: twitch_id.to_owned(),
            token,
        }
    }

    async fn approved(&self, owner: &User, name: &str) -> String {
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
        emotes::set_state(&mut conn, e.id, EmoteState::Approved)
            .await
            .unwrap();
        drop(conn);
        self.db.public(e.id).await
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

    async fn ok(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let body = self.gql(user, query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }

    /// `user`'s channel showing a new set holding `emote` (as `alias` when given); the set's ID.
    async fn showing(
        &self,
        user: &User,
        set_name: &str,
        emote: &str,
        alias: Option<&str>,
    ) -> String {
        let set = self
            .ok(Some(user), CREATE_SET, json!({ "n": set_name }))
            .await["createSet"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        self.ok(Some(user), ADD, json!({ "s": set, "e": emote, "n": alias }))
            .await;
        self.ok(Some(user), ACTIVE, json!({ "c": user.twitch_id, "s": set }))
            .await;
        set
    }
}

#[tokio::test]
async fn channel_uses_name_the_set_and_leave_out_unlisted_sets() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9100", "pageowner", &[]).await;
    let a = w.user("9101", "chanalpha", &[]).await;
    let b = w.user("9102", "chanbeta", &[]).await;
    let e = w.approved(&owner, "pagePog").await;
    let set_a = w.showing(&a, "Alpha main", &e, Some("alphaPog")).await;
    let set_b = w.showing(&b, "Beta main", &e, None).await;

    let uses = w.ok(None, USES, json!({ "id": e })).await["emoteChannelUses"].clone();
    let uses = uses.as_array().unwrap();
    assert_eq!(uses.len(), 2, "{uses:?}");
    // Most recently added first.
    assert_eq!(uses[0]["channel"]["login"], "chanbeta");
    assert_eq!(uses[0]["setId"], set_b.as_str());
    assert_eq!(uses[0]["setName"], "Beta main");
    assert_eq!(uses[0]["alias"], "pagePog");
    assert_eq!(uses[1]["setName"], "Alpha main");
    assert_eq!(uses[1]["alias"], "alphaPog");
    assert!(uses[1]["addedAt"].as_str().unwrap().ends_with('Z'));

    // A set staff took off the listings doesn't show.
    w.db.hide_set(&set_a, "UNLISTED").await;
    let uses = w.ok(None, USES, json!({ "id": e })).await["emoteChannelUses"].clone();
    assert_eq!(uses.as_array().unwrap().len(), 1);
    assert_eq!(uses[0]["channel"]["login"], "chanbeta");

    // Unknown IDs answer nothing.
    let none = w
        .ok(None, USES, json!({ "id": "01JD8X00000000000000000000" }))
        .await;
    assert_eq!(none["emoteChannelUses"], json!([]));
    w.db.close().await;
}

#[tokio::test]
async fn channels_follow_the_roles_people_show() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9110", "orderowner", &[]).await;
    let e = w.approved(&owner, "orderPog").await;
    let mut people = Vec::new();
    for (id, login) in [
        ("9111", "chanmod"),
        ("9112", "chansub"),
        ("9113", "chanhidden"),
        ("9114", "chanplain"),
        ("9115", "chanlater"),
    ] {
        let user = w.user(id, login, &[]).await;
        w.showing(&user, login, &e, None).await;
        people.push(user);
    }
    let order = || async {
        let uses = w.ok(None, USES, json!({ "id": e })).await["emoteChannelUses"].clone();
        let logins: Vec<String> = uses
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["channel"]["login"].as_str().unwrap().to_owned())
            .collect();
        logins
    };
    // Nobody has a role: the most recently added first.
    assert_eq!(
        order().await,
        ["chanlater", "chanplain", "chanhidden", "chansub", "chanmod"]
    );

    // A public role leads, then the subscriber. Hidden and invisible roles, however senior, move
    // nobody: the order must not tell on them.
    let mut conn = w.db.conn().await;
    for (name, position, public, invisible, holder) in [
        ("Order mod", 50, true, false, &people[0]),
        ("Order hidden", 90, false, false, &people[2]),
        ("Order invisible", 91, true, true, &people[2]),
    ] {
        sqlx::query(
            "WITH r AS (INSERT INTO roles (id, name, position, public, invisible)
                        VALUES (gen_random_uuid(), $1, $2, $3, $4) RETURNING id)
             INSERT INTO account_roles (account_id, role_id) SELECT $5, id FROM r",
        )
        .bind(name)
        .bind(position)
        .bind(public)
        .bind(invisible)
        .bind(holder.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO account_subscriptions (id, account_id, source, starts_at, ends_at)
         VALUES (gen_random_uuid(), $1, 'staff', now() - interval '1 day', now() + interval '1 day')",
    )
    .bind(people[1].id)
    .execute(&mut *conn)
    .await
    .unwrap();
    assert_eq!(
        order().await,
        ["chanmod", "chansub", "chanlater", "chanplain", "chanhidden"]
    );

    // The subscription runs out: back among the others at once.
    sqlx::query("UPDATE account_subscriptions SET ends_at = now() WHERE account_id = $1")
        .bind(people[1].id)
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(
        order().await,
        ["chanmod", "chanlater", "chanplain", "chanhidden", "chansub"]
    );

    // A whole restricted account is left out; one that only can't upload stays.
    for (sql, user) in [
        (
            "UPDATE accounts SET blocked_at = now() WHERE id = $1",
            &people[0],
        ),
        (
            "UPDATE accounts SET restricted_at = now() WHERE id = $1",
            &people[4],
        ),
    ] {
        sqlx::query(sql)
            .bind(user.id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    assert_eq!(
        order().await,
        ["chanlater", "chanplain", "chanhidden", "chansub"]
    );
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn lifecycle_shows_the_emotes_own_events_and_no_set_changes() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9200", "lifeowner", &[]).await;
    let chan = w.user("9201", "lifechan", &[]).await;
    let staff = w.user("9202", "lifestaff", &["emotes.edit_any"]).await;
    let reviewer = w.user("9203", "lifereviewer", &["emotes.review"]).await;
    let e = w.approved(&owner, "lifePog").await;
    w.showing(&chan, "Life set", &e, None).await;
    w.ok(Some(&staff), UPDATE, json!({ "id": e, "n": "lifePogV2" }))
        .await;

    let public = w.ok(None, LIFE, json!({ "id": e })).await["emoteLifecycle"].clone();
    let kinds: Vec<&str> = public["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["RENAMED", "UPLOADED"], "{public}");
    assert_eq!(public["entries"][0]["detail"], "lifePogV2");
    assert_eq!(public["entries"][0]["previous"], "lifePog");
    // Staff stay unnamed to the public; the owner's upload is theirs.
    assert!(public["entries"][0]["actor"].is_null());
    assert_eq!(
        public["entries"][1]["actor"]["id"],
        w.db.public(owner.id).await.as_str()
    );
    assert!(public["next"].is_null());

    // A reviewer sees who renamed it.
    let seen = w.ok(Some(&reviewer), LIFE, json!({ "id": e })).await["emoteLifecycle"].clone();
    assert_eq!(
        seen["entries"][0]["actor"]["id"],
        w.db.public(staff.id).await.as_str()
    );
    w.db.close().await;
}

#[tokio::test]
async fn deleted_emotes_are_for_staff_with_view_deleted_only() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9300", "delowner", &[]).await;
    let plain = w.user("9301", "delplain", &["emotes.review"]).await;
    let holder = w
        .user("9302", "delholder", &["emotes.view_deleted", "audit.view"])
        .await;
    let quiet = w.user("9303", "delquiet", &["emotes.view_deleted"]).await;
    let e = w.approved(&owner, "goneZap").await;
    let kept = w.approved(&owner, "goneKeep").await;
    w.ok(Some(&owner), DELETE, json!({ "id": e })).await;

    // Nobody else sees it: signed out, its owner, a reviewer without the permission.
    for user in [None, Some(&owner), Some(&plain)] {
        let r = w.ok(user, EMOTE, json!({ "id": e })).await;
        assert!(r["emote"].is_null(), "{r}");
    }
    // A holder opens it, with when, and (with audit.view) by whom: its owner (audited via owner).
    let r = w.ok(Some(&holder), EMOTE, json!({ "id": e })).await;
    assert_eq!(r["emote"]["id"], e.as_str());
    assert!(r["emote"]["deleted"]["at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        r["emote"]["deleted"]["by"]["id"],
        w.db.public(owner.id).await.as_str()
    );
    // Without audit.view or emotes.review, not by whom.
    let r = w.ok(Some(&quiet), EMOTE, json!({ "id": e })).await;
    assert!(r["emote"]["deleted"]["at"].is_string());
    assert!(r["emote"]["deleted"]["by"].is_null());
    // A live emote has no `deleted`.
    let r = w.ok(Some(&holder), EMOTE, json!({ "id": kept })).await;
    assert!(r["emote"]["deleted"].is_null());

    // Search: never by default, only on request and only for holders.
    let ids = |r: &Value, field: &str| -> Vec<String> {
        let list = if field == "searchEmotes" {
            &r[field]["items"]
        } else {
            &r[field]["emotes"]
        };
        list.as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let r = w
        .ok(Some(&holder), SEARCH, json!({ "q": "gone", "d": null }))
        .await;
    assert_eq!(ids(&r, "searchEmotes"), std::slice::from_ref(&kept));
    let r = w
        .ok(Some(&holder), SEARCH, json!({ "q": "gone", "d": true }))
        .await;
    let found = ids(&r, "searchEmotes");
    assert!(found.contains(&e) && found.contains(&kept), "{r}");
    assert_eq!(r["searchEmotes"]["total"], 2);
    let r = w
        .ok(Some(&holder), QUICK, json!({ "q": "goneZ", "d": true }))
        .await;
    // Live results plus the deleted one: `goneZap` first (name prefix), then `goneKeep` (a
    // similar name, from 3 characters on).
    assert_eq!(ids(&r, "quickSearch"), [e.clone(), kept.clone()]);
    assert!(r["quickSearch"]["emotes"][0]["deleted"]["at"].is_string());
    assert!(r["quickSearch"]["emotes"][1]["deleted"].is_null());
    let r = w
        .ok(Some(&holder), QUICK, json!({ "q": "goneZ", "d": false }))
        .await;
    assert_eq!(ids(&r, "quickSearch"), std::slice::from_ref(&kept));
    for user in [None, Some(&plain)] {
        for query in [SEARCH, QUICK] {
            let r = w.gql(user, query, json!({ "q": "gone", "d": true })).await;
            assert_eq!(code(&r), "forbidden", "{r}");
        }
    }

    // Its history ends with the deletion, for holders only.
    let r = w.ok(Some(&holder), LIFE, json!({ "id": e })).await;
    assert_eq!(r["emoteLifecycle"]["entries"][0]["kind"], "DELETED");
    let r = w.ok(Some(&plain), LIFE, json!({ "id": e })).await;
    assert_eq!(r["emoteLifecycle"]["entries"], json!([]));
    w.db.close().await;
}

#[tokio::test]
async fn the_migration_gives_view_deleted_to_admin() {
    let Some(w) = World::new().await else { return };
    let mut conn = w.db.conn().await;
    let held: Option<(String,)> = sqlx::query_as(
        "SELECT p.permission FROM role_permissions p JOIN roles r ON r.id = p.role_id
         WHERE r.system = 'admin' AND p.permission = 'emotes.view_deleted' AND p.effect = 'allow'",
    )
    .fetch_optional(&mut *conn)
    .await
    .unwrap();
    assert!(held.is_some());
    drop(conn);
    w.db.close().await;
}

const RESTORE: &str = "mutation($id: String!) { restoreEmote(id: $id) { id name } }";
const NOTICES: &str = "query { myNotifications { kind payload } }";

impl World {
    /// Moves the emote's deletion `days` back, straight in the database.
    async fn deleted_days_ago(&self, emote: &str, days: i64) {
        let id = self.db.row(emote).await;
        let mut conn = self.db.conn().await;
        sqlx::query(
            "UPDATE emotes SET deleted_at = now() - make_interval(days => $2::int) WHERE id = $1",
        )
        .bind(id)
        .bind(days as i32)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn restore_brings_an_emote_back_into_its_sets_within_7_days() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9400", "restowner", &[]).await;
    let chan = w.user("9401", "restchan", &[]).await;
    let viewer = w.user("9402", "restviewer", &["emotes.view_deleted"]).await;
    let staff = w.user("9403", "reststaff", &["emotes.restore"]).await;
    let e = w.approved(&owner, "restPog").await;
    w.showing(&chan, "Rest set", &e, Some("restAlias")).await;
    w.ok(Some(&owner), DELETE, json!({ "id": e })).await;
    assert_eq!(
        w.ok(None, USES, json!({ "id": e })).await["emoteChannelUses"],
        json!([])
    );

    // Seeing deleted emotes isn't restoring them.
    let r = w.gql(Some(&viewer), RESTORE, json!({ "id": e })).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    let r = w.ok(Some(&staff), RESTORE, json!({ "id": e })).await;
    assert_eq!(r["restoreEmote"]["id"], e.as_str());
    // Back for everyone, with its approval, and in the set it was in under the same name.
    assert_eq!(
        w.ok(None, EMOTE, json!({ "id": e })).await["emote"]["name"],
        "restPog"
    );
    let uses = w.ok(None, USES, json!({ "id": e })).await["emoteChannelUses"].clone();
    assert_eq!(uses[0]["alias"], "restAlias", "{uses}");
    assert_eq!(uses[0]["setName"], "Rest set");
    // The owner is told.
    let notes = w.ok(Some(&owner), NOTICES, json!({})).await["myNotifications"].clone();
    assert!(
        notes
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["kind"] == "emote.restored"),
        "{notes}"
    );
    // Activity: restored, then deleted (by its owner), then uploaded.
    let life = w.ok(None, LIFE, json!({ "id": e })).await["emoteLifecycle"].clone();
    let kinds: Vec<&str> = life["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["RESTORED", "DELETED", "UPLOADED"], "{life}");
    // Twice is refused.
    let r = w.gql(Some(&staff), RESTORE, json!({ "id": e })).await;
    assert_eq!(code(&r), "not_deleted", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn restore_is_refused_after_7_days_and_for_merged_emotes() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9500", "lateowner", &[]).await;
    let staff = w
        .user(
            "9501",
            "latestaff",
            &["emotes.restore", "emotes.view_deleted"],
        )
        .await;
    let late = w.approved(&owner, "latePog").await;
    let recent = w.approved(&owner, "recentPog").await;
    w.ok(Some(&owner), DELETE, json!({ "id": late })).await;
    w.ok(Some(&owner), DELETE, json!({ "id": recent })).await;
    w.deleted_days_ago(&late, 8).await;
    w.deleted_days_ago(&recent, 6).await;

    let r = w.gql(Some(&staff), RESTORE, json!({ "id": late })).await;
    assert_eq!(code(&r), "restore_window_passed", "{r}");
    // Still deleted, and its page says until when it could have been restored.
    let page = w.ok(Some(&staff), EMOTE, json!({ "id": late })).await;
    assert!(page["emote"]["deleted"]["at"].is_string(), "{page}");
    w.ok(Some(&staff), RESTORE, json!({ "id": recent })).await;

    // A merged emote answers its target and can't be restored.
    let source = w.approved(&owner, "mergedPog").await;
    let target = w.approved(&owner, "targetPog").await;
    let (s, t) = (w.db.row(&source).await, w.db.row(&target).await);
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emotes SET deleted_at = now(), merged_into = $2 WHERE id = $1")
        .bind(s)
        .bind(t)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let r = w.gql(Some(&staff), RESTORE, json!({ "id": source })).await;
    assert_eq!(code(&r), "already_merged", "{r}");
    let r = w.gql(Some(&staff), RESTORE, json!({ "id": target })).await;
    assert_eq!(code(&r), "not_deleted", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn owner_renames_show_in_activity() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9600", "renowner", &[]).await;
    let e = w.approved(&owner, "renPog").await;
    // Renaming an approved emote sends it back to review, so only its owner (and staff) see it.
    w.ok(Some(&owner), UPDATE, json!({ "id": e, "n": "renPogged" }))
        .await;
    let life = w.ok(Some(&owner), LIFE, json!({ "id": e })).await["emoteLifecycle"].clone();
    assert_eq!(life["entries"][0]["kind"], "RENAMED", "{life}");
    assert_eq!(life["entries"][0]["previous"], "renPog");
    assert_eq!(
        life["entries"][0]["actor"]["id"],
        w.db.public(owner.id).await.as_str()
    );
    w.db.close().await;
}

#[tokio::test]
async fn the_migration_gives_restore_to_admin() {
    let Some(w) = World::new().await else { return };
    let mut conn = w.db.conn().await;
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM role_permissions p JOIN roles r ON r.id = p.role_id
         WHERE r.system = 'admin' AND p.effect = 'allow'
           AND p.permission IN ('emotes.restore', 'emotes.view_deleted')",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(held, 2);
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn restore_is_refused_once_the_picture_was_taken_down_or_deleted() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9510", "downowner", &[]).await;
    let staff = w.user("9511", "downstaff", &["emotes.restore"]).await;
    let mut ids = Vec::new();
    for (n, name) in [(1u8, "downPog"), (2, "blockedPog"), (3, "purgedPog")] {
        let e = w.approved(&owner, name).await;
        let id = w.db.row(&e).await;
        let sha = [n; 32];
        let mut conn = w.db.conn().await;
        let (file, _) = cyex_tv_db::files::insert_or_get(
            &mut conn,
            &cyex_tv_db::files::NewFile {
                sha256: &sha,
                dhash: None,
                mime: "image/png",
                width: 32,
                height: 32,
                frame_count: 1,
                storage_key: &format!("originals/{n}"),
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE emotes SET file_id = $2 WHERE id = $1")
            .bind(id)
            .bind(file.id)
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        w.ok(Some(&owner), DELETE, json!({ "id": e })).await;
        ids.push((e, id, file.id));
    }
    let mut conn = w.db.conn().await;
    emotes::take_down(&mut conn, &[ids[0].1]).await.unwrap();
    cyex_tv_db::blocklist::block_file(&mut conn, ids[1].2, "takedown: a copy", staff.id)
        .await
        .unwrap();
    sqlx::query("UPDATE files SET purged_at = now() WHERE id = $1")
        .bind(ids[2].2)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    for ((e, ..), want) in ids.iter().zip([
        "already_taken_down",
        "already_taken_down",
        "restore_window_passed",
    ]) {
        let r = w.gql(Some(&staff), RESTORE, json!({ "id": e })).await;
        assert_eq!(code(&r), want, "{r}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn names_nobody_reviewed_show_to_the_owner_and_staff_only() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9610", "histowner", &[]).await;
    let reviewer = w.user("9611", "histreviewer", &["emotes.review"]).await;
    let approve = "mutation($id: String!) { approveEmote(id: $id) { state } }";
    let e = w.approved(&owner, "goodPog").await;
    // Renamed twice while it waits for review, then approved under the second name.
    for name in ["awfulPog", "betterPog"] {
        w.ok(Some(&owner), UPDATE, json!({ "id": e, "n": name }))
            .await;
    }
    w.ok(Some(&reviewer), approve, json!({ "id": e })).await;

    let names = |life: &Value| -> Vec<(Value, Value)> {
        life["emoteLifecycle"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["kind"] == "RENAMED")
            .map(|l| (l["previous"].clone(), l["detail"].clone()))
            .collect()
    };
    let public = w.ok(None, LIFE, json!({ "id": e })).await;
    assert_eq!(
        names(&public),
        [
            (Value::Null, json!("betterPog")),
            (json!("goodPog"), Value::Null)
        ],
        "{public}"
    );
    for who in [&owner, &reviewer] {
        let full = w.ok(Some(who), LIFE, json!({ "id": e })).await;
        assert_eq!(
            names(&full),
            [
                (json!("awfulPog"), json!("betterPog")),
                (json!("goodPog"), json!("awfulPog"))
            ],
            "{full}"
        );
    }
    w.db.close().await;
}

/// Restoring takes the reach that deleting does.
#[tokio::test]
async fn restore_is_refused_for_accounts_at_your_rank() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("9801", "rankstaff", &["emotes.restore"]).await;
    let peer = w.user("9802", "rankpeer", &["emotes.review"]).await;
    let theirs = w.approved(&peer, "rankPog").await;
    let own = w.approved(&staff, "ownPog").await;
    w.ok(Some(&peer), DELETE, json!({ "id": theirs })).await;
    w.ok(Some(&staff), DELETE, json!({ "id": own })).await;

    let r = w.gql(Some(&staff), RESTORE, json!({ "id": theirs })).await;
    assert_eq!(code(&r), "not_below_you", "{r}");
    w.ok(Some(&staff), RESTORE, json!({ "id": own })).await;
    w.db.close().await;
}
