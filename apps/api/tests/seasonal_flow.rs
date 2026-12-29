//! Seasonal emotes (ADR 0063) through the real router: who may suggest (age, standing, visible
//! emotes), the review rules (never your own, two different moderators below 70, the version's
//! listing first, the locked file), the public read showing served links only, reports pulling a
//! link until kept, families, seasons, audit rows, and that seasonal uploads are never approved
//! instantly while rejecting or changing a link never touches anyone's karma. Runs when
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
use cyex_tv_db::{files, roles};
use cyex_tv_shared::model::{EmoteState, Platform};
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
}

const REVIEWER: &[&str] = &["seasonal.review", "emotes.review"];

const PERMIT: &str = "{ seasonalPermit { allowed code reviewer allowedFrom } }";
const SUGGEST: &str = "mutation($v: String!, $o: String!, $s: String!) { suggestSeasonalVersion(input: { versionId: $v, originalId: $o, season: $s }) { id state similarity needsSecond served season { key } } }";
const APPROVE: &str = "mutation($id: String!) { approveSeasonalLink(id: $id) { id state firstReviewer { id } secondReviewer { id } served } }";
const REJECT: &str = "mutation($id: String!, $r: String) { rejectSeasonalLink(id: $id, reason: $r) { id state reason } }";
const UPDATE: &str = "mutation($id: String!, $s: String) { updateSeasonalLink(id: $id, input: { season: $s }) { id state season { key } firstReviewer { id } } }";
const KEEP: &str =
    "mutation($id: String!) { keepSeasonalLink(id: $id) { id state served pulledAt } }";
const REPORT: &str =
    "mutation($id: String!, $r: String!) { reportSeasonalLink(id: $id, reason: $r) }";
const PUBLIC: &str = "query($id: String!) { emoteSeasonal(id: $id) { versions { linkId season { key } emote { id } } versionOf { linkId emote { id } } } }";
const QUEUE: &str =
    "query($s: SeasonalQueueSection!) { seasonalQueue(section: $s) { total items { id } } }";
const COUNTS: &str = "{ seasonalCounts { pending secondApproval reported } }";
const KARMA: &str = "{ myKarma { points streak } }";
const APPROVE_EMOTES: &str = "mutation($ids: [String!]!) { reviewEmotes(ids: $ids, verdict: APPROVE) { done failed { id code } } }";

const BOUNDARY: &str = "cyextvboundarySeasonal0gW";

