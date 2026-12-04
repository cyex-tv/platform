//! Event sets (ADR 0044): staff make an event with an event set (no owner, `events.manage`
//! only), fill it with emotes approved for personal use, and give it by grant, list, redeem
//! code or claim. Every earned set shows in its holder's chat through the lookup's new fields,
//! and an event set is never taken for the global set or anyone's own set.
//! Through the real router against a real Postgres; runs when `CYEX_TV_TEST_DATABASE_URL` is set
//! (CI sets it) and skips otherwise.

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
use cyex_tv_db::{ids, roles, sets};
use cyex_tv_shared::model::{EmoteState, Platform, SetKind};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
    twitch_id: String,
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

const CREATE: &str = "mutation($i: CreateEvent!) {
    createEvent(input: $i) { id slug state holderCount set { id kind owner { id } capacity } }
}";
const UPDATE: &str = "mutation($id: String!, $i: UpdateEvent!) {
    updateEvent(id: $id, input: $i) { id state claimOpen }
}";
const ADD: &str = "mutation($s: String!, $e: String!) {
    addSetEmote(setId: $s, emoteId: $e) { name }
}";
const GRANT: &str = "mutation($e: String!, $a: String!) {
    grantEventSet(eventId: $e, accountId: $a, reason: \"test\")
}";
const LIST: &str = "mutation($e: String!, $u: [String!]!) {
    grantEventSetList(eventId: $e, input: { platform: TWITCH, users: $u }) { granted already notFound }
}";
const REVOKE: &str = "mutation($e: String!, $a: String!) {
    revokeEventSet(eventId: $e, accountId: $a)
}";
const CLAIM: &str = "mutation($e: String!) { claimEvent(eventId: $e) { held holderCount } }";
const EVENT: &str = "query($s: String!) { event(slug: $s) { id state held holderCount } }";
const EARNED: &str = "query($a: String!) { accountEventSets(accountId: $a) { event { slug } set { id kind } source } }";
const CHATTERS: &str = "query($u: [String!]!) {
    chatterEmoteSets(platform: TWITCH, userIds: $u) {
        sets { platformUserId set { id } }
        eventHolders { platformUserId setIds }
        eventSets { id kind emotes { name } }
    }
}";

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

    async fn role(&self, user: &User, name: &str, permissions: &[&str]) -> Uuid {
        let mut conn = self.db.conn().await;
        let role = roles::create(
            &mut conn,
            &roles::NewRole {
                name,
                description: None,
                position: 10,
                permissions,
                created_by: None,
            },
        )
        .await
        .unwrap();
        roles::assign(&mut conn, user.id, role.id, None)
            .await
            .unwrap();
        role.id
    }

    /// An approved emote; `personal` says whether its personal use is approved too.
    async fn emote(&self, owner: &User, name: &str, personal: bool) -> String {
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
        let review = if personal { "approved" } else { "pending" };
        sqlx::query("UPDATE emotes SET personal_review = $2 WHERE id = $1")
            .bind(emote.id)
            .bind(review)
            .execute(&mut *conn)
            .await
            .unwrap();
        self.db.public(emote.id).await
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        let mut request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", "https://cyex.tv");
        if let Some(user) = user {
            request = request.header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            );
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

    async fn rest(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// A staff account allowed to manage and grant events, and a live event with one emote.
    async fn live_event(&self, staff: &User, slug: &str) -> (String, String) {
        let r = self
            .gql(
                Some(staff),
                CREATE,
                json!({ "i": { "title": "Winter", "slug": slug } }),
            )
            .await;
        ok(&r);
        let event = r["data"]["createEvent"]["id"].as_str().unwrap().to_owned();
        let set = r["data"]["createEvent"]["set"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let e = self.emote(staff, &format!("{slug}Pog"), true).await;
        ok(&self
            .gql(Some(staff), ADD, json!({ "s": set, "e": e }))
            .await);
        ok(&self
            .gql(
                Some(staff),
                UPDATE,
                json!({ "id": event, "i": { "state": "LIVE" } }),
            )
            .await);
        (event, set)
    }
}

#[tokio::test]
async fn an_event_set_has_no_owner_and_only_events_manage_edits_it() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("8101").await;
    let alice = w.user("8102").await;
    w.role(
        &staff,
        "Events 8101",
        &[
            "events.manage",
            "events.grant",
            "events.revoke",
            "events.edit_held",
        ],
    )
    .await;

    // Without the permission: forbidden.
    let r = w
        .gql(
            Some(&alice),
            CREATE,
            json!({ "i": { "title": "Nope", "slug": "nope" } }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    let r = w
        .gql(
            Some(&staff),
            CREATE,
            json!({ "i": { "title": "Winter", "slug": "winter", "capacity": 5 } }),
        )
        .await;
    ok(&r);
    let created = &r["data"]["createEvent"];
    assert_eq!(created["state"], "DRAFT");
    assert_eq!(created["set"]["kind"], "EVENT");
    assert_eq!(created["set"]["owner"], Value::Null);
    assert_eq!(created["set"]["capacity"], 5);
    let set = created["set"]["id"].as_str().unwrap().to_owned();
    let event = created["id"].as_str().unwrap().to_owned();

    // The same slug again: taken; a bad one: bad_slug.
    let r = w
        .gql(
            Some(&staff),
            CREATE,
            json!({ "i": { "title": "Again", "slug": "winter" } }),
        )
        .await;
    assert_eq!(code(&r), "slug_taken", "{r}");
    let r = w
        .gql(
            Some(&staff),
            CREATE,
            json!({ "i": { "title": "Bad", "slug": "-bad" } }),
        )
        .await;
    assert_eq!(code(&r), "bad_slug", "{r}");

    // Only emotes approved for personal use go in.
    let pending = w.emote(&alice, "evPending", false).await;
    let r = w
        .gql(Some(&staff), ADD, json!({ "s": set, "e": pending }))
        .await;
    assert_eq!(code(&r), "personal_use_not_approved", "{r}");
    let good = w.emote(&alice, "evGood", true).await;
    ok(&w
        .gql(Some(&staff), ADD, json!({ "s": set, "e": good }))
        .await);
    // Nobody else edits it: not the emote's owner, not a holder.
    let other = w.emote(&alice, "evOther", true).await;
    let r = w
        .gql(Some(&alice), ADD, json!({ "s": set, "e": other }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    // Its capacity: 1 to 100.
    let r = w
        .gql(
            Some(&staff),
            "mutation($id: String!) { updateSet(id: $id, input: { capacity: 101 }) { capacity } }",
            json!({ "id": set }),
        )
        .await;
    assert_eq!(code(&r), "bad_capacity", "{r}");
    // It can't be deleted on its own, made private, or get editors.
    let r = w
        .gql(
            Some(&staff),
            "mutation($id: String!) { deleteSet(id: $id) }",
            json!({ "id": set }),
        )
        .await;
    assert_eq!(code(&r), "set_protected", "{r}");

    // "No owner" never means "global" (the proposal's named risk).
    {
        let mut conn = w.db.conn().await;
        let global = sets::ensure_global(&mut conn).await.unwrap();
        assert_eq!(global.kind, SetKind::Global);
        assert_ne!(ids::to_text(global.id), set);
        // Never anyone's own set.
        assert!(
            sets::list_for_owner(&mut conn, staff.id)
                .await
                .unwrap()
                .iter()
                .all(|s| s.kind != SetKind::Event)
        );
        let row = w.db.row(&set).await;
        assert!(
            sets::owned_ids(&mut conn, staff.id, &[row])
                .await
                .unwrap()
                .is_empty()
        );
        assert!(!sets::delete(&mut conn, row).await.unwrap());
    }
    let r = w.gql(None, "{ globalSet { kind } }", json!({})).await;
    assert_eq!(r["data"]["globalSet"]["kind"], "GLOBAL", "{r}");
    let r = w.gql(Some(&staff), "{ mySets { kind } }", json!({})).await;
    assert!(
        r["data"]["mySets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["kind"] != "EVENT"),
        "{r}"
    );

    // A draft is hidden from everyone but staff.
    let r = w.gql(Some(&alice), EVENT, json!({ "s": "winter" })).await;
    assert_eq!(r["data"]["event"], Value::Null, "{r}");
    let (status, _) = w.rest("GET", "/v1/events/winter", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let r = w.gql(Some(&staff), EVENT, json!({ "s": "winter" })).await;
    assert_eq!(r["data"]["event"]["state"], "DRAFT", "{r}");

    // Published: public, and never back to draft.
    ok(&w
        .gql(
            Some(&staff),
            UPDATE,
            json!({ "id": event, "i": { "state": "LIVE" } }),
        )
        .await);
    let (status, body) = w.rest("GET", "/v1/events/winter", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["holder_count"], 0, "{body}");
    let r = w
        .gql(
            Some(&staff),
            UPDATE,
            json!({ "id": event, "i": { "state": "DRAFT" } }),
        )
        .await;
    assert_eq!(code(&r), "bad_event_state", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn grants_show_every_earned_set_in_the_lookup_after_the_personal_set() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("8201").await;
    let alice = w.user("8202").await;
    let bob = w.user("8203").await;
    w.role(
        &staff,
        "Events 8201",
        &[
            "events.manage",
            "events.grant",
            "events.revoke",
            "events.edit_held",
        ],
    )
    .await;
    let (winter, winter_set) = w.live_event(&staff, "winter").await;
    let (spring, spring_set) = w.live_event(&staff, "spring").await;

    // One account.
    let alice_id = ids::to_text(alice.id);
    let r = w
        .gql(Some(&staff), GRANT, json!({ "e": winter, "a": alice_id }))
        .await;
    assert_eq!(r["data"]["grantEventSet"], true, "{r}");
    let r = w
        .gql(Some(&staff), GRANT, json!({ "e": winter, "a": alice_id }))
        .await;
    assert_eq!(r["data"]["grantEventSet"], false, "{r}");
    // A non-staff account can't grant.
    let r = w
        .gql(Some(&alice), GRANT, json!({ "e": winter, "a": alice_id }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // A list: a login, an ID, someone who had it, and nobody.
    let r = w
        .gql(
            Some(&staff),
            LIST,
            json!({ "e": spring, "u": ["@User8202", bob.twitch_id, "user8202", "nobody9"] }),
        )
        .await;
    ok(&r);
    let out = &r["data"]["grantEventSetList"];
    assert_eq!(out["granted"], json!(["User8202", "8203"]), "{r}");
    assert_eq!(out["notFound"], json!(["nobody9"]), "{r}");
    // Again: everyone already has it.
    let r = w
        .gql(
            Some(&staff),
            LIST,
            json!({ "e": spring, "u": ["user8202", bob.twitch_id] }),
        )
        .await;
    assert_eq!(r["data"]["grantEventSetList"]["granted"], json!([]), "{r}");
    assert_eq!(
        r["data"]["grantEventSetList"]["already"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // The profile: newest earned first.
    let r = w.gql(None, EARNED, json!({ "a": alice_id })).await;
    ok(&r);
    let earned = r["data"]["accountEventSets"].as_array().unwrap();
    assert_eq!(earned.len(), 2, "{r}");
    assert_eq!(earned[0]["event"]["slug"], "spring");
    assert_eq!(earned[1]["event"]["slug"], "winter");
    assert_eq!(earned[1]["source"], "GRANT");
    assert_eq!(earned[0]["source"], "LIST");

    // The chat lookup: event holders (newest first) and each set once.
    let r = w
        .gql(
            None,
            CHATTERS,
            json!({ "u": [alice.twitch_id, bob.twitch_id, "999"] }),
        )
        .await;
    ok(&r);
    let found = &r["data"]["chatterEmoteSets"];
    assert_eq!(found["sets"], json!([]), "no personal sets yet: {r}");
    let holders = found["eventHolders"].as_array().unwrap();
    assert_eq!(holders.len(), 2, "{r}");
    let alice_row = holders
        .iter()
        .find(|h| h["platformUserId"] == alice.twitch_id.as_str())
        .unwrap();
    assert_eq!(
        alice_row["setIds"],
        json!([spring_set.clone(), winter_set.clone()])
    );
    let event_sets = found["eventSets"].as_array().unwrap();
    assert_eq!(event_sets.len(), 2, "each set once: {r}");
    assert!(event_sets.iter().all(|s| s["kind"] == "EVENT"));

    // REST: the same, in the new fields; `sets` stays as it was.
    let (status, body) = w
        .rest(
            "POST",
            "/v1/personal-sets/lookup",
            Some(json!({ "platform": "twitch", "user_ids": [alice.twitch_id] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["sets"], json!([]));
    assert_eq!(
        body["event_holders"][0]["set_ids"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(body["event_sets"].as_array().unwrap().len(), 2);

    // A live update went to the holder's user topic.
    {
        let mut conn = w.db.conn().await;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events_outbox WHERE type = 'personal.updated' AND $1 = ANY(topics)",
        )
        .bind(format!("user:twitch:{}", alice.twitch_id))
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert!(n >= 2, "{n}");
    }

    // The holder count, never names.
    let r = w.gql(None, EVENT, json!({ "s": "spring" })).await;
    assert_eq!(r["data"]["event"]["holderCount"], 2, "{r}");
    assert_eq!(r["data"]["event"]["held"], Value::Null, "{r}");

    // Revoke.
    let r = w
        .gql(Some(&staff), REVOKE, json!({ "e": winter, "a": alice_id }))
        .await;
    assert_eq!(r["data"]["revokeEventSet"], true, "{r}");
    let r = w.gql(None, EARNED, json!({ "a": alice_id })).await;
    assert_eq!(r["data"]["accountEventSets"].as_array().unwrap().len(), 1);

    // A deleted event with holders: refused; staff end it instead.
    let r = w
        .gql(
            Some(&staff),
            "mutation($id: String!) { deleteEvent(id: $id) }",
            json!({ "id": spring }),
        )
        .await;
    assert_eq!(code(&r), "event_has_holders", "{r}");

    // Erasing an account drops its holder rows.
    {
        let mut conn = w.db.conn().await;
        let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
        sqlx::query("UPDATE accounts SET deleted_at = now(), erase_after = now() WHERE id = $1")
            .bind(bob.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        cyex_tv_db::privacy::erase_account(&mut tx, bob.id)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM event_set_holders WHERE account_id = $1")
                .bind(bob.id)
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        assert_eq!(left, 0);
    }
    w.db.close().await;
}

#[tokio::test]
async fn claiming_needs_an_open_window_and_the_role_when_one_is_set() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("8301").await;
    let alice = w.user("8302").await;
    let bob = w.user("8303").await;
    w.role(
        &staff,
        "Events 8301",
        &[
            "events.manage",
            "events.grant",
            "events.revoke",
            "events.edit_held",
        ],
    )
    .await;
    let (event, _) = w.live_event(&staff, "claimable").await;

    // No window: closed.
    let r = w.gql(Some(&alice), CLAIM, json!({ "e": event })).await;
    assert_eq!(code(&r), "claim_closed", "{r}");

    // An open window, with a role condition.
    let subs = w.role(&alice, "Subscriber 8302", &[]).await;
    let from = (chrono::Utc::now() - Duration::hours(1)).to_rfc3339();
    let until = (chrono::Utc::now() + Duration::hours(1)).to_rfc3339();
    ok(&w
        .gql(
            Some(&staff),
            UPDATE,
            json!({ "id": event, "i": { "claimFrom": from, "claimUntil": until, "claimRoleId": ids::to_text(subs) } }),
        )
        .await);
    let r = w.gql(Some(&bob), CLAIM, json!({ "e": event })).await;
    assert_eq!(code(&r), "claim_role_required", "{r}");
    let r = w.gql(Some(&alice), CLAIM, json!({ "e": event })).await;
    ok(&r);
    assert_eq!(r["data"]["claimEvent"]["held"], true);
    let r = w.gql(Some(&alice), CLAIM, json!({ "e": event })).await;
    assert_eq!(code(&r), "already_held", "{r}");

    // Without the condition anyone signed in can; signed out can't.
    ok(&w
        .gql(
            Some(&staff),
            UPDATE,
            json!({ "id": event, "i": { "claimRoleId": "" } }),
        )
        .await);
    ok(&w.gql(Some(&bob), CLAIM, json!({ "e": event })).await);
    let r = w.gql(None, CLAIM, json!({ "e": event })).await;
    assert_eq!(code(&r), "signed_out", "{r}");

    // Ended: closed, and holders keep the set.
    ok(&w
        .gql(
            Some(&staff),
            UPDATE,
            json!({ "id": event, "i": { "state": "ENDED" } }),
        )
        .await);
    let r = w.gql(Some(&bob), EVENT, json!({ "s": "claimable" })).await;
    assert_eq!(r["data"]["event"]["held"], true, "{r}");
    assert_eq!(r["data"]["event"]["holderCount"], 2, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn a_code_batch_can_give_an_event_set() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("8401").await;
    let alice = w.user("8402").await;
    w.role(
        &staff,
        "Events 8401",
        &["events.manage", "events.grant", "codes.manage"],
    )
    .await;
    let (event, set) = w.live_event(&staff, "coded").await;
    let r = w
        .gql(
            Some(&staff),
            "mutation($e: String!) { createCodeBatch(input: { name: \"Ev\", prefix: \"EV\", count: 1, eventIds: [$e] }) { batch { eventIds } codes } }",
            json!({ "e": event }),
        )
        .await;
    ok(&r);
    assert_eq!(
        r["data"]["createCodeBatch"]["batch"]["eventIds"],
        json!([event.clone()])
    );
    let code_text = r["data"]["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap()
        .to_owned();
    // Redeeming needs a known peer address.
    let mut request = Request::post("/v1/gql")
        .header("content-type", "application/json")
        .header("origin", "https://cyex.tv")
        .header(
            "cookie",
            format!("{}={}", cyex_tv_auth::cookies::SESSION, alice.token),
        )
        .body(Body::from(
            json!({
                "query": "mutation($c: String!) { redeemCode(code: $c) { name events { slug } } }",
                "variables": { "c": code_text }
            })
            .to_string(),
        ))
        .unwrap();
    request
        .extensions_mut()
        .insert(axum::extract::ConnectInfo(std::net::SocketAddr::from((
            [203, 0, 113, 7],
            40000,
        ))));
    let response = w.app.clone().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let r: Value = serde_json::from_slice(&bytes).unwrap();
    ok(&r);
    assert_eq!(r["data"]["redeemCode"]["events"][0]["slug"], "coded", "{r}");
    let r = w
        .gql(None, EARNED, json!({ "a": ids::to_text(alice.id) }))
        .await;
    assert_eq!(r["data"]["accountEventSets"][0]["source"], "CODE", "{r}");
    let mut conn = w.db.conn().await;
    let row = w.db.row(&set).await;
    assert!(
        cyex_tv_db::events::holds(&mut conn, alice.id, row)
            .await
            .unwrap()
    );
    drop(conn);
    w.db.close().await;
}

#[tokio::test]
async fn editing_a_held_set_and_revoking_are_their_own_permissions() {
    let Some(w) = World::new().await else { return };
    let boss = w.user("8501").await;
    let helper = w.user("8502").await;
    let alice = w.user("8503").await;
    w.role(
        &boss,
        "Events 8501",
        &[
            "events.manage",
            "events.grant",
            "events.revoke",
            "events.edit_held",
        ],
    )
    .await;
    w.role(&helper, "Events 8502", &["events.manage", "events.grant"])
        .await;
    let (event, set) = w.live_event(&boss, "held").await;
    let extra = w.emote(&alice, "heldExtra", true).await;

    // Nobody holds it yet: events.manage is enough.
    let other = w.emote(&alice, "heldFirst", true).await;
    ok(&w
        .gql(Some(&helper), ADD, json!({ "s": set, "e": other }))
        .await);

    let alice_id = ids::to_text(alice.id);
    ok(&w
        .gql(Some(&helper), GRANT, json!({ "e": event, "a": alice_id }))
        .await);
    // Held now: changing it needs events.edit_held.
    let r = w
        .gql(Some(&helper), ADD, json!({ "s": set, "e": extra }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    ok(&w
        .gql(Some(&boss), ADD, json!({ "s": set, "e": extra }))
        .await);
    // Revoking needs events.revoke, not events.grant.
    let r = w
        .gql(Some(&helper), REVOKE, json!({ "e": event, "a": alice_id }))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(Some(&boss), REVOKE, json!({ "e": event, "a": alice_id }))
        .await;
    assert_eq!(r["data"]["revokeEventSet"], true, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn staff_take_back_one_reward_or_everything_the_event_gave() {
    let Some(w) = World::new().await else { return };
    let boss = w.user("8601").await;
    let helper = w.user("8602").await;
    let alice = w.user("8603").await;
    let bob = w.user("8604").await;
    w.role(
        &boss,
        "Events 8601",
        &[
            "events.manage",
            "events.grant",
            "events.revoke",
            "cosmetics.grant",
        ],
    )
    .await;
    w.role(&helper, "Events 8602", &["events.revoke", "events.grant"])
        .await;
    // A badge and a paint the event gives.
    let (badge, paint) = {
        let mut conn = w.db.conn().await;
        let sha = [7u8; 32];
        let (image, _) = cyex_tv_db::cosmetics::insert_image(
            &mut conn,
            &cyex_tv_db::cosmetics::NewImage {
                kind: cyex_tv_shared::model::CosmeticKind::Badge,
                sha256: &sha,
                mime: "image/png",
                width: 72,
                height: 72,
                frame_count: 1,
                animated: false,
                storage_key: "originals/cosmetics/test",
                created_by: None,
            },
        )
        .await
        .unwrap();
        let badge =
            cyex_tv_db::cosmetics::create_badge(&mut conn, "Snow", "Winter 2026", image.id, None)
                .await
                .unwrap();
        let stops = json!([{ "at": 0.0, "color": "#FF0000" }, { "at": 1.0, "color": "#0000FF" }]);
        let paint = cyex_tv_db::cosmetics::create_paint(
            &mut conn,
            &cyex_tv_db::cosmetics::PaintFields {
                name: "Frost",
                kind: "linear_gradient",
                angle: 90,
                repeat: false,
                shape: "circle",
                color: None,
                stops: &stops,
                shadows: &json!([]),
                image_id: None,
            },
            None,
        )
        .await
        .unwrap();
        (ids::to_text(badge.id), ids::to_text(paint.id))
    };
    let r = w
        .gql(
            Some(&boss),
            CREATE,
            json!({ "i": { "title": "Rewards", "slug": "rewards", "badgeIds": [badge], "paintIds": [paint] } }),
        )
        .await;
    ok(&r);
    let event = r["data"]["createEvent"]["id"].as_str().unwrap().to_owned();
    for u in [&alice, &bob] {
        ok(&w
            .gql(
                Some(&boss),
                GRANT,
                json!({ "e": event, "a": ids::to_text(u.id) }),
            )
            .await);
    }
    let holders = "query($e: String!) { eventHolders(eventId: $e) { items { account { id } badgeIds paintIds } } }";
    let r = w.gql(Some(&boss), holders, json!({ "e": event })).await;
    ok(&r);
    for h in r["data"]["eventHolders"]["items"].as_array().unwrap() {
        assert_eq!(h["badgeIds"], json!([badge.clone()]), "{r}");
        assert_eq!(h["paintIds"], json!([paint.clone()]), "{r}");
    }

    // One reward on its own: the existing cosmetic revoke.
    let r = w
        .gql(
            Some(&boss),
            "mutation($a: String!, $c: String!) { revokeCosmetic(accountId: $a, kind: BADGE, cosmeticId: $c) }",
            json!({ "a": ids::to_text(bob.id), "c": badge }),
        )
        .await;
    assert_eq!(r["data"]["revokeCosmetic"], true, "{r}");

    // Everything: the set needs events.revoke, the cosmetics cosmetics.grant as well.
    let everything = "mutation($e: String!, $a: String!) {
        revokeEventEverything(eventId: $e, accountId: $a, reason: \"test\") { set badgeIds paintIds }
    }";
    let r = w
        .gql(
            Some(&helper),
            everything,
            json!({ "e": event, "a": ids::to_text(alice.id) }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(
            Some(&boss),
            everything,
            json!({ "e": event, "a": ids::to_text(alice.id) }),
        )
        .await;
    ok(&r);
    let out = &r["data"]["revokeEventEverything"];
    assert_eq!(out["set"], true, "{r}");
    assert_eq!(out["badgeIds"], json!([badge.clone()]), "{r}");
    assert_eq!(out["paintIds"], json!([paint.clone()]), "{r}");
    // Bob keeps the set and the paint; his badge went on its own.
    let r = w.gql(Some(&boss), holders, json!({ "e": event })).await;
    let items = r["data"]["eventHolders"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{r}");
    assert_eq!(items[0]["badgeIds"], json!([]), "{r}");
    assert_eq!(items[0]["paintIds"], json!([paint.clone()]), "{r}");
    {
        let mut conn = w.db.conn().await;
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_log WHERE action IN ('event_set.revoked', 'cosmetic.revoked')",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(audits, 4, "the set, two cosmetics, and Bob's badge");
    }
    // Nothing left to take: an empty answer, no error.
    let r = w
        .gql(
            Some(&helper),
            everything,
            json!({ "e": event, "a": ids::to_text(alice.id) }),
        )
        .await;
    ok(&r);
    assert_eq!(r["data"]["revokeEventEverything"]["set"], false, "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn finer_event_permissions_each_do_one_thing() {
    let Some(w) = World::new().await else { return };
    let viewer = w.user("8601").await;
    let editor = w.user("8602").await;
    let remover = w.user("8603").await;
    w.role(&viewer, "Events 8601", &["events.view"]).await;
    w.role(&editor, "Events 8602", &["events.edit"]).await;
    w.role(&remover, "Events 8603", &["events.delete"]).await;
    let delete = "mutation($id: String!) { deleteEvent(id: $id) }";
    let list = "{ events { id } }";
    let make = |slug: &str| json!({ "i": { "title": "Finer", "slug": slug } });

    // Only events.view: sees events, changes none.
    ok(&w.gql(Some(&viewer), list, json!({})).await);
    let r = w.gql(Some(&viewer), CREATE, make("fine-a")).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // Only events.edit: makes and changes an event (and sees events), can't delete.
    let r = w.gql(Some(&editor), CREATE, make("fine-b")).await;
    ok(&r);
    let event = r["data"]["createEvent"]["id"].as_str().unwrap().to_owned();
    ok(&w.gql(Some(&editor), list, json!({})).await);
    let r = w
        .gql(
            Some(&editor),
            UPDATE,
            json!({ "id": event, "i": { "title": "Renamed" } }),
        )
        .await;
    ok(&r);
    let r = w.gql(Some(&editor), delete, json!({ "id": event })).await;
    assert_eq!(code(&r), "forbidden", "{r}");

    // Only events.delete: deletes, can't make an event.
    let r = w.gql(Some(&remover), CREATE, make("fine-c")).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(Some(&remover), delete, json!({ "id": event })).await;
    assert_eq!(r["data"]["deleteEvent"], true, "{r}");
    w.db.close().await;
}
