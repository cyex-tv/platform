//! Importing your own emotes from 7TV, BTTV and FFZ (ADR 0043), through the real router against a
//! real Postgres, with the providers answered by `StaticFetch` (no network): ownership, the status
//! mapping per provider, private, deleted and NSFW emotes, the 3:1 rule, the 5-channel rule for
//! the personal queue, duplicates, one running import, the audit, the notification, the prompt
//! and erasure. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::future::Future;
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration as Wait;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::import::providers::{FetchError, Response};
use cyex_tv_api::import::{Fetch, Imports, StaticFetch};
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, cookies, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{avatars, emotes, files, ids, roles};
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_storage::{Put, Store, original_key};
use http_body_util::BodyExt;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";
const STV: &str = "https://7tv.io/v4/gql";
/// Longest any one step of these tests may take. A hang then fails in seconds with a message
/// instead of running into the CI job timeout.
const STEP: Wait = Wait::from_secs(30);

async fn bounded<T>(what: &str, fut: impl Future<Output = T>) -> T {
    match tokio::time::timeout(STEP, fut).await {
        Ok(v) => v,
        Err(_) => panic!("timed out after {STEP:?} waiting for {what}"),
    }
}

const BOUNDARY: &str = "cyextvboundaryImport42";

// The people: alice signs in with Twitch 501 (7TV user stv-alice, BTTV user b-alice, FFZ user 9
// "alice"); bob only with Kick 601 (7TV through Kick, no BTTV or FFZ); carol with Twitch 701 and
// no account anywhere (FFZ is down for her).
const ALICE: &str = "501";
const BOB_KICK: &str = "601";
const CAROL: &str = "701";