fn png(seed: u8) -> Vec<u8> {
    let img = RgbaImage::from_fn(64, 64, |x, y| {
        Rgba([
            (x as u8).wrapping_mul(seed),
            (y as u8).wrapping_mul(7),
            seed,
            255,
        ])
    });
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn form(fields: &[(&str, &str)], file: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    // These tests upload many alike pictures from several accounts: skip the duplicate check's
    // pause (`looks_like_existing`). The duplicate-check tests in upload_flow.rs send
    // `upload_anyway` themselves, which turns this off.
    if !fields.iter().any(|(name, _)| *name == "upload_anyway") {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_anyway\"\r\n\r\ntrue\r\n"
            )
            .as_bytes(),
        );
    }
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"emote.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn code(body: &Value) -> &str {
    body["errors"][0]["extensions"]["code"]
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

    /// A Twitch user with a site session, the given permissions (one role), and an account
    /// `age_days` old.
    async fn user(&self, twitch_id: &str, permissions: &[&str], age_days: i32) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("season{twitch_id}");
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
        sqlx::query(
            "UPDATE accounts SET created_at = now() - make_interval(days => $2) WHERE id = $1",
        )
        .bind(signed.account.id)
        .bind(age_days)
        .execute(&mut *conn)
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
        }
    }

    /// An emote of `owner` with a file of its own (`n` makes the sha256, `dhash` the hash), in
    /// `state` (both approvals follow it), by its public ID.
    async fn emote(
        &self,
        owner: &User,
        name: &str,
        n: u8,
        dhash: i64,
        state: EmoteState,
    ) -> String {
        let mut conn = self.db.conn().await;
        let sha = [n; 32];
        let key = format!("originals/seasonal{n}");
        let (file, _) = files::insert_or_get(
            &mut conn,
            &files::NewFile {
                sha256: &sha,
                dhash: Some(dhash),
                mime: "image/png",
                width: 32,
                height: 32,
                frame_count: 1,
                storage_key: &key,
            },
        )
        .await
        .unwrap();
        let e = emotes::create(
            &mut conn,
            &NewEmote {
                owner_account_id: owner.id,
                file_id: Some(file.id),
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

    async fn send(
        &self,
        user: Option<&User>,
        request: axum::http::request::Builder,
        body: Body,
    ) -> Value {
        let mut request = request.header("origin", "https://cyex.tv");
        if let Some(user) = user {
            request = request.header(
                "cookie",
                format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
            );
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    async fn gql(&self, user: Option<&User>, query: &str, variables: Value) -> Value {
        self.send(
            user,
            Request::post("/v1/gql").header("content-type", "application/json"),
            Body::from(json!({ "query": query, "variables": variables }).to_string()),
        )
        .await
    }

    async fn ok(&self, user: &User, query: &str, variables: Value) -> Value {
        let body = self.gql(Some(user), query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }

    async fn fails(&self, user: &User, query: &str, variables: Value) -> String {
        let body = self.gql(Some(user), query, variables).await;
        assert!(!body["errors"].is_null(), "{body}");
        code(&body).to_owned()
    }

    async fn suggest(&self, user: &User, version: &str, original: &str, season: &str) -> Value {
        self.gql(
            Some(user),
            SUGGEST,
            json!({ "v": version, "o": original, "s": season }),
        )
        .await
    }

    async fn suggested(&self, user: &User, version: &str, original: &str, season: &str) -> Value {
        let body = self.suggest(user, version, original, season).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"]["suggestSeasonalVersion"].clone()
    }

    async fn upload(&self, user: &User, fields: &[(&str, &str)], seed: u8) -> Value {
        self.send(
            Some(user),
            Request::post("/v1/emotes").header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            ),
            Body::from(form(fields, &png(seed))),
        )
        .await
    }

    async fn karma(&self, user: &User) -> Value {
        self.ok(user, KARMA, json!({})).await["myKarma"].clone()
    }

    async fn set_karma(&self, user: &User, points: i32, streak: i32) {
        let mut conn = self.db.conn().await;
        sqlx::query(
            "INSERT INTO uploader_karma (account_id, points, streak, last_approved_at, decay_from)
             VALUES ($1, $2, $3, now() - interval '1 day', now() - interval '1 day')
             ON CONFLICT (account_id) DO UPDATE
             SET points = $2, streak = $3, last_approved_at = now() - interval '1 day',
                 decay_from = now() - interval '1 day', decayed_periods = 0",
        )
        .bind(user.id)
        .bind(points)
        .bind(streak)
        .execute(&mut *conn)
        .await
        .unwrap();
    }

    async fn public(&self, emote: &str) -> Value {
        self.gql(None, PUBLIC, json!({ "id": emote })).await["data"]["emoteSeasonal"].clone()
    }

    async fn audited(&self, action: &str, link: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(
            "SELECT count(*) FROM audit_log
             WHERE action = $1 AND target_kind = 'seasonal_link' AND target_id = $2",
        )
        .bind(action)
        .bind(link)
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    }

    async fn notices(&self, user: &User, kind: &str) -> usize {
        self.ok(user, "{ myNotifications { kind } }", json!({}))
            .await["myNotifications"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["kind"] == kind)
            .count()
    }
}

fn versions(seasonal: &Value) -> Vec<String> {
    seasonal["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["emote"]["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn suggesting_needs_age_standing_and_emotes_you_can_see() {
    let Some(w) = World::new().await else {
        return;
    };
    let fresh = w.user("1", &[], 3).await;
    let alice = w.user("2", &[], 30).await;
    let bob = w.user("3", &[], 30).await;
    let original = w.emote(&bob, "pepe", 1, 0, EmoteState::Approved).await;
    let version = w
        .emote(&alice, "pepeXmas", 2, 0b1111, EmoteState::Approved)
        .await;
    let hidden = w.emote(&bob, "pending", 3, 0, EmoteState::Pending).await;

    // Signed out: no permit, no suggestion.
    let body = w.gql(None, PERMIT, json!({})).await;
    assert_eq!(code(&body), "signed_out");

    // Too new: the permit says when, the suggestion is refused.
    let p = w.ok(&fresh, PERMIT, json!({})).await["seasonalPermit"].clone();
    assert_eq!(p["allowed"], false);
    assert_eq!(p["code"], "account_too_new");
    assert!(p["allowedFrom"].is_string());
    let body = w.suggest(&fresh, &version, &original, "christmas").await;
    assert_eq!(code(&body), "account_too_new");

    // Old enough.
    let p = w.ok(&alice, PERMIT, json!({})).await["seasonalPermit"].clone();
    assert_eq!(
        (p["allowed"].clone(), p["reviewer"].clone()),
        (json!(true), json!(false))
    );

    // A season that doesn't exist, an emote nobody can see, the same emote twice.
    assert_eq!(
        code(&w.suggest(&alice, &version, &original, "nope").await),
        "unknown_season"
    );
    assert_eq!(
        code(&w.suggest(&alice, &version, &hidden, "christmas").await),
        "not_found"
    );
    assert_eq!(
        code(&w.suggest(&alice, &version, &version, "christmas").await),
        "version_in_family"
    );

    // A good one waits for review, with its score, and only once per season.
    let link = w.suggested(&alice, &version, &original, "christmas").await;
    assert_eq!(link["state"], "PENDING");
    assert_eq!(link["season"]["key"], "christmas");
    assert_eq!(link["similarity"], 94);
    assert_eq!(link["needsSecond"], false);
    assert_eq!(link["served"], false);
    assert_eq!(
        code(&w.suggest(&alice, &version, &original, "christmas").await),
        "link_exists"
    );
    let id = link["id"].as_str().unwrap();
    assert_eq!(w.audited("seasonal_link.created", id).await, 1);

    // Not served yet: the public read shows nothing.
    assert!(versions(&w.public(&original).await).is_empty());

    // A hold on uploads stops suggestions.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE accounts SET restricted_at = now() WHERE id = $1")
        .bind(alice.id)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    let p = w.ok(&alice, PERMIT, json!({})).await["seasonalPermit"].clone();
    assert_eq!(p["code"], "not_in_good_standing");
    w.db.close().await;
}

#[tokio::test]
async fn review_needs_another_moderator_below_70_and_may_be_your_own() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let bob = w.user("2", &[], 30).await;
    let mod1 = w.user("3", REVIEWER, 30).await;
    let mod2 = w.user("4", REVIEWER, 30).await;
    let plain = w.user("5", &[], 30).await;
    let original = w.emote(&bob, "cat", 1, 0, EmoteState::Approved).await;
    // 40 bits apart: a low score, so two moderators.
    let far = w
        .emote(&alice, "catXmas", 2, 0xFF_FFFF_FFFF, EmoteState::Approved)
        .await;
    let link = w.suggested(&alice, &far, &original, "christmas").await;
    assert_eq!(link["needsSecond"], true);
    let id = link["id"].as_str().unwrap().to_owned();

    // Staff only.
    assert_eq!(
        w.fails(&plain, APPROVE, json!({ "id": id })).await,
        "forbidden"
    );

    // The first approval keeps it pending; the same moderator can't give the second.
    let a = w.ok(&mod1, APPROVE, json!({ "id": id })).await["approveSeasonalLink"].clone();
    assert_eq!(a["state"], "PENDING");
    let counts = w.ok(&mod2, COUNTS, json!({})).await["seasonalCounts"].clone();
    assert_eq!(counts["secondApproval"], 1);
    assert_eq!(
        w.fails(&mod1, APPROVE, json!({ "id": id })).await,
        "second_moderator_needed"
    );
    let a = w.ok(&mod2, APPROVE, json!({ "id": id })).await["approveSeasonalLink"].clone();
    assert_eq!(a["state"], "APPROVED");
    assert_eq!(a["served"], true);
    assert_eq!(w.audited("seasonal_link.first_approved", &id).await, 1);
    assert_eq!(w.audited("seasonal_link.approved", &id).await, 1);
    assert_eq!(w.notices(&alice, "seasonal_link.approved").await, 1);

    // Served now: the original's page shows it, the version's page says what it is a version of.
    assert_eq!(versions(&w.public(&original).await), vec![far.clone()]);
    assert_eq!(
        w.public(&far).await["versionOf"][0]["emote"]["id"],
        json!(original)
    );
    // Approving again is refused.
    assert_eq!(
        w.fails(&mod1, APPROVE, json!({ "id": id })).await,
        "link_not_pending"
    );

    // A reviewer may decide their own version too, but gives one approval of two.
    let owner_mod = w.user("6", REVIEWER, 30).await;
    let theirs = w
        .emote(&owner_mod, "catHalloween", 7, 0xFFFF, EmoteState::Approved)
        .await;
    let own = w.suggested(&alice, &theirs, &original, "halloween").await;
    let a =
        w.ok(&owner_mod, APPROVE, json!({ "id": own["id"] })).await["approveSeasonalLink"].clone();
    assert_eq!(
        a["state"],
        if own["needsSecond"] == true {
            "PENDING"
        } else {
            "APPROVED"
        }
    );
    w.db.close().await;
}

#[tokio::test]
async fn approving_needs_the_versions_listing_and_its_locked_file() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let moderator = w.user("2", REVIEWER, 30).await;
    let original = w.emote(&alice, "dog", 1, 0, EmoteState::Approved).await;
    let unlisted = w.emote(&alice, "dogXmas", 2, 1, EmoteState::Pending).await;
    let link = w.suggested(&alice, &unlisted, &original, "christmas").await;
    let id = link["id"].as_str().unwrap().to_owned();
    assert_eq!(
        w.fails(&moderator, APPROVE, json!({ "id": id })).await,
        "version_not_listed"
    );

    // Listed, then its file swapped: refused, and once approved it stops being served.
    let row = w.db.row(&unlisted).await;
    let mut conn = w.db.conn().await;
    emotes::set_state(&mut conn, row, EmoteState::Approved)
        .await
        .unwrap();
    drop(conn);
    let a = w.ok(&moderator, APPROVE, json!({ "id": id })).await;
    assert_eq!(a["approveSeasonalLink"]["state"], "APPROVED");
    assert_eq!(versions(&w.public(&original).await).len(), 1);
    let other = w.emote(&alice, "other", 9, 3, EmoteState::Approved).await;
    let other = w.db.row(&other).await;
    let mut conn = w.db.conn().await;
    sqlx::query(
        "UPDATE emotes SET file_id = (SELECT file_id FROM emotes WHERE id = $2) WHERE id = $1",
    )
    .bind(row)
    .bind(other)
    .execute(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert!(versions(&w.public(&original).await).is_empty());
    w.db.close().await;
}

#[tokio::test]
async fn reports_pull_a_link_until_a_moderator_keeps_it() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let carol = w.user("2", &[], 30).await;
    let moderator = w.user("3", REVIEWER, 30).await;
    let original = w.emote(&carol, "frog", 1, 0, EmoteState::Approved).await;
    let version = w
        .emote(&alice, "frogXmas", 2, 1, EmoteState::Approved)
        .await;
    let link = w.suggested(&alice, &version, &original, "christmas").await;
    let id = link["id"].as_str().unwrap().to_owned();

    // Only a served link can be reported.
    let body = w
        .gql(
            Some(&carol),
            REPORT,
            json!({ "id": id, "r": "Wrong emote" }),
        )
        .await;
    assert_eq!(code(&body), "not_found");
    w.ok(&moderator, APPROVE, json!({ "id": id })).await;

    assert_eq!(
        code(
            &w.gql(Some(&carol), REPORT, json!({ "id": id, "r": " " }))
                .await
        ),
        "bad_reason"
    );
    let r = w
        .ok(&carol, REPORT, json!({ "id": id, "r": "Wrong emote" }))
        .await;
    assert_eq!(r["reportSeasonalLink"], true);
    assert!(versions(&w.public(&original).await).is_empty());
    let q = w.ok(&moderator, QUEUE, json!({ "s": "REPORTED" })).await;
    assert_eq!(q["seasonalQueue"]["total"], 1);
    assert_eq!(w.audited("seasonal_link.reported", &id).await, 1);

    // Kept: served again, the report closed.
    let k = w.ok(&moderator, KEEP, json!({ "id": id })).await["keepSeasonalLink"].clone();
    assert_eq!(k["served"], true);
    assert!(k["pulledAt"].is_null());
    assert_eq!(versions(&w.public(&original).await), vec![version.clone()]);
    assert_eq!(
        w.fails(&moderator, KEEP, json!({ "id": id })).await,
        "link_not_reported"
    );
    w.db.close().await;
}

/// A link a moderator kept stays served when the same person reports it again, or anyone soon
/// after; the report still reaches the moderators.
#[tokio::test]
async fn a_kept_link_stays_served_through_new_reports() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let carol = w.user("2", &[], 30).await;
    let dave = w.user("4", &[], 30).await;
    let moderator = w.user("3", REVIEWER, 30).await;
    let original = w.emote(&carol, "frog", 1, 0, EmoteState::Approved).await;
    let version = w
        .emote(&alice, "frogXmas", 2, 1, EmoteState::Approved)
        .await;
    let link = w.suggested(&alice, &version, &original, "christmas").await;
    let id = link["id"].as_str().unwrap().to_owned();
    w.ok(&moderator, APPROVE, json!({ "id": id })).await;
    let report = json!({ "id": id, "r": "Wrong emote" });
    w.ok(&carol, REPORT, report.clone()).await;
    assert!(versions(&w.public(&original).await).is_empty());
    w.ok(&moderator, KEEP, json!({ "id": id })).await;

    for who in [&carol, &dave] {
        w.ok(who, REPORT, report.clone()).await;
        assert_eq!(versions(&w.public(&original).await), vec![version.clone()]);
        let q = w.ok(&moderator, QUEUE, json!({ "s": "REPORTED" })).await;
        assert_eq!(q["seasonalQueue"]["total"], 1, "{q}");
        let c = w.ok(&moderator, COUNTS, json!({})).await;
        assert_eq!(c["seasonalCounts"]["reported"], 1, "{c}");
    }
    w.ok(&moderator, KEEP, json!({ "id": id })).await;
    let q = w.ok(&moderator, QUEUE, json!({ "s": "REPORTED" })).await;
    assert_eq!(q["seasonalQueue"]["total"], 0, "{q}");

    // A month later someone new hides it again until a moderator looked.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE seasonal_link_reports SET resolved_at = now() - interval '31 days'")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    w.ok(&carol, REPORT, report.clone()).await;
    assert_eq!(versions(&w.public(&original).await), vec![version.clone()]);
    let erin = w.user("5", &[], 30).await;
    w.ok(&erin, REPORT, report).await;
    assert!(versions(&w.public(&original).await).is_empty());
    w.db.close().await;
}

/// Suggesting someone's emote as a seasonal version doesn't let anyone upload its very picture:
/// only a link a moderator approved says the two belong together.
#[tokio::test]
async fn a_suggested_link_does_not_excuse_an_identical_picture() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let bob = w.user("2", &[], 30).await;
    let moderator = w.user("3", REVIEWER, 30).await;
    let original = w.emote(&bob, "bird", 1, 0, EmoteState::Approved).await;
    let r = w.upload(&bob, &[("name", "bobsOwn")], 20).await;
    let bobs = r["id"].as_str().unwrap_or_else(|| panic!("{r}")).to_owned();
    w.ok(&moderator, APPROVE_EMOTES, json!({ "ids": [bobs] }))
        .await;
    w.suggested(&alice, &bobs, &original, "christmas").await;
    let r = w
        .upload(
            &alice,
            &[
                ("name", "copyOfBobs"),
                ("seasonal_season", "christmas"),
                ("seasonal_original", &original),
            ],
            20,
        )
        .await;
    assert_eq!(r["error"], "duplicate_emote", "{r}");
    w.db.close().await;
}

#[tokio::test]
async fn rejecting_or_changing_a_link_never_touches_karma() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let moderator = w.user("2", REVIEWER, 30).await;
    w.set_karma(&alice, 40, 5).await;
    let before = w.karma(&alice).await;
    let original = w.emote(&moderator, "owl", 1, 0, EmoteState::Approved).await;
    let version = w.emote(&alice, "owlXmas", 2, 1, EmoteState::Approved).await;
    let link = w.suggested(&alice, &version, &original, "christmas").await;
    let id = link["id"].as_str().unwrap().to_owned();

    // The moderator owns the original, not the version, so they may review it.
    let changed = w
        .ok(&moderator, UPDATE, json!({ "id": id, "s": "halloween" }))
        .await["updateSeasonalLink"]
        .clone();
    assert_eq!(changed["season"]["key"], "halloween");
    assert_eq!(changed["state"], "PENDING");
    assert_eq!(w.audited("seasonal_link.changed", &id).await, 1);
    assert_eq!(w.karma(&alice).await, before);

    let r = w
        .ok(
            &moderator,
            REJECT,
            json!({ "id": id, "r": "Not the same emote" }),
        )
        .await["rejectSeasonalLink"]
        .clone();
    assert_eq!(r["state"], "REJECTED");
    assert_eq!(w.karma(&alice).await, before);
    assert_eq!(w.notices(&alice, "seasonal_link.rejected").await, 1);
    assert_eq!(w.audited("seasonal_link.rejected", &id).await, 1);
    // The version keeps its own approval.
    let row = w.db.row(&version).await;
    let mut conn = w.db.conn().await;
    let state: String = sqlx::query_scalar("SELECT state::text FROM emotes WHERE id = $1")
        .bind(row)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(state, "approved");
    w.db.close().await;
}

#[tokio::test]
async fn seasonal_uploads_are_reviewed_by_hand_and_earn_the_normal_points() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let bob = w.user("2", &[], 30).await;
    let moderator = w.user("3", REVIEWER, 30).await;
    let original = w.emote(&bob, "bird", 1, 0, EmoteState::Approved).await;

    // Both fields or neither, and never private.
    let r = w
        .upload(
            &alice,
            &[("name", "half"), ("seasonal_season", "christmas")],
            10,
        )
        .await;
    assert_eq!(r["error"], "bad_seasonal_upload", "{r}");
    let r = w
        .upload(
            &alice,
            &[
                ("name", "priv"),
                ("private", "true"),
                ("seasonal_season", "christmas"),
                ("seasonal_original", &original),
            ],
            11,
        )
        .await;
    assert_eq!(r["error"], "bad_seasonal_upload", "{r}");
    let r = w
        .upload(
            &alice,
            &[
                ("name", "bad"),
                ("seasonal_season", "nope"),
                ("seasonal_original", &original),
            ],
            12,
        )
        .await;
    assert_eq!(r["error"], "unknown_season", "{r}");

    // With instant approval, a seasonal upload still waits for review.
    w.set_karma(&alice, 100, 40).await;
    let r = w
        .upload(
            &alice,
            &[
                ("name", "birdXmas"),
                ("seasonal_season", "christmas"),
                ("seasonal_original", &original),
            ],
            13,
        )
        .await;
    assert_eq!(r["state"], "pending", "{r}");
    let seasonal = r["id"].as_str().unwrap().to_owned();
    // A plain upload is still instant.
    let r = w.upload(&alice, &[("name", "plainOne")], 14).await;
    assert_eq!(r["state"], "approved", "{r}");
    let mut conn = w.db.conn().await;
    let links: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM seasonal_links WHERE source = 'upload' AND state = 'pending'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(links, 1);

    // A reviewer approving the seasonal upload earns exactly what a normal manual approval earns.
    w.set_karma(&alice, 10, 2).await;
    w.set_karma(&bob, 10, 2).await;
    let plain = w.upload(&bob, &[("name", "plainBird")], 15).await;
    let plain = plain["id"].as_str().unwrap().to_owned();
    w.ok(&moderator, APPROVE_EMOTES, json!({ "ids": [seasonal] }))
        .await;
    w.ok(&moderator, APPROVE_EMOTES, json!({ "ids": [plain] }))
        .await;
    assert_eq!(w.karma(&alice).await, w.karma(&bob).await);
    assert_ne!(w.karma(&alice).await["points"], 10);

    // Approving the link then adds nothing.
    let before = w.karma(&alice).await;
    let q = w.ok(&moderator, QUEUE, json!({ "s": "PENDING" })).await;
    let id = q["seasonalQueue"]["items"][0]["id"].clone();
    w.ok(&moderator, APPROVE, json!({ "id": id })).await;
    assert_eq!(w.karma(&alice).await, before);
    w.db.close().await;
}

