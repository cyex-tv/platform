//! `searchEmotes` against a real Postgres. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets
//! it), skips otherwise.

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, EmotePatch, NewEmote};
use cyex_tv_db::{channel_counts, channels, ids, search, sets};
use cyex_tv_shared::model::{EmoteState, Platform, SetKind};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

async fn account(conn: &mut sqlx::PgConnection, twitch_id: &str) -> Uuid {
    let login = format!("user{twitch_id}");
    let id = accounts::sign_in(
        conn,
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
    channels::upsert(conn, id, Platform::Twitch, twitch_id, &login)
        .await
        .unwrap();
    id
}

struct Made {
    owner: Uuid,
    other: Uuid,
}

/// The emotes every test searches.
async fn seed(db: &TestDb) -> Made {
    let mut c = db.conn().await;
    let owner = account(&mut c, "1").await;
    let other = account(&mut c, "2").await;
    let make = |name: &'static str| NewEmote {
        owner_account_id: owner,
        name,
        ..NewEmote::default()
    };
    let mut approved = Vec::new();
    for (name, animated) in [
        ("PogChamp", false),
        ("PogU", true),
        ("KEKW", false),
        ("pog", false),
    ] {
        let e = emotes::create(
            &mut c,
            &NewEmote {
                animated,
                ..make(name)
            },
        )
        .await
        .unwrap();
        emotes::set_state(&mut c, e.id, EmoteState::Approved)
            .await
            .unwrap();
        approved.push(e.id);
    }
    // KEKW is found by its tag.
    emotes::set_tags(&mut c, approved[2], &["poggers".to_owned()])
        .await
        .unwrap();
    // Never found: pending, private, deleted, and one still flagged NSFW (NSFW emotes aren't
    // allowed; an old flag keeps it off the listings until staff save its flags).
    emotes::create(&mut c, &make("PogPending")).await.unwrap();
    let private = emotes::create(&mut c, &make("PogPrivate")).await.unwrap();
    emotes::set_state(&mut c, private.id, EmoteState::Approved)
        .await
        .unwrap();
    emotes::update(
        &mut c,
        private.id,
        &EmotePatch {
            private: Some(true),
            ..EmotePatch::default()
        },
    )
    .await
    .unwrap();
    let deleted = emotes::create(&mut c, &make("PogGone")).await.unwrap();
    emotes::set_state(&mut c, deleted.id, EmoteState::Approved)
        .await
        .unwrap();
    emotes::delete(&mut c, deleted.id).await.unwrap();
    let nsfw = emotes::create(
        &mut c,
        &NewEmote {
            nsfw: true,
            ..make("PogLewd")
        },
    )
    .await
    .unwrap();
    emotes::set_state(&mut c, nsfw.id, EmoteState::Approved)
        .await
        .unwrap();
    // The other account's emote, for the owner filter.
    let theirs = emotes::create(
        &mut c,
        &NewEmote {
            owner_account_id: other,
            ..make("PogTheirs")
        },
    )
    .await
    .unwrap();
    emotes::set_state(&mut c, theirs.id, EmoteState::Approved)
        .await
        .unwrap();

    // PogU is in both channels' active sets; PogChamp in one.
    for (who, platform_id, members) in [
        (owner, "1", vec![approved[1], approved[0]]),
        (other, "2", vec![approved[1]]),
    ] {
        let set = sets::create(&mut c, who, "Main", SetKind::Channel)
            .await
            .unwrap();
        for emote in members {
            sets::add_member(
                &mut c,
                set.id,
                sets::NewMember {
                    emote_id: emote,
                    name: None,
                    added_by: Some(who),
                },
            )
            .await
            .unwrap();
        }
        let ch = channels::find(&mut c, Platform::Twitch, platform_id)
            .await
            .unwrap()
            .unwrap();
        channels::set_active_set(&mut c, ch.id, Some(set.id))
            .await
            .unwrap();
    }
    assert!(search::refresh_popularity(&mut c).await.unwrap() >= 2);
    // The worker's minutely round: the stored channel counts.
    assert!(channel_counts::refresh_queued(&mut c).await.unwrap() >= 2);
    Made { owner, other }
}

