//! The `emotes.avif_backfill` job against a real Postgres, the in-memory store and a fake
//! Cloudflare API. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use cyex_tv_db::cosmetics::{self, NewImage};
use cyex_tv_db::files::{self, NewFile};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{audit, jobs};
use cyex_tv_shared::model::CosmeticKind;
use cyex_tv_storage::{Put, Store};
use cyex_tv_worker::avif_backfill::{self, AUDIT_ACTION};
use cyex_tv_worker::purge::Purge;
use cyex_tv_worker::{Ctx, Handlers, Limits, Outcome, run_one};
use serde_json::{Value, json};
use url::Url;

type Seen = Arc<Mutex<Vec<String>>>;

async fn fake_cloudflare(seen: Seen) -> Url {
    let app = Router::new()
        .route(
            "/client/v4/zones/{zone}/purge_cache",
            post(
                |State(s): State<Seen>, Json(body): Json<Value>| async move {
                    for u in body["files"].as_array().unwrap() {
                        s.lock().unwrap().push(u.as_str().unwrap().to_owned());
                    }
                    Json(json!({ "success": true, "errors": [] }))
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

fn entry(name: &str, size: u64, is_static: bool) -> Value {
    let format = if name.ends_with(".avif") {
        "avif"
    } else {
        "webp"
    };
    json!({ "name": name, "format": format, "size": size, "is_static": is_static })
}

fn hex(sha: &[u8; 32]) -> String {
    sha.iter().map(|b| format!("{b:02x}")).collect()
}

async fn put(store: &Store, key: &str) {
    store
        .put(
            key,
            b"x".to_vec().into(),
            Put {
                content_type: "image/avif",
                cache_control: None,
            },
        )
        .await
        .unwrap();
}

async fn emote_file(
    db: &TestDb,
    store: &Store,
    seed: u8,
    frames: i32,
    variants: &Value,
) -> uuid::Uuid {
    let sha = [seed; 32];
    let mut conn = db.conn().await;
    let (file, _) = files::insert_or_get(
        &mut conn,
        &NewFile {
            sha256: &sha,
            dhash: None,
            mime: "image/png",
            width: 32,
            height: 32,
            frame_count: frames,
            storage_key: &format!("originals/{}", hex(&sha)),
        },
    )
    .await
    .unwrap();
    files::set_variants(&mut conn, file.id, variants)
        .await
        .unwrap();
    for v in variants.as_array().unwrap() {
        put(
            store,
            &format!("emotes/{}/{}", hex(&sha), v["name"].as_str().unwrap()),
        )
        .await;
    }
    file.id
}

async fn names_of(db: &TestDb, id: uuid::Uuid) -> Vec<String> {
    let mut conn = db.conn().await;
    let file = files::get(&mut conn, id).await.unwrap().unwrap();
    file.variants
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap().to_owned())
        .collect()
}

async fn run_all(ctx: &Ctx) -> usize {
    let handlers = Handlers::default().on(avif_backfill::KIND, avif_backfill::run);
    let mut batches = 0;
    while let Some((_, outcome)) = run_one(ctx, &handlers, limits()).await.unwrap() {
        assert_eq!(outcome, Outcome::Done);
        batches += 1;
    }
    batches
}

#[tokio::test]
async fn larger_still_avifs_are_removed_deleted_and_purged_in_batches() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let _ = rustls::crypto::ring::default_provider().install_default();
    let seen = Seen::default();
    let api = fake_cloudflare(seen.clone()).await;
    let store = Store::memory();

    // A still: 1x AVIF larger (goes), 2x smaller (stays).
    let still = emote_file(
        &db,
        &store,
        1,
        1,
        &json!([
            entry("1x.webp", 100, false),
            entry("1x.avif", 150, false),
            entry("2x.webp", 200, false),
            entry("2x.avif", 120, false),
        ]),
    )
    .await;
    // An animation: the animated AVIF stays whatever its size; the larger static one goes.
    let animated = emote_file(
        &db,
        &store,
        2,
        8,
        &json!([
            entry("1x.webp", 100, false),
            entry("1x.avif", 900, false),
            entry("1x_static.webp", 50, true),
            entry("1x_static.avif", 60, true),
        ]),
    )
    .await;
    // Nothing to do.
    let clean = emote_file(&db, &store, 3, 1, &json!([entry("1x.webp", 100, false)])).await;

    // A badge picture.
    let badge_sha = [4u8; 32];
    let mut conn = db.conn().await;
    let (image, _) = cosmetics::insert_image(
        &mut conn,
        &NewImage {
            kind: CosmeticKind::Badge,
            sha256: &badge_sha,
            mime: "image/png",
            width: 72,
            height: 72,
            frame_count: 1,
            animated: false,
            storage_key: "originals/badge",
            created_by: None,
        },
    )
    .await
    .unwrap();
    let badge_files = json!([
        entry("1x.webp", 10, false),
        entry("1x.avif", 10, false),
        entry("2x.webp", 30, false),
        entry("2x.avif", 20, false),
    ]);
    cosmetics::set_image_variants(&mut conn, image.id, &badge_files)
        .await
        .unwrap();
    for v in badge_files.as_array().unwrap() {
        put(
            &store,
            &format!(
                "cosmetics/badges/{}/{}",
                hex(&badge_sha),
                v["name"].as_str().unwrap()
            ),
        )
        .await;
    }
    // Two batches of two emote files, then the cosmetics phase.
    jobs::enqueue(&mut conn, avif_backfill::KIND, &json!({ "batch": 2 }), 5)
        .await
        .unwrap();
    assert!(jobs::active(&mut conn, avif_backfill::KIND).await.unwrap());
    drop(conn);

    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: Some(Purge {
            http: reqwest::Client::new(),
            api,
            zone_id: "zone".to_owned(),
            token: "purge-token".to_owned(),
            cdn_url: "https://cdn.example.test".to_owned(),
        }),
        paddle: None,
        polar: None,
        stripe: None,
    };
    // emotes (2 files), emotes (1 file, short: done), cosmetics (1 image, short: done).
    assert_eq!(run_all(&ctx).await, 3);

    assert_eq!(
        names_of(&db, still).await,
        ["1x.webp", "2x.webp", "2x.avif"]
    );
    assert_eq!(
        names_of(&db, animated).await,
        ["1x.webp", "1x.avif", "1x_static.webp"]
    );
    assert_eq!(names_of(&db, clean).await, ["1x.webp"]);
    let mut conn = db.conn().await;
    let image = cosmetics::get_image(&mut conn, image.id)
        .await
        .unwrap()
        .unwrap();
    let kept: Vec<&str> = image
        .variants
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(kept, ["1x.webp", "2x.webp", "2x.avif"]);
    assert!(!jobs::active(&mut conn, avif_backfill::KIND).await.unwrap());

    let keys = store.keys();
    for gone in [
        format!("emotes/{}/1x.avif", hex(&[1; 32])),
        format!("emotes/{}/1x_static.avif", hex(&[2; 32])),
        format!("cosmetics/badges/{}/1x.avif", hex(&badge_sha)),
    ] {
        assert!(!keys.contains(&gone), "{gone}");
    }
    assert!(keys.contains(&format!("emotes/{}/1x.avif", hex(&[2; 32]))));
    assert!(keys.contains(&format!("emotes/{}/2x.avif", hex(&[1; 32]))));
    assert!(keys.contains(&format!("emotes/{}/1x.webp", hex(&[1; 32]))));
    let mut purged = seen.lock().unwrap().clone();
    purged.sort();
    assert_eq!(
        purged,
        [
            format!(
                "https://cdn.example.test/cosmetics/badges/{}/1x.avif",
                hex(&badge_sha)
            ),
            format!("https://cdn.example.test/emotes/{}/1x.avif", hex(&[1; 32])),
            format!(
                "https://cdn.example.test/emotes/{}/1x_static.avif",
                hex(&[2; 32])
            ),
        ]
    );

    // One audit entry per batch, with counts.
    let entries = audit::list(
        &mut conn,
        &audit::Filter {
            action: Some(AUDIT_ACTION),
            ..Default::default()
        },
        10,
    )
    .await
    .unwrap();
    assert_eq!(entries.len(), 3);
    let total = |key: &str| -> u64 {
        entries
            .iter()
            .map(|e| e.after_json.as_ref().unwrap()[key].as_u64().unwrap())
            .sum()
    };
    assert_eq!(total("scanned"), 4);
    assert_eq!(total("changed"), 3);
    assert_eq!(total("removed"), 3);
    assert_eq!(total("bytes"), 150 + 60 + 10);
    assert_eq!(total("orphaned"), 0);
    drop(conn);

    // Again: nothing changes, nothing is purged.
    let before = seen.lock().unwrap().len();
    let mut conn = db.conn().await;
    jobs::enqueue(&mut conn, avif_backfill::KIND, &json!({}), 5)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(run_all(&ctx).await, 2);
    assert_eq!(seen.lock().unwrap().len(), before);
    assert_eq!(
        names_of(&db, still).await,
        ["1x.webp", "2x.webp", "2x.avif"]
    );
    assert_eq!(store.keys(), keys);
    db.close().await;
}

#[tokio::test]
async fn a_store_that_cannot_delete_does_not_fail_the_batch() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    // A store nobody answers at: every delete fails at once (connection refused).
    let dead = Store::s3(cyex_tv_storage::S3Config {
        endpoint: Url::parse("http://127.0.0.1:1").unwrap(),
        bucket: "none".to_owned(),
        credentials: cyex_tv_storage::sigv4::Credentials {
            access_key_id: "test-key".to_owned(),
            secret_access_key: "test-secret".to_owned(),
            region: "auto".to_owned(),
        },
        upload_endpoint: None,
    })
    .unwrap();
    let id = emote_file(
        &db,
        &Store::memory(),
        5,
        1,
        &json!([
            entry("1x.webp", 100, false),
            entry("1x.avif", 150, false),
            entry("2x.webp", 100, false),
            entry("2x.avif", 150, false),
        ]),
    )
    .await;
    let ctx = Ctx {
        db: db.pool.clone(),
        store: Some(dead),
        purge: None,
        paddle: None,
        polar: None,
        stripe: None,
    };
    let mut conn = db.conn().await;
    jobs::enqueue(&mut conn, avif_backfill::KIND, &json!({}), 5)
        .await
        .unwrap();
    drop(conn);
    // The batch succeeds (emotes, then cosmetics), the list is already right, and the two
    // objects it could not delete are counted.
    assert_eq!(run_all(&ctx).await, 2);
    assert_eq!(names_of(&db, id).await, ["1x.webp", "2x.webp"]);
    let mut conn = db.conn().await;
    let entries = audit::list(
        &mut conn,
        &audit::Filter {
            action: Some(AUDIT_ACTION),
            ..Default::default()
        },
        10,
    )
    .await
    .unwrap();
    let orphaned: u64 = entries
        .iter()
        .map(|e| e.after_json.as_ref().unwrap()["orphaned"].as_u64().unwrap())
        .sum();
    assert_eq!(orphaned, 2);
    drop(conn);
    db.close().await;
}