fn png(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let img = RgbaImage::from_fn(w, h, |x, y| {
        Rgba([
            (x as u8).wrapping_mul(7) ^ seed,
            (y as u8).wrapping_mul(3),
            seed,
            255,
        ])
    });
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn stv_image(id: &str, w: u32, h: u32) -> Value {
    json!([
        { "url": format!("https://cdn.7tv.app/emote/{id}/4x.png"), "mime": "image/png", "scale": 4, "width": w, "height": h, "frameCount": 1 },
        { "url": format!("https://cdn.7tv.app/emote/{id}/2x.webp"), "mime": "image/webp", "scale": 2, "width": w / 2, "height": h / 2, "frameCount": 1 },
    ])
}

fn stv_emote(id: &str, owner: &str, name: &str, flags: Value, size: (u32, u32)) -> Value {
    json!({
        "id": id, "ownerId": owner, "defaultName": name, "tags": ["imported"],
        "imagesPending": false, "deleted": false, "flags": flags,
        "images": stv_image(id, size.0, size.1),
    })
}

// 7TV IDs (ULID-shaped, letters and digits).
const S_LISTED: &str = "01HS7V0000000000000000000A";
const S_UNLISTED: &str = "01HS7V0000000000000000000B";
const S_DENIED: &str = "01HS7V0000000000000000000C";
const S_PRIVATE: &str = "01HS7V0000000000000000000D";
const S_NSFW: &str = "01HS7V0000000000000000000E";
const S_WIDE: &str = "01HS7V0000000000000000000F";
const S_ZW: &str = "01HS7V0000000000000000000G";
const S_DELETED: &str = "01HS7V0000000000000000000H";
const S_PENDING_IMG: &str = "01HS7V0000000000000000000J";
const S_OTHERS: &str = "01HS7V0000000000000000000K";
const S_KICK: &str = "01HS7V0000000000000000000M";

fn fake() -> StaticFetch {
    let mut owned = vec![
        stv_emote(
            S_LISTED,
            "stv-alice",
            "aliceListed",
            json!({ "publicListed": true, "approvedPersonal": true }),
            (128, 128),
        ),
        stv_emote(
            S_UNLISTED,
            "stv-alice",
            "aliceUnlisted",
            json!({}),
            (128, 128),
        ),
        stv_emote(
            S_DENIED,
            "stv-alice",
            "aliceDenied",
            json!({ "publicListed": true, "deniedPersonal": true }),
            (128, 128),
        ),
        stv_emote(
            S_PRIVATE,
            "stv-alice",
            "alicePrivate",
            json!({ "private": true }),
            (128, 128),
        ),
        stv_emote(
            S_NSFW,
            "stv-alice",
            "aliceNsfw",
            json!({ "publicListed": true, "nsfw": true, "approvedPersonal": true }),
            (128, 128),
        ),
        stv_emote(
            S_WIDE,
            "stv-alice",
            "aliceWide",
            json!({ "publicListed": true, "approvedPersonal": true }),
            (400, 128),
        ),
        stv_emote(
            S_ZW,
            "stv-alice",
            "aliceHat",
            json!({ "publicListed": true, "defaultZeroWidth": true }),
            (128, 128),
        ),
        // Someone else's emote in the list: never offered.
        stv_emote(
            S_OTHERS,
            "stv-mallory",
            "malloryEmote",
            json!({ "publicListed": true }),
            (128, 128),
        ),
    ];
    let mut deleted = stv_emote(S_DELETED, "stv-alice", "aliceGone", json!({}), (128, 128));
    deleted["deleted"] = json!(true);
    owned.push(deleted);
    let mut processing = stv_emote(
        S_PENDING_IMG,
        "stv-alice",
        "aliceSoon",
        json!({}),
        (128, 128),
    );
    processing["imagesPending"] = json!(true);
    owned.push(processing);
    let stv_user = |id: &str, platform: &str, pid: &str, emotes: Vec<Value>| {
        json!({ "data": { "users": { "userByConnection": {
            "id": id, "connections": [{ "platform": platform, "platformId": pid }], "ownedEmotes": emotes,
        } } } })
    };
    let mut f = StaticFetch::new()
        .post(STV, &format!("\"{ALICE}\""), 200, stv_user("stv-alice", "TWITCH", ALICE, owned))
        .post(
            STV,
            &format!("\"{BOB_KICK}\""),
            200,
            stv_user("stv-bob", "KICK", BOB_KICK, vec![stv_emote(S_KICK, "stv-bob", "bobKick", json!({ "publicListed": true }), (128, 128))]),
        )
        .post(STV, &format!("\"{CAROL}\""), 200, json!({ "data": { "users": { "userByConnection": null } } }))
        // BTTV: alice's channel emotes (one uploaded by someone else, left out) and a shared row of hers.
        .get(
            &format!("https://api.betterttv.net/3/cached/users/twitch/{ALICE}"),
            200,
            serde_json::to_vec(&json!({
                "id": "b-alice",
                "channelEmotes": [
                    { "id": "5f1b0186cf6d2144653d2970", "code": "aliceBttv", "imageType": "png", "animated": false, "userId": "b-alice" },
                    { "id": "5f1b0186cf6d2144653d2971", "code": "notHers", "imageType": "png", "animated": false, "userId": "b-mallory" },
                ],
                "sharedEmotes": [
                    { "id": "5f1b0186cf6d2144653d2972", "code": "aliceShared", "imageType": "png", "animated": false, "user": { "providerId": ALICE } },
                    { "id": "5f1b0186cf6d2144653d2973", "code": "othersShared", "imageType": "png", "animated": false, "user": { "providerId": "999" } },
                ],
            }))
            .unwrap(),
        )
        .get(&format!("https://api.betterttv.net/3/cached/users/twitch/{CAROL}"), 404, &b"{}"[..])
        // FFZ: alice is user 9; one emote in the list belongs to user 10.
        .get(
            &format!("https://api.frankerfacez.com/v1/user/id/{ALICE}"),
            200,
            serde_json::to_vec(&json!({ "user": { "id": 9, "name": "alice", "twitch_id": 501 } })).unwrap(),
        )
        .get(
            "https://api.frankerfacez.com/v1/emotes?owner=alice&private=on&per_page=200&page=1&sort=created-desc",
            200,
            serde_json::to_vec(&json!({ "_pages": 1, "_total": 5, "emoticons": [
                ffz(1001, "ffzPublic", json!({})),
                ffz(1002, "ffzPrivate", json!({ "public": false })),
                ffz(1003, "ffzWaiting", json!({ "status": 0 })),
                ffz(1004, "ffzOverlay", json!({ "modifier": true })),
                ffz(1005, "ffzHidden", json!({ "hidden": true })),
                ffz(1006, "ffzNotHers", json!({ "owner": { "_id": 10 } })),
            ] }))
            .unwrap(),
        )
        .get(&format!("https://api.frankerfacez.com/v1/user/id/{CAROL}"), 503, &b"{}"[..]);
    for (i, id) in [
        S_LISTED, S_UNLISTED, S_DENIED, S_PRIVATE, S_NSFW, S_ZW, S_KICK,
    ]
    .into_iter()
    .enumerate()
    {
        f = f.get(
            &format!("https://cdn.7tv.app/emote/{id}/4x.png"),
            200,
            png(128, 128, i as u8 + 1),
        );
    }
    f = f.get(
        &format!("https://cdn.7tv.app/emote/{S_WIDE}/4x.png"),
        200,
        png(400, 128, 40),
    );
    for (i, id) in ["5f1b0186cf6d2144653d2970", "5f1b0186cf6d2144653d2972"]
        .into_iter()
        .enumerate()
    {
        f = f.get(
            &format!("https://cdn.betterttv.net/emote/{id}/3x.png"),
            200,
            png(112, 112, 60 + i as u8),
        );
    }
    for (i, id) in [1001, 1002, 1003, 1004].into_iter().enumerate() {
        f = f.get(
            &format!("https://cdn.frankerfacez.com/emote/{id}/4"),
            200,
            png(128, 128, 80 + i as u8),
        );
    }
    f
}

fn ffz(id: u64, name: &str, extra: Value) -> Value {
    let mut v = json!({
        "id": id, "name": name, "width": 32, "height": 32, "public": true, "hidden": false,
        "modifier": false, "modifier_flags": 0, "status": 1, "owner": { "_id": 9 },
        "urls": { "1": format!("https://cdn.frankerfacez.com/emote/{id}/1"), "4": format!("https://cdn.frankerfacez.com/emote/{id}/4") },
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    v
}

struct User {
    id: Uuid,
    token: String,
}

struct World {
    db: TestDb,
    app: Router,
    store: Store,
}

fn code(r: &Value) -> &str {
    r["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

const SOURCES: &str = "query { importSources { provider available reason importable alreadyImported note runningJobId } }";
const PREVIEW: &str = "query($p: ImportProvider!) { importPreview(provider: $p) { emotes { externalId name publicListing personalUse personalReason private zeroWidth notes alreadyImported checked } } }";
const START: &str = "mutation($i: StartImportInput!) { startImport(input: $i) { id state total done imported skipped failed items { externalId name outcome reason emoteId } } }";
const JOB: &str = "query($id: String!) { importJob(id: $id) { id state done } }";
const EMOTE: &str = "query($id: String!) { emote(id: $id) { id name state flags { private zeroWidth } approvals { publicListing personalUse } } }";
const QUEUE: &str =
    "query { reviewQueue(filter: { tab: PERSONAL }) { total items { id } counts { personal } } }";

impl World {
    async fn new() -> Option<Self> {
        Self::with(|_| Arc::new(fake())).await
    }

    /// A world whose providers answer as `fetch` says.
    async fn with(fetch: impl FnOnce(sqlx::PgPool) -> Arc<dyn Fetch>) -> Option<Self> {
        let db = bounded("the test database to be created", TestDb::new()).await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let store = Store::memory();
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test")
            .with_store(store.clone())
            .with_imports(Imports::new(fetch(db.pool.clone())).inline());
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
            store,
        })
    }

    async fn user(&self, platform: Platform, id: &str, login: &str, perms: &[&str]) -> User {
        let mut conn = bounded("a database connection", self.db.conn()).await;
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform,
                platform_user_id: id,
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
                    name: &format!("staff {id}"),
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

    async fn gql(&self, user: &User, query: &str, variables: Value) -> Value {
        let request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .header("origin", SITE)
            .header("cookie", format!("{}={}", cookies::SESSION, user.token))
            .body(Body::from(
                json!({ "query": query, "variables": variables }).to_string(),
            ))
            .unwrap();
        let response = bounded("the API's answer", self.app.clone().oneshot(request))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = bounded("the answer's body", response.into_body().collect())
            .await
            .unwrap()
            .to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn ok(&self, user: &User, query: &str, variables: Value) -> Value {
        let body = self.gql(user, query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }

    async fn import(&self, user: &User, provider: &str, ids: Option<&[&str]>) -> Value {
        let input = match ids {
            Some(ids) => json!({ "provider": provider, "externalIds": ids }),
            None => json!({ "provider": provider }),
        };
        self.ok(user, START, json!({ "i": input })).await["startImport"].clone()
    }

    /// The emote each imported external ID became, from a finished job.
    fn made(job: &Value, external: &str) -> String {
        job["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["externalId"] == external)
            .and_then(|i| i["emoteId"].as_str())
            .unwrap_or_else(|| panic!("{external} wasn't imported: {job}"))
            .to_owned()
    }

    async fn emote(&self, user: &User, id: &str) -> Value {
        self.ok(user, EMOTE, json!({ "id": id })).await["emote"].clone()
    }

    async fn scalar<T>(&self, sql: &str, id: Uuid) -> T
    where
        T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
    {
        let mut conn = bounded("a database connection", self.db.conn()).await;
        sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }
}

/// Drops the test database. The pool waits for every checked-out connection to come back, so a
/// test that still holds one here would wait forever: this fails with a message instead.
async fn finish(w: World) {
    bounded(
        "the pool to close (is a connection still held?)",
        w.db.close(),
    )
    .await;
}

fn item<'a>(job: &'a Value, external: &str) -> &'a Value {
    job["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["externalId"] == external)
        .unwrap_or_else(|| panic!("no item {external}: {job}"))
}

#[tokio::test]
async fn sources_say_where_you_have_an_account() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let bob = w.user(Platform::Kick, BOB_KICK, "bob", &[]).await;
    let carol = w.user(Platform::Twitch, CAROL, "carol", &[]).await;

    let s = w.ok(&alice, SOURCES, json!({})).await["importSources"].clone();
    assert_eq!(s[0]["provider"], "SEVEN_TV");
    assert_eq!(s[0]["available"], true);
    // Seven of hers can come: not the deleted one, the one still processing, or mallory's.
    assert_eq!(s[0]["importable"], 7);
    assert_eq!(s[1]["importable"], 2);
    assert!(
        s[1]["note"]
            .as_str()
            .unwrap()
            .contains("shared into other channels")
    );
    assert_eq!(s[2]["importable"], 4);

    // Kick only: 7TV works, BTTV and FFZ need Twitch.
    let s = w.ok(&bob, SOURCES, json!({})).await["importSources"].clone();
    assert_eq!(s[0]["available"], true);
    assert_eq!(s[0]["importable"], 1);
    assert_eq!(s[1]["reason"], "NOT_LINKED");
    assert_eq!(s[2]["reason"], "NOT_LINKED");

    // No account anywhere, and FFZ down.
    let s = w.ok(&carol, SOURCES, json!({})).await["importSources"].clone();
    assert_eq!(s[0]["reason"], "NO_ACCOUNT");
    assert_eq!(s[1]["reason"], "NO_ACCOUNT");
    assert_eq!(s[2]["reason"], "PROVIDER_UNAVAILABLE");
    let r = w.gql(&carol, PREVIEW, json!({ "p": "FFZ" })).await;
    assert_eq!(code(&r), "import_unavailable", "{r}");
    let r = w.gql(&carol, PREVIEW, json!({ "p": "SEVEN_TV" })).await;
    assert_eq!(code(&r), "import_no_account", "{r}");
    let r = w
        .gql(&bob, START, json!({ "i": { "provider": "BTTV" } }))
        .await;
    assert_eq!(code(&r), "import_not_linked", "{r}");
    finish(w).await;
}

#[tokio::test]
async fn only_your_own_emotes_are_offered_and_imported() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let p =
        w.ok(&alice, PREVIEW, json!({ "p": "SEVEN_TV" })).await["importPreview"]["emotes"].clone();
    let names: Vec<&str> = p
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert!(
        !names.contains(&"malloryEmote")
            && !names.contains(&"aliceGone")
            && !names.contains(&"aliceSoon"),
        "{names:?}"
    );
    // Asking for mallory's by ID doesn't get it either.
    let job = w
        .import(&alice, "SEVEN_TV", Some(&[S_OTHERS, S_LISTED]))
        .await;
    assert_eq!(job["state"], "DONE");
    assert_eq!(item(&job, S_OTHERS)["outcome"], "SKIPPED");
    assert_eq!(item(&job, S_LISTED)["outcome"], "IMPORTED");
    let mut conn = bounded("a database connection", w.db.conn()).await;
    let mallory: i64 =
        sqlx::query_scalar("SELECT count(*) FROM imported_emotes WHERE external_id = $1")
            .bind(S_OTHERS)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(mallory, 0);
    let named: i64 = sqlx::query_scalar("SELECT count(*) FROM emotes WHERE name = 'malloryEmote'")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(named, 0);
    // The import raised `emotes.imported`: the seeded campaign rule fired for her (ADR 0060).
    let fired = cyex_tv_db::campaign_rules::fired_count(&mut conn, "emote-import", alice.id)
        .await
        .unwrap();
    assert_eq!(fired, 1);
    // The pool waits for checked-out connections when it closes.
    drop(conn);
    finish(w).await;
}

#[tokio::test]
async fn a_failing_campaign_rule_never_fails_the_import() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    // A test-only rule on `emotes.imported` whose fire always fails (ADR 0060): only its own id
    // is refused, in this test's own database.
    {
        let mut conn = bounded("a database connection", w.db.conn()).await;
        let doc = json!({
            "version": 1, "id": "failing-import", "name": "Failing import",
            "event": "emotes.imported",
            "when": [{ "field": "imported_total", "op": "gte", "value": 1 }],
            "gives": { "campaigns_with_trigger": "emote_import" },
            "once_per_account": true, "starts_at": null, "ends_at": null, "enabled": true,
        });
        sqlx::query(
            "INSERT INTO campaign_rules (id, name, event, doc, enabled, gives_trigger)
             VALUES ('failing-import', 'Failing import', 'emotes.imported', $1, true, 'emote_import')",
        )
        .bind(&doc)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE campaign_rule_fires ADD CONSTRAINT test_failing_import
             CHECK (rule_id <> 'failing-import') NOT VALID",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let job = w.import(&alice, "SEVEN_TV", Some(&[S_LISTED])).await;
    assert_eq!(job["state"], "DONE", "{job}");
    assert_eq!(item(&job, S_LISTED)["outcome"], "IMPORTED", "{job}");
    let mut conn = bounded("a database connection", w.db.conn()).await;
    let emotes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM imported_emotes WHERE external_id = $1")
            .bind(S_LISTED)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(emotes, 1, "the emote came in");
    // The rules of the event share one savepoint: the seeded rule's fire went with it.
    let fires: i64 =
        sqlx::query_scalar("SELECT count(*) FROM campaign_rule_fires WHERE account_id = $1")
            .bind(alice.id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(fires, 0, "the rules' savepoint was rolled back");
    drop(conn);
    finish(w).await;
}

#[tokio::test]
async fn an_emote_that_does_not_come_in_leaves_no_original() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    // Remembering this one fails, late in its transaction.
    {
        let mut conn = bounded("a database connection", w.db.conn()).await;
        sqlx::query(&format!(
            "ALTER TABLE imported_emotes ADD CONSTRAINT test_failing_import
             CHECK (external_id <> '{S_LISTED}') NOT VALID"
        ))
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let job = w.import(&alice, "SEVEN_TV", Some(&[S_LISTED])).await;
    assert_eq!(item(&job, S_LISTED)["outcome"], "FAILED", "{job}");
    assert_eq!(w.store.keys(), Vec::<String>::new());
    // One that comes in has its original.
    let job = w.import(&alice, "SEVEN_TV", Some(&[S_UNLISTED])).await;
    assert_eq!(item(&job, S_UNLISTED)["outcome"], "IMPORTED", "{job}");
    assert_eq!(w.store.keys().len(), 1);
    finish(w).await;
}

#[tokio::test]
async fn seventv_statuses_carry_over() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let p =
        w.ok(&alice, PREVIEW, json!({ "p": "SEVEN_TV" })).await["importPreview"]["emotes"].clone();
    let by = |id: &str| {
        p.as_array()
            .unwrap()
            .iter()
            .find(|e| e["externalId"] == id)
            .unwrap()
            .clone()
    };
    // Private ones are ticked too (they come in private).
    assert_eq!(by(S_PRIVATE)["checked"], true);
    assert_eq!(by(S_WIDE)["personalUse"], "DENIED");
    assert!(by(S_WIDE)["notes"].to_string().contains("3:1"));

    let all = [
        S_LISTED, S_UNLISTED, S_DENIED, S_PRIVATE, S_NSFW, S_WIDE, S_ZW,
    ];
    let job = w.import(&alice, "SEVEN_TV", Some(&all)).await;
    assert_eq!(job["state"], "DONE", "{job}");
    assert_eq!(job["imported"], 7, "{job}");

    let check = |e: &Value, listing: &str, personal: &str| {
        assert_eq!(e["approvals"]["publicListing"], listing, "{e}");
        assert_eq!(e["approvals"]["personalUse"], personal, "{e}");
    };
    let listed = w.emote(&alice, &World::made(&job, S_LISTED)).await;
    check(&listed, "APPROVED", "APPROVED");
    assert_eq!(listed["state"], "APPROVED");
    let unlisted = w.emote(&alice, &World::made(&job, S_UNLISTED)).await;
    check(&unlisted, "PENDING", "PENDING");
    assert_eq!(unlisted["state"], "PENDING");
    check(
        &w.emote(&alice, &World::made(&job, S_DENIED)).await,
        "APPROVED",
        "DENIED",
    );
    let private = w.emote(&alice, &World::made(&job, S_PRIVATE)).await;
    assert_eq!(private["flags"]["private"], true);
    check(&private, "PENDING", "PENDING");
    // NSFW: the listing is reviewed here, never carried.
    check(
        &w.emote(&alice, &World::made(&job, S_NSFW)).await,
        "PENDING",
        "APPROVED",
    );
    // Wider than 3:1: approved for personal use there, denied here.
    let wide = World::made(&job, S_WIDE);
    check(&w.emote(&alice, &wide).await, "APPROVED", "DENIED");
    let wide_id = w.db.row(&wide).await;
    let reason: Option<String> = w
        .scalar(
            "SELECT personal_review_reason FROM emotes WHERE id = $1",
            wide_id,
        )
        .await;
    assert_eq!(
        reason.as_deref(),
        Some("Personal emotes can't be wider than 3:1.")
    );
    assert_eq!(
        w.emote(&alice, &World::made(&job, S_ZW)).await["flags"]["zeroWidth"],
        true
    );

    // Approving an import later earns nothing more, and the pending ones don't count against the upload cap.
    let listed_id = w.db.row(&World::made(&job, S_LISTED)).await;
    let counted: bool = w
        .scalar("SELECT karma_counted FROM emotes WHERE id = $1", listed_id)
        .await;
    assert!(counted, "an approved import must never earn");
    let unlisted_id = w.db.row(&World::made(&job, S_UNLISTED)).await;
    let counted: bool = w
        .scalar(
            "SELECT karma_counted FROM emotes WHERE id = $1",
            unlisted_id,
        )
        .await;
    assert!(
        counted,
        "a pending import never earns or adds to the streak, even once approved (ADR 0041)"
    );
    // Each of the 7 imported emotes gave a flat +1 (ADR 0041, amendment 3), the streak untouched,
    // and one `imported` change each in the history.
    let (points, streak): (i32, i32) = {
        let mut conn = bounded("a database connection", w.db.conn()).await;
        sqlx::query_as("SELECT points, streak FROM uploader_karma WHERE account_id = $1")
            .bind(alice.id)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    };
    assert_eq!((points, streak), (7, 0));
    let events: i64 = w
        .scalar(
            "SELECT count(*) FROM uploader_karma_events
              WHERE account_id = $1 AND kind = 'imported' AND delta = 1 AND emote_id IS NOT NULL",
            alice.id,
        )
        .await;
    assert_eq!(events, 7);
    // An import counts as an upload for the decay clock (ADR 0041, amendment 2).
    let clock: bool = w
        .scalar(
            "SELECT EXISTS (SELECT 1 FROM uploader_karma WHERE account_id = $1
                            AND decay_from > now() - interval '1 hour')",
            alice.id,
        )
        .await;
    assert!(clock, "an import starts the decay clock again");
    let mut conn = bounded("a database connection", w.db.conn()).await;
    assert_eq!(emotes::count_pending(&mut conn, alice.id).await.unwrap(), 0);
    let from: String = sqlx::query_scalar("SELECT imported_from FROM emotes WHERE id = $1")
        .bind(listed_id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(from, "7tv");

    // Audited per emote, with provider and external ID; the owner is told once.
    let audited: Vec<Value> = sqlx::query_scalar(
        "SELECT after_json FROM audit_log WHERE action = 'emote.imported' AND actor_account_id = $1",
    )
    .bind(alice.id)
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(audited.len(), 7);
    assert!(
        audited
            .iter()
            .any(|a| a["provider"] == "7tv" && a["external_id"] == S_WIDE)
    );
    drop(conn);
    let notes = w
        .ok(
            &alice,
            "query { myNotifications { kind payload } }",
            json!({}),
        )
        .await["myNotifications"]
        .clone();
    let done: Vec<&Value> = notes
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "emote.import_finished")
        .collect();
    assert_eq!(done.len(), 1);
    let payload: Value = serde_json::from_str(done[0]["payload"].as_str().unwrap()).unwrap();
    assert_eq!(payload["imported"], 7);
    assert_eq!(payload["provider"], "7tv");
    finish(w).await;
}

#[tokio::test]
async fn bttv_and_ffz_statuses_carry_over() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    // BTTV: nobody reviewed them there, so both wait.
    let job = w.import(&alice, "BTTV", None).await;
    assert_eq!(job["imported"], 2, "{job}");
    for ext in ["5f1b0186cf6d2144653d2970", "5f1b0186cf6d2144653d2972"] {
        let e = w.emote(&alice, &World::made(&job, ext)).await;
        assert_eq!(
            e["approvals"],
            json!({ "publicListing": "PENDING", "personalUse": "PENDING" }),
            "{e}"
        );
    }
    // FFZ without IDs takes what the preview ticks: the private one too, imported private.
    let job = w.import(&alice, "FFZ", None).await;
    assert_eq!(job["imported"], 4, "{job}");
    assert_eq!(
        w.emote(&alice, &World::made(&job, "1002")).await["flags"]["private"],
        true
    );
    let e = w.emote(&alice, &World::made(&job, "1001")).await;
    assert_eq!(
        e["approvals"],
        json!({ "publicListing": "APPROVED", "personalUse": "PENDING" })
    );
    let e = w.emote(&alice, &World::made(&job, "1003")).await;
    assert_eq!(e["approvals"]["publicListing"], "PENDING");
    assert_eq!(
        w.emote(&alice, &World::made(&job, "1004")).await["flags"]["zeroWidth"],
        true
    );
    // Hidden ones and other people's never come, even when asked for.
    let job = w
        .import(&alice, "FFZ", Some(&["1002", "1005", "1006"]))
        .await;
    assert_eq!(item(&job, "1002")["outcome"], "SKIPPED");
    assert_eq!(item(&job, "1005")["outcome"], "SKIPPED");
    assert_eq!(item(&job, "1006")["outcome"], "SKIPPED");
    finish(w).await;
}

#[tokio::test]
async fn nothing_comes_twice_and_one_import_runs_at_a_time() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let first = w.import(&alice, "SEVEN_TV", Some(&[S_LISTED, S_ZW])).await;
    assert_eq!(first["imported"], 2);
    let p =
        w.ok(&alice, PREVIEW, json!({ "p": "SEVEN_TV" })).await["importPreview"]["emotes"].clone();
    let listed = p
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["externalId"] == S_LISTED)
        .unwrap()
        .clone();
    assert_eq!(listed["alreadyImported"], true);
    assert_eq!(listed["checked"], false);
    let s = w.ok(&alice, SOURCES, json!({})).await["importSources"].clone();
    assert_eq!(s[0]["alreadyImported"], 2);
    assert_eq!(s[0]["importable"], 5);

    let again = w
        .import(&alice, "SEVEN_TV", Some(&[S_LISTED, S_UNLISTED]))
        .await;
    assert_eq!(item(&again, S_LISTED)["outcome"], "SKIPPED");
    assert_eq!(item(&again, S_LISTED)["reason"], "Already imported.");
    assert_eq!(item(&again, S_UNLISTED)["outcome"], "IMPORTED");
    let mut conn = bounded("a database connection", w.db.conn()).await;
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM imported_emotes WHERE external_id = $1")
            .bind(S_LISTED)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(rows, 1);

    // A running import blocks a second one.
    sqlx::query(
        "INSERT INTO emote_imports (id, account_id, provider, total) VALUES ($1, $2, 'ffz', 1)",
    )
    .bind(cyex_tv_db::ids::new_id())
    .bind(alice.id)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    let r = w
        .gql(&alice, START, json!({ "i": { "provider": "BTTV" } }))
        .await;
    assert_eq!(code(&r), "import_running", "{r}");
    // Another account's job reads as not found.
    let bob = w.user(Platform::Kick, BOB_KICK, "bob", &[]).await;
    let r = w.gql(&bob, JOB, json!({ "id": first["id"] })).await;
    assert_eq!(code(&r), "not_found", "{r}");
    assert_eq!(
        w.ok(&alice, JOB, json!({ "id": first["id"] })).await["importJob"]["state"],
        "DONE"
    );
    finish(w).await;
}