#[tokio::test]
async fn families_and_seasons_are_staff_only_and_audited() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let moderator = w.user("2", REVIEWER, 30).await;
    let manager = w.user("3", &["seasons.manage"], 30).await;
    let a = w.emote(&alice, "copyA", 1, 0, EmoteState::Approved).await;
    let b = w.emote(&alice, "copyB", 2, 1, EmoteState::Approved).await;

    const ADD: &str = "mutation($e: String!, $m: String!) { addEmoteFamilyMember(emoteId: $e, memberId: $m) { id members { id } } }";
    assert_eq!(
        w.fails(&alice, ADD, json!({ "e": a, "m": b })).await,
        "forbidden"
    );
    let f = w.ok(&moderator, ADD, json!({ "e": a, "m": b })).await["addEmoteFamilyMember"].clone();
    assert_eq!(f["members"].as_array().unwrap().len(), 2);

    // A version of a family member is refused: it would be its own copy.
    let s = w.suggest(&alice, &b, &a, "christmas").await;
    assert_eq!(code(&s), "version_in_family");

    const CREATE: &str = "mutation($k: String!, $n: String!) { createSeason(input: { key: $k, name: $n, defaultStart: \"02-10\", defaultEnd: \"02-14\" }) { id key moving } }";
    assert_eq!(
        w.fails(
            &moderator,
            CREATE,
            json!({ "k": "valentines", "n": "Valentine's" })
        )
        .await,
        "forbidden"
    );
    let s = w
        .ok(
            &manager,
            CREATE,
            json!({ "k": "valentines", "n": "Valentine's" }),
        )
        .await["createSeason"]
        .clone();
    assert_eq!(s["moving"], false);
    assert_eq!(
        w.fails(&manager, CREATE, json!({ "k": "valentines", "n": "Other" }))
            .await,
        "season_key_taken"
    );
    assert_eq!(
        w.fails(&manager, CREATE, json!({ "k": "Bad Key", "n": "Other" }))
            .await,
        "bad_season"
    );
    let mut conn = w.db.conn().await;
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action IN ('season.created', 'emote_family.member_added')",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!(audited, 2);

    // Retired seasons are for staff.
    let body = w
        .gql(
            Some(&alice),
            "{ seasons(includeRetired: true) { key } }",
            json!({}),
        )
        .await;
    assert_eq!(code(&body), "forbidden");
    let all = w.gql(None, "{ seasons { key } }", json!({})).await;
    assert!(all["data"]["seasons"].as_array().unwrap().len() >= 6);
    w.db.close().await;
}

