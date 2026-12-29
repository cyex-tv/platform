//! Review hints (ADR 0046) and verdicts without a reason: the country an upload came from
//! (Cloudflare's `CF-IPCountry`, only when Cloudflare's headers are trusted, never the IP), its
//! region and the name's script on review queue items for staff only, the queue's country,
//! region and script filters and their facet counts, the script following renames and retags,
//! rejecting and denying with no reason, approving the listing alone, and the name colour on
//! `accountCosmetics`. Through the real router against a real Postgres; runs when
//! `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::io::Cursor;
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
use cyex_tv_db::roles;
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use http_body_util::BodyExt;
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

const SITE: &str = "https://cyex.tv";
const BOUNDARY: &str = "cyextvboundaryRegion46";

struct User {
    id: Uuid,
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

fn png(seed: u8) -> Vec<u8> {
    let img = RgbaImage::from_fn(48, 48, |x, y| {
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
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"e.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

const HINTS: &str = "uploadCountry uploadRegion nameScript frameCount";
const NOTICES: &str = "query { myNotifications { kind payload } }";

impl World {
    /// The API as it runs behind Cloudflare (`trust_cloudflare`), or reached some other way.
    async fn new(trust_cloudflare: bool) -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let state = AppState::new(db.pool.clone(), auth)
            .with_cdn_url("https://cdn.example.test")
            .with_store(Store::memory())
            .with_limits(cyex_tv_api::limits::Limits::new(
                cyex_tv_api::limits::Rates::default(),
                trust_cloudflare,
            ));
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
        })
    }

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
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn ok(&self, user: &User, query: &str, variables: Value) -> Value {
        let body = self.gql(user, query, variables).await;
        assert!(body["errors"].is_null(), "{body}");
        body["data"].clone()
    }

    /// Uploads through `POST /v1/emotes` with `CF-IPCountry: country` (when given); the ID.
    async fn upload(
        &self,
        user: &User,
        fields: &[(&str, &str)],
        seed: u8,
        country: Option<&str>,
    ) -> String {
        let mut request = Request::post("/v1/emotes")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header("cookie", format!("{}={}", cookies::SESSION, user.token))
            .header("origin", SITE)
            .header("cf-connecting-ip", "203.0.113.7");
        if let Some(c) = country {
            request = request.header("cf-ipcountry", c);
        }
        let request = request.body(Body::from(form(fields, &png(seed)))).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        body["id"].as_str().unwrap().to_owned()
    }

    /// A pending emote made in the database, as an import or an older upload leaves it.
    async fn pending(&self, owner: &User, name: &str) -> String {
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
        self.db.public(e.id).await
    }

    /// The queue's items with their hints, by ID.
    async fn queue(&self, user: &User, filter: Value) -> (u64, Vec<Value>) {
        let q = format!(
            "query($f: ReviewQueueFilter) {{ reviewQueue(filter: $f, perPage: 100) {{ total items {{ id name {HINTS} }} }} }}"
        );
        let data = self.ok(user, &q, json!({ "f": filter })).await;
        (
            data["reviewQueue"]["total"].as_u64().unwrap(),
            data["reviewQueue"]["items"].as_array().unwrap().clone(),
        )
    }

    async fn notices(&self, user: &User, kind: &str) -> Vec<Value> {
        self.ok(user, NOTICES, json!({})).await["myNotifications"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["kind"] == kind)
            .map(|n| serde_json::from_str(n["payload"].as_str().unwrap()).unwrap())
            .collect()
    }

    async fn audited(&self, action: &str, emote: &str) -> Vec<Value> {
        let emote = cyex_tv_db::ids::to_text(self.db.row(emote).await);
        let mut conn = self.db.conn().await;
        let rows: Vec<(Option<Value>,)> = sqlx::query_as(
            "SELECT after_json FROM audit_log
             WHERE action = $1 AND target_kind = 'emote' AND target_id = $2
             ORDER BY created_at, id",
        )
        .bind(action)
        .bind(&emote)
        .fetch_all(&mut *conn)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(a,)| a.unwrap_or(Value::Null))
            .collect()
    }