/// Deleting an imported emote and importing it again doesn't bring its approvals back, and earns
/// nothing more.
#[tokio::test]
async fn an_emote_imported_again_waits_for_review_and_earns_nothing() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let both = [S_LISTED, S_WIDE];
    let points = async || -> i64 {
        w.ok(&alice, "query { myKarma { points } }", json!({}))
            .await["myKarma"]["points"]
            .as_i64()
            .unwrap()
    };
    let first = w.import(&alice, "SEVEN_TV", Some(&both)).await;
    assert_eq!(first["imported"], 2, "{first}");
    assert_eq!(points().await, 2);
    for ext in both {
        let id = World::made(&first, ext);
        w.ok(
            &alice,
            "mutation($id: String!) { deleteEmote(id: $id) }",
            json!({ "id": id }),
        )
        .await;
    }

    // The preview says so before it comes.
    let p =
        w.ok(&alice, PREVIEW, json!({ "p": "SEVEN_TV" })).await["importPreview"]["emotes"].clone();
    let shown = p
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["externalId"] == S_LISTED)
        .unwrap();
    assert_eq!(shown["publicListing"], "PENDING", "{shown}");
    assert_eq!(shown["personalUse"], "PENDING");
    assert!(
        shown["notes"].to_string().contains("waits for review"),
        "{shown}"
    );

    let again = w.import(&alice, "SEVEN_TV", Some(&both)).await;
    assert_eq!(again["imported"], 2, "{again}");
    let e = w.emote(&alice, &World::made(&again, S_LISTED)).await;
    assert_eq!(e["state"], "PENDING", "{e}");
    assert_eq!(
        e["approvals"],
        json!({ "publicListing": "PENDING", "personalUse": "PENDING" })
    );
    // What its shape decides stays decided.
    let e = w.emote(&alice, &World::made(&again, S_WIDE)).await;
    assert_eq!(
        e["approvals"],
        json!({ "publicListing": "PENDING", "personalUse": "DENIED" }),
        "{e}"
    );
    assert_eq!(points().await, 2);
    finish(w).await;
}

