//! Reports, takedowns and restrictions end to end, against a real Postgres, the in-memory store
//! and the live-update hub. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips
//! otherwise.

mod common;

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{channels, emotes, ids, roles};
use cyex_tv_hub::Message;
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use tokio::sync::watch;
use tower::ServiceExt;
use uuid::Uuid;

struct User {
    id: Uuid,
    token: String,
    twitch: String,
}

struct World {
    db: TestDb,
    app: Router,
    state: AppState,
    stop: watch::Sender<bool>,
    feeder: tokio::task::JoinHandle<Result<(), cyex_tv_db::DbError>>,
}

const BOUNDARY: &str = "abuseboundary0Xz";

fn png(seed: u8) -> Vec<u8> {
    let img = RgbaImage::from_fn(64, 64, |x, y| {
        Rgba([(x * 4) as u8, (y * 4) as u8, seed, 255])
    });
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn code(v: &Value) -> &str {
    v["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let cfg = AuthConfig::from_source(|name| {
            (name == "CYEX_TV_OWNER_IDS").then(|| "twitch:9000".to_owned())
        })
        .unwrap();
        let state = AppState::new(db.pool.clone(), Arc::new(Auth::new(cfg).unwrap()))
            .with_store(Store::memory());
        let (stop, mut rx) = watch::channel(false);
        let feeder = tokio::spawn(cyex_tv_hub::feeder::run(
            db.pool.clone(),
            state.hub.clone(),
            async move {
                let _ = rx.wait_for(|s| *s).await;
            },
        ));
        common::wait_for_feeders(&db, 1).await;
        Some(Self {
            app: cyex_tv_api::app(state.clone()),
            state,
            db,
            stop,
            feeder,
        })
    }

    /// Stops the feeder, then drops the database. The feeder's listener holds a pool connection,
    /// and closing the pool waits for every connection to come back, so it has to stop first.
    async fn close(self) {
        let _ = self.stop.send(true);
        let _ = self.feeder.await;
        self.db.close().await;
    }

    async fn user(&self, twitch_id: &str, permissions: &[&str]) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let id = accounts::sign_in(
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
        .unwrap()
        .account
        .id;
        channels::upsert(&mut conn, id, Platform::Twitch, twitch_id, &login)
            .await
            .unwrap();
        if !permissions.is_empty() {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name: &format!("mods {twitch_id}"),
                    description: None,
                    position: 1,
                    permissions,
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::assign(&mut conn, id, role.id, None).await.unwrap();
        }
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            id,
            SessionKind::Site,
            chrono::Duration::days(1),
        )
        .await
        .unwrap();
        User {
            id,
            token,
            twitch: twitch_id.to_owned(),
        }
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
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// Uploads `file` as `name`; returns the reply status and body.
    async fn upload(&self, user: &User, name: &str, file: &[u8]) -> (StatusCode, Value) {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_anyway\"\r\n\r\ntrue\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{name}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"e.png\"\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        let request = Request::post("/v1/emotes")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            )
            .header("origin", "https://cyex.tv")
            .body(Body::from(body))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// Uploads, approves (as `reviewer`) and puts the emote in its owner's active channel set.
    async fn live_emote(
        &self,
        owner: &User,
        reviewer: &User,
        name: &str,
        file: &[u8],
    ) -> (String, String) {
        let (status, body) = self.upload(owner, name, file).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        let emote = body["id"].as_str().unwrap().to_owned();
        let r = self
            .gql(
                reviewer,
                "mutation($id: String!) { approveEmote(id: $id) { state } }",
                json!({ "id": emote }),
            )
            .await;
        assert_eq!(r["data"]["approveEmote"]["state"], "APPROVED", "{r}");
        let made = self
            .gql(
                owner,
                "mutation { createSet(input: { name: \"Main\", kind: CHANNEL }) { id } }",
                json!({}),
            )
            .await;
        let set = made["data"]["createSet"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{made}"))
            .to_owned();
        let r = self
            .gql(
                owner,
                "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name } }",
                json!({ "s": set, "e": emote }),
            )
            .await;
        assert!(r["errors"].is_null(), "{r}");
        let r = self
            .gql(
                owner,
                "mutation($id: String!, $s: String) { updateChannelSettings(platform: TWITCH, id: $id, input: { activeSetId: $s }) { activeSetId } }",
                json!({ "id": owner.twitch, "s": set }),
            )
            .await;
        assert!(r["errors"].is_null(), "{r}");
        (emote, set)
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }
}

const REPORT: &str = "mutation($id: String!, $r: String!) { reportEmote(id: $id, reason: $r) { id state reason emote { name } } }";
const RESOLVE: &str = "mutation($id: String!, $a: ReportAction!, $n: String) { resolveReport(id: $id, action: $a, note: $n) { state resolution emote { state deleted { at } } } }";

#[tokio::test]
async fn report_then_dismiss() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("1", &[]).await;
    let bob = w.user("2", &[]).await;
    let reviewer = w.user("3", &["emotes.review"]).await;
    let (emote, _) = w.live_emote(&alice, &reviewer, "aliceOk", &png(1)).await;

    let r = w
        .gql(&bob, REPORT, json!({ "id": emote, "r": "  spam  " }))
        .await;
    assert_eq!(r["data"]["reportEmote"]["state"], "OPEN", "{r}");
    assert_eq!(r["data"]["reportEmote"]["reason"], "spam");
    let report = r["data"]["reportEmote"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        code(
            &w.gql(&bob, REPORT, json!({ "id": emote, "r": "again" }))
                .await
        ),
        "already_reported"
    );
    assert_eq!(
        code(&w.gql(&bob, REPORT, json!({ "id": emote, "r": "" })).await),
        "bad_reason"
    );

    // An emote someone else can't see can't be reported by them.
    let (_, pending) = w.upload(&alice, "alicePending", &png(2)).await;
    {
        // Private, so it stays hidden until it is approved (ADR 0092).
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emotes SET private = true WHERE id = $1")
            .bind(w.db.row(pending["id"].as_str().unwrap()).await)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let r = w
        .gql(&bob, REPORT, json!({ "id": pending["id"], "r": "x" }))
        .await;
    assert_eq!(code(&r), "not_found");

    let queue = "{ reportQueue { total items { id reason emote { name } } } }";
    assert_eq!(code(&w.gql(&bob, queue, json!({})).await), "forbidden");
    let q = w.gql(&reviewer, queue, json!({})).await;
    assert_eq!(q["data"]["reportQueue"]["total"], 1, "{q}");
    assert_eq!(
        q["data"]["reportQueue"]["items"][0]["emote"]["name"],
        "aliceOk"
    );

    // A reviewer can dismiss, but taking down needs emotes.takedown.
    assert_eq!(
        code(
            &w.gql(
                &reviewer,
                RESOLVE,
                json!({ "id": report, "a": "TAKE_DOWN" })
            )
            .await
        ),
        "forbidden"
    );
    let r = w
        .gql(
            &reviewer,
            RESOLVE,
            json!({ "id": report, "a": "DISMISS", "n": "fine" }),
        )
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "DISMISSED", "{r}");
    assert_eq!(
        code(
            &w.gql(&reviewer, RESOLVE, json!({ "id": report, "a": "DISMISS" }))
                .await
        ),
        "not_open"
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'report.dismissed'")
            .await,
        1
    );
    w.close().await;
}

