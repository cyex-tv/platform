//! The `cosmetic.paint_avif` job (ADR 0096) against a real Postgres and the in-memory store.
//! Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::time::Duration;

use cyex_tv_db::cosmetics::{self, NewImage};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, jobs};
use cyex_tv_shared::model::CosmeticKind;
use cyex_tv_storage::{IMMUTABLE, Put, Store, cosmetic_original_key, sigv4};
use cyex_tv_worker::paint_avif::{self as job, Backfill, KIND};
use cyex_tv_worker::{Ctx, Limits, Outcome, paint_avif_handlers, run_one};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const LIMITS: Limits = Limits {
    lease: Duration::from_secs(60),
    timeout: Duration::from_secs(60),
    poll: Duration::from_millis(50),
};

fn gif(seed: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = GifEncoder::new(&mut out);
    enc.set_repeat(Repeat::Infinite).unwrap();
    for i in 0..3u8 {
        let picture = RgbaImage::from_fn(64, 32, |x, y| {
            Rgba([x as u8 * 4, y as u8 * 8, seed + i * 40, 255])
        });
        let delay = Delay::from_numer_denom_ms(80, 1);
        enc.encode_frame(Frame::from_parts(picture, 0, 0, delay))
            .unwrap();
    }
    drop(enc);
    out
}

fn webp(name: &str, size: u32) -> Value {
    json!({ "name": name, "format": "webp", "scale": 2, "width": 64, "height": 32,
            "size": size, "is_static": false, "url": "", "mime": "" })
}

/// A stored picture whose 2x and 4x WebP are recorded as `size` bytes.
async fn picture(db: &TestDb, store: &Store, kind: CosmeticKind, seed: u8, size: u32) -> Uuid {
    let bytes = gif(seed);
    let sha: [u8; 32] = Sha256::digest(&bytes).into();
    let key = cosmetic_original_key(&sigv4::hex(&sha));
    let put = Put {
        content_type: "image/gif",
        cache_control: None,
    };
    store.put(&key, bytes.into(), put).await.unwrap();
    let mut conn = db.conn().await;
    let new = NewImage {
        kind,
        sha256: &sha,
        mime: "image/gif",
        width: 64,
        height: 32,
        frame_count: 3,
        animated: true,
        storage_key: &key,
        created_by: None,
    };
    let (image, _) = cosmetics::insert_image(&mut conn, &new).await.unwrap();
    let files = json!([
        webp("1x.webp", size),
        webp("2x.webp", size),
        webp("4x.webp", size)
    ]);
    cosmetics::set_image_variants(&mut conn, image.id, &files)
        .await
        .unwrap();
    image.id
}

async fn names(db: &TestDb, id: Uuid) -> Vec<String> {
    let mut conn = db.conn().await;
    let image = cosmetics::get_image(&mut conn, id).await.unwrap().unwrap();
    let files = image.variants.as_array().unwrap().clone();
    files
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_owned())
        .collect()
}

fn ctx(db: &TestDb, store: &Store) -> Ctx {
    Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: None,
        paddle: None,
        polar: None,
        stripe: None,
    }
}

const ALL: [&str; 5] = ["1x.webp", "2x.webp", "4x.webp", "2x.avif", "4x.avif"];

#[tokio::test]
async fn large_paints_get_their_avif_sizes_one_at_a_time() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let ctx = ctx(&db, &store);
    let big = job::MIN_WEBP_BYTES;
    let paint = picture(&db, &store, CosmeticKind::Paint, 1, big).await;
    let light = picture(&db, &store, CosmeticKind::Paint, 2, big - 1).await;
    let badge = picture(&db, &store, CosmeticKind::Badge, 3, big).await;
    let newest = picture(&db, &store, CosmeticKind::Paint, 4, big).await;

    let mut backfill = Backfill::default();
    for id in [newest, paint] {
        assert!(backfill.tick(&db.pool).await.unwrap());
        assert!(
            !backfill.tick(&db.pool).await.unwrap(),
            "one waits already, so no second one is queued"
        );
        let (_, outcome) = run_one(&ctx, &paint_avif_handlers(), LIMITS)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(names(&db, id).await, ALL);
    }
    assert!(!backfill.tick(&db.pool).await.unwrap());
    assert!(!backfill.tick(&db.pool).await.unwrap());
    assert!(backfill.is_done());
    for id in [light, badge] {
        assert_eq!(names(&db, id).await, ALL[..3]);
    }

    let stored: Vec<String> = store
        .keys()
        .into_iter()
        .filter(|k| k.ends_with(".avif"))
        .collect();
    assert_eq!(stored.len(), 4, "{stored:?}");
    for key in stored {
        assert!(key.starts_with("cosmetics/paints/"), "{key}");
        let object = store.get(&key).await.unwrap().unwrap();
        assert_eq!(object.content_type.as_deref(), Some("image/avif"));
        assert_eq!(object.cache_control.as_deref(), Some(IMMUTABLE));
    }

    // A second job for the same paint has nothing to do and adds nothing twice.
    let mut conn = db.conn().await;
    let payload = json!({ "image_id": ids::to_text(paint) });
    assert!(
        !job::queue_if_wanted(&mut conn, paint, &payload)
            .await
            .unwrap()
    );
    jobs::enqueue(&mut conn, KIND, &payload, 3).await.unwrap();
    drop(conn);
    run_one(&ctx, &paint_avif_handlers(), LIMITS).await.unwrap();
    assert_eq!(names(&db, paint).await, ALL);
    db.close().await;
}

#[tokio::test]
async fn a_shutdown_puts_the_running_job_back() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let id = picture(&db, &store, CosmeticKind::Paint, 1, job::MIN_WEBP_BYTES).await;
    let mut conn = db.conn().await;
    let payload = json!({ "image_id": ids::to_text(id) });
    let queued = jobs::enqueue(&mut conn, KIND, &payload, 3).await.unwrap();
    let claimed = jobs::claim(&mut conn, &[KIND.to_owned()], chrono::Duration::hours(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((claimed.id, claimed.attempts), (queued, 1));
    drop(conn);
    let (stop, stopped) = tokio::sync::watch::channel(false);
    stop.send(true).unwrap();
    job::lane(ctx(&db, &store), paint_avif_handlers(), stopped).await;
    let mut conn = db.conn().await;
    let after = jobs::get(&mut conn, queued).await.unwrap().unwrap();
    assert_eq!((after.state.as_str(), after.attempts), ("queued", 0));
    drop(conn);
    db.close().await;
}
