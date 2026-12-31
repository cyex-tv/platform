//! Uploader karma (ADR 0041): the steps of a streak, what denials, unlistings, removals and time
//! take, the floor, instant approval at the threshold, and that automatic approvals earn nothing;
//! amendment 2: decay from the last upload, -3, public reads, kept-unlisted uploads and the staff
//! flag that pauses the rating.
//! Through the real router against a real Postgres and the in-memory store; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::io::Cursor;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{editors, roles};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use image::{ImageFormat, Rgba, RgbaImage};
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
    store: Store,
}

const KARMA: &str = "{ myKarma { points streak nextApprovalAdds threshold floor instantApproval lastApprovedAt nextDecayAt paused } }";
const APPROVE: &str = "mutation($ids: [String!]!) { reviewEmotes(ids: $ids, verdict: APPROVE) { done failed { id code } } }";
const DENY: &str = "mutation($ids: [String!]!) { reviewApprovals(ids: $ids, input: { publicListing: DENY, reason: \"Not for the listings\", onlyPending: false }) { done failed { id code } } }";
const UNLIST: &str = "mutation($id: String!) { setEmoteFlags(id: $id, input: { visibility: UNLISTED }) { visibility } }";
const DELETE: &str = "mutation($id: String!) { deleteEmote(id: $id) }";
const TAKEDOWN: &str =
    "mutation($id: String!) { takedownEmote(id: $id, reason: \"Copied art\") { state } }";
const STAFF_KARMA: &str = "query($a: String!) { accountKarma(accountId: $a) { points streak } }";
const RESET: &str = "mutation($a: String!) { resetAccountKarma(accountId: $a) { points streak } }";

const BOUNDARY: &str = "cyextvboundaryKarma0gW";

fn png(seed: u8) -> Vec<u8> {
    let img = RgbaImage::from_fn(64, 64, |x, y| Rgba([x as u8 * 4, y as u8 * 4, seed, 255]));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn form(name: &str, file: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_anyway\"\r\n\r\ntrue\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{name}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"emote.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let store = Store::memory();
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test")
            .with_store(store.clone());
        Some(Self {
            store,
            app: cyex_tv_api::app(state),
            db,
        })
    }

    /// A Twitch user with a site session and the given permissions (one role).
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

    /// A pending emote of `owner`, as its public ID.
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
        self.db.public(emote.id).await
    }

    async fn emotes(&self, owner: &User, n: usize) -> Vec<String> {
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            out.push(self.emote(owner, &format!("karma{i}")).await);
        }
        out
    }

    async fn send(&self, user: &User, request: axum::http::request::Builder, body: Body) -> Value {
        let request = request
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(body)
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        self.send(
            user,
            Request::post("/v1/gql").header("content-type", "application/json"),
            Body::from(json!({ "query": query, "variables": variables }).to_string()),
        )
        .await
    }

    /// `gql` that must succeed: its data.
    async fn ok(&self, user: &User, query: &str, variables: Value) -> Value {
        let body = self.gql(user, query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }

    async fn karma(&self, user: &User) -> Value {
        self.ok(user, KARMA, json!({})).await["myKarma"].clone()
    }

    async fn points(&self, user: &User) -> (i64, i64) {
        let k = self.karma(user).await;
        (k["points"].as_i64().unwrap(), k["streak"].as_i64().unwrap())
    }

    async fn upload(&self, user: &User, name: &str, seed: u8) -> Value {
        self.send(
            user,
            Request::post("/v1/emotes").header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ),
            Body::from(form(name, &png(seed))),
        )
        .await
    }

    /// Writes an account's karma row straight in the database: the last upload and approval
    /// `days_ago` (the decay clock runs from the upload, amendment 2).
    async fn set_karma(&self, user: &User, points: i32, streak: i32, days_ago: Option<i32>) {
        let mut conn = self.db.conn().await;
        sqlx::query(
            "INSERT INTO uploader_karma (account_id, points, streak, last_approved_at, decay_from)
             VALUES ($1, $2, $3, now() - make_interval(days => $4),
                     now() - make_interval(days => $4))
             ON CONFLICT (account_id) DO UPDATE
             SET points = $2, streak = $3, last_approved_at = now() - make_interval(days => $4),
                 decay_from = now() - make_interval(days => $4), decayed_periods = 0",
        )
        .bind(user.id)
        .bind(points)
        .bind(streak)
        .bind(days_ago)
        .execute(&mut *conn)
        .await
        .unwrap();
    }

    /// Uploads through the form with `keep_unlisted=true`.
    async fn upload_kept(&self, user: &User, name: &str, seed: u8) -> Value {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"keep_unlisted\"\r\n\r\ntrue\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&form(name, &png(seed)));
        self.send(
            user,
            Request::post("/v1/emotes").header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ),
            Body::from(body),
        )
        .await
    }

    /// Reads a query as someone else (a signed-in account with no role).
    async fn karma_of(&self, reader: &User, of: &User) -> Value {
        let a = self.db.public(of.id).await;
        self.ok(
            reader,
            "query($a: String!) { accountKarma(accountId: $a) { points streak instantApproval paused nextDecayAt } }",
            json!({ "a": a }),
        )
        .await["accountKarma"]
            .clone()
    }
}