#[tokio::test]
async fn staff_look_up_an_account() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("21", &[]).await;
    let bob = w.user("22", &[]).await;
    let reviewer = w.user("23", &["emotes.review"]).await;
    let viewer = w.user("24", &["users.view", "audit.view"]).await;
    let (emote, _) = w.live_emote(&alice, &reviewer, "aliceSeen", &png(21)).await;
    let r = w
        .gql(&bob, REPORT, json!({ "id": emote, "r": "spam" }))
        .await;
    assert!(r["errors"].is_null(), "{r}");

    let about = "query($a: String!) { accountReports(accountId: $a) { about { reason emote { name } } by { reason } } }";
    let alice_id = ids::to_text(alice.id);
    let bob_id = ids::to_text(bob.id);
    assert_eq!(
        code(&w.gql(&bob, about, json!({ "a": alice_id })).await),
        "forbidden"
    );
    let r = w.gql(&reviewer, about, json!({ "a": alice_id })).await;
    assert_eq!(
        r["data"]["accountReports"]["about"][0]["reason"], "spam",
        "{r}"
    );
    assert_eq!(
        r["data"]["accountReports"]["about"][0]["emote"]["name"],
        "aliceSeen"
    );
    assert_eq!(
        r["data"]["accountReports"]["by"].as_array().unwrap().len(),
        0
    );
    let r = w.gql(&reviewer, about, json!({ "a": bob_id })).await;
    assert_eq!(
        r["data"]["accountReports"]["by"][0]["reason"], "spam",
        "{r}"
    );
    assert_eq!(
        r["data"]["accountReports"]["about"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    let account = "query($a: String!) { adminAccount(accountId: $a) { id displayName identities { platform login } blocked uploadsBlocked } }";
    assert_eq!(
        code(&w.gql(&reviewer, account, json!({ "a": alice_id })).await),
        "forbidden"
    );
    let r = w.gql(&viewer, account, json!({ "a": alice_id })).await;
    assert_eq!(r["data"]["adminAccount"]["displayName"], "user21", "{r}");
    assert_eq!(
        r["data"]["adminAccount"]["identities"][0]["platform"],
        "TWITCH"
    );
    assert_eq!(r["data"]["adminAccount"]["blocked"], false);
    let unknown = ids::to_text(ids::new_id());
    assert_eq!(
        code(&w.gql(&viewer, account, json!({ "a": unknown })).await),
        "not_found"
    );

    let emotes =
        "query($a: String!) { accountEmotes(accountId: $a) { total items { name state } } }";
    assert_eq!(
        code(&w.gql(&bob, emotes, json!({ "a": alice_id })).await),
        "forbidden"
    );
    let r = w.gql(&viewer, emotes, json!({ "a": alice_id })).await;
    assert_eq!(r["data"]["accountEmotes"]["total"], 1, "{r}");
    assert_eq!(r["data"]["accountEmotes"]["items"][0]["state"], "APPROVED");

    // The audit log narrows by actor, action and time.
    let log = "query($actor: String, $action: String, $since: String, $until: String) { auditLog(actorId: $actor, action: $action, since: $since, until: $until) { action actorId } }";
    let r = w
        .gql(&viewer, log, json!({ "actor": ids::to_text(reviewer.id) }))
        .await;
    let rows = r["data"]["auditLog"].as_array().unwrap();
    assert!(!rows.is_empty(), "{r}");
    let reviewer_public = w.db.public(reviewer.id).await;
    assert!(
        rows.iter()
            .all(|e| e["actorId"] == reviewer_public.as_str())
    );
    let r = w
        .gql(&viewer, log, json!({ "action": "no.such.action" }))
        .await;
    assert!(r["data"]["auditLog"].as_array().unwrap().is_empty(), "{r}");
    let r = w
        .gql(&viewer, log, json!({ "since": "2999-01-01T00:00:00Z" }))
        .await;
    assert!(r["data"]["auditLog"].as_array().unwrap().is_empty(), "{r}");
    let r = w.gql(&viewer, log, json!({ "since": "yesterday" })).await;
    assert_eq!(code(&r), "bad_time", "{r}");
    let r = w.gql(&viewer, log, json!({ "actor": "nope" })).await;
    assert!(!r["errors"].is_null(), "{r}");
    w.close().await;
}

#[tokio::test]
async fn reports_are_limited_per_account() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("11", &[]).await;
    let bob = w.user("12", &[]).await;
    let reviewer = w.user("13", &["emotes.review"]).await;
    let mut emotes = Vec::new();
    for i in 0..11u8 {
        let (status, body) = w.upload(&alice, &format!("e{i}"), &png(100 + i)).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let id = body["id"].as_str().unwrap().to_owned();
        w.gql(
            &reviewer,
            "mutation($id: String!) { approveEmote(id: $id) { state } }",
            json!({ "id": id }),
        )
        .await;
        emotes.push(id);
    }
    for id in &emotes[..10] {
        let r = w.gql(&bob, REPORT, json!({ "id": id, "r": "x" })).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    assert_eq!(
        code(
            &w.gql(&bob, REPORT, json!({ "id": emotes[10], "r": "x" }))
                .await
        ),
        "rate_limited"
    );
    w.close().await;
}

#[tokio::test]
async fn reports_sent_at_once_stay_under_the_limit() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("14", &[]).await;
    let bob = w.user("15", &[]).await;
    let mut emotes = Vec::new();
    for i in 0..13u8 {
        let (status, body) = w.upload(&alice, &format!("m{i}"), &png(130 + i)).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        emotes.push(body["id"].as_str().unwrap().to_owned());
    }
    for id in &emotes[..9] {
        let r = w.gql(&bob, REPORT, json!({ "id": id, "r": "x" })).await;
        assert!(r["errors"].is_null(), "{r}");
    }
    // One place is left: of four at once, one gets it.
    let send = |i: usize| w.gql(&bob, REPORT, json!({ "id": emotes[i], "r": "x" }));
    let (a, b, c, d) = tokio::join!(send(9), send(10), send(11), send(12));
    let answers = [a, b, c, d];
    let filed = answers.iter().filter(|r| r["errors"].is_null()).count();
    let limited = answers.iter().filter(|r| code(r) == "rate_limited").count();
    assert_eq!((filed, limited), (1, 3), "{answers:?}");
    assert_eq!(w.count("SELECT count(*) FROM reports").await, 10);
    w.close().await;
}