#[tokio::test]
async fn deleting_a_season_takes_its_links_and_keeps_the_emotes() {
    let Some(w) = World::new().await else {
        return;
    };
    let alice = w.user("1", &[], 30).await;
    let moderator = w.user("2", REVIEWER, 30).await;
    let manager = w.user("3", &["seasons.manage"], 30).await;
    let original = w
        .emote(&moderator, "pepe", 1, 0, EmoteState::Approved)
        .await;
    let version = w
        .emote(&alice, "pepeXmas", 2, 0b1111, EmoteState::Approved)
        .await;
    w.suggested(&alice, &version, &original, "christmas").await;
    let seasons = w.gql(None, "{ seasons { id key } }", json!({})).await["data"]["seasons"].clone();
    let christmas = seasons
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "christmas")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    const DELETE: &str = "mutation($id: String!) { deleteSeason(id: $id) }";
    assert_eq!(
        w.fails(&moderator, DELETE, json!({ "id": christmas }))
            .await,
        "forbidden"
    );
    let gone = w.ok(&manager, DELETE, json!({ "id": christmas })).await;
    assert_eq!(gone["deleteSeason"], 1);
    assert_eq!(
        w.fails(&manager, DELETE, json!({ "id": christmas })).await,
        "not_found"
    );

    let keys = w
        .ok(
            &manager,
            "{ seasons(includeRetired: true) { key } }",
            json!({}),
        )
        .await["seasons"]
        .clone();
    assert!(
        !keys
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["key"] == "christmas")
    );
    // The emotes stay; the season's links and years are gone; the delete is audited.
    let mut conn = w.db.conn().await;
    let (emotes, links, audited): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM emotes WHERE deleted_at IS NULL),
                (SELECT count(*) FROM seasonal_links),
                (SELECT count(*) FROM audit_log WHERE action = 'season.deleted')",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    drop(conn);
    assert_eq!((emotes, links, audited), (2, 0, 1));
    // A new season can take the freed key.
    const CREATE: &str = "mutation { createSeason(input: { key: \"christmas\", name: \"Christmas\", defaultStart: \"12-01\", defaultEnd: \"12-26\" }) { key } }";
    w.ok(&manager, CREATE, json!({})).await;
    w.db.close().await;
}