#[tokio::test]
async fn a_streak_earns_more_as_it_grows() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review"]).await;
    let alice = w.user("2", &[]).await;
    let k = w.karma(&alice).await;
    assert_eq!(
        k,
        json!({ "points": 0, "streak": 0, "nextApprovalAdds": 1, "threshold": 100, "floor": -50,
                "instantApproval": false, "lastApprovedAt": null, "nextDecayAt": null, "paused": false })
    );

    // The 1st to 10th approval in a row add 1 each.
    let ids = w.emotes(&alice, 21).await;
    let r = w.ok(&mod_, APPROVE, json!({ "ids": ids[..10] })).await;
    assert_eq!(r["reviewEmotes"]["done"].as_array().unwrap().len(), 10);
    let k = w.karma(&alice).await;
    assert_eq!(
        (k["points"].clone(), k["streak"].clone()),
        (json!(10), json!(10))
    );
    assert_eq!(k["nextApprovalAdds"], 2);
    // These emotes were made straight in the database, not uploaded, so no upload started the
    // 30-day clock (amendment 2: the clock runs from the last upload).
    assert!(k["nextDecayAt"].is_null());
    // The 11th to 20th add 2, from the 21st on 3.
    w.ok(&mod_, APPROVE, json!({ "ids": ids[10..20] })).await;
    assert_eq!(w.points(&alice).await, (30, 20));
    assert_eq!(w.karma(&alice).await["nextApprovalAdds"], 3);
    w.ok(&mod_, APPROVE, json!({ "ids": ids[20..] })).await;
    assert_eq!(w.points(&alice).await, (33, 21));

    // A reviewer approving their own upload earns nothing.
    let own = w.emote(&mod_, "mine").await;
    w.ok(&mod_, APPROVE, json!({ "ids": [own] })).await;
    assert_eq!(w.points(&mod_).await, (0, 0));
    w.db.close().await;
}

#[tokio::test]
async fn a_denial_or_an_unlisting_costs_three_and_the_streak() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review", "emotes.flags"]).await;
    let alice = w.user("2", &[]).await;
    let ids = w.emotes(&alice, 4).await;
    w.ok(&mod_, APPROVE, json!({ "ids": ids[..3] })).await;
    assert_eq!(w.points(&alice).await, (3, 3));

    // A pending upload's listing denied.
    w.ok(&mod_, DENY, json!({ "ids": [ids[3]] })).await;
    assert_eq!(w.points(&alice).await, (0, 0));
    // An approved one unlisted by a moderator.
    let r = w.ok(&mod_, UNLIST, json!({ "id": ids[0] })).await;
    assert_eq!(r["setEmoteFlags"]["visibility"], "UNLISTED");
    assert_eq!(w.points(&alice).await, (-3, 0));
    // Unlisting it again changes nothing; approving it again earns nothing (it counted once).
    w.ok(&mod_, UNLIST, json!({ "id": ids[0] })).await;
    assert_eq!(w.points(&alice).await, (-3, 0));
    w.ok(
        &mod_,
        "mutation($ids: [String!]!) { reviewApprovals(ids: $ids, input: { publicListing: APPROVE, onlyPending: false }) { done } }",
        json!({ "ids": [ids[0]] }),
    )
    .await;
    assert_eq!(w.points(&alice).await, (-3, 0));
    // A rejection is a denied listing too.
    let other = w.emote(&alice, "rejected").await;
    w.ok(
        &mod_,
        "mutation($id: String!) { rejectEmote(id: $id, reason: \"Blurry\") { state } }",
        json!({ "id": other }),
    )
    .await;
    assert_eq!(w.points(&alice).await, (-6, 0));
    w.db.close().await;
}