#[tokio::test]
async fn what_a_blocked_account_has_opens_for_staff_and_where_others_show_it() {
    let Some(w) = World::new().await else { return };
    let staff = w.user("41", &["emotes.review"]).await;
    let dave = w.user("42", &[]).await;
    let erin = w.user("43", &[]).await;
    let bob = w.user("44", &[]).await;
    let (emote, set) = w.live_emote(&dave, &staff, "wave", &png(60)).await;
    // Erin has Dave's emote in the set her own channel shows.
    let (_, erins) = w.live_emote(&erin, &staff, "nod", &png(61)).await;
    let r = w
        .gql(
            &erin,
            "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name } }",
            json!({ "s": erins, "e": emote }),
        )
        .await;
    assert!(r["errors"].is_null(), "{r}");

    const LOOK: &str = "query($e: String!, $s: String!, $c: String!, $l: String!,
                              $es: [ID!]!, $ss: [ID!]!, $cs: [String!]!) {
        emote(id: $e) { id } emotes(ids: $es) { id }
        set(id: $s) { id } sets(ids: $ss) { id }
        channel(platform: TWITCH, id: $c) { login } channelByLogin(platform: TWITCH, login: $l) { login }
        channels(platform: TWITCH, ids: $cs) { login } }";
    let vars = json!({ "e": emote, "s": set, "c": "42", "l": "user42",
                       "es": [emote], "ss": [set], "cs": ["42"] });
    // How many of the seven lookups find something.
    let found = |r: &Value| {
        assert!(r["errors"].is_null(), "{r}");
        r["data"]
            .as_object()
            .unwrap()
            .values()
            .filter(|v| v.as_array().map_or(!v.is_null(), |list| !list.is_empty()))
            .count()
    };
    assert_eq!(found(&w.gql(&bob, LOOK, vars.clone()).await), 7);

    {
        let mut conn = w.db.conn().await;
        accounts::set_blocked(&mut conn, dave.id, true)
            .await
            .unwrap();
    }
    let r = w.gql(&bob, LOOK, vars.clone()).await;
    assert_eq!(found(&r), 0, "{r}");
    let r = w.gql(&staff, LOOK, vars.clone()).await;
    assert_eq!(found(&r), 7, "{r}");
    for path in [
        format!("/v1/emotes/{emote}"),
        format!("/v1/sets/{set}"),
        "/v1/channels/twitch/42".to_owned(),
    ] {
        let request = Request::get(&path).body(Body::empty()).unwrap();
        let status = w.app.clone().oneshot(request).await.unwrap().status();
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }

    // Erin's chat shows the emote as before, and people there can report and hide it.
    let r = w
        .gql(
            &bob,
            "query($s: String!) { set(id: $s) { emotes { name } } }",
            json!({ "s": erins }),
        )
        .await;
    assert_eq!(
        r["data"]["set"]["emotes"].as_array().unwrap().len(),
        2,
        "{r}"
    );
    let r = w.gql(&bob, REPORT, json!({ "id": emote, "r": "x" })).await;
    assert!(r["errors"].is_null(), "{r}");
    let r = w
        .gql(
            &bob,
            "mutation($id: String!) { hideEmote(id: $id) }",
            json!({ "id": emote }),
        )
        .await;
    assert_eq!(r["data"]["hideEmote"], true, "{r}");

    // Dave's set stays open while Erin's channel shows it.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE channels SET active_set_id = (SELECT active_set_id FROM channels
                                                   WHERE account_id = $1)
              WHERE account_id = $2",
        )
        .bind(dave.id)
        .bind(erin.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let r = w.gql(&bob, LOOK, vars.clone()).await;
    assert_eq!(r["data"]["set"]["id"], set.as_str(), "{r}");
    assert_eq!(found(&r), 2, "the set, asked for both ways: {r}");

    // A block that ran out hides nothing.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE accounts SET blocked_at = now() - interval '2 days',
                    blocked_until = now() - interval '1 day' WHERE id = $1",
        )
        .bind(dave.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    assert_eq!(found(&w.gql(&bob, LOOK, vars).await), 7);
    w.close().await;
}