async fn find(app: &axum::Router, args: &str) -> Value {
    let query = format!(
        "{{ searchEmotes({args}) {{ total page perPage items {{ name animated flags {{ nsfw }} }} }} }}"
    );
    let request = Request::post("/v1/gql")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "query": query }).to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(v["errors"].is_null(), "{v}");
    v["data"]["searchEmotes"].clone()
}

fn names(result: &Value) -> Vec<String> {
    result["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap().to_owned())
        .collect()
}

/// With the search caches on (as the api binary runs), a search's total and the header search
/// may be a little old; the page of a search never is, and an instance without them reads
/// everything fresh.
#[tokio::test]
async fn search_totals_and_the_header_search_are_kept_briefly() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let made = seed(&db).await;
    let auth = || Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
    let long = std::time::Duration::from_secs(600);
    let cached =
        cyex_tv_api::app(AppState::new(db.pool.clone(), auth()).with_search_caches(long, long));
    let plain = cyex_tv_api::app(AppState::new(db.pool.clone(), auth()));
    async fn quick(app: &axum::Router, text: &str) -> Vec<String> {
        let query = format!("{{ quickSearch(query: \"{text}\") {{ emotes {{ name }} }} }}");
        let request = Request::post("/v1/gql")
            .header("content-type", "application/json")
            .body(Body::from(json!({ "query": query }).to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(v["errors"].is_null(), "{v}");
        v["data"]["quickSearch"]["emotes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap().to_owned())
            .collect()
    }

    // A full page, so the total is counted apart (and kept).
    let page = r#"query: "pog", perPage: 2"#;
    let before = find(&cached, page).await;
    let total = before["total"].as_u64().unwrap();
    assert!(total > 2, "{before}");
    assert_eq!(find(&plain, page).await["total"], total);
    let quick_before = quick(&cached, "pog").await;
    assert!(quick_before.contains(&"pog".to_owned()), "{quick_before:?}");

    // One more match, and the exact match gone.
    {
        let mut c = db.conn().await;
        let new = emotes::create(
            &mut c,
            &NewEmote {
                owner_account_id: made.owner,
                name: "PogNew",
                ..NewEmote::default()
            },
        )
        .await
        .unwrap();
        emotes::set_state(&mut c, new.id, EmoteState::Approved)
            .await
            .unwrap();
        let gone: Uuid = sqlx::query_scalar("SELECT id FROM emotes WHERE name = 'pog'")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        emotes::delete(&mut c, gone).await.unwrap();
    }
    // Without the caches: fresh. One added, one removed: the same total, so count names.
    let fresh = find(&plain, r#"query: "pog", perPage: 50"#).await;
    assert!(names(&fresh).contains(&"PogNew".to_owned()));
    assert!(!names(&fresh).contains(&"pog".to_owned()));
    assert!(!quick(&plain, "pog").await.contains(&"pog".to_owned()));
    {
        let mut c = db.conn().await;
        let more = emotes::create(
            &mut c,
            &NewEmote {
                owner_account_id: made.owner,
                name: "PogMore",
                ..NewEmote::default()
            },
        )
        .await
        .unwrap();
        emotes::set_state(&mut c, more.id, EmoteState::Approved)
            .await
            .unwrap();
    }
    assert_eq!(find(&plain, page).await["total"], total + 1);

    // With them: the total and the header search are the kept ones...
    let after = find(&cached, page).await;
    assert_eq!(after["total"], total, "the kept total");
    assert_eq!(quick(&cached, "pog").await, quick_before);
    // ...the page is read fresh (the deleted exact match no longer leads it)...
    assert!(!names(&after).contains(&"pog".to_owned()), "{after}");
    // ...another order shares the total, and another filter or text has its own.
    assert_eq!(
        find(&cached, r#"query: "pog", perPage: 2, sort: NEW"#).await["total"],
        total
    );
    let animated = r#"query: "pog", perPage: 1, animated: false"#;
    assert_eq!(
        find(&cached, animated).await["total"],
        find(&plain, animated).await["total"]
    );
    assert_eq!(
        find(&cached, r#"query: "po", perPage: 2"#).await["total"],
        find(&plain, r#"query: "po", perPage: 2"#).await["total"]
    );
    // A short page gives its own exact total, kept or not.
    assert_eq!(
        find(&cached, r#"query: "pog", perPage: 50"#).await["total"],
        total + 1
    );
    db.close().await;
}

#[tokio::test]
async fn search_finds_approved_listed_emotes_in_rank_order() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let made = seed(&db).await;
    let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
    let app = cyex_tv_api::app(AppState::new(db.pool.clone(), auth));

    // The exact name first, then prefixes, then the tag-only match. Never pending, private,
    // deleted or (unasked) NSFW ones.
    let r = find(&app, r#"query: "pog""#).await;
    let got = names(&r);
    assert_eq!(got.first().map(String::as_str), Some("pog"), "{got:?}");
    assert_eq!(got.last().map(String::as_str), Some("KEKW"), "{got:?}");
    for hidden in ["PogPending", "PogPrivate", "PogGone", "PogLewd"] {
        assert!(!got.iter().any(|n| n == hidden), "{hidden} in {got:?}");
    }
    assert_eq!(r["total"], got.len());
    assert!(got.contains(&"PogTheirs".to_owned()));

    // Not even when asked: `nsfw: true` is retired and changes nothing.
    let r = find(&app, r#"query: "pog", nsfw: true"#).await;
    assert!(!names(&r).contains(&"PogLewd".to_owned()));
    assert_eq!(names(&r), got);

    // Filters.
    let r = find(&app, r#"query: "pog", animated: true"#).await;
    assert_eq!(names(&r), ["PogU"]);
    let owner = ids::to_text(made.other);
    let r = find(&app, &format!(r#"query: "pog", owner: "{owner}""#)).await;
    assert_eq!(names(&r), ["PogTheirs"]);
    let r = find(&app, r#"query: "pog", owner: "not-an-id""#).await;
    assert_eq!(r["total"], 0);
    let _ = made.owner;

    // No query: the most used first.
    let r = find(&app, r#"query: """#).await;
    assert_eq!(names(&r)[..2], ["PogU".to_owned(), "PogChamp".to_owned()]);

    // Paging.
    let r = find(&app, r#"query: "pog", perPage: 2, page: 2"#).await;
    assert_eq!(
        (r["page"].as_u64(), r["perPage"].as_u64()),
        (Some(2), Some(2))
    );
    assert_eq!(names(&r).len(), 2);
    let r = find(&app, r#"query: "pog", perPage: 500"#).await;
    assert_eq!(r["perPage"], 300);

    // LIKE wildcards are literal.
    let r = find(&app, r#"query: "%""#).await;
    assert_eq!(r["total"], 0);
    db.close().await;
}

/// Without three letters in a row a text is the start of a name or a tag, in the page and in the
/// total; three are found inside a name too.
#[tokio::test]
async fn one_or_two_letters_match_the_start_of_a_name() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let made = seed(&db).await;
    {
        let mut c = db.conn().await;
        for name in ["o_o", "Two_o_o", ":)", "Hey:)"] {
            let new = NewEmote {
                owner_account_id: made.owner,
                name,
                ..NewEmote::default()
            };
            let e = emotes::create(&mut c, &new).await.unwrap();
            emotes::set_state(&mut c, e.id, EmoteState::Approved)
                .await
                .unwrap();
        }
    }
    let app = app_for(&db);
    // KEKW has the tag `poggers`.
    for (text, want) in [
        ("p", &["KEKW", "PogChamp", "PogTheirs", "PogU", "pog"][..]),
        ("PO", &["KEKW", "PogChamp", "PogTheirs", "PogU", "pog"][..]),
        ("ke", &["KEKW"][..]),
        ("og", &[][..]),
        ("ek", &[][..]),
        ("ogc", &["PogChamp"][..]),
        ("o_o", &["o_o"][..]),
        (":)", &[":)"][..]),
    ] {
        for sort in ["RELEVANCE", "NEW"] {
            let r = find(&app, &format!(r#"query: "{text}", sort: {sort}"#)).await;
            let mut got = names(&r);
            got.sort();
            assert_eq!(got, want, "{text} by {sort}");
            assert_eq!(r["total"], want.len(), "{text} by {sort}");
        }
    }
    db.close().await;
}

#[tokio::test]
async fn popularity_counts_channels_showing_the_emote() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    seed(&db).await;
    let mut c = db.conn().await;
    let rows: Vec<(String, i32)> =
        sqlx::query_as("SELECT name, popularity FROM emotes WHERE popularity > 0 ORDER BY name")
            .fetch_all(&mut *c)
            .await
            .unwrap();
    assert_eq!(rows, [("PogChamp".to_owned(), 1), ("PogU".to_owned(), 2)]);
    // Nothing changes on a second run.
    assert_eq!(search::refresh_popularity(&mut c).await.unwrap(), 0);
    drop(c);
    db.close().await;
}

async fn gql(app: &axum::Router, query: &str) -> Value {
    let request = Request::post("/v1/gql")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "query": query }).to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(v["errors"].is_null(), "{v}");
    v["data"].clone()
}

fn app_for(db: &TestDb) -> axum::Router {
    let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
    cyex_tv_api::app(AppState::new(db.pool.clone(), auth))
}

#[tokio::test]
async fn a_page_past_the_last_served_one_is_empty_without_reading_that_far() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    seed(&db).await;
    let app = app_for(&db);
    let started = std::time::Instant::now();
    let r = find(&app, r#"query: "", page: 1000000000"#).await;
    assert!(names(&r).is_empty(), "{r}");
    assert_eq!(r["page"], 1_000_000_000);
    assert_eq!(r["perPage"], 50);
    // The total is still the real one.
    assert_eq!(r["total"], 5);
    let r = find(&app, r#"query: "", sort: TRENDING, page: 1000000000"#).await;
    assert!(names(&r).is_empty(), "{r}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    // The last page served still reads rows.
    let r = find(&app, r#"query: "", perPage: 1, page: 5"#).await;
    assert_eq!(names(&r).len(), 1);
    db.close().await;
}

#[tokio::test]
async fn search_sorts_by_relevance_top_and_new() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    seed(&db).await;
    let app = app_for(&db);

    // An empty query lists every approved, listed emote, whatever the sort.
    let r = find(&app, r#"query: """#).await;
    assert_eq!(r["total"], 5);
    let r = find(&app, r#"query: "", sort: RELEVANCE"#).await;
    assert_eq!(names(&r)[..2], ["PogU".to_owned(), "PogChamp".to_owned()]);

    // Most used first, then by name.
    let r = find(&app, r#"query: "", sort: TOP"#).await;
    assert_eq!(names(&r), ["PogU", "PogChamp", "KEKW", "pog", "PogTheirs"]);

    // Newest first.
    let r = find(&app, r#"query: "", sort: NEW"#).await;
    assert_eq!(names(&r), ["PogTheirs", "pog", "KEKW", "PogU", "PogChamp"]);

    // A text query still filters.
    let r = find(&app, r#"query: "kekw", sort: NEW"#).await;
    assert_eq!(names(&r), ["KEKW"]);
    db.close().await;
}

#[tokio::test]
async fn channel_count_is_on_every_emote_of_a_list() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    seed(&db).await;
    let app = app_for(&db);
    let data = gql(
        &app,
        r#"{ searchEmotes(query: "") { items { name channelCount } } }"#,
    )
    .await;
    let counts: Vec<(String, u64)> = data["searchEmotes"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["name"].as_str().unwrap().to_owned(),
                i["channelCount"].as_u64().unwrap(),
            )
        })
        .collect();
    let count = |name: &str| counts.iter().find(|(n, _)| n == name).unwrap().1;
    assert_eq!(count("PogU"), 2);
    assert_eq!(count("PogChamp"), 1);
    assert_eq!(count("KEKW"), 0);
    db.close().await;
}

#[tokio::test]
async fn account_is_public_and_null_when_unknown_or_blocked() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let made = seed(&db).await;
    let app = app_for(&db);
    let id = db.public(made.owner).await;
    let data = gql(
        &app,
        &format!(r#"{{ account(id: "{id}") {{ id displayName avatar }} }}"#),
    )
    .await;
    assert_eq!(data["account"]["id"], id);
    assert_eq!(data["account"]["displayName"], "user1");

    for unknown in ["not-an-id", &ids::to_text(Uuid::from_u128(0x1234))] {
        let data = gql(&app, &format!(r#"{{ account(id: "{unknown}") {{ id }} }}"#)).await;
        assert!(data["account"].is_null(), "{unknown}");
    }

    let mut c = db.conn().await;
    accounts::set_blocked(&mut c, made.owner, true)
        .await
        .unwrap();
    drop(c);
    let data = gql(&app, &format!(r#"{{ account(id: "{id}") {{ id }} }}"#)).await;
    assert!(data["account"].is_null());
    db.close().await;
}

#[tokio::test]
async fn emote_channels_lists_public_channels_and_clamps_the_limit() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let made = seed(&db).await;
    let app = app_for(&db);
    let mut c = db.conn().await;
    let (pogu,): (Uuid,) = sqlx::query_as("SELECT id FROM emotes WHERE name = 'PogU'")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    let (pending,): (Uuid,) = sqlx::query_as("SELECT id FROM emotes WHERE name = 'PogPending'")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    drop(c);
    let pogu = ids::to_text(pogu);

    let logins = |data: &Value| -> Vec<String> {
        data["emoteChannels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["login"].as_str().unwrap().to_owned())
            .collect()
    };
    let q = |args: &str| {
        format!(r#"{{ emoteChannels({args}) {{ login platform account {{ displayName }} }} }}"#)
    };

    // Most recently added first.
    let data = gql(&app, &q(&format!(r#"id: "{pogu}""#))).await;
    assert_eq!(logins(&data), ["user2", "user1"]);

    // An invisible role never reorders it: user1 holding a senior invisible (and public) role stays where
    // the time it added the emote puts it (ADR 0010, amendment 2026/11/22).
    let mut c = db.conn().await;
    let (user1,): (Uuid,) = sqlx::query_as(
        "SELECT a.id FROM accounts a JOIN channels ch ON ch.account_id = a.id WHERE ch.login = 'user1'",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    let staff = cyex_tv_db::roles::create(
        &mut c,
        &cyex_tv_db::roles::NewRole {
            name: "Quiet staff",
            description: None,
            position: 900,
            permissions: &[],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::set_public(&mut c, staff.id, true)
        .await
        .unwrap();
    cyex_tv_db::roles::set_invisible(&mut c, staff.id, true)
        .await
        .unwrap();
    cyex_tv_db::roles::assign(&mut c, user1, staff.id, None)
        .await
        .unwrap();
    let held = cyex_tv_db::roles::roles_of(&mut c, user1).await.unwrap();
    assert_eq!(cyex_tv_db::roles::display_rank(&held), None);
    drop(c);
    let data = gql(&app, &q(&format!(r#"id: "{pogu}""#))).await;
    assert_eq!(logins(&data), ["user2", "user1"]);

    // The limit is clamped to 1..=50.
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", limit: 1"#))).await;
    assert_eq!(logins(&data), ["user2"]);
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", limit: 0"#))).await;
    assert_eq!(logins(&data).len(), 1);
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", limit: 500"#))).await;
    assert_eq!(logins(&data).len(), 2);

    // `offset` pages through the same order; past the end, or past the cap, is empty.
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", limit: 1, offset: 1"#))).await;
    assert_eq!(logins(&data), ["user1"]);
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", offset: 0"#))).await;
    assert_eq!(logins(&data), ["user2", "user1"]);
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", offset: 2"#))).await;
    assert!(logins(&data).is_empty());
    let data = gql(&app, &q(&format!(r#"id: "{pogu}", offset: 10001"#))).await;
    assert!(logins(&data).is_empty());

    // A channel showing a set that staff took off the listings isn't named.
    let visibility = async |to: &str| {
        sqlx::query("UPDATE emote_sets SET visibility = $1 WHERE owner_account_id = $2")
            .bind(to)
            .bind(made.other)
            .execute(&db.pool)
            .await
            .unwrap();
    };
    visibility("unlisted").await;
    let data = gql(&app, &q(&format!(r#"id: "{pogu}""#))).await;
    assert_eq!(logins(&data), ["user1"]);
    visibility("listed").await;

    // Unknown, malformed and unlisted emotes have no channels.
    let data = gql(&app, &q(r#"id: "not-an-id""#)).await;
    assert!(logins(&data).is_empty());
    let data = gql(&app, &q(&format!(r#"id: "{}""#, ids::to_text(pending)))).await;
    assert!(logins(&data).is_empty());

    // A blocked account's channel drops out of the list and the count.
    let mut c = db.conn().await;
    accounts::set_blocked(&mut c, made.other, true)
        .await
        .unwrap();
    // The stored count follows on the worker's next round.
    channel_counts::refresh_queued(&mut c).await.unwrap();
    drop(c);
    let data = gql(&app, &q(&format!(r#"id: "{pogu}""#))).await;
    assert_eq!(logins(&data), ["user1"]);
    let data = gql(
        &app,
        &format!(r#"{{ emote(id: "{pogu}") {{ channelCount }} }}"#),
    )
    .await;
    assert_eq!(data["emote"]["channelCount"], 1);
    db.close().await;
}

#[tokio::test]
async fn emote_channel_uses_can_list_each_account_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    seed(&db).await;
    let app = app_for(&db);
    let mut c = db.conn().await;
    let (pogu,): (Uuid,) = sqlx::query_as("SELECT id FROM emotes WHERE name = 'PogU'")
        .fetch_one(&mut *c)
        .await
        .unwrap();
    // user2 shows the same set on Kick too.
    sqlx::query(
        "INSERT INTO channels (id, account_id, platform, platform_channel_id, login, active_set_id)
         SELECT $1, account_id, 'kick', '9002', 'user2kick', active_set_id
         FROM channels WHERE login = 'user2'",
    )
    .bind(ids::new_id())
    .execute(&mut *c)
    .await
    .unwrap();
    drop(c);
    let pogu = ids::to_text(pogu);
    let ask = |args: &str| {
        format!(
            r#"{{ emoteChannelUses(id: "{pogu}"{args}) {{ channel {{ login }} others {{ channel {{ login }} setName }} }} }}"#
        )
    };
    let logins = |uses: &Value| -> Vec<String> {
        let mut all: Vec<String> = uses
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["channel"]["login"].as_str().unwrap().to_owned())
            .collect();
        all.sort();
        all
    };

    // By channel, as before.
    let data = gql(&app, &ask("")).await;
    let uses = &data["emoteChannelUses"];
    assert_eq!(logins(uses), ["user1", "user2", "user2kick"]);
    assert!(uses[0]["others"].as_array().unwrap().is_empty());

    // By account: user2 once, with the other channel beside it.
    let data = gql(&app, &ask(", perAccount: true")).await;
    let uses = data["emoteChannelUses"].as_array().unwrap();
    assert_eq!(uses.len(), 2, "{data}");
    let mut both = logins(&uses[0]["others"]);
    both.push(uses[0]["channel"]["login"].as_str().unwrap().to_owned());
    both.sort();
    assert_eq!(both, ["user2", "user2kick"]);
    assert_eq!(uses[1]["channel"]["login"], "user1");
    assert!(uses[1]["others"].as_array().unwrap().is_empty());

    // Pages count accounts.
    let data = gql(&app, &ask(", perAccount: true, limit: 1, offset: 1")).await;
    assert_eq!(logins(&data["emoteChannelUses"]), ["user1"]);
    db.close().await;
}