    async fn stored_country(&self, emote: &str) -> Option<String> {
        let id = self.db.row(emote).await;
        let mut conn = self.db.conn().await;
        sqlx::query_scalar("SELECT upload_country FROM emotes WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }
}

fn item<'a>(items: &'a [Value], id: &str) -> &'a Value {
    items.iter().find(|e| e["id"] == id).unwrap()
}

const BOTH: &[&str] = &["emotes.review", "emotes.review_personal"];

#[tokio::test]
async fn staff_see_where_an_upload_came_from_and_nobody_else_does() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1", "alice", &[]).await;
    let mod_ = w.user("2", "mod", &["emotes.review"]).await;

    let de = w
        .upload(&alice, &[("name", "aliceWave")], 1, Some("de"))
        .await;
    let ru = w
        .upload(
            &alice,
            &[("name", "aliceKek"), ("tags", "смех")],
            2,
            Some("RU"),
        )
        .await;
    let unknown = w
        .upload(&alice, &[("name", "aliceXx")], 3, Some("XX"))
        .await;
    let tor = w
        .upload(&alice, &[("name", "aliceTor")], 4, Some("T1"))
        .await;
    let none = w.upload(&alice, &[("name", "aliceNone")], 5, None).await;

    // Stored as two upper-case letters; `XX`, `T1` and a missing header are none.
    assert_eq!(w.stored_country(&de).await.as_deref(), Some("DE"));
    assert_eq!(w.stored_country(&ru).await.as_deref(), Some("RU"));
    assert_eq!(w.stored_country(&unknown).await, None);
    assert_eq!(w.stored_country(&tor).await, None);
    assert_eq!(w.stored_country(&none).await, None);

    // Staff see the hints on the queue's items.
    let (_, items) = w.queue(&mod_, Value::Null).await;
    assert_eq!(
        item(&items, &de),
        &json!({ "id": de, "name": "aliceWave", "uploadCountry": "DE", "uploadRegion": "EUROPE", "nameScript": "LATIN", "frameCount": 1 })
    );
    assert_eq!(item(&items, &ru)["uploadRegion"], "CIS");
    assert_eq!(item(&items, &ru)["nameScript"], "CYRILLIC");
    assert_eq!(item(&items, &unknown)["uploadCountry"], Value::Null);
    assert_eq!(item(&items, &unknown)["uploadRegion"], "UNKNOWN");

    // The uploader (and anyone else) never does: the emote and its owner's lists say nothing.
    let q = format!("query($id: String!) {{ emote(id: $id) {{ {HINTS} }} }}");
    let mine = w.ok(&alice, &q, json!({ "id": de })).await;
    assert_eq!(
        mine["emote"],
        json!({ "uploadCountry": null, "uploadRegion": null, "nameScript": null, "frameCount": null })
    );
    let q =
        format!("query($a: String!) {{ accountEmotes(accountId: $a) {{ items {{ {HINTS} }} }} }}");
    let a = cyex_tv_db::ids::to_text(alice.id);
    let body = w.gql(&alice, &q, json!({ "a": a })).await;
    for e in body["data"]["accountEmotes"]["items"]
        .as_array()
        .into_iter()
        .flatten()
    {
        assert_eq!(e["uploadCountry"], Value::Null, "{body}");
        assert_eq!(e["uploadRegion"], Value::Null, "{body}");
    }
    let body = w
        .gql(&alice, "query { reviewQueue { total } }", json!({}))
        .await;
    assert_eq!(code(&body), "forbidden", "{body}");
    let body = w
        .gql(
            &alice,
            "query { reviewQueueFacets { regions { key } } }",
            json!({}),
        )
        .await;
    assert_eq!(code(&body), "forbidden", "{body}");

    // REST never carries it.
    let request = Request::get(format!("/v1/emotes/{de}"))
        .body(Body::empty())
        .unwrap();
    let response = w.app.clone().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        !text.contains("upload_country") && !text.contains("\"DE\""),
        "{text}"
    );
    w.db.close().await;
}