#[tokio::test]
async fn staff_removing_an_upload_costs_ten_its_owner_and_editors_do_not() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w
        .user(
            "1",
            &["emotes.review", "emotes.delete_any", "emotes.takedown"],
        )
        .await;
    let alice = w.user("2", &[]).await;
    let editor = w.user("3", &[]).await;
    let staff_editor = w.user("4", &["emotes.delete_any"]).await;
    {
        let mut conn = w.db.conn().await;
        for who in [&editor, &staff_editor] {
            editors::add(
                &mut conn,
                alice.id,
                who.id,
                &["emote_manage".to_owned()],
                None,
            )
            .await
            .unwrap();
        }
    }
    let ids = w.emotes(&alice, 6).await;
    w.ok(&mod_, APPROVE, json!({ "ids": ids })).await;
    assert_eq!(w.points(&alice).await, (6, 6));

    // The owner, an editor, or staff who are also the owner's editor: nothing lost.
    assert_eq!(
        w.ok(&alice, DELETE, json!({ "id": ids[0] })).await["deleteEmote"],
        true
    );
    assert_eq!(
        w.ok(&editor, DELETE, json!({ "id": ids[1] })).await["deleteEmote"],
        true
    );
    assert_eq!(
        w.ok(&staff_editor, DELETE, json!({ "id": ids[2] })).await["deleteEmote"],
        true
    );
    assert_eq!(w.points(&alice).await, (6, 6));

    // Staff deleting it: -10 and the streak.
    assert_eq!(
        w.ok(&mod_, DELETE, json!({ "id": ids[3] })).await["deleteEmote"],
        true
    );
    assert_eq!(w.points(&alice).await, (-4, 0));
    // A takedown: -10, once.
    let r = w.ok(&mod_, TAKEDOWN, json!({ "id": ids[4] })).await;
    assert_eq!(r["takedownEmote"]["state"], "TAKEN_DOWN");
    assert_eq!(w.points(&alice).await, (-14, 0));
    // Clearing away the taken-down emote costs nothing more.
    w.ok(&mod_, DELETE, json!({ "id": ids[4] })).await;
    assert_eq!(w.points(&alice).await, (-14, 0));
    w.db.close().await;
}

#[tokio::test]
async fn points_decay_without_uploads_and_stop_at_zero() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review", "emotes.takedown"]).await;
    let alice = w.user("2", &[]).await;

    // Two full 30-day periods since the last upload: -20.
    w.set_karma(&alice, 50, 7, Some(61)).await;
    let k = w.karma(&alice).await;
    assert_eq!(k["points"], 30);
    assert_eq!(k["streak"], 7);
    assert!(k["nextDecayAt"].is_string());
    // A penalty takes the decay in once: reading again doesn't take it twice.
    let id = w.emote(&alice, "gone").await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": id })).await;
    assert_eq!(w.points(&alice).await, (20, 0));
    assert_eq!(w.points(&alice).await, (20, 0));
    // An approval doesn't start the clock again (amendment 2): only an upload does.
    let before = w.karma(&alice).await["nextDecayAt"].clone();
    let id = w.emote(&alice, "fresh").await;
    w.ok(&mod_, APPROVE, json!({ "ids": [id] })).await;
    assert_eq!(w.points(&alice).await, (21, 1));
    assert_eq!(w.karma(&alice).await["nextDecayAt"], before);
    let r = w.upload(&alice, "keepsItUp", 9).await;
    assert_eq!(r["state"], "pending", "{r}");
    let after = w.karma(&alice).await;
    assert_eq!(after["points"], 21);
    let next = |v: &Value| chrono::DateTime::parse_from_rfc3339(v.as_str().unwrap()).unwrap();
    // The next decay is a full 30 days after the upload now, not 29 after the old clock.
    assert!(next(&after["nextDecayAt"]) - next(&before) > Duration::hours(12));

    // The floor: never below -50 by penalties; time alone stops at 0 and takes nothing below it.
    w.set_karma(&alice, -45, 0, Some(1)).await;
    let id = w.emote(&alice, "floor").await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": id })).await;
    assert_eq!(w.points(&alice).await, (-50, 0));
    w.set_karma(&alice, 10, 0, Some(3000)).await;
    let k = w.karma(&alice).await;
    assert_eq!(k["points"], 0);
    assert!(k["nextDecayAt"].is_null());
    w.set_karma(&alice, -20, 0, Some(3000)).await;
    let k = w.karma(&alice).await;
    assert_eq!(k["points"], -20);
    assert!(k["nextDecayAt"].is_null());
    w.db.close().await;
}