/// Points from imports are part of the standing, but don't bring instant approval.
#[tokio::test]
async fn points_from_imports_do_not_count_towards_instant_approval() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    {
        let mut conn = bounded("a database connection", w.db.conn()).await;
        sqlx::query(
            "INSERT INTO uploader_karma (account_id, points, streak, decay_from)
             VALUES ($1, 99, 5, now())",
        )
        .bind(alice.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let job = w
        .import(&alice, "SEVEN_TV", Some(&[S_LISTED, S_UNLISTED]))
        .await;
    assert_eq!(job["imported"], 2, "{job}");
    let karma = "query { myKarma { points earnedPoints instantApproval } }";
    assert_eq!(
        w.ok(&alice, karma, json!({})).await["myKarma"],
        json!({ "points": 101, "earnedPoints": 99, "instantApproval": false })
    );
    finish(w).await;
}

/// A picture that is someone else's emote isn't imported, as it can't be uploaded, unless nobody
/// could open that emote.
#[tokio::test]
async fn a_picture_someone_else_has_is_skipped() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let mallory = w.user(Platform::Twitch, "901", "mallory", &[]).await;
    {
        let mut conn = bounded("a database connection", w.db.conn()).await;
        // The pictures of the first and the third 7TV emote.
        for (seed, state) in [(1, EmoteState::Approved), (3, EmoteState::Rejected)] {
            let sha: [u8; 32] = Sha256::digest(png(128, 128, seed)).into();
            let (file, _) = files::insert_or_get(
                &mut conn,
                &files::NewFile {
                    sha256: &sha,
                    dhash: None,
                    mime: "image/png",
                    width: 128,
                    height: 128,
                    frame_count: 1,
                    storage_key: &format!("originals/{seed}"),
                },
            )
            .await
            .unwrap();
            let theirs = emotes::create(
                &mut conn,
                &emotes::NewEmote {
                    owner_account_id: mallory.id,
                    file_id: Some(file.id),
                    name: "theirs",
                    ..emotes::NewEmote::default()
                },
            )
            .await
            .unwrap();
            emotes::set_state(&mut conn, theirs.id, state)
                .await
                .unwrap();
        }
    }
    let job = w
        .import(&alice, "SEVEN_TV", Some(&[S_LISTED, S_DENIED]))
        .await;
    assert_eq!(item(&job, S_LISTED)["outcome"], "SKIPPED", "{job}");
    assert!(
        item(&job, S_LISTED)["reason"]
            .as_str()
            .unwrap()
            .contains("already an emote on cyex.tv"),
        "{job}"
    );
    assert_eq!(item(&job, S_DENIED)["outcome"], "IMPORTED", "{job}");
    finish(w).await;
}