#[tokio::test]
async fn the_header_is_ignored_unless_cloudflare_is_trusted() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let alice = w.user("1", "alice", &[]).await;
    let id = w
        .upload(&alice, &[("name", "aliceDirect")], 1, Some("DE"))
        .await;
    assert_eq!(w.stored_country(&id).await, None);
    w.db.close().await;
}

#[tokio::test]
async fn the_queue_filters_and_counts_by_region_country_and_script() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1", "alice", &[]).await;
    let mod_ = w.user("2", "mod", &["emotes.review"]).await;
    let de = w.upload(&alice, &[("name", "deOne")], 1, Some("DE")).await;
    let fr = w.upload(&alice, &[("name", "frOne")], 2, Some("FR")).await;
    let ru = w
        .upload(&alice, &[("name", "ruOne"), ("tags", "кек")], 3, Some("RU"))
        .await;
    let sa = w
        .upload(&alice, &[("name", "saOne"), ("tags", "ضحك")], 4, Some("SA"))
        .await;
    let aq = w.upload(&alice, &[("name", "aqOne")], 5, Some("AQ")).await;
    let old = w.pending(&alice, "oldOne").await;

    let ids = |items: &[Value]| -> Vec<String> {
        let mut v: Vec<String> = items
            .iter()
            .map(|e| e["id"].as_str().unwrap().to_owned())
            .collect();
        v.sort();
        v
    };
    let sorted = |mut v: Vec<&String>| -> Vec<String> {
        v.sort();
        v.into_iter().cloned().collect()
    };

    let (total, items) = w.queue(&mod_, json!({ "region": "EUROPE" })).await;
    assert_eq!(total, 2);
    assert_eq!(ids(&items), sorted(vec![&de, &fr]));
    let (_, items) = w.queue(&mod_, json!({ "country": "fr" })).await;
    assert_eq!(ids(&items), vec![fr.clone()]);
    let (_, items) = w.queue(&mod_, json!({ "region": "CIS" })).await;
    assert_eq!(ids(&items), vec![ru.clone()]);
    let (_, items) = w.queue(&mod_, json!({ "region": "UNKNOWN" })).await;
    assert_eq!(ids(&items), vec![old.clone()]);
    let (_, items) = w.queue(&mod_, json!({ "region": "OTHER" })).await;
    assert_eq!(ids(&items), vec![aq.clone()]);
    // A country outside the region asked for matches nothing.
    let (total, _) = w
        .queue(&mod_, json!({ "region": "CIS", "country": "DE" }))
        .await;
    assert_eq!(total, 0);
    let (_, items) = w.queue(&mod_, json!({ "script": "ARABIC" })).await;
    assert_eq!(ids(&items), vec![sa.clone()]);
    let (_, items) = w
        .queue(&mod_, json!({ "script": "LATIN", "region": "EUROPE" }))
        .await;
    assert_eq!(ids(&items), sorted(vec![&de, &fr]));
    let body = w
        .gql(
            &mod_,
            "query { reviewQueue(filter: { country: \"DEU\" }) { total } }",
            json!({}),
        )
        .await;
    assert_eq!(code(&body), "bad_country", "{body}");

    // Facets: each list ignores its own filter.
    const FACETS: &str = "query($f: ReviewQueueFilter) { reviewQueueFacets(filter: $f) { regions { key count } countries { key count } scripts { key count } } }";
    let f = w.ok(&mod_, FACETS, json!({ "f": null })).await["reviewQueueFacets"].clone();
    assert_eq!(f["regions"][0], json!({ "key": "EUROPE", "count": 2 }));
    let regions = f["regions"].as_array().unwrap();
    for key in ["CIS", "MIDDLE_EAST_NORTH_AFRICA", "OTHER", "UNKNOWN"] {
        assert!(
            regions.contains(&json!({ "key": key, "count": 1 })),
            "{key}: {f}"
        );
    }
    assert!(
        f["countries"]
            .as_array()
            .unwrap()
            .contains(&json!({ "key": "UNKNOWN", "count": 1 }))
    );
    assert_eq!(f["scripts"][0], json!({ "key": "LATIN", "count": 4 }));
    let f = w
        .ok(
            &mod_,
            FACETS,
            json!({ "f": { "region": "EUROPE", "script": "CYRILLIC" } }),
        )
        .await["reviewQueueFacets"]
        .clone();
    // Regions under the script filter only; scripts under the region filter only.
    assert_eq!(f["regions"], json!([{ "key": "CIS", "count": 1 }]));
    assert_eq!(f["scripts"], json!([{ "key": "LATIN", "count": 2 }]));

    // The script follows renames and retags.
    const UPDATE: &str =
        "mutation($id: String!, $i: UpdateEmoteInput!) { updateEmote(id: $id, input: $i) { id } }";
    w.ok(
        &alice,
        UPDATE,
        json!({ "id": ru, "i": { "tags": ["kek"] } }),
    )
    .await;
    let (_, items) = w.queue(&mod_, Value::Null).await;
    assert_eq!(item(&items, &ru)["nameScript"], "LATIN");
    w.ok(
        &alice,
        UPDATE,
        json!({ "id": de, "i": { "tags": ["γέλιο"] } }),
    )
    .await;
    let (_, items) = w.queue(&mod_, Value::Null).await;
    assert_eq!(item(&items, &de)["nameScript"], "GREEK");
    w.db.close().await;
}