#[tokio::test]
async fn the_threshold_grants_instant_approval_which_earns_nothing() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review", "emotes.flags"]).await;
    let alice = w.user("2", &[]).await;

    // Below 100: an upload waits for review as before.
    w.set_karma(&alice, 99, 40, Some(1)).await;
    assert_eq!(w.karma(&alice).await["instantApproval"], false);
    let r = w.upload(&alice, "waits", 1).await;
    assert_eq!(r["state"], "pending", "{r}");

    // At 100: the listing is approved on upload, personal use still waits, nothing earned.
    w.set_karma(&alice, 100, 40, Some(1)).await;
    assert_eq!(w.karma(&alice).await["instantApproval"], true);
    let r = w.upload(&alice, "instant", 2).await;
    assert_eq!(r["state"], "approved", "{r}");
    assert_eq!(r["visibility"], "public");
    assert_eq!(r["approvals"]["public_listing"], "approved");
    assert_eq!(r["approvals"]["personal_use"], "pending");
    assert_eq!(w.points(&alice).await, (100, 40));
    let id = r["id"].as_str().unwrap().to_owned();
    // In the audit log as an approval by nobody, because of karma.
    let mut conn = w.db.conn().await;
    let (actor, after): (Option<Uuid>, Value) = sqlx::query_as(
        "SELECT actor_account_id, after_json FROM audit_log
         WHERE action = 'emote.approved' AND target_kind = 'emote' AND target_id = $1",
    )
    .bind(cyex_tv_db::ids::to_text(w.db.row(&id).await))
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(actor, None);
    assert_eq!(after["via"], "karma");
    assert_eq!(after["automatic"], true);
    // Not in the main queue; a later approval of it earns nothing either.
    let q = w
        .ok(&mod_, "{ reviewQueue { items { id } } }", json!({}))
        .await;
    assert!(
        !q["reviewQueue"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == id)
    );

    // A moderator unlisting it still costs 3, and below 100 the status goes.
    w.ok(&mod_, UNLIST, json!({ "id": id })).await;
    let k = w.karma(&alice).await;
    assert_eq!(
        (k["points"].clone(), k["instantApproval"].clone()),
        (json!(97), json!(false))
    );
    let r = w.upload(&alice, "waitsAgain", 3).await;
    assert_eq!(r["state"], "pending", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn staff_see_and_reset_karma() {
    let Some(w) = World::new().await else {
        return;
    };
    let viewer = w.user("1", &["users.karma"]).await;
    let keeper = w.user("2", &["users.karma_reset"]).await;
    let alice = w.user("3", &[]).await;
    let bob = w.user("4", &[]).await;
    // Owner rule 2026/11/30: reading and resetting are permissions of their own; the broader ones
    // they used to ride on no longer do it.
    let broad = w
        .user(
            "5",
            &["users.view", "users.restrict", "users.restrict_uploads"],
        )
        .await;
    w.set_karma(&alice, 80, 12, Some(2)).await;
    let a = w.db.public(alice.id).await;

    let r = w.ok(&viewer, STAFF_KARMA, json!({ "a": a })).await;
    assert_eq!(r["accountKarma"], json!({ "points": 80, "streak": 12 }));
    // Ratings are public (amendment 2): the account itself and anyone else read it.
    assert_eq!(
        w.ok(&alice, STAFF_KARMA, json!({ "a": a })).await["accountKarma"]["points"],
        80
    );
    assert_eq!(
        w.ok(&bob, STAFF_KARMA, json!({ "a": a })).await["accountKarma"]["points"],
        80
    );
    // The broad permissions read the public rating like anyone, but no longer reset it.
    assert_eq!(
        w.ok(&broad, STAFF_KARMA, json!({ "a": a })).await["accountKarma"]["points"],
        80
    );
    let r = w.gql(&broad, RESET, json!({ "a": a })).await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden", "{r}");
    // Reading isn't resetting.
    let r = w.gql(&viewer, RESET, json!({ "a": a })).await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden");

    let r = w.ok(&keeper, RESET, json!({ "a": a })).await;
    assert_eq!(r["resetAccountKarma"], json!({ "points": 0, "streak": 0 }));
    assert_eq!(w.points(&alice).await, (0, 0));
    let mut conn = w.db.conn().await;
    let (actor, before): (Option<Uuid>, Value) = sqlx::query_as(
        "SELECT actor_account_id, before_json FROM audit_log WHERE action = 'account.karma_reset'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(actor, Some(keeper.id));
    assert_eq!(before["points"], 80);
    w.db.close().await;
}

const HISTORY: &str = "query($first: Int) { myKarmaHistory(first: $first) { events { at kind delta pointsAfter streakAfter emoteId emoteName derived } series { at points } } }";
const STAFF_HISTORY: &str = "query($a: String!) { accountKarmaHistory(accountId: $a) { events { kind delta pointsAfter } series { points } } }";

fn kinds(h: &Value) -> Vec<(String, bool, i64, i64)> {
    h["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["kind"].as_str().unwrap().to_owned(),
                e["derived"].as_bool().unwrap(),
                e["delta"].as_i64().unwrap(),
                e["pointsAfter"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn every_change_is_in_the_history_and_the_series() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w
        .user(
            "1",
            &["emotes.review", "emotes.takedown", "users.karma_reset"],
        )
        .await;
    let alice = w.user("2", &[]).await;
    let bob = w.user("3", &[]).await;
    let viewer = w.user("4", &["users.karma"]).await;

    // Nothing yet: no changes, one point (now, 0).
    let h = w.ok(&alice, HISTORY, json!({})).await["myKarmaHistory"].clone();
    assert_eq!(h["events"], json!([]));
    assert_eq!(h["series"].as_array().unwrap().len(), 1);
    assert_eq!(h["series"][0]["points"], 0);

    let ids = w.emotes(&alice, 3).await;
    w.ok(&mod_, APPROVE, json!({ "ids": ids[..2] })).await;
    w.ok(&mod_, DENY, json!({ "ids": [ids[2]] })).await;
    let gone = w.emote(&alice, "gone").await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": gone })).await;
    assert_eq!(w.points(&alice).await, (-11, 0));

    let h = w.ok(&alice, HISTORY, json!({})).await["myKarmaHistory"].clone();
    // Newest first, each with what it did and the points after.
    assert_eq!(
        kinds(&h),
        vec![
            ("REMOVED".into(), false, -10, -11),
            ("DENIED".into(), false, -3, -1),
            ("APPROVED".into(), false, 1, 2),
            ("APPROVED".into(), false, 1, 1),
        ]
    );
    assert_eq!(h["events"][0]["emoteId"], json!(gone));
    assert_eq!(h["events"][0]["emoteName"], "gone");
    assert_eq!(h["events"][0]["streakAfter"], 0);
    assert_eq!(h["events"][1]["emoteId"], json!(ids[2]));
    assert_eq!(h["events"][2]["streakAfter"], 2);
    // Oldest first: before the first change, after each, and now.
    let series: Vec<i64> = h["series"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["points"].as_i64().unwrap())
        .collect();
    assert_eq!(series, vec![0, 1, 2, -1, -11, -11]);
    // `first` keeps the latest.
    let h = w.ok(&alice, HISTORY, json!({ "first": 1 })).await["myKarmaHistory"].clone();
    assert_eq!(h["events"].as_array().unwrap().len(), 1);
    assert_eq!(h["events"][0]["kind"], "REMOVED");

    // A reset is a change too, by staff; staff who read karma see the history.
    let a = w.db.public(alice.id).await;
    w.ok(&mod_, RESET, json!({ "a": a })).await;
    let h = w.ok(&viewer, STAFF_HISTORY, json!({ "a": a })).await["accountKarmaHistory"].clone();
    assert_eq!(
        h["events"][0],
        json!({ "kind": "RESET", "delta": 11, "pointsAfter": 0 })
    );
    // The account itself reads its own that way, and so does anyone else (public, amendment 2).
    assert!(
        w.ok(&alice, STAFF_HISTORY, json!({ "a": a })).await["accountKarmaHistory"]["events"]
            .is_array()
    );
    let h = w.ok(&bob, STAFF_HISTORY, json!({ "a": a })).await["accountKarmaHistory"].clone();
    assert_eq!(h["events"][0]["kind"], "RESET");
    w.db.close().await;
}

const NAMES: &str =
    "query($a: String!) { accountKarmaHistory(accountId: $a) { events { emoteId emoteName } } }";

#[tokio::test]
async fn the_public_history_leaves_private_emotes_unnamed() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review"]).await;
    let alice = w.user("2", &[]).await;
    let bob = w.user("3", &[]).await;
    let viewer = w.user("4", &["users.karma"]).await;
    // users.view alone no longer reads beyond the public view (ADR 0010, amendment 2026/11/30).
    let broad = w.user("5", &["users.view", "users.restrict"]).await;
    let id = w.emote(&alice, "secretOne").await;
    w.ok(&mod_, APPROVE, json!({ "ids": [id] })).await;
    let row = w.db.row(&id).await;
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
        .bind(row)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let a = w.db.public(alice.id).await;
    for reader in [&bob, &broad] {
        let public = w.ok(reader, NAMES, json!({ "a": a })).await;
        assert_eq!(
            public["accountKarmaHistory"]["events"][0],
            json!({ "emoteId": null, "emoteName": null })
        );
    }
    for reader in [&alice, &viewer] {
        let full = w.ok(reader, NAMES, json!({ "a": a })).await;
        assert_eq!(
            full["accountKarmaHistory"]["events"][0]["emoteName"],
            "secretOne"
        );
    }
    w.db.close().await;
}

const REQUEST: &str = "mutation($id: String!) { requestEmoteListing(id: $id) { state approvals { publicListing listingRequested } } }";
const QUEUE: &str = "{ reviewQueue { items { id } } }";

async fn in_queue(w: &World, staff: &User, id: &str) -> bool {
    w.ok(staff, QUEUE, json!({})).await["reviewQueue"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["id"] == id)
}

#[tokio::test]
async fn an_upload_kept_unlisted_is_spared_listing_verdicts_until_its_listing_is_asked_for() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w
        .user("1", &["emotes.review", "emotes.flags", "emotes.delete_any"])
        .await;
    let alice = w.user("2", &[]).await;
    let bob = w.user("3", &[]).await;

    // Below the threshold it isn't allowed.
    w.set_karma(&alice, 99, 30, Some(1)).await;
    let r = w.upload_kept(&alice, "notYet", 1).await;
    assert_eq!(r["error"], "keep_unlisted_not_allowed", "{r}");
    // Refused, so nothing went to storage.
    assert!(w.store.keys().is_empty(), "{:?}", w.store.keys());

    // At it: usable now, unlisted, its listing not asked for, out of the queue.
    w.set_karma(&alice, 110, 30, Some(1)).await;
    let r = w.upload_kept(&alice, "maybeNot", 2).await;
    assert_eq!(r["state"], "approved", "{r}");
    assert_eq!(r["visibility"], "unlisted");
    assert_eq!(r["approvals"]["public_listing"], "pending");
    assert_eq!(r["approvals"]["listing_requested"], false);
    assert_eq!(r["approvals"]["personal_use"], "pending");
    let id = r["id"].as_str().unwrap().to_owned();
    assert!(!in_queue(&w, &mod_, &id).await);

    // Staff denying its listing costs nothing; staff removing it still costs 10 (owner, 2026/11/30).
    w.ok(&mod_, DENY, json!({ "ids": [id] })).await;
    assert_eq!(w.points(&alice).await, (110, 30));
    let other = w.upload_kept(&alice, "maybeNot2", 3).await;
    let other = other["id"].as_str().unwrap().to_owned();
    w.ok(&mod_, DELETE, json!({ "id": other })).await;
    assert_eq!(w.points(&alice).await, (100, 0));

    // Asking for the listing: only the owner, only once; then normal review and karma.
    let third = w.upload_kept(&alice, "askLater", 4).await;
    let third = third["id"].as_str().unwrap().to_owned();
    let r = w.gql(&bob, REQUEST, json!({ "id": third })).await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden", "{r}");
    let r = w.ok(&alice, REQUEST, json!({ "id": third })).await;
    assert_eq!(
        r["requestEmoteListing"],
        json!({ "state": "PENDING", "approvals": { "publicListing": "PENDING", "listingRequested": true } })
    );
    assert!(in_queue(&w, &mod_, &third).await);
    let r = w.gql(&alice, REQUEST, json!({ "id": third })).await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "listing_not_requestable",
        "{r}"
    );
    w.ok(&mod_, DENY, json!({ "ids": [third] })).await;
    assert_eq!(w.points(&alice).await, (97, 0));
    // An emote that asked for its listing can't ask again.
    let r = w.gql(&alice, REQUEST, json!({ "id": third })).await;
    assert_eq!(
        r["errors"][0]["extensions"]["code"], "listing_not_requestable",
        "{r}"
    );
    w.db.close().await;
}

const SET_FLAG: &str = "mutation($a: String!, $e: Boolean!) { setInstantApproval(accountId: $a, enabled: $e) { enabled since by } }";
const READ_FLAG: &str =
    "query($a: String!) { accountInstantApproval(accountId: $a) { enabled by } }";

#[tokio::test]
async fn staff_grant_instant_approval_which_pauses_the_rating() {
    let Some(w) = World::new().await else {
        return;
    };
    let granter = w.user("1", &["uploads.grant_instant"]).await;
    let mod_ = w
        .user("2", &["emotes.review", "emotes.takedown", "users.view"])
        .await;
    let alice = w.user("3", &[]).await;
    let bob = w.user("4", &[]).await;
    let a = w.db.public(alice.id).await;
    // 20 points, the last upload 40 days ago: one period of decay due.
    w.set_karma(&alice, 20, 3, Some(40)).await;
    let waiting = w.emote(&alice, "waiting").await;

    // Only with uploads.grant_instant.
    let r = w.gql(&mod_, SET_FLAG, json!({ "a": a, "e": true })).await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden", "{r}");
    let r = w.ok(&granter, SET_FLAG, json!({ "a": a, "e": true })).await;
    assert_eq!(r["setInstantApproval"]["enabled"], true);
    assert_eq!(r["setInstantApproval"]["by"], w.db.public(granter.id).await);
    // The flag (and who set it) reads with uploads.grant_instant or users.karma, not users.view.
    let karma_reader = w.user("5", &["users.karma"]).await;
    for reader in [&granter, &karma_reader] {
        let r = w.ok(reader, READ_FLAG, json!({ "a": a })).await;
        assert_eq!(r["accountInstantApproval"]["enabled"], true, "{r}");
    }
    for reader in [&mod_, &bob] {
        let r = w.gql(reader, READ_FLAG, json!({ "a": a })).await;
        assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden", "{r}");
    }

    // Paused at 10 (the decay due was taken first), with instant approval, for everyone to see.
    let k = w.karma_of(&bob, &alice).await;
    assert_eq!(
        k,
        json!({ "points": 10, "streak": 3, "instantApproval": true, "paused": true, "nextDecayAt": null })
    );
    // Uploads are approved instantly; nothing moves the points meanwhile.
    let r = w.upload(&alice, "flagged", 5).await;
    assert_eq!(r["state"], "approved", "{r}");
    assert_eq!(r["approvals"]["public_listing"], "approved");
    w.ok(&mod_, APPROVE, json!({ "ids": [waiting] })).await;
    let gone = w.emote(&alice, "gone").await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": gone })).await;
    assert_eq!(w.points(&alice).await, (10, 3));
    // Kept unlisted works with the flag too.
    let r = w.upload_kept(&alice, "flaggedKept", 6).await;
    assert_eq!(r["approvals"]["listing_requested"], false, "{r}");

    // Audited, and alice is told.
    let mut conn = w.db.conn().await;
    let (actions, notes): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM audit_log WHERE action = 'account.instant_approval_granted'),
                (SELECT count(*) FROM notifications WHERE account_id = $1
                    AND kind = 'account.instant_approval')",
    )
    .bind(alice.id)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!((actions, notes), (1, 1));

    // Removed: the rating resumes where it was; the paused time isn't charged.
    let r = w
        .ok(&granter, SET_FLAG, json!({ "a": a, "e": false }))
        .await;
    assert_eq!(r["setInstantApproval"]["enabled"], false);
    let k = w.karma_of(&bob, &alice).await;
    assert_eq!(k["points"], 10);
    assert_eq!(k["paused"], false);
    assert_eq!(k["instantApproval"], false);
    assert!(k["nextDecayAt"].is_string());
    // Turning it off again changes nothing.
    w.ok(&granter, SET_FLAG, json!({ "a": a, "e": false }))
        .await;

    // The built-in Admin role holds uploads.grant_instant (the migration gives it).
    let mut conn = w.db.conn().await;
    let admin: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_permissions p JOIN roles r ON r.id = p.role_id
                        WHERE r.system = 'admin' AND p.permission = 'uploads.grant_instant')",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(admin);
    w.db.close().await;
}