#[tokio::test]
async fn a_takedown_removes_the_image_everywhere_and_reaches_clients() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("21", &[]).await;
    let bob = w.user("22", &[]).await;
    let carol = w.user("23", &[]).await;
    let moderator = w.user("24", &["emotes.review", "emotes.takedown"]).await;
    let image = png(7);
    let (alice_emote, alice_set) = w.live_emote(&alice, &moderator, "alicePic", &image).await;
    // Bob uploaded the same image: it shares the file. The duplicate check now refuses that, so
    // Alice's copy is hidden from it for Bob's upload, like a copy from before the check.
    let hide = |deleted: bool| {
        let w = &w;
        let id = alice_emote.clone();
        async move {
            let mut conn = w.db.conn().await;
            sqlx::query("UPDATE emotes SET deleted_at = CASE WHEN $2 THEN now() END WHERE id = $1")
                .bind(w.db.row(&id).await)
                .bind(deleted)
                .execute(&mut *conn)
                .await
                .unwrap();
        }
    };
    hide(true).await;
    let (bob_emote, _) = w.live_emote(&bob, &moderator, "bobPic", &image).await;
    hide(false).await;

    let report = w
        .gql(
            &carol,
            REPORT,
            json!({ "id": alice_emote, "r": "not theirs" }),
        )
        .await;
    let report = report["data"]["reportEmote"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // A client watching Alice's channel. Events from the set-up above may still be on their way,
    // so it reads until the one it waits for and checks how the stream ends.
    let mut watcher = w.state.hub.subscriber();
    watcher.subscribe([format!("channel:twitch:{}", alice.twitch).as_str()]);

    let r = w
        .gql(
            &moderator,
            RESOLVE,
            json!({ "id": report, "a": "TAKE_DOWN", "n": "copyright claim" }),
        )
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "ACTIONED", "{r}");
    assert_eq!(r["data"]["resolveReport"]["emote"]["state"], "TAKEN_DOWN");

    // The client hears that it changed and that it left the set, within a second.
    let mut types = Vec::new();
    while types.last().map(String::as_str) != Some("set.emote_removed") {
        match tokio::time::timeout(Duration::from_secs(5), watcher.recv()).await {
            Ok(Some(Message::Event(d))) => types.push(d.event.event_type.clone()),
            other => panic!("no event in time: {other:?} after {types:?}"),
        }
    }
    assert!(
        types.ends_with(&["emote.updated".to_owned(), "set.emote_removed".to_owned()]),
        "{types:?}"
    );

    // Both uploads of the image are down and out of their sets.
    for id in [&alice_emote, &bob_emote] {
        let state: String = {
            let mut conn = w.db.conn().await;
            sqlx::query_scalar("SELECT state FROM emotes WHERE id = $1")
                .bind(w.db.row(id).await)
                .fetch_one(&mut *conn)
                .await
                .unwrap()
        };
        assert_eq!(state, "taken_down");
    }
    assert_eq!(w.count("SELECT count(*) FROM emote_set_members").await, 0);
    let public = w
        .app
        .clone()
        .oneshot(
            Request::get(format!("/v1/sets/{alice_set}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body: Value =
        serde_json::from_slice(&public.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["emotes"], json!([]));

    // Blocked, queued for deletion, owners told, audited.
    assert_eq!(w.count("SELECT count(*) FROM blocked_images").await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE kind = 'files.delete'")
            .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'emote.taken_down'")
            .await,
        1
    );
    let notes = w
        .gql(
            &alice,
            "{ myNotifications { kind payload read } }",
            json!({}),
        )
        .await;
    assert_eq!(
        notes["data"]["myNotifications"][0]["kind"], "emote.taken_down",
        "{notes}"
    );
    let payload: Value = serde_json::from_str(
        notes["data"]["myNotifications"][0]["payload"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(payload["reason"], "copyright claim");
    let marked = w
        .gql(&alice, "mutation { markNotificationsRead }", json!({}))
        .await;
    // The takedown and, from before it, the approval (`emote.approved`).
    assert_eq!(marked["data"]["markNotificationsRead"], 2);
    let unread = w
        .gql(
            &alice,
            "{ myNotifications(unreadOnly: true) { id } }",
            json!({}),
        )
        .await;
    assert_eq!(unread["data"]["myNotifications"], json!([]));
    // Both owners: a takedown each, and each emote's approval before it.
    assert_eq!(w.count("SELECT count(*) FROM notifications").await, 4);

    // The image can't come back, and a second takedown has nothing to do.
    let (status, body) = w.upload(&carol, "again", &image).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("blocked"))
    );
    let again = w
        .gql(
            &moderator,
            "mutation($id: String!) { takedownEmote(id: $id, reason: \"x\") { state } }",
            json!({ "id": bob_emote }),
        )
        .await;
    assert_eq!(code(&again), "already_taken_down");
    w.close().await;
}

#[tokio::test]
async fn restricting_and_blocking_accounts() {
    let Some(w) = World::new().await else { return };
    let owner = w.user("9000", &[]).await;
    let admin = w.user("31", &["users.restrict"]).await;
    let dave = w.user("32", &[]).await;
    let restrict = "mutation($a: String!, $u: Boolean, $b: Boolean) { restrictAccount(accountId: $a, uploadsBlocked: $u, blocked: $b) { uploadsBlocked blocked } }";

    assert_eq!(
        code(
            &w.gql(
                &dave,
                restrict,
                json!({ "a": ids::to_text(admin.id), "u": true })
            )
            .await
        ),
        "forbidden"
    );
    assert_eq!(
        code(
            &w.gql(
                &admin,
                restrict,
                json!({ "a": ids::to_text(owner.id), "b": true })
            )
            .await
        ),
        "owner_protected"
    );
    // Nobody changes their own holds, by either mutation, placing or lifting.
    let me = ids::to_text(admin.id);
    for (q, vars) in [
        (restrict, json!({ "a": me, "u": false })),
        (restrict, json!({ "a": me, "b": true })),
        (PLACE, json!({ "a": me, "k": "UPLOADS", "r": "test" })),
        (LIFT, json!({ "a": me, "k": "UPLOADS" })),
    ] {
        let r = w.gql(&admin, q, vars).await;
        assert_eq!(code(&r), "own_account", "{r}");
    }

    let r = w
        .gql(
            &admin,
            restrict,
            json!({ "a": ids::to_text(dave.id), "u": true }),
        )
        .await;
    assert_eq!(
        r["data"]["restrictAccount"],
        json!({ "uploadsBlocked": true, "blocked": false }),
        "{r}"
    );
    let (status, body) = w.upload(&dave, "nope", &png(50)).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::FORBIDDEN, Some("restricted"))
    );

    let r = w
        .gql(
            &admin,
            restrict,
            json!({ "a": ids::to_text(dave.id), "u": false, "b": true }),
        )
        .await;
    assert_eq!(
        r["data"]["restrictAccount"],
        json!({ "uploadsBlocked": false, "blocked": true })
    );
    // Signed out at once, and can't come back in.
    assert_eq!(
        code(&w.gql(&dave, "{ me { id } }", json!({})).await),
        "signed_out"
    );

    // Reading the state needs users.view or users.restrict.
    let status = "query($a: String!) { accountStatus(accountId: $a) { uploadsBlocked blocked } }";
    let r = w
        .gql(&admin, status, json!({ "a": ids::to_text(dave.id) }))
        .await;
    assert_eq!(
        r["data"]["accountStatus"],
        json!({ "uploadsBlocked": false, "blocked": true }),
        "{r}"
    );
    let viewer = w.user("33", &["users.view"]).await;
    let r = w
        .gql(&viewer, status, json!({ "a": ids::to_text(owner.id) }))
        .await;
    assert_eq!(r["data"]["accountStatus"]["blocked"], false, "{r}");
    let nobody = w.user("34", &[]).await;
    assert_eq!(
        code(
            &w.gql(&nobody, status, json!({ "a": ids::to_text(admin.id) }))
                .await
        ),
        "forbidden"
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'account.restricted'")
            .await,
        2
    );
    w.close().await;
}

const PLACE: &str = "mutation($a: String!, $k: RestrictionKind!, $u: String, $r: String!) { placeRestriction(accountId: $a, input: { kind: $k, until: $u, reason: $r }) { uploadsBlocked ticketsBlocked blocked uploadsBlockedUntil ticketsBlockedUntil blockedUntil } }";
const LIFT: &str = "mutation($a: String!, $k: RestrictionKind!) { liftRestriction(accountId: $a, kind: $k, reason: \"appeal\") { uploadsBlocked ticketsBlocked blocked } }";
const HISTORY: &str = "query($a: String!) { accountRestrictions(accountId: $a) { kind reason endsAt createdBy liftedAt liftedBy active } }";