#[tokio::test]
async fn a_rejection_or_denial_may_come_without_a_reason() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1", "alice", &[]).await;
    let mod_ = w.user("2", "mod", BOTH).await;
    let a = w.pending(&alice, "aliceA").await;
    let b = w.pending(&alice, "aliceB").await;
    let c = w.pending(&alice, "aliceC").await;
    let d = w.pending(&alice, "aliceD").await;

    // `rejectEmote` with the reason left out, and with a blank one.
    let r = w
        .ok(
            &mod_,
            "mutation($id: String!) { rejectEmote(id: $id) { state } }",
            json!({ "id": a }),
        )
        .await;
    assert_eq!(r["rejectEmote"]["state"], "REJECTED");
    let r = w
        .ok(
            &mod_,
            "mutation($id: String!) { rejectEmote(id: $id, reason: \"   \") { state } }",
            json!({ "id": b }),
        )
        .await;
    assert_eq!(r["rejectEmote"]["state"], "REJECTED");
    // Audited and told, with no reason.
    let rows = w.audited("emote.rejected", &a).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["reason"], Value::Null);
    let notes = w.notices(&alice, "emote.rejected").await;
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().all(|n| n["reason"].is_null()), "{notes:?}");

    // `reviewEmotes` REJECT without a reason.
    let r = w
        .ok(
            &mod_,
            "mutation($ids: [String!]!) { reviewEmotes(ids: $ids, verdict: REJECT) { done failed { code } } }",
            json!({ "ids": [c] }),
        )
        .await;
    assert_eq!(r["reviewEmotes"]["done"], json!([c]));

    // `reviewApprovals` DENY without a reason.
    let r = w
        .ok(
            &mod_,
            "mutation($ids: [String!]!) { reviewApprovals(ids: $ids, input: { publicListing: DENY }) { done failed { code } } }",
            json!({ "ids": [d] }),
        )
        .await;
    assert_eq!(r["reviewApprovals"]["done"], json!([d]));
    let rows = w.audited("emote.approved", &d).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["reason"], Value::Null);
    assert_eq!(rows[0]["public_listing"], "denied");
    w.db.close().await;
}

#[tokio::test]
async fn approving_the_listing_alone_leaves_personal_use_pending() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1", "alice", &[]).await;
    let mod_ = w.user("2", "mod", BOTH).await;
    let id = w.pending(&alice, "aliceList").await;
    let r = w
        .ok(
            &mod_,
            "mutation($id: String!) { approveEmote(id: $id) { state approvals { publicListing personalUse } } }",
            json!({ "id": id }),
        )
        .await;
    assert_eq!(r["approveEmote"]["state"], "APPROVED");
    assert_eq!(
        r["approveEmote"]["approvals"],
        json!({ "publicListing": "APPROVED", "personalUse": "PENDING" })
    );
    w.db.close().await;
}