#[tokio::test]
async fn decay_shows_in_the_history_before_and_after_it_is_stored() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.takedown"]).await;
    let alice = w.user("2", &[]).await;
    // 50 points, the last approval 65 days ago: two periods of decay, not stored yet.
    w.set_karma(&alice, 50, 7, Some(65)).await;
    let h = w.ok(&alice, HISTORY, json!({})).await["myKarmaHistory"].clone();
    assert_eq!(
        kinds(&h),
        vec![
            ("DECAY".into(), true, -10, 30),
            ("DECAY".into(), true, -10, 40),
        ]
    );
    assert_eq!(
        h["series"].as_array().unwrap().last().unwrap()["points"],
        30
    );

    // A takedown folds them in: stored now, dated at the end of each period, then the takedown.
    let id = w.emote(&alice, "gone").await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": id })).await;
    let h = w.ok(&alice, HISTORY, json!({})).await["myKarmaHistory"].clone();
    assert_eq!(
        kinds(&h),
        vec![
            ("REMOVED".into(), false, -10, 20),
            ("DECAY".into(), false, -10, 30),
            ("DECAY".into(), false, -10, 40),
        ]
    );
    assert!(h["events"][1]["at"].as_str() < h["events"][0]["at"].as_str());
    w.db.close().await;
}