#[tokio::test]
async fn timed_restrictions_end_on_their_own() {
    let Some(w) = World::new().await else { return };
    let mods = w
        .user("41", &["users.restrict", "users.restriction_history"])
        .await;
    let erin = w.user("42", &[]).await;
    let erin_id = w.db.public(erin.id).await;
    let soon = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();

    // A reason is required, and the end has to be in the future.
    let r = w
        .gql(
            &mods,
            PLACE,
            json!({ "a": erin_id, "k": "UPLOADS", "u": soon, "r": "" }),
        )
        .await;
    assert_eq!(code(&r), "bad_reason", "{r}");
    let r = w
        .gql(
            &mods,
            PLACE,
            json!({ "a": erin_id, "k": "UPLOADS", "u": "2001-01-01T00:00:00Z", "r": "spam" }),
        )
        .await;
    assert_eq!(code(&r), "bad_time", "{r}");

    // One hour without uploads.
    let r = w
        .gql(
            &mods,
            PLACE,
            json!({ "a": erin_id, "k": "UPLOADS", "u": soon, "r": "spam uploads" }),
        )
        .await;
    let s = &r["data"]["placeRestriction"];
    assert_eq!(s["uploadsBlocked"], true, "{r}");
    assert!(s["uploadsBlockedUntil"].is_string(), "{r}");
    assert_eq!(s["ticketsBlocked"], false);
    let (status, body) = w.upload(&erin, "nope", &png(60)).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::FORBIDDEN, Some("restricted"))
    );

    // The hour passes (moved back in the database): the API lets her upload again, untouched.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE accounts SET restricted_at = now() - interval '2 hours',
                 restricted_until = now() - interval '1 second' WHERE id = $1",
        )
        .bind(erin.id)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE account_restrictions SET created_at = now() - interval '2 hours',
                 ends_at = now() - interval '1 second' WHERE account_id = $1",
        )
        .bind(erin.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let st = w
        .gql(
            &mods,
            "query($a: String!) { accountStatus(accountId: $a) { uploadsBlocked uploadsBlockedUntil } }",
            json!({ "a": erin_id }),
        )
        .await;
    assert_eq!(
        st["data"]["accountStatus"],
        json!({ "uploadsBlocked": false, "uploadsBlockedUntil": null }),
        "{st}"
    );
    let (status, body) = w.upload(&erin, "allowed", &png(61)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let h = w.gql(&mods, HISTORY, json!({ "a": erin_id })).await;
    let rows = h["data"]["accountRestrictions"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{h}");
    assert_eq!(rows[0]["kind"], "UPLOADS");
    assert_eq!(rows[0]["reason"], "spam uploads");
    assert_eq!(rows[0]["active"], false);
    assert_eq!(rows[0]["createdBy"], w.db.public(mods.id).await.as_str());

    // A timed block ends the same way: sessions end now, sign-in works again afterwards.
    let r = w
        .gql(
            &mods,
            PLACE,
            json!({ "a": erin_id, "k": "ACCOUNT", "u": soon, "r": "cool off" }),
        )
        .await;
    assert_eq!(r["data"]["placeRestriction"]["blocked"], true, "{r}");
    assert_eq!(
        code(&w.gql(&erin, "{ me { id } }", json!({})).await),
        "signed_out"
    );
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE accounts SET blocked_until = now() - interval '1 second' WHERE id = $1",
        )
        .bind(erin.id)
        .execute(&mut *conn)
        .await
        .unwrap();
        let again = accounts::get(&mut conn, erin.id).await.unwrap().unwrap();
        assert_eq!(again.blocked_at, None);
        assert_eq!(again.blocked_until, None);
    }
    let back = w.user("42", &[]).await;
    assert_eq!(back.id, erin.id);
    let r = w.gql(&back, "{ me { id } }", json!({})).await;
    assert_eq!(r["data"]["me"]["id"], erin_id.as_str(), "{r}");

    // Each one placed is audited.
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'account.restriction_placed'")
            .await,
        2
    );
    w.close().await;
}

#[tokio::test]
async fn whoever_may_not_upload_any_more_is_told() {
    let Some(w) = World::new().await else { return };
    let mods = w.user("45", &["users.restrict"]).await;
    let erin = w.user("46", &[]).await;
    let erin_id = ids::to_text(erin.id);
    let told = async || -> Vec<Value> {
        let mut conn = w.db.conn().await;
        sqlx::query_scalar(
            "SELECT payload FROM notifications
              WHERE account_id = $1 AND kind = 'account.uploads_stopped' ORDER BY created_at, id",
        )
        .bind(erin.id)
        .fetch_all(&mut *conn)
        .await
        .unwrap()
    };
    let soon = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    let r = w
        .gql(
            &mods,
            PLACE,
            json!({ "a": erin_id, "k": "UPLOADS", "u": soon, "r": "spam uploads" }),
        )
        .await;
    assert_eq!(r["data"]["placeRestriction"]["uploadsBlocked"], true, "{r}");
    let notes = told().await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0]["what"], "emote");
    assert_eq!(notes[0]["reason"], "spam uploads");
    assert!(notes[0]["until"].is_string(), "{notes:?}");

    // The older switch: for good, without a reason. Told once, not each time it is sent.
    let restrict = "mutation($a: String!) { restrictAccount(accountId: $a, uploadsBlocked: true) { uploadsBlocked } }";
    for _ in 0..2 {
        let r = w.gql(&mods, restrict, json!({ "a": erin_id })).await;
        assert_eq!(r["data"]["restrictAccount"]["uploadsBlocked"], true, "{r}");
    }
    let notes = told().await;
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(
        notes[1],
        json!({ "what": "emote", "until": null, "reason": null })
    );

    // The other restrictions, and lifting one, send none.
    for kind in ["TICKETS", "BUG_REPORTS"] {
        let r = w
            .gql(&mods, PLACE, json!({ "a": erin_id, "k": kind, "r": "x" }))
            .await;
        assert!(r["errors"].is_null(), "{r}");
    }
    let r = w
        .gql(&mods, LIFT, json!({ "a": erin_id, "k": "UPLOADS" }))
        .await;
    assert_eq!(r["data"]["liftRestriction"]["uploadsBlocked"], false, "{r}");
    assert_eq!(w.count("SELECT count(*) FROM notifications").await, 2);
    w.close().await;
}