/// Bytes known from before: their pictures are made unless they are there.
#[tokio::test]
async fn known_bytes_get_the_pictures_they_miss() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let mut known = Vec::new();
    for (seed, purged, pictures) in [
        // The files of the first 7TV emote went after the last emote made from them was deleted.
        (1, true, json!([])),
        // The second's import stopped once the original was stored.
        (2, false, json!([])),
        // The third has all of them.
        (3, false, json!([{ "name": "1x.webp" }])),
    ] {
        let bytes = png(128, 128, seed);
        let sha: [u8; 32] = Sha256::digest(&bytes).into();
        let key = original_key(&avatars::hex(&sha));
        let new = files::NewFile {
            sha256: &sha,
            dhash: None,
            mime: "image/png",
            width: 128,
            height: 128,
            frame_count: 1,
            storage_key: &key,
        };
        let mut conn = bounded("a database connection", w.db.conn()).await;
        let (file, _) = files::insert_or_get(&mut conn, &new).await.unwrap();
        files::set_variants(&mut conn, file.id, &pictures)
            .await
            .unwrap();
        if purged {
            sqlx::query("UPDATE files SET purged_at = now() WHERE id = $1")
                .bind(file.id)
                .execute(&mut *conn)
                .await
                .unwrap();
        } else {
            let put = Put {
                content_type: "image/png",
                cache_control: None,
            };
            w.store.put(&key, bytes.into(), put).await.unwrap();
        }
        known.push((ids::to_text(file.id), key));
    }
    let job = w
        .import(&alice, "SEVEN_TV", Some(&[S_LISTED, S_UNLISTED, S_DENIED]))
        .await;
    assert_eq!(job["imported"], 3, "{job}");
    let mut originals: Vec<String> = known.iter().map(|(_, key)| key.clone()).collect();
    originals.sort();
    assert_eq!(w.store.keys(), originals);
    let mut conn = bounded("a database connection", w.db.conn()).await;
    let mut asked: Vec<String> =
        sqlx::query_scalar("SELECT payload ->> 'file_id' FROM jobs WHERE kind = 'emote.transcode'")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    asked.sort();
    let mut missing: Vec<String> = known[..2].iter().map(|(id, _)| id.clone()).collect();
    missing.sort();
    assert_eq!(asked, missing);
    let purged: i64 = sqlx::query_scalar("SELECT count(*) FROM files WHERE purged_at IS NOT NULL")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(purged, 0);
    // One behind the other, so everyone else's go in between.
    let places: Vec<i64> =
        sqlx::query_scalar("SELECT place FROM jobs WHERE kind = 'emote.transcode' ORDER BY id")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(places, [3, 4]);
    drop(conn);
    finish(w).await;
}