const THEMES: &str =
    "id: setId activeId endsWithSeason themes { id name versions automatic season { key } }";
const SLOTS: &str = "query($s: String!) { set(id: $s) { version emotes { name emote { id } } } }";

impl World {
    /// The set's emotes as chat gets them: name to emote, by name.
    async fn shown(&self, user: &User, set: &str) -> Vec<(String, String)> {
        let data = self.ok(user, SLOTS, json!({ "s": set })).await;
        let mut out: Vec<(String, String)> = data["set"]["emotes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["name"].as_str().unwrap().to_owned(),
                    m["emote"]["id"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        out.sort();
        out
    }

    async fn add(&self, user: &User, set: &str, emote: &str) -> Value {
        self.gql(
            Some(user),
            "mutation($s: String!, $e: String!) { addSetEmote(setId: $s, emoteId: $e) { name emote { id } } }",
            json!({ "s": set, "e": emote }),
        )
        .await
    }

    async fn switch(&self, user: &User, set: &str, theme: Option<&str>) -> Value {
        self.ok(
            user,
            &format!("mutation($s: String!, $t: String) {{ switchSetTheme(setId: $s, themeId: $t) {{ {THEMES} }} }}"),
            json!({ "s": set, "t": theme }),
        )
        .await["switchSetTheme"]
            .clone()
    }

    async fn theme(
        &self,
        user: &User,
        set: &str,
        season: Option<&str>,
        name: Option<&str>,
    ) -> Value {
        self.gql(
            Some(user),
            &format!("mutation($s: String!, $k: String, $n: String) {{ createSetTheme(setId: $s, season: $k, name: $n) {{ {THEMES} }} }}"),
            json!({ "s": set, "k": season, "n": name }),
        )
        .await
    }

    /// An approved Christmas version of `original`.
    async fn christmas(&self, owner: &User, original: &str, version: &str) {
        let link = self.suggested(owner, version, original, "christmas").await;
        let mut conn = self.db.conn().await;
        sqlx::query("UPDATE seasonal_links SET state = 'approved', first_reviewed_at = now(), decided_at = now()")
            .execute(&mut *conn)
            .await
            .unwrap();
        assert!(link["id"].is_string());
    }
}

fn pairs(of: &[(&str, &str)]) -> Vec<(String, String)> {
    of.iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

#[tokio::test]
async fn a_theme_changes_the_emotes_of_one_set_and_puts_them_back() {
    let Some(w) = World::new().await else {
        return;
    };
    let ann = w.user("1", &[], 30).await;
    let bob = w.user("2", &[], 30).await;
    let ok = EmoteState::Approved;
    let pepe = w.emote(&ann, "pepe", 1, 0, ok).await;
    let pepe_xmas = w.emote(&ann, "pepeXmas", 2, 1, ok).await;
    let kek = w.emote(&ann, "kek", 3, -1, ok).await;
    let kek_xmas = w.emote(&ann, "kekXmas", 4, -2, ok).await;
    let plain = w.emote(&ann, "plain", 5, 0x0f0f, ok).await;
    w.christmas(&ann, &pepe, &pepe_xmas).await;
    w.christmas(&ann, &kek, &kek_xmas).await;

    let made = w
        .ok(
            &ann,
            "mutation { createSet(input: { name: \"Main\", kind: CHANNEL }) { id } }",
            json!({}),
        )
        .await;
    let set = made["createSet"]["id"].as_str().unwrap().to_owned();
    for e in [&pepe, &plain] {
        assert!(w.add(&ann, &set, e).await["errors"].is_null());
    }

    // The set's own people only, one theme per season, a season or a name.
    assert_eq!(
        code(&w.theme(&bob, &set, Some("christmas"), None).await),
        "forbidden"
    );
    assert_eq!(code(&w.theme(&ann, &set, None, None).await), "bad_theme");
    let body = w.theme(&ann, &set, Some("christmas"), None).await;
    let themes = &body["data"]["createSetTheme"];
    let xmas = themes["themes"][0]["id"].as_str().unwrap().to_owned();
    // The approved version is picked right away, and nothing shows yet.
    assert_eq!(themes["themes"][0]["versions"], 1, "{body}");
    assert!(themes["activeId"].is_null());
    assert_eq!(
        code(&w.theme(&ann, &set, Some("christmas"), None).await),
        "theme_exists"
    );
    let normal = pairs(&[("pepe", &pepe), ("plain", &plain)]);
    assert_eq!(w.shown(&ann, &set).await, normal);

    // On: the version under the original's name.
    let now = w.switch(&ann, &set, Some(&xmas)).await;
    assert_eq!(now["activeId"], json!(xmas));
    assert_eq!(
        w.shown(&ann, &set).await,
        pairs(&[("pepe", &pepe_xmas), ("plain", &plain)])
    );

    // Adding a version adds the original too, and shows the version.
    let added = w.add(&ann, &set, &kek_xmas).await;
    assert_eq!(added["data"]["addSetEmote"]["name"], "kek", "{added}");
    assert_eq!(added["data"]["addSetEmote"]["emote"]["id"], json!(kek_xmas));

    // A copy of the set gets the normal emotes.
    let copy = w
        .ok(
            &bob,
            "mutation($s: String!) { cloneSet(id: $s) { set { id } } }",
            json!({ "s": set }),
        )
        .await;
    let all = pairs(&[("kek", &kek), ("pepe", &pepe), ("plain", &plain)]);
    let copy = copy["cloneSet"]["set"]["id"].as_str().unwrap();
    assert_eq!(w.shown(&bob, copy).await, all);

    // Off: every original is there.
    w.switch(&ann, &set, None).await;
    assert_eq!(w.shown(&ann, &set).await, all);

    // With a theme off, a version is an emote like any other.
    let added = w.add(&ann, &set, &kek_xmas).await;
    assert_eq!(added["data"]["addSetEmote"]["name"], "kekXmas");
    let remove = "mutation($s: String!, $e: String!) { removeSetEmote(setId: $s, emoteId: $e) }";
    w.ok(&ann, remove, json!({ "s": set, "e": kek_xmas })).await;

    // A theme of one's own, with any emote; removing the normal emote takes its slot along.
    let body = w.theme(&ann, &set, None, Some("Party")).await;
    let party = body["data"]["createSetTheme"]["themes"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    w.switch(&ann, &set, Some(&party)).await;
    let pick = "mutation($t: String!, $n: String!, $e: String) { pickSetThemeVersion(themeId: $t, name: $n, emoteId: $e) { setId } }";
    w.ok(
        &ann,
        pick,
        json!({ "t": party, "n": "plain", "e": pepe_xmas }),
    )
    .await;
    assert_eq!(
        w.shown(&ann, &set).await,
        pairs(&[("kek", &kek), ("pepe", &pepe), ("plain", &pepe_xmas)])
    );
    assert_eq!(
        w.fails(
            &ann,
            pick,
            json!({ "t": party, "n": "nope", "e": pepe_xmas })
        )
        .await,
        "not_found"
    );
    // Dropping a pick names a slot of the set too, and puts the normal emote back.
    assert_eq!(
        w.fails(&ann, pick, json!({ "t": party, "n": "nope", "e": null }))
            .await,
        "not_found"
    );
    w.ok(&ann, pick, json!({ "t": party, "n": "plain", "e": null }))
        .await;
    assert_eq!(w.shown(&ann, &set).await, all);
    w.ok(&ann, remove, json!({ "s": set, "e": plain })).await;
    assert_eq!(
        w.shown(&ann, &set).await,
        pairs(&[("kek", &kek), ("pepe", &pepe)])
    );

    // Deleting a version's emote leaves the original in the set; deleting an original takes it.
    w.switch(&ann, &set, Some(&xmas)).await;
    let delete = "mutation($e: String!) { deleteEmote(id: $e) }";
    w.ok(&ann, delete, json!({ "e": pepe_xmas })).await;
    assert_eq!(
        w.shown(&ann, &set).await,
        pairs(&[("kek", &kek_xmas), ("pepe", &pepe)])
    );
    w.ok(&ann, delete, json!({ "e": kek })).await;
    assert_eq!(w.shown(&ann, &set).await, pairs(&[("pepe", &pepe)]));

    // Deleting the theme that is on turns it off.
    let body = w
        .ok(
            &ann,
            &format!("mutation($t: String!) {{ deleteSetTheme(id: $t) {{ {THEMES} }} }}"),
            json!({ "t": xmas }),
        )
        .await;
    assert!(body["deleteSetTheme"]["activeId"].is_null());
}

#[tokio::test]
async fn an_automatic_theme_follows_its_season() {
    let Some(w) = World::new().await else {
        return;
    };
    let ann = w.user("1", &[], 30).await;
    let ok = EmoteState::Approved;
    let pepe = w.emote(&ann, "pepe", 1, 0, ok).await;
    let pepe_xmas = w.emote(&ann, "pepeXmas", 2, 1, ok).await;
    w.christmas(&ann, &pepe, &pepe_xmas).await;
    let made = w
        .ok(
            &ann,
            "mutation { createSet(input: { name: \"Main\", kind: CHANNEL }) { id } }",
            json!({}),
        )
        .await;
    let set = made["createSet"]["id"].as_str().unwrap().to_owned();
    w.add(&ann, &set, &pepe).await;
    let body = w.theme(&ann, &set, Some("christmas"), None).await;
    let xmas = body["data"]["createSetTheme"]["themes"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // The season runs from yesterday to tomorrow, whatever day the test runs on.
    let dates = |from: i64, to: i64| {
        let day = |d: i64| (chrono::Utc::now() + Duration::days(d)).date_naive();
        (day(from), day(to))
    };
    let window = async |from: i64, to: i64| {
        let (from, to) = dates(from, to);
        let mut conn = w.db.conn().await;
        sqlx::query("DELETE FROM season_years")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO season_years (season_id, year, starts_on, ends_on)
             SELECT id, extract(year FROM $1::date)::int, $1, $2 FROM seasons WHERE key = 'christmas'",
        )
        .bind(from)
        .bind(to)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE seasons SET default_start = NULL, default_end = NULL WHERE key = 'christmas'",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
    };
    let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
    let state = AppState::new(w.db.pool.clone(), auth);
    let due = async || {
        cyex_tv_api::catalog::themes::apply_due(&state)
            .await
            .unwrap()
    };

    window(-1, 1).await;
    assert_eq!(due().await, 0, "not automatic yet");
    let auto = "mutation($t: String!) { updateSetTheme(id: $t, automatic: true, timeZone: \"UTC\") { activeId endsWithSeason } }";
    let on = w.ok(&ann, auto, json!({ "t": xmas })).await["updateSetTheme"].clone();
    assert_eq!(on["activeId"], json!(xmas));
    assert_eq!(on["endsWithSeason"], true);
    assert_eq!(w.shown(&ann, &set).await, pairs(&[("pepe", &pepe_xmas)]));

    // Turned off by hand: it stays off this season.
    w.switch(&ann, &set, None).await;
    assert_eq!(due().await, 0);
    assert_eq!(w.shown(&ann, &set).await, pairs(&[("pepe", &pepe)]));

    // On again, and off when the season is over.
    w.switch(&ann, &set, Some(&xmas)).await;
    let until = "mutation($s: String!, $t: String!) { switchSetTheme(setId: $s, themeId: $t, untilSeasonEnds: true) { endsWithSeason } }";
    w.ok(&ann, until, json!({ "s": set, "t": xmas })).await;
    window(-3, -2).await;
    assert_eq!(due().await, 1);
    assert_eq!(w.shown(&ann, &set).await, pairs(&[("pepe", &pepe)]));
    assert_eq!(
        w.fails(&ann, until, json!({ "s": set, "t": xmas })).await,
        "season_not_running"
    );
}

#[tokio::test]
async fn theme_changes_and_slot_reads_are_limited_per_account() {
    let Some(w) = World::new().await else {
        return;
    };
    let ann = w.user("7301", &[], 30).await;
    let bob = w.user("7302", &[], 30).await;
    let nothing = json!({ "t": cyex_tv_db::ids::to_text(Uuid::from_u128(1)) });
    let change = "mutation($t: String!) { deleteSetTheme(id: $t) { setId } }";
    let read = "query($t: String!) { setThemeSlots(themeId: $t) { name } }";
    // The minute refills while this runs, so the limit comes a little after its count.
    for (query, limit) in [(change, 60), (read, 120)] {
        let mut taken = 0;
        let end = loop {
            let code = w.fails(&ann, query, nothing.clone()).await;
            if code != "not_found" {
                break code;
            }
            taken += 1;
            assert!(taken < limit * 3, "never limited");
        };
        assert_eq!(end, "rate_limited");
        assert!(taken >= limit, "limited after {taken}");
        assert_eq!(w.fails(&bob, query, nothing.clone()).await, "not_found");
    }
    w.db.close().await;
}