#[tokio::test]
async fn a_ticket_ban_stops_reports_until_lifted() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("51", &[]).await;
    let frank = w.user("52", &[]).await;
    let reviewer = w.user("53", &["emotes.review"]).await;
    let ticket_mod = w
        .user(
            "54",
            &["users.restrict_tickets", "users.restriction_history"],
        )
        .await;
    let (emote, _) = w.live_emote(&alice, &reviewer, "aliceTix", &png(70)).await;
    let frank_id = ids::to_text(frank.id);

    // The narrow permission covers tickets only.
    let r = w
        .gql(
            &ticket_mod,
            PLACE,
            json!({ "a": frank_id, "k": "ACCOUNT", "r": "nope" }),
        )
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(
            &ticket_mod,
            PLACE,
            json!({ "a": frank_id, "k": "TICKETS", "r": "report spam" }),
        )
        .await;
    assert_eq!(r["data"]["placeRestriction"]["ticketsBlocked"], true, "{r}");
    assert!(r["data"]["placeRestriction"]["ticketsBlockedUntil"].is_null());
    let r = w
        .gql(&frank, REPORT, json!({ "id": emote, "r": "spam" }))
        .await;
    assert_eq!(code(&r), "tickets_blocked", "{r}");

    let r = w
        .gql(&ticket_mod, LIFT, json!({ "a": frank_id, "k": "TICKETS" }))
        .await;
    assert_eq!(r["data"]["liftRestriction"]["ticketsBlocked"], false, "{r}");
    let r = w
        .gql(&frank, REPORT, json!({ "id": emote, "r": "spam" }))
        .await;
    assert_eq!(r["data"]["reportEmote"]["state"], "OPEN", "{r}");

    let h = w.gql(&reviewer, HISTORY, json!({ "a": frank_id })).await;
    assert_eq!(code(&h), "forbidden");
    // The history is a permission of its own (owner rule 2026/11/30): restricting or viewing
    // users doesn't bring it.
    let broad = w.user("55", &["users.restrict", "users.view"]).await;
    let h = w.gql(&broad, HISTORY, json!({ "a": frank_id })).await;
    assert_eq!(code(&h), "forbidden", "{h}");
    let h = w.gql(&ticket_mod, HISTORY, json!({ "a": frank_id })).await;
    let rows = &h["data"]["accountRestrictions"];
    assert_eq!(rows[0]["kind"], "TICKETS", "{h}");
    assert_eq!(rows[0]["active"], false);
    assert_eq!(
        rows[0]["liftedBy"],
        w.db.public(ticket_mod.id).await.as_str()
    );
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'account.restriction_lifted'")
            .await,
        1
    );
    // Lifting what isn't on changes nothing and writes nothing.
    w.gql(&ticket_mod, LIFT, json!({ "a": frank_id, "k": "TICKETS" }))
        .await;
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'account.restriction_lifted'")
            .await,
        1
    );
    w.close().await;
}

/// A role above User that denies `reports.file` stops its holders from reporting, though User
/// allows it (ADR 0010, amendment 2026/11/22).
#[tokio::test]
async fn a_role_that_denies_reporting_stops_reports() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("61", &[]).await;
    let bob = w.user("62", &[]).await;
    let reviewer = w.user("63", &["emotes.review"]).await;
    let (emote, _) = w.live_emote(&alice, &reviewer, "aliceMute", &png(4)).await;
    let mut conn = w.db.conn().await;
    let muted = roles::create(
        &mut conn,
        &roles::NewRole {
            name: "Muted",
            description: None,
            position: 5,
            permissions: &[],
            created_by: None,
        },
    )
    .await
    .unwrap();
    roles::set_effects(&mut conn, muted.id, &[], &["reports.file"])
        .await
        .unwrap();
    roles::assign(&mut conn, bob.id, muted.id, None)
        .await
        .unwrap();
    drop(conn);

    let r = w
        .gql(&bob, REPORT, json!({ "id": emote, "r": "spam" }))
        .await;
    assert_eq!(r["errors"][0]["extensions"]["code"], "forbidden", "{r}");
    // Someone without the role still may.
    let r = w
        .gql(&reviewer, REPORT, json!({ "id": emote, "r": "spam" }))
        .await;
    assert_eq!(r["data"]["reportEmote"]["state"], "OPEN", "{r}");
    w.close().await;
}

const TAKEDOWN: &str = "mutation($id: String!, $r: String!) { takedownEmote(id: $id, reason: $r) { id state sameFile { name } } }";
const DELETE: &str = "mutation($id: String!) { deleteEmote(id: $id) }";

impl World {
    /// Another pending emote made from the file of `emote`, as from before the duplicate check.
    async fn copy_of(&self, emote: &str, owner: &User, name: &str) -> String {
        let id = self.db.row(emote).await;
        let mut conn = self.db.conn().await;
        let file_id = emotes::file_of(&mut conn, id).await.unwrap().unwrap();
        let copy = emotes::create(
            &mut conn,
            &emotes::NewEmote {
                owner_account_id: owner.id,
                file_id,
                name,
                ..emotes::NewEmote::default()
            },
        )
        .await
        .unwrap();
        ids::to_text(copy.id)
    }

    async fn state_of(&self, emote: &str) -> (String, bool) {
        let id = self.db.row(emote).await;
        let mut conn = self.db.conn().await;
        sqlx::query_as("SELECT state, deleted_at IS NOT NULL FROM emotes WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_deleted_emote_is_taken_down_too() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("71", &[]).await;
    let carol = w.user("72", &[]).await;
    let moderator = w.user("73", &["emotes.review", "emotes.takedown"]).await;
    let keeper = w.user("74", &["emotes.restore"]).await;
    let (emote, _) = w.live_emote(&alice, &moderator, "aliceGone", &png(8)).await;
    let r = w
        .gql(
            &carol,
            REPORT,
            json!({ "id": emote, "r": "alice is awful" }),
        )
        .await;
    let report = r["data"]["reportEmote"]["id"].as_str().unwrap().to_owned();
    let r = w.gql(&alice, DELETE, json!({ "id": emote })).await;
    assert_eq!(r["data"]["deleteEmote"], true, "{r}");

    let r = w
        .gql(
            &moderator,
            RESOLVE,
            json!({ "id": report, "a": "TAKE_DOWN" }),
        )
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "ACTIONED", "{r}");
    assert_eq!(w.state_of(&emote).await, ("taken_down".to_owned(), true));
    assert_eq!(w.count("SELECT count(*) FROM blocked_images").await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE kind = 'files.delete' AND max_attempts = 100")
            .await,
        1
    );
    // Its owner reads a neutral reason, not the reporter's words, and it costs them standing.
    let r = w
        .gql(
            &alice,
            "{ myNotifications { kind payload } myKarma { points } }",
            json!({}),
        )
        .await;
    let notice = &r["data"]["myNotifications"][0];
    assert_eq!(notice["kind"], "emote.taken_down", "{r}");
    let payload: Value = serde_json::from_str(notice["payload"].as_str().unwrap()).unwrap();
    assert_eq!(payload["reason"], "Taken down after a report.");
    assert_eq!(r["data"]["myKarma"]["points"], -9, "{r}");
    // It neither comes back nor can be uploaded again.
    let r = w
        .gql(
            &keeper,
            "mutation($id: String!) { restoreEmote(id: $id) { id } }",
            json!({ "id": emote }),
        )
        .await;
    assert_eq!(code(&r), "already_taken_down", "{r}");
    let (status, body) = w.upload(&alice, "again", &png(8)).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("blocked"))
    );
    w.close().await;
}