/// Restricts every account when the second picture is asked for.
struct Restricting {
    inner: StaticFetch,
    db: sqlx::PgPool,
    pictures: std::sync::atomic::AtomicU32,
}

#[async_trait::async_trait]
impl Fetch for Restricting {
    async fn get(&self, url: &str, max_bytes: usize) -> Result<Response, FetchError> {
        use std::sync::atomic::Ordering;
        if url.contains("cdn.7tv.app") && self.pictures.fetch_add(1, Ordering::SeqCst) == 1 {
            sqlx::query("UPDATE accounts SET restricted_at = now()")
                .execute(&self.db)
                .await
                .unwrap();
        }
        Fetch::get(&self.inner, url, max_bytes).await
    }

    async fn post_json(&self, url: &str, body: &Value) -> Result<Response, FetchError> {
        self.inner.post_json(url, body).await
    }
}

#[tokio::test]
async fn an_import_stops_when_its_account_is_restricted() {
    let made = World::with(|db| {
        Arc::new(Restricting {
            inner: fake(),
            db,
            pictures: std::sync::atomic::AtomicU32::new(0),
        })
    });
    let Some(w) = made.await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let job = w
        .import(&alice, "SEVEN_TV", Some(&[S_LISTED, S_UNLISTED, S_DENIED]))
        .await;
    assert_eq!(job["state"], "FAILED", "{job}");
    assert_eq!(job["imported"], 1, "{job}");
    assert_eq!(job["items"].as_array().unwrap().len(), 1, "{job}");
    let emotes: i64 = w
        .scalar(
            "SELECT count(*) FROM emotes WHERE owner_account_id = $1",
            alice.id,
        )
        .await;
    assert_eq!(emotes, 1);
    finish(w).await;
}

