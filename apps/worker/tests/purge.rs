//! The `files.delete` job against a real Postgres, the in-memory store and a fake Cloudflare
//! API. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use cyex_tv_db::files::{self, NewFile};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{accounts, blocklist, emotes, ids, jobs};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::{Put, Store};
use cyex_tv_worker::purge::{self, Purge};
use cyex_tv_worker::{Ctx, Handlers, JobError, Limits, Outcome, run_one};
use serde_json::{Value, json};
use url::Url;

#[derive(Default)]
struct Seen {
    calls: Vec<(String, Option<String>, Value)>,
    fail: bool,
    /// The zone refuses to purge by prefix.
    no_prefixes: bool,
}

type Shared = Arc<Mutex<Seen>>;

async fn fake_cloudflare(seen: Shared) -> Url {
    let app = Router::new()
        .route(
            "/client/v4/zones/{zone}/purge_cache",
            post(
                |State(s): State<Shared>,
                 Path(zone): Path<String>,
                 headers: HeaderMap,
                 Json(body): Json<Value>| async move {
                    let auth = headers
                        .get("authorization")
                        .map(|v| v.to_str().unwrap().to_owned());
                    let mut s = s.lock().unwrap();
                    let refused = s.no_prefixes && body["prefixes"].is_array();
                    s.calls.push((zone, auth, body));
                    if s.fail {
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(json!({ "success": false })),
                        )
                    } else if refused {
                        (StatusCode::BAD_REQUEST, Json(json!({ "success": false })))
                    } else {
                        (
                            StatusCode::OK,
                            Json(json!({ "success": true, "errors": [] })),
                        )
                    }
                },
            ),
        )
        .with_state(seen);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Url::parse(&format!("http://{addr}/client/v4/")).unwrap()
}

fn limits() -> Limits {
    Limits {
        lease: Duration::from_secs(60),
        timeout: Duration::from_secs(30),
        poll: Duration::from_millis(50),
    }
}

/// A transcoded file: its original and two variants in the store.
async fn transcoded(db: &TestDb, store: &Store) -> (uuid::Uuid, String) {
    let sha = [7u8; 32];
    let hex: String = sha.iter().map(|b| format!("{b:02x}")).collect();
    let mut conn = db.conn().await;
    let (file, _) = files::insert_or_get(
        &mut conn,
        &NewFile {
            sha256: &sha,
            dhash: None,
            mime: "image/png",
            width: 32,
            height: 32,
            frame_count: 1,
            storage_key: &format!("originals/{hex}"),
        },
    )
    .await
    .unwrap();
    files::set_variants(
        &mut conn,
        file.id,
        &json!([{ "name": "1x.webp" }, { "name": "1x.avif" }]),
    )
    .await
    .unwrap();
    for key in [
        format!("originals/{hex}"),
        format!("emotes/{hex}/1x.webp"),
        format!("emotes/{hex}/1x.avif"),
    ] {
        store
            .put(
                &key,
                b"x".to_vec().into(),
                Put {
                    content_type: "image/webp",
                    cache_control: None,
                },
            )
            .await
            .unwrap();
    }
    jobs::enqueue(
        &mut conn,
        purge::KIND,
        &json!({ "file_id": ids::to_text(file.id) }),
        3,
    )
    .await
    .unwrap();
    (file.id, hex)
}

#[tokio::test]
async fn files_are_deleted_and_purged() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    // The workspace builds reqwest without a crypto provider; `Purge::from_env` installs ring,
    // and so does this test.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let seen = Shared::default();
    let api = fake_cloudflare(seen.clone()).await;
    let store = Store::memory();
    let (file, hex) = transcoded(&db, &store).await;
    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: Some(Purge {
            http: reqwest::Client::new(),
            api,
            zone_id: "zone123".to_owned(),
            token: "purge-token".to_owned(),
            cdn_url: "https://cdn.example.test".to_owned(),
        }),
        polar: None,
        stripe: None,
    };
    let handlers = Handlers::default().on(purge::KIND, purge::run);

    // Cloudflare refuses once: the job retries, and nothing is forgotten.
    seen.lock().unwrap().fail = true;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap().unwrap().1,
        Outcome::Retrying
    );
    let mut conn = db.conn().await;
    assert_eq!(
        files::get(&mut conn, file)
            .await
            .unwrap()
            .unwrap()
            .variants
            .as_array()
            .unwrap()
            .len(),
        2
    );
    sqlx::query("UPDATE jobs SET run_after = now()")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);

    seen.lock().unwrap().fail = false;
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap().unwrap().1,
        Outcome::Done
    );
    assert!(store.keys().is_empty());
    let mut conn = db.conn().await;
    assert_eq!(
        files::get(&mut conn, file).await.unwrap().unwrap().variants,
        json!([])
    );
    drop(conn);

    let (zone, auth, body) = seen.lock().unwrap().calls.last().cloned().unwrap();
    assert_eq!(zone.as_str(), "zone123");
    assert_eq!(auth.as_deref(), Some("Bearer purge-token"));
    // The file's whole folder, whatever query a copy was asked for with.
    assert_eq!(
        body,
        json!({ "prefixes": [format!("cdn.example.test/emotes/{hex}/")] })
    );
    db.close().await;
}