#[tokio::test]
async fn an_emote_in_very_many_slots_is_taken_down_at_once() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("75", &[]).await;
    let bob = w.user("76", &[]).await;
    let moderator = w.user("77", &["emotes.review", "emotes.takedown"]).await;
    let (emote, set) = w.live_emote(&alice, &moderator, "aliceMany", &png(9)).await;
    let id = w.db.row(&emote).await;
    // 600 slots in 30 more sets.
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "INSERT INTO emote_sets (id, owner_account_id, name, kind, capacity, visibility)
             SELECT gen_random_uuid(), $1, 'many' || g, 'channel', 1000, 'listed'
               FROM generate_series(1, 30) g",
        )
        .bind(bob.id)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO emote_set_members (set_id, emote_id, name)
             SELECT s.id, $2, 'n' || g FROM emote_sets s, generate_series(1, 20) g
              WHERE s.owner_account_id = $1",
        )
        .bind(bob.id)
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }

    let r = w
        .gql(&moderator, TAKEDOWN, json!({ "id": emote, "r": "x" }))
        .await;
    assert_eq!(r["data"]["takedownEmote"]["state"], "TAKEN_DOWN", "{r}");
    assert_eq!(w.count("SELECT count(*) FROM blocked_images").await, 1);
    for kind in ["files.delete", "emote.clear_sets"] {
        assert_eq!(
            w.count(&format!("SELECT count(*) FROM jobs WHERE kind = '{kind}'"))
                .await,
            1,
            "{kind}"
        );
    }
    // Nobody sees it any more, though its slots are still there and no set was gone through yet.
    let r = w
        .gql(
            &bob,
            "query($s: String!) { set(id: $s) { emotes { name } } }",
            json!({ "s": set }),
        )
        .await;
    assert_eq!(r["data"]["set"]["emotes"], json!([]), "{r}");
    assert_eq!(w.count("SELECT count(*) FROM emote_set_members").await, 601);
    assert_eq!(
        w.count("SELECT count(*) FROM emote_set_changes WHERE kind = 'emote'")
            .await,
        0
    );

    // The worker's job takes it out, a few sets at a time, with one event per set.
    let mut conn = w.db.conn().await;
    let mut sets = 0;
    loop {
        let done = emotes::clear_next_sets(&mut conn, &[id], 10).await.unwrap();
        assert!(done <= 10);
        if done == 0 {
            break;
        }
        sets += done;
    }
    drop(conn);
    assert_eq!(sets, 31);
    assert_eq!(w.count("SELECT count(*) FROM emote_set_members").await, 0);
    assert_eq!(
        w.count("SELECT count(*) FROM events_outbox WHERE type = 'set.emote_removed'")
            .await,
        31
    );
    // A taken-down emote can't be restored, so what it left isn't kept.
    assert_eq!(
        w.count("SELECT count(*) FROM emote_deleted_members").await,
        0
    );
    w.close().await;
}

#[tokio::test]
async fn a_report_names_who_shares_the_file_and_can_end_with_one_emote_only() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("81", &[]).await;
    let bob = w.user("82", &[]).await;
    let carol = w.user("83", &[]).await;
    let reviewer = w.user("84", &["emotes.review"]).await;
    let moderator = w
        .user(
            "85",
            &["emotes.review", "emotes.delete_any", "emotes.takedown"],
        )
        .await;
    let (alices, _) = w.live_emote(&alice, &reviewer, "alicePic", &png(10)).await;
    let rude = w.copy_of(&alices, &bob, "rudeName").await;
    let ruder = w.copy_of(&alices, &bob, "ruderName").await;
    let mut reports = Vec::new();
    for id in [&rude, &ruder] {
        let r = w
            .gql(&carol, REPORT, json!({ "id": id, "r": "name" }))
            .await;
        reports.push(
            r["data"]["reportEmote"]["id"]
                .as_str()
                .unwrap_or_else(|| panic!("{r}"))
                .to_owned(),
        );
    }

    // Before anything is taken down, the queue says whose emotes would go along.
    let q = w
        .gql(
            &reviewer,
            "{ reportQueue { items { sameFile { name deleted owner { displayName } } } } }",
            json!({}),
        )
        .await;
    assert_eq!(
        q["data"]["reportQueue"]["items"][0]["sameFile"],
        json!([{ "name": "alicePic", "deleted": false, "owner": { "displayName": "user81" } }]),
        "{q}"
    );

    // Each way needs its own permission, and leaves Alice's emote alone.
    let act = |report: &str, action: &str| json!({ "id": report, "a": action, "n": "The name" });
    let r = w
        .gql(&reviewer, RESOLVE, act(&reports[1], "DELETE_EMOTE"))
        .await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w
        .gql(&reviewer, RESOLVE, act(&reports[0], "REJECT_EMOTE"))
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "ACTIONED", "{r}");
    assert_eq!(
        r["data"]["resolveReport"]["emote"],
        json!({ "state": "APPROVED", "deleted": null })
    );
    let r = w
        .gql(&moderator, RESOLVE, act(&reports[1], "DELETE_EMOTE"))
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "ACTIONED", "{r}");
    // The report keeps the emote and says that it is gone.
    assert!(
        r["data"]["resolveReport"]["emote"]["deleted"]["at"].is_string(),
        "{r}"
    );
    // Its listing is denied, and it stays usable (ADR 0113).
    assert_eq!(w.state_of(&rude).await, ("approved".to_owned(), false));
    assert_eq!(w.state_of(&ruder).await, ("pending".to_owned(), true));
    assert_eq!(w.state_of(&alices).await, ("approved".to_owned(), false));
    assert_eq!(w.count("SELECT count(*) FROM blocked_images").await, 0);

    // The file's emotes, found by the hash in their address, and what a takedown took along.
    let r = w
        .gql(
            &moderator,
            "query($id: String!) { emote(id: $id) { host } }",
            json!({ "id": alices }),
        )
        .await;
    let host = r["data"]["emote"]["host"].as_str().unwrap();
    let sha = host.rsplit('/').next().unwrap();
    let of_file = "query($s: String!) { emotesOfFile(sha256: $s) { name deleted } }";
    let r = w.gql(&bob, of_file, json!({ "s": sha })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(&reviewer, of_file, json!({ "s": sha })).await;
    assert_eq!(
        r["data"]["emotesOfFile"],
        json!([
            { "name": "ruderName", "deleted": true },
            { "name": "rudeName", "deleted": false },
            { "name": "alicePic", "deleted": false },
        ]),
        "{r}"
    );
    let r = w
        .gql(&moderator, TAKEDOWN, json!({ "id": rude, "r": "x" }))
        .await;
    assert_eq!(
        r["data"]["takedownEmote"]["sameFile"],
        json!([{ "name": "alicePic" }]),
        "{r}"
    );
    w.close().await;
}