/// What nobody may see of an account isn't in its public history either: emotes that were
/// rejected or taken down stay unnamed, and a blocked or deleted account isn't there.
#[tokio::test]
async fn the_public_history_leaves_refused_emotes_and_hidden_accounts_out() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review", "emotes.takedown"]).await;
    let alice = w.user("2", &[]).await;
    let bob = w.user("3", &[]).await;
    let viewer = w.user("4", &["users.karma"]).await;
    let ids = [
        w.emote(&alice, "fineOne").await,
        w.emote(&alice, "takenOne").await,
        w.emote(&alice, "refusedOne").await,
    ];
    w.ok(&mod_, APPROVE, json!({ "ids": ids[..2] })).await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": ids[1] })).await;
    let reject = "mutation($id: String!) { rejectEmote(id: $id) { state } }";
    w.ok(&mod_, reject, json!({ "id": ids[2] })).await;

    let a = w.db.public(alice.id).await;
    let mut named = Vec::new();
    for reader in [&bob, &alice, &viewer] {
        let r = w.ok(reader, NAMES, json!({ "a": a })).await;
        let mut names: Vec<String> = r["accountKarmaHistory"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["emoteName"].as_str().map(str::to_owned))
            .collect();
        names.sort();
        names.dedup();
        named.push(names);
    }
    // A refused listing leaves the emote open to everyone (ADR 0113), so its name shows.
    assert_eq!(named[0], ["fineOne", "refusedOne"]);
    assert_eq!(named[1], ["fineOne", "refusedOne", "takenOne"]);
    assert_eq!(named[2], named[1]);

    for hide in [
        "UPDATE accounts SET blocked_at = now() WHERE id = $1",
        "UPDATE accounts SET blocked_at = NULL, deleted_at = now(),
                erase_after = now() + interval '30 days' WHERE id = $1",
    ] {
        let mut conn = w.db.conn().await;
        sqlx::query(hide)
            .bind(alice.id)
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);
        for query in [STAFF_KARMA, NAMES] {
            let r = w.gql(&bob, query, json!({ "a": a })).await;
            assert_eq!(r["errors"][0]["extensions"]["code"], "not_found", "{r}");
            w.ok(&viewer, query, json!({ "a": a })).await;
        }
    }
    w.db.close().await;
}