#[tokio::test]
async fn a_zone_that_takes_no_prefixes_gets_the_urls() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let seen = Shared::default();
    seen.lock().unwrap().no_prefixes = true;
    let purge = Purge {
        http: reqwest::Client::new(),
        api: fake_cloudflare(seen.clone()).await,
        zone_id: "zone123".to_owned(),
        token: "purge-token".to_owned(),
        cdn_url: "https://cdn.example.test".to_owned(),
    };
    let keys: Vec<String> = (0..31).map(|i| format!("emotes/ab/{i}.webp")).collect();
    purge.purge_folder(&keys).await.unwrap();
    let bodies: Vec<Value> = seen
        .lock()
        .unwrap()
        .calls
        .iter()
        .map(|(.., body)| body.clone())
        .collect();
    assert_eq!(
        bodies[0],
        json!({ "prefixes": ["cdn.example.test/emotes/ab/"] })
    );
    let batches: Vec<usize> = bodies[1..]
        .iter()
        .map(|b| b["files"].as_array().unwrap().len())
        .collect();
    assert_eq!(batches, [30, 1]);
    assert_eq!(
        bodies[1]["files"][0],
        "https://cdn.example.test/emotes/ab/0.webp"
    );
    // A server error isn't an answer about prefixes: the job tries again.
    seen.lock().unwrap().fail = true;
    assert!(matches!(
        purge.purge_folder(&keys).await,
        Err(JobError::Retry(_))
    ));
}

/// An emote made from `file`, deleted `days_ago` if given.
async fn emote(db: &TestDb, file: uuid::Uuid, days_ago: Option<i32>) -> uuid::Uuid {
    let mut conn = db.conn().await;
    let owner = accounts::sign_in(
        &mut conn,
        accounts::Profile {
            platform: Platform::Twitch,
            platform_user_id: "1",
            login: "a",
            display_name: "a",
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id;
    let id = emotes::create(
        &mut conn,
        &emotes::NewEmote {
            owner_account_id: owner,
            file_id: Some(file),
            name: "wave",
            ..emotes::NewEmote::default()
        },
    )
    .await
    .unwrap()
    .id;
    sqlx::query("UPDATE emotes SET deleted_at = now() - make_interval(days => $2) WHERE id = $1")
        .bind(id)
        .bind(days_ago)
        .execute(&mut *conn)
        .await
        .unwrap();
    id
}

/// Whether a file is marked as purged, and how many variants it lists.
async fn file_state(db: &TestDb, id: uuid::Uuid) -> (bool, usize) {
    let mut conn = db.conn().await;
    let file = files::get(&mut conn, id).await.unwrap().unwrap();
    (
        file.purged_at.is_some(),
        file.variants.as_array().unwrap().len(),
    )
}

#[tokio::test]
async fn the_files_of_long_deleted_emotes_go() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let (file, _) = transcoded(&db, &store).await;
    let mut conn = db.conn().await;
    sqlx::query("DELETE FROM jobs")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    emote(&db, file, Some(30)).await;
    // While one can still be restored, the files stay.
    let late = emote(&db, file, Some(6)).await;
    assert_eq!(purge::queue_unused(&db.pool).await.unwrap(), 0);
    let mut conn = db.conn().await;
    sqlx::query("UPDATE emotes SET deleted_at = now() - interval '8 days' WHERE id = $1")
        .bind(late)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(purge::queue_unused(&db.pool).await.unwrap(), 1);
    // Once is enough.
    assert_eq!(purge::queue_unused(&db.pool).await.unwrap(), 0);
    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: None,
        polar: None,
        stripe: None,
    };
    let handlers = Handlers::default().on(purge::KIND, purge::run);
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap().unwrap().1,
        Outcome::Done
    );
    assert!(store.keys().is_empty());
    assert_eq!(file_state(&db, file).await, (true, 0));
    db.close().await;
}