#[tokio::test]
async fn approve_both_on_a_wide_emote_lists_it_and_denies_personal_use() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1", "alice", &[]).await;
    let mod_ = w.user("2", "mod", BOTH).await;
    let id = w.pending(&alice, "aliceWide").await;
    // A stored picture wider than 3:1 (ADR 0043).
    {
        let mut conn = w.db.conn().await;
        let (file, _) = cyex_tv_db::files::insert_or_get(
            &mut conn,
            &cyex_tv_db::files::NewFile {
                sha256: &[46; 32],
                dhash: None,
                mime: "image/png",
                width: 400,
                height: 100,
                frame_count: 1,
                storage_key: "wide-46",
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE emotes SET file_id = $2 WHERE id = $1")
            .bind(w.db.row(&id).await)
            .bind(file.id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let r = w
        .ok(
            &mod_,
            "mutation($ids: [String!]!) { reviewApprovals(ids: $ids, input: { publicListing: APPROVE, personalUse: APPROVE }) { done failed { code } } }",
            json!({ "ids": [id] }),
        )
        .await;
    assert_eq!(r["reviewApprovals"]["done"], json!([id]));
    let e = w
        .ok(
            &mod_,
            "query($id: String!) { emote(id: $id) { approvals { publicListing personalUse } } }",
            json!({ "id": id }),
        )
        .await;
    assert_eq!(
        e["emote"]["approvals"],
        json!({ "publicListing": "APPROVED", "personalUse": "DENIED" })
    );
    let rows = w.audited("emote.approved", &id).await;
    assert_eq!(rows[0]["personal_reason"], emotes::TOO_WIDE_FOR_PERSONAL);
    w.db.close().await;
}

#[tokio::test]
async fn account_cosmetics_carry_the_name_colour_of_the_top_public_role() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let viewer = w.user("1", "viewer", &[]).await;
    let plain = w.user("2", "plain", &[]).await;
    let coloured = w.user("3", "coloured", &[]).await;
    {
        let mut conn = w.db.conn().await;
        for (name, position, color, public) in [
            ("Helpers", 5, "#22aa66", true),
            ("Leads", 9, "#aa2266", true),
            ("Secret", 50, "#000000", false),
        ] {
            let role = roles::create(
                &mut conn,
                &roles::NewRole {
                    name,
                    description: None,
                    position,
                    permissions: &[],
                    created_by: None,
                },
            )
            .await
            .unwrap();
            roles::update(
                &mut conn,
                role.id,
                &roles::RolePatch {
                    color: Some(Some(color)),
                    ..roles::RolePatch::default()
                },
            )
            .await
            .unwrap();
            roles::set_public(&mut conn, role.id, public).await.unwrap();
            roles::assign(&mut conn, coloured.id, role.id, None)
                .await
                .unwrap();
        }
    }
    let ids = json!([
        cyex_tv_db::ids::to_text(plain.id),
        cyex_tv_db::ids::to_text(coloured.id)
    ]);
    const Q: &str = "query($ids: [String!]!, $n: Boolean!) { accountCosmetics(accountIds: $ids, withNameColor: $n) { accountId paint { id } nameColor } }";
    // As before by default: only accounts showing a badge or paint.
    let r = w.ok(&viewer, Q, json!({ "ids": ids, "n": false })).await;
    assert_eq!(r["accountCosmetics"], json!([]));
    // With the name colour asked for: the most senior public role's colour, never a hidden one.
    let r = w.ok(&viewer, Q, json!({ "ids": ids, "n": true })).await;
    assert_eq!(
        r["accountCosmetics"],
        json!([{ "accountId": w.db.public(coloured.id).await, "paint": null, "nameColor": "#aa2266" }])
    );
    w.db.close().await;
}