/// Staff change the standing of accounts below their own highest role only, not of their peers and
/// not their own.
#[tokio::test]
async fn standing_is_changed_for_accounts_below_yours_only() {
    let Some(w) = World::new().await else {
        return;
    };
    let staff = w
        .user("1", &["users.karma_reset", "uploads.grant_instant"])
        .await;
    let peer = w.user("2", &["users.view"]).await;
    let alice = w.user("3", &[]).await;
    for (target, may) in [(&staff, false), (&peer, false), (&alice, true)] {
        let a = w.db.public(target.id).await;
        for (query, vars) in [
            (RESET, json!({ "a": a })),
            (SET_FLAG, json!({ "a": a, "e": true })),
        ] {
            let r = w.gql(&staff, query, vars).await;
            if may {
                assert!(r["errors"].is_null(), "{r}");
            } else {
                assert_eq!(r["errors"][0]["extensions"]["code"], "not_below_you", "{r}");
            }
        }
    }
    w.db.close().await;
}

/// A takedown of an emote staff had deleted costs its owner nothing more; one its owner had
/// deleted costs what it would have.
#[tokio::test]
async fn a_removal_is_paid_for_once() {
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w
        .user(
            "1",
            &["emotes.review", "emotes.delete_any", "emotes.takedown"],
        )
        .await;
    let alice = w.user("2", &[]).await;
    let ids = w.emotes(&alice, 2).await;
    w.ok(&mod_, APPROVE, json!({ "ids": ids })).await;
    w.ok(&mod_, DELETE, json!({ "id": ids[0] })).await;
    assert_eq!(w.points(&alice).await, (-8, 0));
    w.ok(&mod_, TAKEDOWN, json!({ "id": ids[0] })).await;
    assert_eq!(w.points(&alice).await, (-8, 0));
    w.ok(&alice, DELETE, json!({ "id": ids[1] })).await;
    w.ok(&mod_, TAKEDOWN, json!({ "id": ids[1] })).await;
    assert_eq!(w.points(&alice).await, (-18, 0));
    w.db.close().await;
}