#[tokio::test]
async fn wide_uploads_are_denied_personal_use() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let upload = |file: Vec<u8>, name: &'static str| {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{name}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"e.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        Request::post("/v1/emotes")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header("cookie", format!("{}={}", cookies::SESSION, alice.token))
            .header("origin", SITE)
            .body(Body::from(body))
            .unwrap()
    };
    for (file, name, personal) in [
        (png(250, 64, 1), "wideOne", "denied"),
        (png(192, 64, 2), "threeToOne", "pending"),
    ] {
        let response = w.app.clone().oneshot(upload(file, name)).await.unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body["approvals"]["personal_use"], personal,
            "{name}: {body}"
        );
        assert_eq!(body["approvals"]["public_listing"], "pending");
    }
    finish(w).await;
}

#[tokio::test]
async fn the_personal_queue_waits_for_five_channels() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let helper = w
        .user(
            Platform::Twitch,
            "502",
            "helper",
            &["emotes.review_personal"],
        )
        .await;
    // Listed already, personal use waits.
    let job = w.import(&alice, "FFZ", Some(&["1001"])).await;
    let id = World::made(&job, "1001");
    let row = w.db.row(&id).await;
    let set_count = |n: i32| {
        let pool = w.db.pool.clone();
        async move {
            sqlx::query("UPDATE emotes SET channel_count = $2 WHERE id = $1")
                .bind(row)
                .bind(n)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    set_count(emotes::PERSONAL_REVIEW_MIN_CHANNELS - 1).await;
    let q = w.ok(&helper, QUEUE, json!({})).await["reviewQueue"].clone();
    assert_eq!(q["total"], 0, "{q}");
    assert_eq!(q["counts"]["personal"], 0);
    set_count(emotes::PERSONAL_REVIEW_MIN_CHANNELS).await;
    let q = w.ok(&helper, QUEUE, json!({})).await["reviewQueue"].clone();
    assert_eq!(q["total"], 1, "{q}");
    assert_eq!(q["items"][0]["id"], id);
    assert_eq!(q["counts"]["personal"], 1);
    finish(w).await;
}

#[tokio::test]
async fn the_prompt_shows_once_and_erasure_forgets_imports() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user(Platform::Twitch, ALICE, "alice", &[]).await;
    let seen = "query { me { importPromptSeen } }";
    // The prompt belongs to signing up: an account older than a day that never got it isn't
    // asked later (another device, cleared cookies), and counts as seen.
    let old = w.user(Platform::Twitch, "801", "dora", &[]).await;
    assert_eq!(
        w.ok(&old, seen, json!({})).await["me"]["importPromptSeen"],
        false
    );
    {
        let mut conn = bounded("a database connection", w.db.conn()).await;
        sqlx::query(
            "UPDATE accounts SET created_at = now() - interval '25 hours'
             WHERE id = (SELECT account_id FROM identities WHERE login = 'dora')",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    assert_eq!(
        w.ok(&old, seen, json!({})).await["me"]["importPromptSeen"],
        true
    );
    assert_eq!(
        w.ok(&alice, seen, json!({})).await["me"]["importPromptSeen"],
        false
    );
    assert_eq!(
        w.ok(&alice, "mutation { dismissImportPrompt }", json!({}))
            .await["dismissImportPrompt"],
        true
    );
    assert_eq!(
        w.ok(&alice, seen, json!({})).await["me"]["importPromptSeen"],
        true
    );

    w.import(&alice, "SEVEN_TV", Some(&[S_LISTED])).await;
    let mut conn = bounded("a database connection", w.db.conn()).await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    cyex_tv_db::privacy::erase_account(&mut tx, alice.id)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    for table in ["imported_emotes", "emote_imports"] {
        let n: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {table} WHERE account_id = $1"
        ))
        .bind(alice.id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    drop(conn);
    finish(w).await;
}