#[tokio::test]
async fn a_file_that_is_in_use_again_keeps_its_pictures() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let (file, _) = transcoded(&db, &store).await;
    emote(&db, file, Some(30)).await;
    let mut conn = db.conn().await;
    sqlx::query("DELETE FROM jobs")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(purge::queue_unused(&db.pool).await.unwrap(), 1);
    // The same bytes came again before the job's turn.
    emote(&db, file, None).await;
    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: None,
        polar: None,
        stripe: None,
    };
    let handlers = Handlers::default().on(purge::KIND, purge::run);
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap().unwrap().1,
        Outcome::Done
    );
    assert_eq!(store.keys().len(), 3);
    assert_eq!(file_state(&db, file).await, (false, 2));
    db.close().await;
}

/// Runs the next removal, without a CDN.
async fn remove(db: &TestDb, store: &Store) -> Outcome {
    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: None,
        polar: None,
        stripe: None,
    };
    let handlers = Handlers::default().on(purge::KIND, purge::run);
    run_one(&ctx, &handlers, limits()).await.unwrap().unwrap().1
}

/// The removal of a takedown that gets its turn after staff lifted the block.
#[tokio::test]
async fn a_late_takedown_leaves_what_was_uploaded_since_alone() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let (file, _) = transcoded(&db, &store).await;
    let taken = emote(&db, file, None).await;
    let mut conn = db.conn().await;
    emotes::take_down(&mut conn, &[taken]).await.unwrap();
    drop(conn);
    let again = emote(&db, file, None).await;
    assert_eq!(remove(&db, &store).await, Outcome::Done);
    assert_eq!(store.keys().len(), 3);
    assert_eq!(file_state(&db, file).await, (false, 2));

    // Deleted since: it can be restored, so its files stay for that long.
    let deleted = async |days: i32| {
        let mut conn = db.conn().await;
        sqlx::query(
            "UPDATE emotes SET deleted_at = now() - make_interval(days => $2) WHERE id = $1",
        )
        .bind(again)
        .bind(days)
        .execute(&mut *conn)
        .await
        .unwrap();
    };
    deleted(6).await;
    let mut conn = db.conn().await;
    let payload = json!({ "file_id": ids::to_text(file) });
    jobs::enqueue(&mut conn, purge::KIND, &payload, 3)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(remove(&db, &store).await, Outcome::Done);
    assert_eq!(store.keys().len(), 3);

    // Then they go like any other, whatever was taken down of them before.
    deleted(8).await;
    assert_eq!(purge::queue_unused(&db.pool).await.unwrap(), 1);
    assert_eq!(remove(&db, &store).await, Outcome::Done);
    assert!(store.keys().is_empty());
    assert_eq!(file_state(&db, file).await, (true, 0));
    db.close().await;
}

#[tokio::test]
async fn a_takedown_deletes_a_blocked_file_whatever_was_made_from_it() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let (file, _) = transcoded(&db, &store).await;
    emote(&db, file, None).await;
    let mut conn = db.conn().await;
    blocklist::add(&mut conn, Some(&[7; 32]), None, "takedown: test", None)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(remove(&db, &store).await, Outcome::Done);
    assert!(store.keys().is_empty());
    assert_eq!(file_state(&db, file).await, (false, 0));
    db.close().await;
}

#[tokio::test]
async fn without_a_token_files_are_still_deleted() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    transcoded(&db, &store).await;
    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: None,
        polar: None,
        stripe: None,
    };
    let handlers = Handlers::default().on(purge::KIND, purge::run);
    assert_eq!(
        run_one(&ctx, &handlers, limits()).await.unwrap().unwrap().1,
        Outcome::Done
    );
    assert!(store.keys().is_empty());
    assert!(Purge::from_env(|_| None).unwrap().is_none());
    db.close().await;
}