/// Once staff list an emote its owner kept unlisted, a new name is reviewed as for any listed one.
/// Listing it still moves no karma.
#[tokio::test]
async fn a_kept_upload_staff_listed_goes_back_to_review_when_renamed() {
    const LIST: &str = "mutation($id: String!) { setEmoteFlags(id: $id, input: { visibility: PUBLIC }) { visibility } }";
    const RENAME: &str = "mutation($id: String!, $n: String!) { updateEmote(id: $id, input: { name: $n }) { state approvals { publicListing listingRequested } } }";
    let Some(w) = World::new().await else {
        return;
    };
    let mod_ = w.user("1", &["emotes.review", "emotes.flags"]).await;
    let alice = w.user("2", &[]).await;
    w.set_karma(&alice, 110, 30, Some(1)).await;
    let listed = w.upload_kept(&alice, "keptOne", 1).await;
    let listed = listed["id"].as_str().unwrap().to_owned();
    let kept = w.upload_kept(&alice, "keptTwo", 2).await;
    let kept = kept["id"].as_str().unwrap().to_owned();

    let r = w.ok(&mod_, LIST, json!({ "id": listed })).await;
    assert_eq!(r["setEmoteFlags"]["visibility"], "PUBLIC", "{r}");
    assert_eq!(w.points(&alice).await, (110, 30));

    let r = w
        .ok(&alice, RENAME, json!({ "id": listed, "n": "otherOne" }))
        .await;
    assert_eq!(
        r["updateEmote"],
        json!({ "state": "PENDING", "approvals": { "publicListing": "PENDING", "listingRequested": true } })
    );
    assert!(in_queue(&w, &mod_, &listed).await);
    // One that is still unlisted has nothing to review.
    let r = w
        .ok(&alice, RENAME, json!({ "id": kept, "n": "otherTwo" }))
        .await;
    assert_eq!(
        r["updateEmote"],
        json!({ "state": "APPROVED", "approvals": { "publicListing": "PENDING", "listingRequested": false } })
    );
    w.db.close().await;
}