/// A listing denied from a report counts for the emote as the reviewer saw it, as on the review page.
#[tokio::test]
async fn a_report_rejects_only_the_emote_the_reviewer_saw() {
    const REJECT: &str = "mutation($id: String!, $n: String, $t: [String!]) {
        resolveReport(id: $id, action: REJECT_EMOTE, seenName: $n, seenTags: $t) { state }
    }";
    let Some(w) = World::new().await else { return };
    let alice = w.user("86", &[]).await;
    let bob = w.user("89", &[]).await;
    let carol = w.user("87", &[]).await;
    let reviewer = w.user("88", &["emotes.review"]).await;
    let (alices, _) = w.live_emote(&alice, &reviewer, "aliceSeen", &png(12)).await;
    let emote = w.copy_of(&alices, &bob, "newName").await;
    let r = w
        .gql(&carol, REPORT, json!({ "id": emote, "r": "name" }))
        .await;
    let report = r["data"]["reportEmote"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"))
        .to_owned();

    for (name, tags) in [("oldName", json!(null)), ("newName", json!(["old"]))] {
        let r = w
            .gql(
                &reviewer,
                REJECT,
                json!({ "id": report, "n": name, "t": tags }),
            )
            .await;
        assert_eq!(code(&r), "not_pending", "{r}");
        assert_eq!(w.state_of(&emote).await, ("pending".to_owned(), false));
    }
    let r = w
        .gql(
            &reviewer,
            REJECT,
            json!({ "id": report, "n": "newName", "t": [] }),
        )
        .await;
    assert_eq!(r["data"]["resolveReport"]["state"], "ACTIONED", "{r}");
    assert_eq!(w.state_of(&emote).await, ("approved".to_owned(), false));
    w.close().await;
}

#[tokio::test]
async fn staff_see_blocked_files_and_can_take_one_off_the_list() {
    let Some(w) = World::new().await else { return };
    let alice = w.user("91", &[]).await;
    let moderator = w.user("92", &["emotes.review", "emotes.takedown"]).await;
    let viewer = w.user("93", &["emotes.blocks_view"]).await;
    let lifter = w.user("94", &["emotes.blocks_lift"]).await;
    let (emote, _) = w
        .live_emote(&alice, &moderator, "aliceOops", &png(11))
        .await;
    // The longest reason there is fits too.
    let reason = "r".repeat(500);
    let r = w
        .gql(&moderator, TAKEDOWN, json!({ "id": emote, "r": reason }))
        .await;
    assert_eq!(r["data"]["takedownEmote"]["state"], "TAKEN_DOWN", "{r}");

    let list =
        "{ blockedEmoteFiles { total items { id reason emoteName createdBy { displayName } } } }";
    for who in [&moderator, &lifter] {
        assert_eq!(code(&w.gql(who, list, json!({})).await), "forbidden");
    }
    let r = w.gql(&viewer, list, json!({})).await;
    let blocks = &r["data"]["blockedEmoteFiles"];
    assert_eq!(blocks["total"], 1, "{r}");
    assert_eq!(blocks["items"][0]["emoteName"], "aliceOops");
    assert_eq!(blocks["items"][0]["createdBy"]["displayName"], "user92");
    let block = blocks["items"][0]["id"].as_str().unwrap().to_owned();

    let lift = "mutation($id: String!) { liftEmoteFileBlock(id: $id, reason: \"a mistake\") }";
    let r = w.gql(&viewer, lift, json!({ "id": block })).await;
    assert_eq!(code(&r), "forbidden", "{r}");
    let r = w.gql(&lifter, lift, json!({ "id": block })).await;
    assert_eq!(r["data"]["liftEmoteFileBlock"], true, "{r}");
    let r = w.gql(&lifter, lift, json!({ "id": block })).await;
    assert_eq!(r["data"]["liftEmoteFileBlock"], false, "{r}");
    assert_eq!(
        w.count("SELECT count(*) FROM audit_log WHERE action = 'emote.block_lifted'")
            .await,
        1
    );
    let (status, body) = w.upload(&alice, "again", &png(11)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    w.close().await;
}

#[tokio::test]
async fn an_account_waiting_for_deletion_can_be_held() {
    let Some(w) = World::new().await else { return };
    let mods = w.user("95", &["users.restrict"]).await;
    let gone = w.user("96", &[]).await;
    let erased = w.user("97", &[]).await;
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "UPDATE accounts SET deleted_at = now(),
                    erase_after = CASE WHEN id = $1 THEN now() + interval '30 days' END
              WHERE id = ANY($2)",
        )
        .bind(gone.id)
        .bind([gone.id, erased.id].as_slice())
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let place = |a: Uuid| json!({ "a": ids::to_text(a), "k": "ACCOUNT", "r": "spam" });
    let r = w.gql(&mods, PLACE, place(gone.id)).await;
    assert_eq!(r["data"]["placeRestriction"]["blocked"], true, "{r}");
    let status = "query($a: String!) { accountStatus(accountId: $a) { blocked } }";
    let r = w
        .gql(&mods, status, json!({ "a": ids::to_text(gone.id) }))
        .await;
    assert_eq!(r["data"]["accountStatus"]["blocked"], true, "{r}");
    let r = w.gql(&mods, PLACE, place(erased.id)).await;
    assert_eq!(code(&r), "not_found", "{r}");
    w.close().await;
}
