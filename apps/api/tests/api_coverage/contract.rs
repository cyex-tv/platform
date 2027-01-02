//! The website's side of the contract. Every GraphQL operation the site sends is read from its
//! source (`apps/web/src/lib/queries/*.ts` and `paint-studio/queries.ts`, not copied here), with
//! the fragments it uses, and run against the real schema through the real router: as the site
//! sends it (the cookie and its `Origin`), with seeded data and real variables. A field or an
//! operation the API doesn't have fails validation; a read or a main mutation that answers an
//! error fails too, unless it is listed below with the one error it may give here and why. The
//! REST calls the site makes run the same way: the emote and cosmetic picture uploads, the
//! offline screen upload, the sign-in redirects and signing out.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use axum::http::StatusCode;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::sessions::SessionKind;
use cyex_tv_db::{files, ids, shop, subscription_gifts};
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_storage::{Put, upload_key};
use serde_json::{Value, json};

use crate::world::{As, OWNER, User, World, error_code, form, png};

/// A parsed document of the site: an operation or a fragment.
struct Doc {
    kind: &'static str,
    name: String,
    text: String,
}

fn web_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/src/lib")
}

/// Every `graphql(`...`)` template in the site's query files.
fn site_documents() -> Vec<Doc> {
    let mut docs = Vec::new();
    let mut files: Vec<String> = std::fs::read_dir(web_dir().join("queries"))
        .expect("the queries folder")
        .map(|e| {
            e.expect("a directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.ends_with(".ts") && n != "index.ts")
        .map(|n| format!("queries/{n}"))
        .collect();
    files.sort();
    files.push("paint-studio/queries.ts".to_owned());
    for file in &files {
        let path = web_dir().join(file);
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
        let mut rest = source.as_str();
        while let Some(start) = rest.find("graphql(`") {
            let body = &rest[start + "graphql(`".len()..];
            let end = body.find('`').expect("a closing backtick");
            let text = body[..end].trim().to_owned();
            assert!(
                !text.contains("${"),
                "{file}: an interpolated GraphQL document can't be checked"
            );
            let mut words = text.split(|c: char| !(c.is_alphanumeric() || c == '_'));
            let kind = match words.next() {
                Some("query") => "query",
                Some("mutation") => "mutation",
                Some("subscription") => "subscription",
                Some("fragment") => "fragment",
                other => panic!("{file}: unknown document start {other:?}"),
            };
            let name = words
                .find(|w| !w.is_empty())
                .expect("a named document")
                .to_owned();
            docs.push(Doc { kind, name, text });
            rest = &body[end + 1..];
        }
    }
    docs
}

/// `...Name` spreads in a document.
fn spreads(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("...") {
        let after = &rest[i + 3..];
        let name: String = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        // `... on Type` is an inline fragment, not a spread.
        if !name.is_empty() && name != "on" {
            out.push(name);
        }
        rest = after;
    }
    out
}

/// The operation with every fragment it uses, the way the site's client sends it.
fn with_fragments(op: &Doc, fragments: &HashMap<String, String>) -> String {
    let mut needed = BTreeSet::new();
    let mut todo = spreads(&op.text);
    while let Some(name) = todo.pop() {
        if needed.insert(name.clone()) {
            let text = fragments
                .get(&name)
                .unwrap_or_else(|| panic!("{}: fragment {name} isn't defined", op.name));
            todo.extend(spreads(text));
        }
    }
    let mut out = op.text.clone();
    for name in needed {
        out.push_str("\n\n");
        out.push_str(&fragments[&name]);
    }
    out
}

/// Errors that a call may answer here, with why. Everything else must answer without errors.
const EXPECTED: &[(&str, &str, &str)] = &[
    (
        "PickDeckBadge",
        "unavailable",
        "no cyex deck partner secret in tests; deck_flow covers picks against a stand-in",
    ),
    (
        "StartCheckout",
        "checkout_unavailable",
        "no payment provider keys in tests; shop_flow covers checkout against stubs",
    ),
    (
        "StartCartCheckout",
        "checkout_unavailable",
        "no payment provider keys in tests; shop_flow covers cart checkout against a Polar stub",
    ),
    (
        "RefundOrderLine",
        "not_found",
        "the order here is a one-item order (no lines); shop_flow covers line refunds against a Polar stub",
    ),
    (
        "RefundOrder",
        "refund_unavailable",
        "no payment provider keys in tests; shop_flow covers refunds against stubs",
    ),
    (
        "RefundSubscriptionPayment",
        "refund_unavailable",
        "no payment provider keys in tests; shop_flow covers subscription refunds against stubs",
    ),
    (
        "StartSubscriptionCheckout",
        "subscription_unavailable",
        "no payment provider keys in tests; shop_flow covers the subscription against stubs",
    ),
    (
        "StartGiftCheckout",
        "gift_unavailable",
        "no payment provider keys in tests; subscription_gifts_flow covers gift checkouts against stubs",
    ),
    (
        "RefundSubscriptionGift",
        "refund_unavailable",
        "no payment provider keys in tests; subscription_gifts_flow covers gift refunds against stubs",
    ),
    (
        "ClaimCampaignOffer",
        "campaign_not_eligible",
        "the viewer imported nothing, so the campaign isn't open to it (and giving days would block its deletion below); shop_flow covers both rewards",
    ),
    (
        "CancelSubscription",
        "subscription_unavailable",
        "no payment provider keys in tests; shop_flow covers the subscription against stubs",
    ),
    (
        "ResumeSubscription",
        "subscription_unavailable",
        "no payment provider keys in tests; shop_flow covers the subscription against stubs",
    ),
    (
        "ChangeSubscriptionPlan",
        "subscription_unavailable",
        "no payment provider keys in tests; shop_flow covers the subscription against stubs",
    ),
    (
        "KeepSubscriptionPlan",
        "subscription_unavailable",
        "no payment provider keys in tests; shop_flow covers the subscription against stubs",
    ),
    (
        "MoveSubscription",
        "subscription_unavailable",
        "no payment provider keys in tests; stripe_flow covers moving a subscription against stubs",
    ),
    (
        "SubscriptionPortal",
        "subscription_unavailable",
        "no payment provider keys in tests; shop_flow covers the subscription against stubs",
    ),
];

struct Contract<'a> {
    w: &'a World,
    ops: BTreeMap<String, String>,
    run: BTreeSet<String>,
    failures: Vec<String>,
}

impl Contract<'_> {
    /// Runs the site's operation `name` and checks the answer; returns its `data`.
    async fn op(&mut self, who: As<'_>, name: &str, variables: Value) -> Value {
        let Some(query) = self.ops.get(name).cloned() else {
            self.failures
                .push(format!("{name}: not in the site's query files any more"));
            return Value::Null;
        };
        self.run.insert(name.to_owned());
        let r = self.w.gql(who, &query, variables).await;
        if let Some(errors) = r["errors"].as_array() {
            let invalid: Vec<&Value> = errors.iter().filter(|e| e.get("path").is_none()).collect();
            if !invalid.is_empty() {
                self.failures.push(format!(
                    "{name}: the API refuses the document: {}",
                    Value::Array(invalid.into_iter().cloned().collect())
                ));
                return Value::Null;
            }
            let code = error_code(&r);
            let allowed = EXPECTED
                .iter()
                .any(|(op, expected, _)| *op == name && *expected == code);
            if !allowed {
                self.failures
                    .push(format!("{name}: answered an error: {r}"));
            }
        }
        r["data"].clone()
    }

    async fn id(&mut self, who: As<'_>, name: &str, variables: Value, pointer: &str) -> String {
        let data = self.op(who, name, variables).await;
        match data.pointer(pointer).and_then(Value::as_str) {
            Some(id) => id.to_owned(),
            None => {
                self.failures
                    .push(format!("{name}: no {pointer} in the answer: {data}"));
                String::new()
            }
        }
    }

    fn check(&mut self, ok: bool, what: impl Into<String>) {
        if !ok {
            self.failures.push(what.into());
        }
    }
}

/// An offline screen uploaded as the site does it (ADR 0093): open, the bytes to storage, finalize;
/// then finished as the media worker does. Its ID.
async fn offline_screen(c: &mut Contract<'_>, who: As<'_>, sha: u8) -> String {
    let w = c.w;
    let uploads = "/v1/me/offline-screen/uploads";
    let r = w
        .post_json(
            who,
            uploads,
            &json!({ "size": 4, "content_type": "video/mp4" }),
        )
        .await;
    // What the site reads: the ID, the address and the headers of the PUT.
    c.check(
        r.status == StatusCode::CREATED
            && r.body["url"].is_string()
            && r.body["headers"].is_object(),
        format!("POST {uploads}: {} {}", r.status, r.body),
    );
    let id = r.body["id"].as_str().unwrap_or_default().to_owned();
    if id.is_empty() {
        return id;
    }
    w.media
        .put(
            &upload_key(&id),
            bytes::Bytes::from_static(b"clip"),
            Put {
                content_type: "video/mp4",
                cache_control: None,
            },
        )
        .await
        .unwrap();
    let r = w.post_empty(who, &format!("{uploads}/{id}/finalize")).await;
    c.check(
        r.status == StatusCode::ACCEPTED,
        format!("POST {uploads}/{{id}}/finalize: {} {}", r.status, r.body),
    );
    w.finish_offline_screen(&id, sha).await;
    id
}

async fn emote(w: &World, owner: &User, name: &str, state: EmoteState) -> String {
    let mut conn = w.db.conn().await;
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
    if state != EmoteState::Pending {
        emotes::set_state(&mut conn, e.id, state).await.unwrap();
    }
    drop(conn);
    // As the API shows it (ADR 0027), so answers compare equal.
    w.db.public(e.id).await
}

/// An approved emote of `owner` with a file of its own (`n` makes the sha256, `dhash` the hash),
/// by its public ID: what a seasonal link needs to compare pictures.
async fn emote_with_file(w: &World, owner: &User, name: &str, n: u8, dhash: i64) -> String {
    let mut conn = w.db.conn().await;
    let key = format!("originals/contract{n}");
    let (file, _) = files::insert_or_get(
        &mut conn,
        &files::NewFile {
            sha256: &[n; 32],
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
    emotes::set_state(&mut conn, e.id, EmoteState::Approved)
        .await
        .unwrap();
    drop(conn);
    w.db.public(e.id).await
}

// One test drives every site operation, so its future is large in debug builds: it runs boxed on
// a thread with room to spare instead of the test thread's 2 MB stack.
#[test]
fn every_site_operation_runs_against_the_real_api() {
    let run = std::thread::Builder::new()
        .stack_size(32 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(Box::pin(every_site_operation()))
        })
        .expect("test thread");
    if let Err(panic) = run.join() {
        std::panic::resume_unwind(panic);
    }
}

async fn every_site_operation() {
    let Some(w) = World::with_config(&[
        ("CYEX_TV_TWITCH_CLIENT_ID", "twitch-test-client"),
        ("CYEX_TV_TWITCH_CLIENT_SECRET", "twitch-test-secret"),
        ("CYEX_TV_KICK_CLIENT_ID", "kick-test-client"),
        ("CYEX_TV_KICK_CLIENT_SECRET", "kick-test-secret"),
    ])
    .await
    else {
        return;
    };

    // The documents, parsed from the site's files.
    let docs = site_documents();
    assert!(docs.len() > 100, "only {} documents parsed", docs.len());
    let fragments: HashMap<String, String> = docs
        .iter()
        .filter(|d| d.kind == "fragment")
        .map(|d| (d.name.clone(), d.text.clone()))
        .collect();
    let mut ops = BTreeMap::new();
    for d in docs.iter().filter(|d| d.kind != "fragment") {
        let full = with_fragments(d, &fragments);
        assert!(
            ops.insert(d.name.clone(), full).is_none(),
            "two operations named {}",
            d.name
        );
    }

    // The people: the owner (all permissions), an editor of theirs, a staff target, and an
    // account that deletes itself.
    let o = w.user(OWNER).await;
    let f = w.user("7002").await;
    let t = w.user("7003").await;
    let v = w.user("7004").await;
    let (os, fs, ts, vs) = (As::Site(&o), As::Site(&f), As::Site(&t), As::Site(&v));
    {
        let mut conn = w.db.conn().await;
        accounts::link(
            &mut conn,
            o.id,
            Profile {
                platform: Platform::Kick,
                platform_user_id: "7101",
                login: "kickowner",
                display_name: "kickowner",
                avatar: None,
            },
        )
        .await
        .unwrap();
    }
    let e1 = emote(&w, &o, "covPog", EmoteState::Approved).await;
    let e2 = emote(&w, &o, "covKek", EmoteState::Approved).await;
    let e3 = emote(&w, &o, "covGive", EmoteState::Approved).await;
    let e_del = emote(&w, &o, "covGone", EmoteState::Approved).await;
    let e_reject = emote(&w, &o, "covNope", EmoteState::Pending).await;
    let e_report = emote(&w, &t, "covBad", EmoteState::Approved).await;
    let e_merge = emote(&w, &o, "covMerge", EmoteState::Approved).await;
    // Kept unlisted on upload (ADR 0041, amendment 2): approved, its listing not asked for.
    let e_kept = emote(&w, &o, "covKept", EmoteState::Pending).await;
    {
        let row = w.db.row(&e_kept).await;
        let mut conn = w.db.conn().await;
        emotes::keep_unlisted(&mut conn, row).await.unwrap();
    }
    let spare_session = w.session(o.id, SessionKind::Site).await;

    let mut c = Contract {
        w: &w,
        ops,
        run: BTreeSet::new(),
        failures: Vec::new(),
    };

    // REST: the uploads, as the site sends them (cookie and Origin).
    let r = w
        .post_form(
            os,
            "/v1/emotes",
            form(
                &[("name", "covUpload"), ("tags", "cov, test")],
                Some(&png(64, 64, 1)),
            ),
        )
        .await;
    c.check(
        r.status.is_success() && r.body["id"].is_string(),
        format!("POST /v1/emotes: {} {}", r.status, r.body),
    );
    let uploaded = r.body["id"].as_str().unwrap_or_default().to_owned();
    let r = w
        .post_form(
            os,
            "/v1/cosmetics/images",
            form(&[("kind", "badge")], Some(&png(72, 72, 2))),
        )
        .await;
    c.check(
        r.status == StatusCode::ACCEPTED && r.body["id"].is_string(),
        format!("POST /v1/cosmetics/images (badge): {} {}", r.status, r.body),
    );
    let badge_image = r.body["id"].as_str().unwrap_or_default().to_owned();
    // The same bytes again: the same picture, as the paint studio expects.
    let again = w
        .post_form(
            os,
            "/v1/cosmetics/images",
            form(&[("kind", "badge")], Some(&png(72, 72, 2))),
        )
        .await;
    c.check(
        again.status.is_success() && again.body["id"] == r.body["id"],
        format!(
            "POST /v1/cosmetics/images again: {} {}",
            again.status, again.body
        ),
    );
    let r = w
        .post_form(
            os,
            "/v1/cosmetics/images",
            form(&[("kind", "paint")], Some(&png(256, 64, 3))),
        )
        .await;
    c.check(
        r.status == StatusCode::ACCEPTED && r.body["id"].is_string(),
        format!("POST /v1/cosmetics/images (paint): {} {}", r.status, r.body),
    );
    let paint_image = r.body["id"].as_str().unwrap_or_default().to_owned();
    if !badge_image.is_empty() {
        w.finish_picture(&badge_image).await;
    }
    if !paint_image.is_empty() {
        w.finish_picture(&paint_image).await;
    }
    // The sign-in links the site builds (`loginUrl`).
    for platform in ["twitch", "kick"] {
        let r = w
            .get(
                As::Nobody,
                &format!("/v1/auth/{platform}/login?return_to=%2Femotes"),
            )
            .await;
        let location = r
            .headers
            .get("location")
            .and_then(|l| l.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        c.check(
            r.status == StatusCode::FOUND && location.starts_with("https://"),
            format!("GET /v1/auth/{platform}/login: {} {location}", r.status),
        );
    }

    // Public and own reads.
    let tid = o.tid();
    c.op(os, "Me", json!({})).await;
    c.op(os, "MyRoles", json!({})).await;
    c.op(os, "MyEmotes", json!({ "page": 1, "perPage": 20 }))
        .await;
    c.op(
        os,
        "Search",
        json!({ "query": "cov", "page": 1, "perPage": 20, "sort": "RELEVANCE" }),
    )
    .await;
    c.op(
        As::Nobody,
        "Search",
        json!({ "query": "", "sort": "TRENDING", "window": "WEEK", "flags": ["ZERO_WIDTH"], "tags": ["cov"], "exact": false, "animated": false }),
    )
    .await;
    c.op(
        os,
        "SearchByOwner",
        json!({ "owner": tid, "page": 1, "perPage": 20, "sort": "NEW" }),
    )
    .await;
    c.op(
        os,
        "FindPeople",
        json!({ "query": "user70", "page": 1, "perPage": 10 }),
    )
    .await;
    c.op(As::Nobody, "NoteEmotes", json!({ "ids": [e1] })).await;
    let data = c.op(As::Nobody, "Emote", json!({ "id": e1 })).await;
    c.check(data["emote"]["name"] == "covPog", format!("Emote: {data}"));
    c.op(
        As::Nobody,
        "EmoteTrending",
        json!({ "id": e1, "window": "DAY" }),
    )
    .await;
    let login = json!({ "platform": "TWITCH", "login": o.login });
    c.op(As::Nobody, "Channel", login.clone()).await;
    c.op(os, "User", login).await;
    c.op(As::Nobody, "PublicAccount", json!({ "id": tid }))
        .await;
    c.op(As::Nobody, "AccountProfile", json!({ "accountId": tid }))
        .await;

    // The user graph (ADR 0087): each way in, as a client of the API sends it. The site doesn't
    // use it yet, so these aren't site operations.
    let public = w.db.public(o.id).await;
    let graph = "query($id: String!) { user(id: $id) { id displayName connections { platform } subscription { subscribed } activity(limit: 5) { next } listedSets(preview: 1) { id } badge { id } } }";
    let r = w.gql(As::Nobody, graph, json!({ "id": tid })).await;
    c.check(
        r["errors"].is_null() && r["data"]["user"]["id"] == public,
        format!("user: {r}"),
    );
    let r = w
        .gql(
            As::Nobody,
            "query($i: String!) { userByConnection(platform: TWITCH, id: $i) { id connections { platform platformUserId } } }",
            json!({ "i": o.twitch_id }),
        )
        .await;
    c.check(
        r["errors"].is_null() && r["data"]["userByConnection"]["id"] == public,
        format!("userByConnection: {r}"),
    );
    let r = w
        .gql(
            os,
            "{ me { id user { id cosmetics { badges { id } } allRoles { id } } } }",
            json!({}),
        )
        .await;
    c.check(
        r["errors"].is_null() && r["data"]["me"]["user"]["id"] == public,
        format!("me {{ user }}: {r}"),
    );
    c.op(As::Nobody, "QuickSearch", json!({ "query": "cov" }))
        .await;

    // Sets.
    let set1 = c
        .id(
            os,
            "CreateSet",
            json!({ "input": { "name": "Cov main", "kind": "CHANNEL" } }),
            "/createSet/id",
        )
        .await;
    // Give the test set a midnight before its first edit. Restoring identical slots is a no-op.
    sqlx::query("UPDATE set_history_start SET started_at=set_midnight()-interval '1 day'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE emote_sets SET created_at=set_midnight()-interval '1 day' WHERE id=$1")
        .bind(w.db.row(&set1).await)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let history = c.op(os, "SetHistory", json!({"setId":set1})).await;
    let snapshot = &history["setHistory"];
    let restored = c.op(os, "RestoreSetSnapshot", json!({
        "setId":set1, "at":snapshot["snapshots"][0]["at"], "expectedVersion":snapshot["version"]
    })).await;
    c.check(
        restored["restoreSetSnapshot"] == false,
        format!("RestoreSetSnapshot: {restored}"),
    );

    c.op(os, "AddSetEmote", json!({ "setId": set1, "emoteId": e1 }))
        .await;
    c.op(
        os,
        "AddSetEmote",
        json!({ "setId": set1, "emoteId": e2, "input": { "name": "covKekw" } }),
    )
    .await;
    // The same emote again under another name (ADR 0071): slots are named.
    c.op(
        os,
        "AddSetEmote",
        json!({ "setId": set1, "emoteId": e2, "input": { "name": "covKekw2" } }),
    )
    .await;
    c.op(
        os,
        "UpdateSetEmote",
        json!({ "setId": set1, "emoteId": e2, "name": "covKekw", "input": { "name": "covKekwR" } }),
    )
    .await;
    c.op(
        os,
        "RemoveSetEmote",
        json!({ "setId": set1, "emoteId": e2, "name": "covKekw2" }),
    )
    .await;
    c.op(
        os,
        "RemoveSetEmote",
        json!({ "setId": set1, "emoteId": e2, "name": "covKekwR" }),
    )
    .await;
    c.op(
        os,
        "UpdateSet",
        json!({ "id": set1, "input": { "name": "Cov renamed", "visibility": "LISTED" } }),
    )
    .await;
    let range = c.op(os, "SetCapacityRange", json!({ "id": set1 })).await;
    assert!(
        range["setCapacityRange"]["max"]
            .as_u64()
            .is_some_and(|m| m >= 1000),
        "{range}"
    );
    let menu = c.op(os, "SetMenu", json!({ "id": set1 })).await;
    assert!(menu["setCapacityRange"]["min"].as_u64().is_some(), "{menu}");
    let set2 = c
        .id(
            os,
            "CloneSet",
            json!({ "id": set1, "name": "Cov copy", "visibility": "LISTED" }),
            "/cloneSet/set/id",
        )
        .await;
    c.op(
        os,
        "UpdateChannel",
        json!({ "platform": "TWITCH", "id": o.twitch_id, "input": { "activeSetId": set1, "allowPersonalEmotes": true } }),
    )
    .await;
    // Set schedules (ADR 0065): a nightly switch to the copy, read back, removed.
    let added = c
        .op(
            os,
            "AddSetSchedule",
            json!({ "platform": "TWITCH", "id": o.twitch_id, "input": { "setId": set2, "kind": "WEEKLY", "timeZone": "Europe/Berlin", "days": [1, 2, 3, 4, 5, 6, 7], "startTime": "23:00", "endTime": "07:00" } }),
        )
        .await;
    let schedule = added
        .pointer("/addSetSchedule/schedules/0/id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    c.check(
        !schedule.is_empty()
            && added
                .pointer("/addSetSchedule/next")
                .is_some_and(|n| !n.is_null()),
        format!("AddSetSchedule: {added}"),
    );
    let read = c
        .op(
            os,
            "ChannelSetSchedules",
            json!({ "platform": "TWITCH", "id": o.twitch_id }),
        )
        .await;
    c.check(
        read.pointer("/channelSetSchedules/schedules/0/startTime") == Some(&json!("23:00")),
        format!("ChannelSetSchedules: {read}"),
    );
    c.op(
        os,
        "RemoveSetSchedule",
        json!({ "platform": "TWITCH", "id": o.twitch_id, "scheduleId": schedule }),
    )
    .await;
    // Set themes (ADR 0063): made, filled, on, off, gone.
    let made = c
        .op(
            os,
            "CreateSetTheme",
            json!({ "setId": set1, "name": "Coverage" }),
        )
        .await;
    let theme = made
        .pointer("/createSetTheme/themes/0/id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    c.check(!theme.is_empty(), format!("CreateSetTheme: {made}"));
    c.op(
        os,
        "UpdateSetTheme",
        json!({ "id": theme, "name": "Coverage 2" }),
    )
    .await;
    let on = c
        .op(
            os,
            "SwitchSetTheme",
            json!({ "setId": set1, "themeId": theme, "untilSeasonEnds": false }),
        )
        .await;
    c.check(
        on.pointer("/switchSetTheme/activeId") == Some(&json!(theme)),
        format!("SwitchSetTheme: {on}"),
    );
    c.op(os, "SetThemes", json!({ "setId": set1 })).await;
    c.op(os, "SetThemeSlots", json!({ "themeId": theme })).await;
    // Dropping the pick of a slot that has none changes nothing.
    c.op(
        os,
        "PickSetThemeVersion",
        json!({ "themeId": theme, "name": "covPog" }),
    )
    .await;
    c.op(os, "DeleteSetTheme", json!({ "id": theme })).await;
    // The profile's set picker (ADR 0048), under whatever name the site gives its operation.
    let pickers: Vec<String> = c
        .ops
        .iter()
        .filter(|(_, text)| text.contains("channelActivatableSets("))
        .map(|(name, _)| name.clone())
        .collect();
    for name in pickers {
        let data = c
            .op(
                os,
                &name,
                json!({ "platform": "TWITCH", "id": o.twitch_id }),
            )
            .await;
        let first = data.pointer("/channelActivatableSets/0/sets").cloned();
        c.check(
            first
                .as_ref()
                .and_then(Value::as_array)
                .is_some_and(|s| !s.is_empty()),
            format!("{name}: the owner's sets are missing: {data}"),
        );
    }
    let all = c.op(As::Nobody, "PublicSet", json!({ "id": set1 })).await;
    let used = all["set"]["slotsUsed"].as_u64().unwrap_or_default();
    let listed = all["set"]["emotes"].as_array().map_or(0, Vec::len);
    c.check(
        used > 0 && listed > 0,
        format!("PublicSet: no emotes: {all}"),
    );
    // `set(emotesUpTo)`: a set within it comes whole, a bigger one without its emotes.
    let data = c
        .op(
            As::Nobody,
            "PublicSet",
            json!({ "id": set1, "emotesUpTo": used }),
        )
        .await;
    c.check(
        data["set"]["emotes"].as_array().map(Vec::len) == Some(listed),
        format!("PublicSet within emotesUpTo: {data}"),
    );
    let data = c
        .op(
            As::Nobody,
            "PublicSet",
            json!({ "id": set1, "emotesUpTo": used.saturating_sub(1) }),
        )
        .await;
    c.check(
        data["set"]["emotes"].as_array().is_some_and(Vec::is_empty)
            && data["set"]["slotsUsed"].as_u64() == Some(used),
        format!("PublicSet over emotesUpTo: {data}"),
    );
    // How such a set is read instead: in pages, then only what changed since.
    let data = c
        .op(
            As::Nobody,
            "SetEmotes",
            json!({ "id": set1, "page": 1, "perPage": 200 }),
        )
        .await;
    c.check(
        data["setEmotes"]["items"].as_array().map(Vec::len) == Some(listed),
        format!("SetEmotes: {data}"),
    );
    let data = c
        .op(
            As::Nobody,
            "SetChanges",
            json!({ "id": set1, "since": all["set"]["version"] }),
        )
        .await;
    c.check(
        data["setChanges"]["full"] == false
            && data["setChanges"]["version"] == all["set"]["version"],
        format!("SetChanges: {data}"),
    );
    c.op(os, "SetEditors", json!({ "id": set1 })).await;
    c.op(
        os,
        "SetSlots",
        json!({ "id": set1, "page": 1, "perPage": 200 }),
    )
    .await;
    c.op(os, "SetNameClashes", json!({ "id": set1 })).await;
    c.op(os, "MySets", json!({})).await;
    c.op(os, "MySetNames", json!({})).await;
    c.op(os, "MySetMembers", json!({})).await;
    c.op(os, "MyChannels", json!({})).await;
    // The developer platform (ADR 0033, 0034): a key in Settings → Account, a webhook on the channel.
    let key = c
        .id(
            os,
            "CreateApiKey",
            json!({ "name": "cov bot" }),
            "/createApiKey/apiKey/id",
        )
        .await;
    let keys = c.op(os, "MyApiKeys", json!({})).await;
    c.check(
        keys["myApiKeys"][0]["id"] == key.as_str() && keys["myApiKeys"][0]["prefix"].is_string(),
        format!("MyApiKeys: {keys}"),
    );
    c.op(os, "RevokeApiKey", json!({ "id": key })).await;
    // Developer apps (ADR 0083): register, list, change and delete one.
    let app = c
        .id(
            os,
            "CreateApp",
            json!({ "input": { "name": "cov app", "scopes": ["sets.emotes"], "deviceSignIn": true, "redirectUris": ["https://app.example.com/callback"] } }),
            "/createApp/id",
        )
        .await;
    let apps = c.op(os, "MyApps", json!({})).await;
    c.check(
        apps["myApps"][0]["id"] == app.as_str()
            && apps["myApps"][0]["clientId"]
                .as_str()
                .is_some_and(|id| id.starts_with("cyex_app_")),
        format!("MyApps: {apps}"),
    );
    c.op(
        os,
        "UpdateApp",
        json!({ "id": app, "input": { "name": "cov app 2", "scopes": ["sets.emotes", "cosmetics.select"], "deviceSignIn": false, "redirectUris": ["https://app.example.com/callback"] } }),
    )
    .await;
    // The same app for staff (ADR 0100).
    let of = json!({ "id": app });
    let data = c
        .op(
            os,
            "DeveloperApps",
            json!({ "page": 1, "perPage": 50, "filter": { "search": "cov app" }, "sort": "NEWEST" }),
        )
        .await;
    c.check(
        data["developerApps"]["items"][0]["id"] == app.as_str(),
        format!("DeveloperApps: {data}"),
    );
    c.op(os, "DeveloperApp", of.clone()).await;
    c.op(os, "DeveloperAppStats", json!({ "id": app, "days": 30 }))
        .await;
    for scopes in [
        json!(["sets.emotes"]),
        json!(["sets.emotes", "cosmetics.select"]),
    ] {
        c.op(
            os,
            "SetDeveloperAppScopes",
            json!({ "id": app, "scopes": scopes }),
        )
        .await;
    }
    c.op(
        os,
        "RevokeDeveloperApp",
        json!({ "id": app, "reason": "contract" }),
    )
    .await;
    c.op(os, "RestoreDeveloperApp", of).await;
    c.op(os, "DeleteApp", json!({ "id": app })).await;
    let hook = c
        .id(
            os,
            "CreateWebhook",
            json!({ "platform": "TWITCH", "id": o.twitch_id, "input": { "url": "https://hooks.example.com/cyex", "events": ["SET_EMOTE_ADDED"] } }),
            "/createWebhook/webhook/id",
        )
        .await;
    c.op(
        os,
        "ChannelWebhooks",
        json!({ "platform": "TWITCH", "id": o.twitch_id }),
    )
    .await;
    c.op(
        os,
        "UpdateWebhook",
        json!({ "id": hook, "input": { "enabled": false, "events": ["SET_EMOTE_ADDED", "EMOTE_UPDATED"] } }),
    )
    .await;
    c.op(os, "TestWebhook", json!({ "id": hook })).await;
    c.op(os, "WebhookDeliveries", json!({ "id": hook })).await;
    c.op(os, "RotateWebhookSecret", json!({ "id": hook })).await;
    c.op(os, "DeleteWebhook", json!({ "id": hook })).await;
    c.op(os, "ProfileMine", json!({})).await;
    c.op(As::Nobody, "AccountSets", json!({ "accountId": tid }))
        .await;
    c.op(
        As::Nobody,
        "EmoteChannels",
        json!({ "id": e1, "limit": 10, "offset": 0 }),
    )
    .await;
    c.op(
        As::Nobody,
        "AccountActivity",
        json!({ "accountId": tid, "limit": 20, "filter": { "groups": null } }),
    )
    .await;
    c.op(
        As::Nobody,
        "EmoteActivity",
        json!({ "emoteId": e1, "limit": 20 }),
    )
    .await;
    c.op(
        As::Nobody,
        "EmoteChannelUses",
        json!({ "id": e1, "limit": 10, "offset": 0 }),
    )
    .await;
    c.op(
        As::Nobody,
        "EmoteLifecycle",
        json!({ "emoteId": e1, "limit": 20 }),
    )
    .await;
    // Deleted emotes in search are for staff with `emotes.view_deleted` (the owner holds it).
    c.op(
        os,
        "QuickSearch",
        json!({ "query": "cov", "includeDeleted": true }),
    )
    .await;
    c.op(
        os,
        "Search",
        json!({ "query": "cov", "includeDeleted": true }),
    )
    .await;
    c.op(
        As::Nobody,
        "ActivityTopActors",
        json!({ "accountId": tid, "filter": { "groups": null }, "limit": 5 }),
    )
    .await;
    c.op(
        As::Nobody,
        "ActivityTopActors",
        json!({ "emoteId": e1, "limit": 5 }),
    )
    .await;

    // Account editors, and the owner giving an emote to an account that trusts them with uploads
    // (editors can't ask for a transfer: ADR 0014, amendment 2026/11/22). ADR 0039: the owner here
    // holds `emotes.transfer` (the site owner holds every permission), so the move still happens.
    c.op(
        os,
        "AddAccountEditor",
        json!({ "input": { "accountId": f.tid(), "permissions": ["EMOTES", "SETS", "PROFILE"] } }),
    )
    .await;
    c.op(
        os,
        "UpdateAccountEditor",
        json!({ "accountId": f.tid(), "permissions": ["EMOTES", "SETS", "CHANNELS", "PROFILE", "EMOTE_UPLOAD"] }),
    )
    .await;
    c.op(os, "Editors", json!({})).await;
    c.op(os, "AccountEditors", json!({ "accountId": tid }))
        .await;
    c.op(fs, "EditorOf", json!({})).await;
    c.op(fs, "ProfileEdited", json!({})).await;
    c.op(fs, "EditableChannels", json!({})).await;
    c.op(
        os,
        "UpdateEmote",
        json!({ "id": e1, "input": { "tags": ["cov", "pog"], "zeroWidth": false } }),
    )
    .await;
    // The owner asks for the listing of an emote kept unlisted (ADR 0041, amendment 2).
    let data = c
        .op(os, "RequestEmoteListing", json!({ "id": e_kept }))
        .await;
    c.check(
        data["requestEmoteListing"]["approvals"]["listingRequested"] == true,
        format!("RequestEmoteListing: {data}"),
    );
    c.op(
        fs,
        "AddAccountEditor",
        json!({ "input": { "accountId": o.tid(), "permissions": ["EMOTE_UPLOAD"] } }),
    )
    .await;
    let data = c
        .op(
            os,
            "TransferEmote",
            json!({ "id": e3, "toAccountId": f.tid() }),
        )
        .await;
    c.check(
        data["transferEmote"]["owner"]["id"] == c.w.db.public(f.id).await.as_str(),
        format!("TransferEmote: the owner's emote moves at once: {data}"),
    );

    // Cosmetics (staff), and picking them.
    c.op(os, "CosmeticImage", json!({ "id": badge_image }))
        .await;
    // Its original is stored: making its files again is queued.
    let data = c
        .op(os, "RemakeCosmeticImage", json!({ "id": badge_image }))
        .await;
    c.check(
        data["remakeCosmeticImage"]["id"] == badge_image.as_str(),
        format!("RemakeCosmeticImage: the same picture: {data}"),
    );
    c.op(os, "StudioCosmeticImage", json!({ "id": paint_image }))
        .await;
    let badge = c
        .id(
            os,
            "CreateBadge",
            json!({ "input": { "name": "Cov badge", "tooltip": "Cov", "imageId": badge_image } }),
            "/createBadge/id",
        )
        .await;
    c.op(
        os,
        "UpdateBadge",
        json!({ "id": badge, "input": { "tooltip": "Cov badge", "requiresSubscription": false } }),
    )
    .await;
    c.op(
        os,
        "SetBadgeSiteName",
        json!({ "badgeId": badge, "siteName": "Coverage" }),
    )
    .await;
    let data = c.op(As::Nobody, "BadgeSiteNames", json!({})).await;
    c.check(
        data["badgeSiteNames"] == json!([{ "badgeId": badge, "siteName": "Coverage" }]),
        format!("BadgeSiteNames: the one that was set: {data}"),
    );
    let gradient = |name: &str| {
        json!({
            "name": name, "kind": "LINEAR_GRADIENT", "angle": 90, "repeat": false,
            "color": "#ff8800",
            "stops": [{ "at": 0.0, "color": "#ff8800" }, { "at": 1.0, "color": "#8800ff" }],
            "shadows": [{ "x": 0.0, "y": 1.0, "radius": 2.0, "color": "#00000080" }]
        })
    };
    let paint = c
        .id(
            os,
            "StudioCreatePaint",
            json!({ "input": gradient("Cov paint") }),
            "/createPaint/id",
        )
        .await;
    c.op(
        os,
        "StudioUpdatePaint",
        json!({ "id": paint, "input": gradient("Cov paint two") }),
    )
    .await;
    // Subscriber-only (ADR 0047): set on the admin paint inspector, and back off.
    for required in [true, false] {
        c.op(
            os,
            "SetCosmeticRequiresSubscription",
            json!({ "kind": "PAINT", "id": paint, "required": required }),
        )
        .await;
    }
    let image_paint = c
        .id(
            os,
            "StudioCreatePaint",
            json!({ "input": { "name": "Cov image paint", "kind": "IMAGE", "imageId": paint_image } }),
            "/createPaint/id",
        )
        .await;
    c.op(os, "StudioPaints", json!({})).await;
    // The paint generator's kept history (ADR 0077).
    c.op(
        os,
        "StudioSaveHistory",
        json!({ "history": r#"[{"seed":1}]"# }),
    )
    .await;
    c.op(os, "StudioHistory", json!({})).await;
    c.op(As::Nobody, "Cosmetics", json!({})).await;
    for (kind, id) in [("BADGE", &badge), ("PAINT", &paint)] {
        c.op(
            os,
            "GrantCosmetic",
            json!({ "input": { "accountId": tid, "kind": kind, "cosmeticId": id, "reason": "contract test" } }),
        )
        .await;
    }
    c.op(os, "MyCosmetics", json!({})).await;
    c.op(fs, "MyCosmetics", json!({ "accountId": tid })).await;
    // cyex deck cosmetics (ADR 0064): off here (no partner secret), so only availability reads.
    let data = c.op(os, "MyDeckCosmetics", json!({})).await;
    c.check(
        data["myDeckCosmetics"]["available"] == false,
        format!("MyDeckCosmetics without a partner secret: {data}"),
    );
    c.op(
        os,
        "PickDeckBadge",
        json!({ "twitchId": o.twitch_id, "badge": "founder" }),
    )
    .await;
    // A paint, then a badge: each operation sends one field, and the other pick stays.
    c.op(os, "SelectPaint", json!({ "paintId": paint })).await;
    let data = c.op(os, "SelectBadge", json!({ "badgeId": badge })).await;
    c.check(
        data["selectCosmetics"]["badgeId"] == badge.as_str()
            && data["selectCosmetics"]["paintId"] == paint.as_str(),
        format!("SelectBadge keeps the paint: {data}"),
    );
    let data = c.op(os, "SelectPaint", json!({ "paintId": paint })).await;
    c.check(
        data["selectCosmetics"]["badgeId"] == badge.as_str(),
        format!("SelectPaint keeps the badge: {data}"),
    );
    // Taking the font off needs no subscription (`subscribers_show_their_name_in_a_font` picks one).
    let data = c.op(os, "SelectFont", json!({ "fontId": null })).await;
    c.check(
        data["selectCosmetics"]["fontId"].is_null() && data["selectCosmetics"].is_object(),
        format!("SelectFont takes the font off: {data}"),
    );
    c.op(
        fs,
        "SelectBadge",
        json!({ "badgeId": badge, "ownerId": tid }),
    )
    .await;
    c.op(
        As::Nobody,
        "UserCosmetics",
        json!({ "platform": "TWITCH", "userIds": [OWNER] }),
    )
    .await;
    let data = c
        .op(
            As::Nobody,
            "CosmeticCollection",
            json!({ "accountId": tid }),
        )
        .await;
    c.check(
        data["cosmeticCollection"]["badges"].is_array(),
        format!("CosmeticCollection: {data}"),
    );
    c.op(
        As::Nobody,
        "AccountCosmetics",
        json!({ "accountIds": [tid] }),
    )
    .await;
    c.op(As::Nobody, "CosmeticCounts", json!({})).await;
    c.op(
        os,
        "Entitlements",
        json!({ "kind": "BADGE", "cosmeticId": badge, "page": 1, "perPage": 20 }),
    )
    .await;
    c.op(os, "EntitlementGraph", json!({ "accountId": tid }))
        .await;
    c.op(os, "EntitlementTopHolders", json!({ "limit": 5 }))
        .await;
    c.op(
        os,
        "EntitlementHolders",
        json!({ "kind": "BADGE", "id": badge }),
    )
    .await;
    c.op(
        os,
        "RevokeCosmetic",
        json!({ "accountId": tid, "kind": "PAINT", "cosmeticId": paint, "reason": "contract test" }),
    )
    .await;

    // Subscriber rewards (ADR 0050): a step, its preview, run, push and removal.
    let items = json!([{ "kind": "BADGE", "id": badge }, { "kind": "PAINT", "id": image_paint }]);
    c.op(
        os,
        "SubscriberRewardPreview",
        json!({ "minMonths": 6, "items": items }),
    )
    .await;
    let step = c
        .id(
            os,
            "CreateSubscriberReward",
            json!({ "input": { "minMonths": 6, "note": "contract", "items": items, "launch": "DRAFT" } }),
            "/createSubscriberReward/id",
        )
        .await;
    c.op(
        os,
        "UpdateSubscriberReward",
        json!({ "id": step, "input": { "minMonths": 3, "items": items, "launch": "NOW" } }),
    )
    .await;
    let data = c.op(os, "SubscriberRewards", json!({})).await;
    c.check(
        data["subscriberRewards"]["rewards"][0]["state"] == "LIVE",
        format!("SubscriberRewards: the step is live: {data}"),
    );
    // Kept off the hub's lists, then shown again.
    for hidden in [true, false] {
        c.op(
            os,
            "SetSubscriberRewardItemHidden",
            json!({ "rewardId": step, "kind": "BADGE", "cosmeticId": badge, "hidden": hidden }),
        )
        .await;
    }
    c.op(os, "RunSubscriberRewards", json!({})).await;
    // No worker here: the queued run is finished by hand so the push can queue its own.
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE subscriber_reward_runs SET state = 'done' WHERE state = 'queued'")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    c.op(os, "PushSubscriberReward", json!({ "id": step }))
        .await;
    c.op(os, "MySubscriberProgress", json!({})).await;
    c.op(os, "EndSubscriberReward", json!({ "id": step })).await;
    c.op(os, "DeleteSubscriberReward", json!({ "id": step }))
        .await;

    // Campaigns (ADR 0056, 0081): made, changed, offered, claimed and dismissed, removed.
    let campaign_input = |trial_days: i32| json!({ "name": "Contract campaign", "title": "Your first month is on us", "body": "Try a subscription free.", "trigger": "EMOTE_IMPORT", "trialDays": trial_days, "enabled": true });
    let campaign = c
        .id(
            os,
            "CreateCampaign",
            json!({ "input": campaign_input(30) }),
            "/createCampaign/id",
        )
        .await;
    c.op(
        os,
        "UpdateCampaign",
        json!({ "id": campaign, "input": campaign_input(14) }),
    )
    .await;
    c.op(os, "Campaigns", json!({})).await;
    c.op(vs, "MyCampaignOffers", json!({})).await;
    c.op(vs, "ClaimCampaignOffer", json!({ "campaignId": campaign }))
        .await;
    c.op(
        vs,
        "DismissCampaignOffer",
        json!({ "campaignId": campaign }),
    )
    .await;
    // Its trigger rules (ADR 0060): checked, imported, listed, switched and deleted.
    let rule = json!({ "version": 1, "id": "contract-rule", "name": "Contract rule",
        "event": "emotes.uploaded", "when": [{ "field": "uploads_total", "op": "gte", "value": 1 }],
        "gives": { "campaign": campaign }, "once_per_account": true, "enabled": false })
    .to_string();
    c.op(os, "CampaignRuleCatalog", json!({})).await;
    c.op(os, "ValidateCampaignRule", json!({ "json": rule }))
        .await;
    c.op(os, "ImportCampaignRule", json!({ "json": rule }))
        .await;
    c.op(os, "CampaignRules", json!({})).await;
    c.op(
        os,
        "SetCampaignRuleEnabled",
        json!({ "id": "contract-rule", "enabled": true }),
    )
    .await;
    c.op(os, "DeleteCampaignRule", json!({ "id": "contract-rule" }))
        .await;
    c.op(os, "DeleteCampaign", json!({ "id": campaign })).await;

    // The shop.
    let item_input = |name: &str| json!({ "name": name, "description": "A test item", "priceCents": 500, "currency": "EUR", "badgeIds": [badge], "paintIds": [], "visible": true, "sortOrder": 1 });
    let item = c
        .id(
            os,
            "CreateShopItem",
            json!({ "input": item_input("Cov item") }),
            "/createShopItem/id",
        )
        .await;
    c.op(
        os,
        "UpdateShopItem",
        json!({ "id": item, "input": item_input("Cov item two") }),
    )
    .await;
    c.op(fs, "ShopItems", json!({})).await;
    c.op(os, "ShopItems", json!({ "all": true })).await;
    c.op(fs, "ShopItem", json!({ "id": item })).await;
    c.op(
        os,
        "ShopCounts",
        json!({ "items": true, "orders": true, "codes": true }),
    )
    .await;
    c.op(fs, "MySubscription", json!({})).await;
    c.op(
        os,
        "AccountSubscriptionBilling",
        json!({ "accountId": tid }),
    )
    .await;
    // A subscription payment, as Polar's webhook leaves it (shop_flow tests that path).
    {
        let mut conn = w.db.conn().await;
        cyex_tv_db::polar_subscriptions::record_payment(
            &mut conn,
            cyex_tv_db::polar_subscriptions::NewPayment {
                provider: "polar",
                polar_order_id: "contract_order_1",
                polar_subscription_id: "contract_sub_1",
                account: f.id,
                amount_cents: 300,
                currency: "EUR",
                billing_reason: Some("subscription_create"),
                granted: true,
            },
        )
        .await
        .unwrap();
    }
    let data = c
        .op(
            os,
            "AccountSubscriptionPayments",
            json!({ "accountId": f.tid() }),
        )
        .await;
    c.check(
        data["accountSubscriptionPayments"][0]["polarOrderId"] == "contract_order_1",
        format!("AccountSubscriptionPayments: {data}"),
    );
    c.op(
        os,
        "RefundSubscriptionPayment",
        json!({ "polarOrderId": "contract_order_1", "reason": "contract test" }),
    )
    .await;
    let data = c
        .op(
            os,
            "GrantSubscription",
            json!({ "accountId": f.tid(), "days": 7, "reason": "contract test" }),
        )
        .await;
    c.check(
        data["grantSubscription"]["source"] == "staff",
        format!("GrantSubscription: {data}"),
    );
    c.op(
        fs,
        "StartSubscriptionCheckout",
        json!({ "plan": "MONTHLY" }),
    )
    .await;
    c.op(fs, "CancelSubscription", json!({})).await;
    c.op(fs, "ResumeSubscription", json!({})).await;
    c.op(fs, "ChangeSubscriptionPlan", json!({ "plan": "YEARLY" }))
        .await;
    c.op(fs, "KeepSubscriptionPlan", json!({})).await;
    c.op(fs, "MoveSubscription", json!({})).await;
    c.op(fs, "SubscriptionPortal", json!({})).await;
    // Subscription gifts (ADR 0053): the subscription page's reads, the checkout (refused
    // without Polar), and a gift Polar has taken payment for, which staff can see and refund
    // (the refund needs Polar: subscription_gifts_flow covers it against stubs).
    c.op(fs, "HubProgress", json!({})).await;
    c.op(fs, "MyReceivedGifts", json!({ "limit": 20 })).await;
    c.op(fs, "MySentGifts", json!({ "limit": 20 })).await;
    c.op(
        fs,
        "StartGiftCheckout",
        json!({ "recipientId": t.tid(), "kind": "MONTH", "anonymous": false }),
    )
    .await;
    let gift = {
        let mut conn = w.db.conn().await;
        let id = ids::new_id();
        subscription_gifts::insert(
            &mut conn,
            subscription_gifts::NewGift {
                provider: "polar",
                id,
                buyer: f.id,
                recipient: t.id,
                kind: subscription_gifts::Kind::Month,
                anonymous: true,
                product_id: "contract_gift_product",
                checkout_id: "contract_gift_checkout",
                checkout_url: None,
                checkout_expires_at: None,
                currency: Some("EUR"),
            },
        )
        .await
        .unwrap();
        subscription_gifts::settle(
            &mut conn,
            id,
            subscription_gifts::PAID,
            subscription_gifts::Paid {
                polar_order_id: "contract_gift_order_1",
                amount_cents: Some(399),
                currency: Some("EUR"),
            },
        )
        .await
        .unwrap();
        ids::to_text(id)
    };
    let data = c
        .op(
            os,
            "AccountSubscriptionGifts",
            json!({ "accountId": t.tid() }),
        )
        .await;
    c.check(
        data["accountSubscriptionGifts"][0]["id"] == gift.as_str()
            && data["accountSubscriptionGifts"][0]["anonymous"] == true
            && data["accountSubscriptionGifts"][0]["buyer"]["id"]
                == c.w.db.public(f.id).await.as_str(),
        format!("AccountSubscriptionGifts: staff see the buyer of an anonymous gift: {data}"),
    );
    c.op(
        os,
        "RefundSubscriptionGift",
        json!({ "giftId": gift, "reason": "contract test" }),
    )
    .await;
    c.op(fs, "StartCheckout", json!({ "itemId": item })).await;
    // A cart with a line for the buyer and a gift for t (ADR 0074), as the cart sheet sends it.
    let gift_lines = json!([{ "itemId": item }, { "itemId": item, "recipientId": t.tid() }]);
    c.op(fs, "StartCartCheckout", json!({ "lines": gift_lines }))
        .await;
    let data = c
        .op(fs, "CartGiftCheck", json!({ "lines": gift_lines }))
        .await;
    c.check(
        data["cartGiftCheck"].as_array().map(Vec::len) == Some(1)
            && data["cartGiftCheck"][0]["canReceive"] == true
            && data["cartGiftCheck"][0]["owned"] == false,
        format!("CartGiftCheck: one gift line, t can get it: {data}"),
    );
    c.op(
        fs,
        "StartCheckout",
        json!({ "itemId": item, "recipient": { "platform": "TWITCH", "login": t.login } }),
    )
    .await;
    // A paid order, as a provider's webhook leaves it (shop_flow tests that path).
    let order = if let Some(item_id) = ids::from_text(&item) {
        let mut conn = w.db.conn().await;
        let row = shop::get_item(&mut conn, item_id).await.unwrap().unwrap();
        let bundle = shop::item_bundles(&mut conn, &[item_id])
            .await
            .unwrap()
            .remove(&item_id)
            .unwrap_or_default();
        let order = shop::create_order(&mut conn, f.id, f.id, &row, &bundle)
            .await
            .unwrap();
        shop::mark_paid(&mut conn, order.id, Some(500), Some("EUR"))
            .await
            .unwrap();
        ids::to_text(order.id)
    } else {
        String::new()
    };
    c.op(fs, "Order", json!({ "id": order })).await;
    c.op(fs, "MyOrders", json!({ "page": 1, "perPage": 20 }))
        .await;
    c.op(
        os,
        "AdminOrders",
        json!({ "status": "PAID", "itemId": item, "page": 1, "perPage": 20 }),
    )
    .await;
    c.op(
        os,
        "OrderTopBuyers",
        json!({ "status": "PAID", "itemId": item, "limit": 5 }),
    )
    .await;
    c.op(
        os,
        "RefundOrderLine",
        json!({ "orderId": order, "lineId": order, "reason": "contract test" }),
    )
    .await;
    c.op(
        os,
        "RefundOrder",
        json!({ "id": order, "reason": "contract test" }),
    )
    .await;
    let data = c
        .op(
            os,
            "CreateCodeBatch",
            json!({ "input": { "name": "Cov codes", "prefix": "COV", "count": 2, "usesPerCode": 1, "itemId": item } }),
        )
        .await;
    let batch = data["createCodeBatch"]["batch"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let code = data["createCodeBatch"]["codes"][0]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    c.check(
        !batch.is_empty() && !code.is_empty(),
        format!("CreateCodeBatch: {data}"),
    );
    c.op(os, "CodeBatches", json!({ "page": 1, "perPage": 20 }))
        .await;
    c.op(ts, "RedeemCode", json!({ "code": code })).await;
    // The generator's reads and per-code revoke (ADR 0047).
    c.op(os, "CodeBatch", json!({ "id": batch })).await;
    let code_id = c
        .id(
            os,
            "RedeemCodes",
            json!({ "batchId": batch, "page": 1, "perPage": 50 }),
            "/redeemCodes/items/1/id",
        )
        .await;
    // Generated codes are sealed with the server key, so codes.reveal shows them (ADR 0059).
    let data = c
        .op(
            os,
            "RevealRedeemCodes",
            json!({ "batchId": batch, "page": 1, "perPage": 50 }),
        )
        .await;
    c.check(
        data["revealRedeemCodes"]["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|i| i["code"] == code.as_str())),
        format!("RevealRedeemCodes: {data}"),
    );
    c.op(
        os,
        "SetRedeemCodeDisabled",
        json!({ "id": code_id, "disabled": true }),
    )
    .await;
    let data = c
        .op(
            os,
            "CodeRedemptions",
            json!({ "batchId": batch, "page": 1, "perPage": 50 }),
        )
        .await;
    c.check(
        data["codeRedemptions"]["total"] == 1,
        format!("CodeRedemptions: {data}"),
    );
    c.op(os, "DisableCodeBatch", json!({ "id": batch })).await;
    c.op(os, "EnableCodeBatch", json!({ "id": batch })).await;
    c.op(os, "DisableCodeBatch", json!({ "id": batch })).await;
    c.op(os, "DeleteCodeBatch", json!({ "id": batch })).await;

    // Events and event sets (ADR 0044): made, filled, published, granted, claimed, revoked.
    let from = (chrono::Utc::now() - chrono::Duration::hours(1)).to_rfc3339();
    let until = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    let data = c
        .op(
            os,
            "CreateEvent",
            json!({ "input": { "title": "Cov event", "slug": "cov-event", "claimFrom": from, "claimUntil": until } }),
        )
        .await;
    let event = data["createEvent"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let event_set = data["createEvent"]["set"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    c.check(
        !event.is_empty() && !event_set.is_empty(),
        format!("CreateEvent: {data}"),
    );
    c.op(
        os,
        "AddSetEmote",
        json!({ "setId": event_set, "emoteId": e3 }),
    )
    .await;
    c.op(
        os,
        "UpdateEvent",
        json!({ "id": event, "input": { "state": "LIVE", "description": "Contract test" } }),
    )
    .await;
    c.op(os, "AdminEvents", json!({ "state": "LIVE" })).await;
    c.op(os, "AdminEvent", json!({ "slug": event })).await;
    c.op(
        os,
        "GrantEventSet",
        json!({ "eventId": event, "accountId": f.tid(), "reason": "contract test" }),
    )
    .await;
    let data = c
        .op(
            os,
            "GrantEventSetList",
            json!({ "eventId": event, "input": { "platform": "TWITCH", "users": [t.login.clone(), "nobody-cov"] } }),
        )
        .await;
    c.check(
        data["grantEventSetList"]["granted"] == json!([t.login.clone()]),
        format!("GrantEventSetList: {data}"),
    );
    c.op(
        os,
        "EventHolders",
        json!({ "eventId": event, "search": "user", "page": 1, "perPage": 20 }),
    )
    .await;
    c.op(os, "ClaimEvent", json!({ "eventId": event })).await;
    let data = c.op(ts, "EventPage", json!({ "slug": "cov-event" })).await;
    c.check(
        data["event"]["held"] == json!(true),
        format!("EventPage: the list grant shows as held: {data}"),
    );
    let data = c
        .op(ts, "AccountEventSets", json!({ "accountId": t.tid() }))
        .await;
    c.check(
        data["accountEventSets"][0]["event"]["slug"] == "cov-event",
        format!("AccountEventSets: {data}"),
    );
    c.op(
        os,
        "RevokeEventSet",
        json!({ "eventId": event, "accountId": f.tid(), "reason": "contract test" }),
    )
    .await;
    let data = c
        .op(
            os,
            "RevokeEventEverything",
            json!({ "eventId": event, "accountId": t.tid(), "reason": "contract test" }),
        )
        .await;
    c.check(
        data["revokeEventEverything"]["set"] == json!(true),
        format!("RevokeEventEverything: {data}"),
    );
    // Event gift goals (ADR 0053): made, changed, read in public and own progress, removed.
    let goal_input = |needed: u32| {
        json!({ "giftsNeeded": needed, "countsFrom": from, "countsUntil": until, "note": "contract",
                "items": [{ "kind": "BADGE", "id": badge }] })
    };
    let goal = c
        .id(
            os,
            "CreateEventGiftGoal",
            json!({ "eventId": event, "input": goal_input(3) }),
            "/createEventGiftGoal/id",
        )
        .await;
    c.op(
        os,
        "UpdateEventGiftGoal",
        json!({ "id": goal, "input": goal_input(4) }),
    )
    .await;
    let data = c
        .op(os, "EventGiftGoals", json!({ "eventId": event }))
        .await;
    c.check(
        data["eventGiftGoals"][0]["giftsNeeded"] == 4,
        format!("EventGiftGoals: {data}"),
    );
    let data = c.op(ts, "EventPage", json!({ "slug": "cov-event" })).await;
    c.check(
        data["event"]["giftGoals"][0]["cosmetics"][0]["kind"] == "BADGE",
        format!("EventPage: the goal shows its cosmetics: {data}"),
    );
    let data = c
        .op(ts, "MyEventGiftProgress", json!({ "eventId": event }))
        .await;
    c.check(
        data["myEventGiftProgress"]["goals"][0]["reached"] == json!(false),
        format!("MyEventGiftProgress: {data}"),
    );
    c.op(os, "DeleteEventGiftGoal", json!({ "id": goal })).await;
    let draft = c
        .id(
            os,
            "CreateEvent",
            json!({ "input": { "title": "Cov draft", "slug": "cov-draft" } }),
            "/createEvent/id",
        )
        .await;
    c.op(os, "DeleteEvent", json!({ "id": draft })).await;

    // Switchable global sets (ADR 0045).
    let data = c.op(os, "GlobalSets", json!({})).await;
    let first_global = data["globalSets"]["activeId"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let winter = c
        .id(
            os,
            "CreateGlobalSet",
            json!({ "name": "Cov winter", "copyFrom": first_global }),
            "/createGlobalSet/id",
        )
        .await;
    c.op(os, "SetActiveGlobalSet", json!({ "id": winter }))
        .await;
    c.op(
        os,
        "ScheduleGlobalSet",
        json!({
            "id": first_global,
            "startsAt": (chrono::Utc::now() + chrono::Duration::days(1)).to_rfc3339(),
            "endsAt": (chrono::Utc::now() + chrono::Duration::days(2)).to_rfc3339(),
        }),
    )
    .await;
    c.op(os, "CancelGlobalSetSchedule", json!({})).await;
    c.op(os, "SetActiveGlobalSet", json!({ "id": first_global }))
        .await;

    // Review and reports.
    c.op(
        os,
        "ReviewQueue",
        json!({ "page": 1, "perPage": 20, "filter": { "search": "cov", "descending": true } }),
    )
    .await;
    c.op(
        os,
        "ReviewQueueFacets",
        json!({ "filter": { "search": "cov", "region": "EUROPE", "script": "LATIN" } }),
    )
    .await;
    c.op(
        As::Nobody,
        "ReviewUploaderNames",
        json!({ "accountIds": [tid] }),
    )
    .await;
    c.op(
        os,
        "ReviewTopUploaders",
        json!({ "filter": { "tab": "PUBLIC", "search": "cov" }, "limit": 5 }),
    )
    .await;
    c.op(
        os,
        "AdminCounts",
        json!({ "review": true, "reports": true, "personal": true, "bugs": true, "screens": true }),
    )
    .await;

    // Staff planner. Delete the specific revision returned by the create operation.
    let created = c.op(os, "SavePlannerTask", json!({"input": {
        "title":"Coverage task", "notes":"", "status":"doing", "milestone":"Spring", "assigneeName":""
    }})).await;
    let task = &created["savePlannerTask"][0];
    let listed = c.op(os, "PlannerTasks", json!({})).await;
    c.check(
        task["id"].is_string() && listed["plannerTasks"][0]["id"] == task["id"],
        format!("PlannerTasks: {listed}"),
    );
    c.op(
        os,
        "DeletePlannerTask",
        json!({"id":task["id"], "revision":task["revision"]}),
    )
    .await;

    // Bug reports (ADR 0062): filed from the header, worked through on /admin/bugs.
    let bug = c
        .id(
            ts,
            "ReportBug",
            json!({ "input": { "summary": "The save button is gone", "details": "Clicked it.", "page": "/emotes?q=cov", "client": "test, 1920x1080, dark, mouse" } }),
            "/reportBug/id",
        )
        .await;
    let data = c
        .op(
            os,
            "BugReports",
            json!({ "page": 1, "perPage": 30, "filter": { "statuses": ["OPEN"] } }),
        )
        .await;
    c.check(
        data["bugReports"]["items"][0]["id"] == bug.as_str(),
        format!("BugReports: {data}"),
    );
    c.op(os, "BugReport", json!({ "id": bug })).await;
    c.op(os, "BugReportCounts", json!({})).await;
    c.op(os, "BugAssignees", json!({})).await;
    let data = c
        .op(
            os,
            "UpdateBugReport",
            json!({ "id": bug, "input": { "status": "IN_PROGRESS", "priority": "HIGH" } }),
        )
        .await;
    c.check(
        data["updateBugReport"]["status"] == "IN_PROGRESS",
        format!("UpdateBugReport: {data}"),
    );
    // Seasonal emotes (ADR 0063): the account of `t` is old enough to suggest; its emotes are
    // 16 bits from the original's picture (a score of 75: one moderator decides). The owner
    // holds `seasonal.review` and `seasons.manage` and made none of the links.
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE accounts SET created_at = now() - interval '30 days' WHERE id = $1")
            .bind(t.id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let s_orig = emote_with_file(&w, &o, "covSeasonOrig", 101, 0).await;
    let s_v1 = emote_with_file(&w, &t, "covSeasonOne", 102, 0xFFFF).await;
    let s_v2 = emote_with_file(&w, &t, "covSeasonTwo", 103, 0xFFFF).await;
    let s_v3 = emote_with_file(&w, &t, "covSeasonThree", 104, 0xFFFF).await;
    let s_copy = emote(&w, &o, "covSeasonCopy", EmoteState::Approved).await;
    let s_fam_a = emote(&w, &o, "covSeasonFamA", EmoteState::Approved).await;
    let s_fam_b = emote(&w, &o, "covSeasonFamB", EmoteState::Approved).await;
    let data = c.op(As::Nobody, "SignInPlatforms", json!({})).await;
    c.check(
        data["signInPlatforms"].is_array(),
        format!("SignInPlatforms: {data}"),
    );
    c.op(As::Nobody, "Seasons", json!({ "includeRetired": false }))
        .await;
    c.op(os, "Seasons", json!({ "includeRetired": true })).await;
    let data = c
        .op(
            As::Nobody,
            "EmoteModifiers",
            json!({ "ids": [e1], "perPage": 3 }),
        )
        .await;
    c.check(
        data["emoteModifiers"]
            .as_array()
            .is_some_and(|m| !m.is_empty()),
        format!("EmoteModifiers: {data}"),
    );
    let data = c.op(ts, "SeasonalPermit", json!({})).await;
    c.check(
        data["seasonalPermit"]["allowed"] == true,
        format!("SeasonalPermit: {data}"),
    );
    let link = c
        .id(
            ts,
            "SuggestSeasonalVersion",
            json!({ "input": { "versionId": s_v1, "originalId": s_orig, "season": "christmas" } }),
            "/suggestSeasonalVersion/id",
        )
        .await;
    let link_reject = c
        .id(
            ts,
            "SuggestSeasonalVersion",
            json!({ "input": { "versionId": s_v2, "originalId": s_orig, "season": "halloween" } }),
            "/suggestSeasonalVersion/id",
        )
        .await;
    let link_change = c
        .id(
            ts,
            "SuggestSeasonalVersion",
            json!({ "input": { "versionId": s_v3, "originalId": s_orig, "season": "christmas" } }),
            "/suggestSeasonalVersion/id",
        )
        .await;
    c.op(
        os,
        "SeasonalQueue",
        json!({ "section": "PENDING", "page": 1, "perPage": 20 }),
    )
    .await;
    c.op(os, "SeasonalLink", json!({ "id": link })).await;
    c.op(os, "SeasonalCounts", json!({})).await;
    let data = c.op(os, "ApproveSeasonalLink", json!({ "id": link })).await;
    c.check(
        data["approveSeasonalLink"]["state"] == "APPROVED",
        format!("ApproveSeasonalLink: {data}"),
    );
    c.op(
        os,
        "RejectSeasonalLink",
        json!({ "id": link_reject, "reason": "Not a version." }),
    )
    .await;
    c.op(
        os,
        "UpdateSeasonalLink",
        json!({ "id": link_change, "input": { "season": "halloween" } }),
    )
    .await;
    let data = c
        .op(As::Nobody, "EmoteSeasonal", json!({ "id": s_orig }))
        .await;
    c.check(
        data["emoteSeasonal"]["versions"][0]["emote"]["id"] == s_v1.as_str(),
        format!("EmoteSeasonal: {data}"),
    );
    c.op(
        fs,
        "ReportSeasonalLink",
        json!({ "id": link, "reason": "This one is not seasonal." }),
    )
    .await;
    c.op(os, "KeepSeasonalLink", json!({ "id": link })).await;
    c.op(os, "EmoteFamily", json!({ "emoteId": s_orig })).await;
    c.op(os, "EmoteFamilySuggestions", json!({ "emoteId": s_orig }))
        .await;
    c.op(
        os,
        "AddEmoteFamilyMember",
        json!({ "emoteId": s_orig, "memberId": s_copy }),
    )
    .await;
    c.op(os, "RemoveEmoteFamilyMember", json!({ "emoteId": s_copy }))
        .await;
    c.op(
        os,
        "AddEmoteFamilyMember",
        json!({ "emoteId": s_fam_a, "memberId": s_fam_b }),
    )
    .await;
    c.op(
        os,
        "MergeEmoteFamilies",
        json!({ "intoEmoteId": s_orig, "fromEmoteId": s_fam_a }),
    )
    .await;
    let season = c
        .id(
            os,
            "CreateSeason",
            json!({ "input": { "key": "covseason", "name": "Contract season", "defaultStart": "03-01", "defaultEnd": "03-05" } }),
            "/createSeason/id",
        )
        .await;
    c.op(
        os,
        "UpdateSeason",
        json!({ "id": season, "input": { "name": "Contract season 2" } }),
    )
    .await;
    c.op(
        os,
        "SetSeasonYear",
        json!({ "id": season, "year": 2027, "startsOn": "2027-03-01", "endsOn": "2027-03-08" }),
    )
    .await;
    c.op(os, "ClearSeasonYear", json!({ "id": season, "year": 2027 }))
        .await;
    c.op(os, "DeleteSeason", json!({ "id": season })).await;
    let note = c
        .id(
            os,
            "AddEmoteNote",
            json!({ "emoteId": uploaded, "body": "Looks fine." }),
            "/addEmoteNote/id",
        )
        .await;
    c.op(os, "EmoteNotes", json!({ "emoteId": uploaded })).await;
    c.op(os, "DeleteEmoteNote", json!({ "id": note })).await;
    let data = c
        .op(
            os,
            "Approve",
            json!({ "id": uploaded, "visibility": "PUBLIC" }),
        )
        .await;
    c.check(
        data["approveEmote"]["state"] == "APPROVED",
        format!("Approve: {data}"),
    );
    c.op(os, "EmoteHistory", json!({ "emoteId": uploaded }))
        .await;
    let data = c
        .op(
            os,
            "ReviewEmotes",
            json!({ "ids": [e_reject], "verdict": "DELETE", "reason": "Not for this site." }),
        )
        .await;
    c.check(
        data["reviewEmotes"]["done"] == json!([e_reject]),
        format!("ReviewEmotes, delete: {data}"),
    );
    let report = c
        .id(
            fs,
            "ReportEmote",
            json!({ "id": e_report, "reason": "This one is not okay." }),
            "/reportEmote/id",
        )
        .await;
    c.op(os, "ReportQueue", json!({ "page": 1, "perPage": 20 }))
        .await;
    c.op(
        os,
        "ResolveReport",
        json!({ "id": report, "action": "DISMISS", "note": "Fine." }),
    )
    .await;

    // Many at once, possible duplicates, the ready reasons, pasted logins, the same-file check.
    let e_batch = emote(&w, &o, "covBatch", EmoteState::Pending).await;
    let data = c
        .op(
            os,
            "ReviewEmotes",
            json!({ "ids": [e_batch], "verdict": "APPROVE", "visibility": "UNLISTED" }),
        )
        .await;
    c.check(
        data["reviewEmotes"]["done"] == json!([e_batch]),
        format!("ReviewEmotes: {data}"),
    );
    c.op(os, "EmoteDuplicates", json!({ "emoteId": e_batch }))
        .await;
    // ADR 0039: both approvals of a pending upload in one call (the queues), then a decision taken
    // back on an approved one (`onlyPending: false`, the edit dialog).
    let e_approvals = emote(&w, &o, "covApprovals", EmoteState::Pending).await;
    let data = c
        .op(
            os,
            "ReviewApprovals",
            json!({ "ids": [e_approvals], "input": { "publicListing": "APPROVE", "personalUse": "APPROVE" } }),
        )
        .await;
    c.check(
        data["reviewApprovals"]["done"] == json!([e_approvals]),
        format!("ReviewApprovals: {data}"),
    );
    let data = c
        .op(
            os,
            "EmoteReviewApprovals",
            json!({ "ids": [e_approvals], "input": { "publicListing": "DENY", "reason": "Not for the listings.", "onlyPending": false } }),
        )
        .await;
    c.check(
        data["reviewApprovals"]["done"] == json!([e_approvals]),
        format!("EmoteReviewApprovals: {data}"),
    );
    // An undone approval goes back last; flags changed after review (ADR 0024).
    let e_requeue = emote(&w, &o, "covRequeue", EmoteState::Pending).await;
    let data = c
        .op(os, "RequeueEmotes", json!({ "ids": [e_requeue] }))
        .await;
    c.check(
        data["requeueEmotes"]["done"] == json!([e_requeue]),
        format!("RequeueEmotes: {data}"),
    );
    let data = c
        .op(
            os,
            "SetEmoteFlags",
            json!({ "id": e_batch, "input": { "visibility": "PUBLIC", "zeroWidth": true } }),
        )
        .await;
    c.check(
        data["setEmoteFlags"]["visibility"] == "PUBLIC"
            && data["setEmoteFlags"]["flags"]["zeroWidth"] == true,
        format!("SetEmoteFlags: {data}"),
    );
    let data = c.op(os, "ReviewReasons", json!({})).await;
    c.check(
        data["reviewReasons"]
            .as_array()
            .is_some_and(|r| r.len() == 7),
        format!("ReviewReasons: {data}"),
    );
    c.op(
        os,
        "SetReviewReasons",
        json!({ "reasons": ["Blurry", "Not an emote"] }),
    )
    .await;
    let data = c.op(As::Nobody, "StandingRules", json!({})).await;
    c.check(
        data["standingSettings"]["threshold"] == 100,
        format!("StandingRules: {data}"),
    );
    let data = c.op(os, "StandingSettings", json!({})).await;
    let defaults = data["standingSettingsDefaults"].clone();
    c.check(
        defaults["threshold"] == 100,
        format!("StandingSettings: {data}"),
    );
    // Saving the defaults again changes nothing, so later operations keep today's numbers.
    let data = c
        .op(os, "SetStandingSettings", json!({ "input": defaults }))
        .await;
    c.check(
        data["setStandingSettings"]["threshold"] == 100,
        format!("SetStandingSettings: {data}"),
    );
    let data = c.op(As::Nobody, "EmoteSlotRules", json!({})).await;
    c.check(
        data["emoteSlotSettings"]["base"] == 1000,
        format!("EmoteSlotRules: {data}"),
    );
    let data = c.op(os, "EmoteSlotSettings", json!({})).await;
    c.check(
        data["emoteSlotSettings"]["max"] == 2500,
        format!("EmoteSlotSettings: {data}"),
    );
    // The same numbers again: nothing to raise, and later operations keep today's.
    let slots = json!({ "input": { "base": 1000, "step": 50, "max": 2500 } });
    let data = c.op(os, "EmoteSlotPreview", slots.clone()).await;
    c.check(
        data["emoteSlotPreview"]["sets"] == 0,
        format!("EmoteSlotPreview: {data}"),
    );
    let data = c.op(os, "SetEmoteSlotSettings", slots).await;
    c.check(
        data["setEmoteSlotSettings"]["settings"]["step"] == 50,
        format!("SetEmoteSlotSettings: {data}"),
    );
    let data = c.op(As::Nobody, "NameRules", json!({})).await;
    c.check(
        data["nameRules"]["scripts"][0]["id"] == "latin"
            && data["nameRules"]["scripts"][0]["enabled"] == true,
        format!("NameRules: {data}"),
    );
    // Saving no switched off scripts changes nothing, so later names keep passing.
    let data = c.op(os, "SetNameScripts", json!({ "blocked": [] })).await;
    c.check(
        data["setNameScripts"]["symbols"] == "_-.:;!?'()<>=+*&#^~",
        format!("SetNameScripts: {data}"),
    );
    // The shop's pause and banner (ADR 0076): paused and resumed again, so checkouts above and
    // below keep their answers; a banner set, seen by everyone, then removed.
    let data = c.op(os, "SetShopPaused", json!({ "paused": true })).await;
    c.check(
        data["setShopPaused"]["paused"] == true,
        format!("SetShopPaused: {data}"),
    );
    let data = c.op(As::Nobody, "ShopStatus", json!({})).await;
    c.check(
        data["shopStatus"]["paused"] == true,
        format!("ShopStatus: {data}"),
    );
    c.op(os, "SetShopPaused", json!({ "paused": false })).await;
    let data = c
        .op(
            os,
            "SetShopBanner",
            json!({ "input": { "text": "A test banner", "linkUrl": "/shop", "tone": "WARNING" } }),
        )
        .await;
    c.check(
        data["setShopBanner"]["bannerLive"] == true
            && data["setShopBanner"]["banner"]["version"] == 1,
        format!("SetShopBanner: {data}"),
    );
    let data = c.op(As::Nobody, "ShopStatus", json!({})).await;
    c.check(
        data["shopStatus"]["banner"]["text"] == "A test banner",
        format!("ShopStatus: {data}"),
    );
    let data = c.op(os, "ShopSettings", json!({})).await;
    c.check(
        data["shopSettings"]["paused"] == false
            && data["shopSettings"]["updatedBy"]["id"].is_string(),
        format!("ShopSettings: {data}"),
    );
    c.op(os, "SetShopBanner", json!({ "input": null })).await;
    // Site statistics (ADR 0072): the page and its money, before the worker's first count.
    let data = c.op(os, "SiteStats", json!({ "days": 7 })).await;
    c.check(
        data["siteStats"]["days"]
            .as_array()
            .is_some_and(|d| d.len() == 7)
            && data["siteStats"]["previousDays"]
                .as_array()
                .is_some_and(|d| d.len() == 7),
        format!("SiteStats: {data}"),
    );
    let data = c.op(os, "SiteMoneyStats", json!({ "days": 7 })).await;
    c.check(
        data["siteMoneyStats"]["days"]
            .as_array()
            .is_some_and(|d| d.len() == 7),
        format!("SiteMoneyStats: {data}"),
    );
    let data = c.op(os, "SiteInsights", json!({ "days": 7 })).await;
    c.check(
        data["siteInsights"]["days"]
            .as_array()
            .is_some_and(|d| d.len() == 7)
            && data["siteInsights"]["previousDays"]
                .as_array()
                .is_some_and(|d| d.len() == 7)
            && data["siteInsights"]["zeroSearches"].is_array()
            && data["siteInsights"]["badges"].is_array(),
        format!("SiteInsights: {data}"),
    );
    // The visit beacon the site's layout sends: always 204, counted or not.
    let r = w.post_empty(ts, "/v1/visit").await;
    c.check(
        r.status == StatusCode::NO_CONTENT,
        format!("POST /v1/visit: {} {}", r.status, r.body),
    );
    let e_report2 = emote(&w, &t, "covWorse", EmoteState::Approved).await;
    let report2 = c
        .id(
            fs,
            "ReportEmote",
            json!({ "id": e_report2, "reason": "This one too." }),
            "/reportEmote/id",
        )
        .await;
    let data = c
        .op(
            os,
            "DismissReports",
            json!({ "ids": [report2], "note": "Fine." }),
        )
        .await;
    c.check(
        data["dismissReports"]["done"] == json!([report2]),
        format!("DismissReports: {data}"),
    );
    // A takedown blocks the emote's file, and staff can take it off the list again.
    let e_blocked = emote_with_file(&w, &t, "covBlocked", 105, 0x5555).await;
    let report3 = c
        .id(
            fs,
            "ReportEmote",
            json!({ "id": e_blocked, "reason": "This one is mine." }),
            "/reportEmote/id",
        )
        .await;
    c.op(
        os,
        "ResolveReport",
        json!({ "id": report3, "action": "TAKE_DOWN", "note": "Theirs." }),
    )
    .await;
    let of_file = json!({ "sha256": "69".repeat(32), "page": 1, "perPage": 50 });
    let block = c
        .id(
            os,
            "BlockedEmoteFiles",
            of_file,
            "/blockedEmoteFiles/items/0/id",
        )
        .await;
    let data = c
        .op(
            os,
            "LiftEmoteFileBlock",
            json!({ "id": block, "reason": "A mistake." }),
        )
        .await;
    c.check(
        data["liftEmoteFileBlock"] == true,
        format!("LiftEmoteFileBlock: {data}"),
    );
    let data = c
        .op(
            os,
            "AccountsByLogin",
            json!({ "logins": ["kickowner", "nobody_here"] }),
        )
        .await;
    c.check(
        data["accountsByLogin"][1]["problem"] == "not_found",
        format!("AccountsByLogin: {data}"),
    );
    c.op(
        fs,
        "EmotesWithSameFile",
        json!({ "sha256": "00".repeat(32) }),
    )
    .await;

    // Staff pages about an account.
    let ttid = t.tid();
    c.op(os, "AdminAccount", json!({ "accountId": ttid })).await;
    // Uploader karma (ADR 0041): anyone reads it (amendment 2), staff reset it.
    c.op(os, "AccountKarma", json!({ "accountId": ttid })).await;
    c.op(os, "ResetAccountKarma", json!({ "accountId": ttid }))
        .await;
    c.op(ts, "MyKarma", json!({})).await;
    c.op(ts, "MyKarmaHistory", json!({ "first": 20 })).await;
    c.op(
        os,
        "AccountKarmaHistory",
        json!({ "accountId": ttid, "first": 20 }),
    )
    .await;
    // Instant approval (amendment 2): staff read the flag, turn it on and off again.
    c.op(os, "AccountInstantApproval", json!({ "accountId": ttid }))
        .await;
    c.op(
        os,
        "SetInstantApproval",
        json!({ "accountId": ttid, "enabled": true }),
    )
    .await;
    c.op(
        os,
        "SetInstantApproval",
        json!({ "accountId": ttid, "enabled": false }),
    )
    .await;
    // All cosmetics: staff read the flag, turn it on and off again.
    c.op(os, "AccountAllCosmetics", json!({ "accountId": ttid }))
        .await;
    c.op(
        os,
        "SetAllCosmetics",
        json!({ "accountId": ttid, "enabled": true }),
    )
    .await;
    c.op(
        os,
        "SetAllCosmetics",
        json!({ "accountId": ttid, "enabled": false }),
    )
    .await;
    c.op(
        os,
        "UserDetails",
        json!({ "accountId": ttid, "status": true, "roles": true }),
    )
    .await;
    c.op(
        os,
        "AccountEmotes",
        json!({ "accountId": ttid, "page": 1, "perPage": 20 }),
    )
    .await;
    c.op(os, "AccountReports", json!({ "accountId": ttid }))
        .await;
    c.op(os, "AccountRoles", json!({ "accountId": ttid })).await;
    let decided = c
        .op(os, "AccountPermissions", json!({ "accountId": ttid }))
        .await;
    c.check(
        decided["accountPermissions"].as_array().is_some_and(|l| {
            l.iter()
                .any(|d| d["permission"] == "emotes.upload" && d["granted"] == true)
        }),
        "AccountPermissions: the User role allows emotes.upload",
    );
    let staff_note = c
        .id(
            os,
            "AddStaffNote",
            json!({ "accountId": ttid, "body": "A note from a test." }),
            "/addStaffNote/id",
        )
        .await;
    c.op(os, "StaffNotes", json!({ "accountId": ttid })).await;
    c.op(os, "DeleteStaffNote", json!({ "id": staff_note }))
        .await;
    c.op(os, "AccountSessions", json!({ "accountId": ttid }))
        .await;
    c.op(os, "AccountSubscriptions", json!({ "accountId": ttid }))
        .await;
    c.op(
        os,
        "PlaceRestriction",
        json!({ "accountId": ttid, "input": { "kind": "TICKETS", "reason": "A test." } }),
    )
    .await;
    c.op(os, "AccountRestrictions", json!({ "accountId": ttid }))
        .await;
    c.op(
        os,
        "LiftRestriction",
        json!({ "accountId": ttid, "kind": "TICKETS", "reason": "Done." }),
    )
    .await;

    // Roles.
    let data = c.op(os, "Roles", json!({})).await;
    let perm = data["permissions"][0]
        .as_str()
        .unwrap_or("emotes.review")
        .to_owned();
    c.op(os, "AllRoles", json!({})).await;
    let role = c
        .id(
            os,
            "CreateRole",
            json!({ "input": { "name": "Cov role", "description": "From a test", "position": 5, "permissions": [perm], "public": false } }),
            "/createRole/id",
        )
        .await;
    c.op(
        os,
        "UpdateRole",
        json!({ "id": role, "input": { "description": "", "public": true, "invisible": true, "denies": ["reports.file"] } }),
    )
    .await;
    c.op(os, "LimitDefaults", json!({})).await;
    c.op(
        os,
        "SetRoleLimits",
        json!({ "id": role, "limits": [{ "key": "pending_emotes", "value": 40 }] }),
    )
    .await;
    c.op(os, "RoleLimits", json!({ "id": role })).await;
    for locked in [true, false] {
        c.op(os, "SetRoleLocked", json!({ "id": role, "locked": locked }))
            .await;
    }
    c.op(os, "UploadQuota", json!({ "ownerId": null })).await;
    c.op(
        os,
        "AssignRole",
        json!({ "accountId": ttid, "roleId": role }),
    )
    .await;
    c.op(
        os,
        "UnassignRole",
        json!({ "accountId": ttid, "roleId": role }),
    )
    .await;
    c.op(os, "DeleteRole", json!({ "id": role })).await;
    c.op(os, "StartAvifBackfill", json!({})).await;
    c.op(
        os,
        "Audit",
        json!({ "targetKind": "account", "targetId": ttid, "limit": 20 }),
    )
    .await;
    c.op(os, "Audit", json!({ "limit": 20 })).await;
    c.op(
        os,
        "AuditTopPeople",
        json!({ "by": "TARGET", "targetKind": "account", "limit": 5 }),
    )
    .await;

    // The site announcement.
    let announcement = c
        .id(
            os,
            "CreateAnnouncement",
            json!({ "input": { "kind": "CAMPAIGN", "text": "Contract test", "linkUrl": "/shop", "linkLabel": "Shop", "types": ["BANNER", "POPUP", "INBOX"], "title": "Contract title", "details": "Contract details" } }),
            "/createAnnouncement/id",
        )
        .await;
    c.op(
        os,
        "UpdateAnnouncement",
        json!({ "id": announcement, "input": { "kind": "INFO", "text": "Contract test two", "types": ["BANNER", "POPUP", "INBOX"], "title": "Contract title two" } }),
    )
    .await;
    c.op(As::Nobody, "ActiveAnnouncement", json!({})).await;
    c.op(As::Nobody, "ActivePopups", json!({})).await;
    c.op(As::Nobody, "PublicLimits", json!({})).await;
    c.op(os, "Announcements", json!({})).await;
    c.op(os, "EndAnnouncement", json!({ "id": announcement }))
        .await;

    // A message to an account, closed by it and taken back; what shows of restrictions.
    let message = c
        .id(
            os,
            "SendStaffMessage",
            json!({ "input": { "accountIds": [ttid], "tone": "WARNING", "types": ["BANNER", "POPUP", "INBOX"], "title": "Contract message", "text": "Contract text", "showSender": true } }),
            "/sendStaffMessage/id",
        )
        .await;
    c.op(os, "StaffMessages", json!({ "accountId": ttid }))
        .await;
    c.op(os, "StaffMessageRecipients", json!({ "id": message }))
        .await;
    c.op(os, "MyStaffMessages", json!({})).await;
    c.op(
        ts,
        "CloseStaffMessage",
        json!({ "id": message, "place": "BANNER" }),
    )
    .await;
    c.op(os, "WithdrawStaffMessage", json!({ "id": message }))
        .await;
    c.op(
        As::Nobody,
        "PublicRestriction",
        json!({ "accountId": ttid }),
    )
    .await;
    c.op(fs, "MyRestrictions", json!({})).await;

    // Notification preferences.
    c.op(fs, "NotificationPrefs", json!({})).await;
    c.op(
        fs,
        "SetNotificationPrefs",
        json!({ "prefs": [{ "kind": "emote.approved", "notify": true, "toast": false }] }),
    )
    .await;

    // The account hub.
    c.op(fs, "MyNotifications", json!({})).await;
    c.op(fs, "UnreadCount", json!({})).await;
    c.op(fs, "MarkRead", json!({})).await;
    let data = c.op(os, "MySessions", json!({})).await;
    let other = data["mySessions"]
        .as_array()
        .and_then(|s| s.iter().find(|s| s["current"] == false))
        .and_then(|s| s["id"].as_str())
        .unwrap_or_default()
        .to_owned();
    c.op(os, "RevokeSession", json!({ "id": other })).await;
    c.op(os, "RevokeOtherSessions", json!({})).await;
    c.op(os, "ExportMyData", json!({})).await;
    c.op(os, "SetDisplayPlatform", json!({ "platform": "KICK" }))
        .await;
    c.op(os, "Unlink", json!({ "platform": "KICK" })).await;
    c.op(os, "PendingDeletion", json!({})).await;

    // Imports (ADR 0043), against the canned 7TV answer for the owner (`world::import_fetch`).
    let data = c.op(os, "ImportSources", json!({})).await;
    c.check(
        data["importSources"][0]["importable"] == json!(1),
        format!("ImportSources: {data}"),
    );
    c.op(os, "ImportPreview", json!({ "provider": "SEVEN_TV" }))
        .await;
    let job = c
        .id(
            os,
            "StartImport",
            json!({ "input": { "provider": "SEVEN_TV" } }),
            "/startImport/id",
        )
        .await;
    let data = c.op(os, "ImportJob", json!({ "id": job })).await;
    c.check(
        data["importJob"]["state"] == json!("DONE") && data["importJob"]["imported"] == json!(1),
        format!("ImportJob: {data}"),
    );
    c.op(os, "DismissImportPrompt", json!({})).await;

    // Personal lists: hide for me, as the tile menu, the emote page and Settings → Hidden send them.
    c.op(os, "HideEmote", json!({ "id": e_report })).await;
    c.op(os, "HideCreator", json!({ "accountId": t.tid() }))
        .await;
    let data = c.op(os, "PersonalLists", json!({})).await;
    let t_public = c.w.db.public(t.id).await;
    c.check(
        data["hiddenEmotes"][0]["emoteId"] == json!(e_report)
            && data["hiddenCreators"][0]["accountId"] == json!(t_public),
        format!("PersonalLists: {data}"),
    );
    let data = c.op(os, "HiddenLists", json!({})).await;
    c.check(
        data["hiddenEmotes"][0]["emote"]["name"] == "covBad",
        format!("HiddenLists: {data}"),
    );
    c.op(os, "UnhideCreator", json!({ "accountId": t.tid() }))
        .await;
    c.op(os, "UnhideEmote", json!({ "id": e_report })).await;

    // Merging (ADR 0040; the site owner holds emotes.merge): the preview, then the merge.
    let data = c
        .op(
            os,
            "EmoteMergePreview",
            json!({ "id": e_merge, "intoId": e2 }),
        )
        .await;
    c.check(
        data["emoteMergePreview"]["target"]["id"] == e2.as_str(),
        format!("EmoteMergePreview: the target as asked: {data}"),
    );
    let data = c
        .op(os, "MergeEmote", json!({ "id": e_merge, "intoId": e2 }))
        .await;
    c.check(
        data["mergeEmote"]["target"]["id"] == e2.as_str(),
        format!("MergeEmote: merged into the target: {data}"),
    );

    // Cleaning up, as the site does it.
    c.op(os, "DeleteEmote", json!({ "id": e_del })).await;
    // Staff (the owner holds every permission) restore it within 7 days, and delete it again.
    c.op(os, "RestoreEmote", json!({ "id": e_del })).await;
    c.op(os, "DeleteEmote", json!({ "id": e_del })).await;
    c.op(os, "DeleteSet", json!({ "id": set2 })).await;
    c.op(
        os,
        "RemoveSetEditor",
        json!({ "setId": set1, "accountId": f.tid() }),
    )
    .await;
    c.op(os, "RemoveAccountEditor", json!({ "accountId": f.tid() }))
        .await;
    c.op(os, "ArrangeShopItems", json!({ "ids": [item] })).await;
    let rows = json!([{ "height": "LARGE",
        "blocks": [{ "width": 100, "columns": 1, "itemIds": [item] }] }]);
    let data = c
        .op(
            os,
            "SaveShopLayout",
            json!({ "input": { "version": 0, "rest": "GRID", "rows": rows, "order": [item] } }),
        )
        .await;
    c.check(
        data["saveShopLayout"]["version"] == 1 && data["saveShopLayout"]["rows"] == rows,
        format!("SaveShopLayout: the layout as sent: {data}"),
    );
    let data = c.op(os, "ShopLayout", json!({ "all": true })).await;
    c.check(
        data["shopLayout"]["rest"] == "GRID" && data["shopLayout"]["rows"] == rows,
        format!("ShopLayout: the saved layout: {data}"),
    );
    c.op(os, "DeleteShopItem", json!({ "id": item })).await;
    c.op(os, "DeletePaint", json!({ "id": image_paint })).await;
    c.op(os, "DeleteBadge", json!({ "id": badge })).await;

    // Profile pictures (ADR 0051): the owner and the staff target subscribe, upload (REST, as
    // the site sends it), pick, switch the animation; the owner moderates the target's.
    for who in [o.id, t.id] {
        let mut conn = w.db.conn().await;
        cyex_tv_db::subscriptions::grant(
            &mut conn,
            who,
            30,
            cyex_tv_db::subscriptions::Source {
                kind: "staff",
                code_id: None,
                batch_id: None,
            },
        )
        .await
        .unwrap();
    }
    for (who, seed) in [(os, 21u8), (ts, 22u8)] {
        let r = w
            .post_form(who, "/v1/me/avatar", form(&[], Some(&png(96, 64, seed))))
            .await;
        c.check(
            r.status == StatusCode::ACCEPTED && r.body["pictures"][0]["id"].is_string(),
            format!("POST /v1/me/avatar: {} {}", r.status, r.body),
        );
    }
    let avatar = c
        .id(os, "MyAvatars", json!({}), "/myAvatars/pictures/0/id")
        .await;
    c.op(os, "SetAvatar", json!({ "id": null })).await;
    c.op(os, "SetAvatar", json!({ "id": avatar })).await;
    c.op(os, "SetAvatarAnimated", json!({ "animated": false }))
        .await;
    c.op(os, "AccountAvatar", json!({ "accountId": t.tid() }))
        .await;
    // A picture report (ADR 0054) names the picture that shows, so the target's files are made
    // (the worker's step). The report is dismissed; the owner's removal of the picture then blocks
    // its file, which is listed and the block lifted (flow tests cover REMOVE_PICTURE).
    {
        let mut conn = w.db.conn().await;
        for a in cyex_tv_db::avatars::list(&mut conn, t.id).await.unwrap() {
            cyex_tv_db::avatars::set_ready_content(
                &mut conn,
                &a.sha256,
                &json!([{ "name": "4x.webp" }]),
            )
            .await
            .unwrap();
        }
    }
    let picture_report = c
        .id(
            fs,
            "ReportPicture",
            json!({ "accountId": t.tid(), "reason": "This is someone else." }),
            "/reportPicture/id",
        )
        .await;
    c.op(
        os,
        "ResolveReport",
        json!({ "id": picture_report, "action": "DISMISS", "note": "contract" }),
    )
    .await;
    c.op(
        os,
        "RestrictAvatarUploads",
        json!({ "accountId": t.tid(), "reason": "contract", "until": null, "removeCurrent": false }),
    )
    .await;
    c.op(os, "LiftAvatarRestriction", json!({ "accountId": t.tid() }))
        .await;
    c.op(
        os,
        "RemoveAccountAvatar",
        json!({ "accountId": t.tid(), "reason": "contract" }),
    )
    .await;
    let blocked = c
        .id(
            os,
            "BlockedPictures",
            json!({}),
            "/blockedPictures/items/0/sha256",
        )
        .await;
    c.op(os, "LiftPictureBlock", json!({ "sha256": blocked }))
        .await;
    c.op(os, "DeleteAvatar", json!({ "id": avatar })).await;

    // Offline screens (ADR 0093): the same two subscribers upload one, the owner picks and switches
    // platforms, and moderates the target's: a stop, a removal that blocks the file, the staff
    // lists, and the block lifted (offline_screens_flow covers the refusals and reports).
    let screen = offline_screen(&mut c, os, 0x31).await;
    let target_screen = offline_screen(&mut c, ts, 0x32).await;
    let data = c.op(os, "MyOfflineScreens", json!({})).await;
    c.check(
        data["myOfflineScreens"]["enabled"] == true
            && data["myOfflineScreens"]["current"]["id"] == screen.as_str()
            && data["myOfflineScreens"]["current"]["files"][0]["url"].is_string(),
        format!("MyOfflineScreens after an upload: {data}"),
    );
    c.op(os, "SetOfflineScreen", json!({ "id": null })).await;
    c.op(os, "SetOfflineScreen", json!({ "id": screen })).await;
    c.op(
        os,
        "SetOfflineScreenPlatforms",
        json!({ "twitch": true, "kick": false }),
    )
    .await;
    c.op(os, "AccountOfflineScreen", json!({ "accountId": t.tid() }))
        .await;
    let data = c
        .op(
            os,
            "OfflineScreenQueue",
            json!({ "tab": "RECENT", "after": null, "perPage": 24 }),
        )
        .await;
    c.check(
        data["offlineScreenQueue"]["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|i| i["id"] == target_screen.as_str())),
        format!("OfflineScreenQueue: the target's screen isn't in it: {data}"),
    );
    c.op(
        os,
        "RestrictOfflineScreenUploads",
        json!({ "accountId": t.tid(), "reason": "contract", "until": null, "removeCurrent": false }),
    )
    .await;
    c.op(
        os,
        "LiftOfflineScreenRestriction",
        json!({ "accountId": t.tid() }),
    )
    .await;
    c.op(
        os,
        "RemoveAccountOfflineScreen",
        json!({ "accountId": t.tid(), "id": target_screen, "reason": "contract" }),
    )
    .await;
    let blocked = c
        .id(
            os,
            "BlockedOfflineScreens",
            json!({}),
            "/blockedOfflineScreens/items/0/sha256",
        )
        .await;
    c.op(os, "LiftOfflineScreenBlock", json!({ "sha256": blocked }))
        .await;
    c.op(os, "DeleteOfflineScreen", json!({ "id": screen }))
        .await;

    // Deleting an account, and undoing it from a restorable site session.
    c.op(vs, "DeleteAccount", json!({ "confirm": v.login }))
        .await;
    let restorable = w.session(v.id, SessionKind::Site).await;
    let data = c
        .op(As::Cookie(&restorable), "PendingDeletion", json!({}))
        .await;
    c.check(
        data["pendingDeletion"]["eraseAfter"].is_string(),
        format!("PendingDeletion after deleting: {data}"),
    );
    c.op(As::Cookie(&restorable), "RestoreAccount", json!({}))
        .await;

    // Signing out (REST), then everywhere (GraphQL), last.
    let r = w
        .post_empty(As::Cookie(&spare_session), "/v1/auth/logout")
        .await;
    c.check(
        r.status.is_success(),
        format!("POST /v1/auth/logout: {} {}", r.status, r.body),
    );
    // The console's API token (`cyextv.token()`, ADR 0028): a Bearer token that reads `me`.
    let r = w.post_empty(ts, "/v1/auth/token/export").await;
    c.check(
        r.status == StatusCode::OK && r.body["token"].is_string(),
        format!("POST /v1/auth/token/export: {} {}", r.status, r.body),
    );
    let console = r.body["token"].as_str().unwrap_or_default().to_owned();
    let me = w
        .gql(As::Bearer(&console), "{ me { id } }", json!({}))
        .await;
    c.check(
        me["errors"].is_null(),
        format!("the console token doesn't read me: {me}"),
    );
    // Settings → Account shows its expiry (ADR 0029), never the token.
    let data = c.op(ts, "MyConsoleToken", json!({})).await;
    c.check(
        data["myConsoleToken"]["id"] == r.body["session_id"]
            && data["myConsoleToken"]["expiresAt"] == r.body["expires_at"]
            && !data.to_string().contains(&console),
        format!("MyConsoleToken: {data}"),
    );

    // Possible alts and IP restrictions (ADR 0097). Everybody here comes from one address.
    let of = json!({ "accountId": t.tid() });
    let data = c.op(os, "AccountAddresses", of.clone()).await;
    c.check(
        data["accountAddresses"][0]["address"] == "203.0.113.7",
        format!("AccountAddresses: {data}"),
    );
    let data = c.op(os, "LinkedAccounts", of).await;
    c.check(
        data["linkedAccounts"]
            .as_array()
            .is_some_and(|l| !l.is_empty()),
        format!("LinkedAccounts: {data}"),
    );
    let input = json!({ "input": {
        "address": "198.51.100.7", "kind": "UPLOADS", "until": null, "reason": "contract",
    } });
    let id = c
        .id(os, "PlaceIpRestriction", input, "/placeIpRestriction/id")
        .await;
    let data = c.op(os, "IpRestrictions", json!({})).await;
    c.check(
        data["ipRestrictions"][0]["id"] == json!(id),
        format!("IpRestrictions: {data}"),
    );
    c.op(os, "LiftIpRestriction", json!({ "id": id })).await;

    // Tokens staff make for an account (ADR 0091): staff never see the token, its owner shows it.
    let mut made = Vec::new();
    for name in ["Contract bot", "Contract spare"] {
        let input = json!({ "accountId": t.tid(), "input": { "name": name, "expiresAt": null } });
        made.push(
            c.id(os, "CreateIssuedToken", input, "/createIssuedToken/id")
                .await,
        );
    }
    let data = c
        .op(os, "AccountIssuedTokens", json!({ "accountId": t.tid() }))
        .await;
    c.check(
        data["accountIssuedTokens"].as_array().map(Vec::len) == Some(2),
        format!("AccountIssuedTokens: {data}"),
    );
    let issued = c
        .id(
            ts,
            "RevealIssuedToken",
            json!({ "id": made[0] }),
            "/revealIssuedToken/token",
        )
        .await;
    let me = w.gql(As::Bearer(&issued), "{ me { id } }", json!({})).await;
    c.check(
        me["errors"].is_null(),
        format!("the issued token doesn't read me: {me}"),
    );
    c.op(ts, "RevokeIssuedToken", json!({ "id": made[0] }))
        .await;
    c.op(os, "DeleteIssuedToken", json!({ "id": made[1] }))
        .await;
    let data = c.op(ts, "MyIssuedTokens", json!({})).await;
    c.check(
        data["myIssuedTokens"].as_array().is_some_and(Vec::is_empty),
        format!("MyIssuedTokens after both are gone: {data}"),
    );

    c.op(ts, "SignOutEverywhere", json!({})).await;
    let r = w.gql(ts, "{ me { id } }", json!({})).await;
    c.check(
        error_code(&r) == "signed_out",
        format!("SignOutEverywhere left the session working: {r}"),
    );
    let r = w
        .gql(As::Bearer(&console), "{ me { id } }", json!({}))
        .await;
    c.check(
        error_code(&r) == "signed_out",
        format!("SignOutEverywhere left the console token working: {r}"),
    );

    // Every operation of the site ran.
    let not_run: Vec<&String> = c.ops.keys().filter(|k| !c.run.contains(*k)).collect();
    if !not_run.is_empty() {
        c.failures.push(format!(
            "operations of the site this test doesn't run yet (add them above): {not_run:?}"
        ));
    }
    eprintln!("{} site operations run", c.run.len());
    let failures = std::mem::take(&mut c.failures);
    w.close().await;
    assert!(
        failures.is_empty(),
        "{} problems:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
