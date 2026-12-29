//! The profile picture jobs (ADR 0051) against a real Postgres and the in-memory store: files are
//! stored only while a picture still names their bytes (a picture deleted while it was encoded
//! doesn't get public files made again after `avatar.delete` ran), and a picture whose original
//! is missing is marked failed instead of staying "processing".
//! Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::io::Cursor;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::avatars::{self as db, NewAvatar};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, jobs};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use cyex_tv_worker::{Ctx, Handlers, Limits, Outcome, avatars as job, run_one};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

fn png(side: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbaImage::from_fn(side, side, |x, y| Rgba([x as u8, y as u8, 90, 255]))
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn ctx(db: &TestDb, store: &Store) -> Ctx {
    Ctx {
        db: db.pool.clone(),
        store: Some(store.clone()),
        purge: None,
        polar: None,
        stripe: None,
    }
}

async fn account(conn: &mut PgConnection, twitch_id: &str) -> Uuid {
    accounts::sign_in(
        conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: twitch_id,
            login: twitch_id,
            display_name: twitch_id,
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id
}

fn new_avatar(sha: &[u8]) -> NewAvatar<'_> {
    NewAvatar {
        sha256: sha,
        mime: "image/png",
        width: 64,
        height: 64,
        frame_count: 1,
        animated: false,
    }
}

#[tokio::test]
async fn files_are_stored_only_while_a_picture_names_them() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let ctx = ctx(&db, &store);
    let bytes = png(64);
    let sha: [u8; 32] = Sha256::digest(&bytes).into();
    let encoded = job::make(&bytes, &AtomicBool::new(false)).unwrap();
    let all: Vec<_> = encoded.webp.iter().collect();

    let mut conn = db.conn().await;
    let who = account(&mut conn, "9101").await;
    let row = db::insert(&mut conn, who, &new_avatar(&sha)).await.unwrap();
    // Deleted (by its owner, a 6th upload, erase or staff) while the worker encoded it.
    db::delete(&mut conn, who, row.avatar.id).await.unwrap();
    drop(conn);
    assert!(
        !job::store_while_named(&ctx, &store, &sha, &encoded.webp, &all)
            .await
            .unwrap()
    );
    assert!(
        !store.keys().iter().any(|k| k.starts_with("avatars/")),
        "{:?}",
        store.keys()
    );

    // Named: stored and ready.
    let mut conn = db.conn().await;
    let row = db::insert(&mut conn, who, &new_avatar(&sha)).await.unwrap();
    drop(conn);
    assert!(
        job::store_while_named(&ctx, &store, &sha, &encoded.webp, &all)
            .await
            .unwrap()
    );
    assert!(store.keys().iter().any(|k| k.starts_with("avatars/")));
    let mut conn = db.conn().await;
    let got = db::get(&mut conn, row.avatar.id).await.unwrap().unwrap();
    assert_eq!(got.state, "ready");
    drop(conn);
    db.close().await;
}

/// The deletion a staff removal queued, on its turn only after they lifted the block and the
/// picture was uploaded again. An older one still says `force`.
#[tokio::test]
async fn a_late_removal_leaves_a_picture_uploaded_again_alone() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let ctx = ctx(&db, &store);
    let bytes = png(64);
    let sha: [u8; 32] = Sha256::digest(&bytes).into();
    let encoded = job::make(&bytes, &AtomicBool::new(false)).unwrap();
    let all: Vec<_> = encoded.webp.iter().collect();
    let mut conn = db.conn().await;
    let who = account(&mut conn, "9104").await;
    let row = db::insert(&mut conn, who, &new_avatar(&sha)).await.unwrap();
    drop(conn);
    assert!(
        job::store_while_named(&ctx, &store, &sha, &encoded.webp, &all)
            .await
            .unwrap()
    );
    let handlers = Handlers::default().on(job::DELETE, job::delete);
    let limits = Limits {
        lease: Duration::from_secs(60),
        timeout: Duration::from_secs(60),
        poll: Duration::from_millis(50),
    };
    // Its files stay while a picture names them, and go with it.
    for left in [store.keys(), Vec::new()] {
        let mut conn = db.conn().await;
        if left.is_empty() {
            db::delete(&mut conn, who, row.avatar.id).await.unwrap();
        }
        let payload = json!({ "sha256": db::hex(&sha), "force": true });
        jobs::enqueue(&mut conn, job::DELETE, &payload, 3)
            .await
            .unwrap();
        drop(conn);
        let (_, outcome) = run_one(&ctx, &handlers, limits).await.unwrap().unwrap();
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(store.keys(), left);
    }
    db.close().await;
}

#[tokio::test]
async fn a_missing_original_marks_the_picture_failed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let store = Store::memory();
    let ctx = ctx(&db, &store);
    let bytes = png(48);
    let sha: [u8; 32] = Sha256::digest(&bytes).into();
    let mut conn = db.conn().await;
    let who = account(&mut conn, "9102").await;
    let row = db::insert(&mut conn, who, &new_avatar(&sha)).await.unwrap();
    jobs::enqueue(
        &mut conn,
        job::TRANSCODE,
        &json!({ "avatar_id": ids::to_text(row.avatar.id) }),
        3,
    )
    .await
    .unwrap();
    drop(conn);
    let handlers = Handlers::default().on(job::TRANSCODE, job::transcode);
    let limits = Limits {
        lease: Duration::from_secs(60),
        timeout: Duration::from_secs(60),
        poll: Duration::from_millis(50),
    };
    let (_, outcome) = run_one(&ctx, &handlers, limits).await.unwrap().unwrap();
    assert_eq!(outcome, Outcome::Failed);
    let mut conn = db.conn().await;
    let got = db::get(&mut conn, row.avatar.id).await.unwrap().unwrap();
    assert_eq!(got.state, "failed");
    assert!(got.error.is_some());
    drop(conn);
    db.close().await;
}

/// A picture that takes too long twice shows as failed instead of staying "processing".
#[tokio::test]
async fn a_picture_that_is_too_slow_twice_is_marked_failed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let ctx = ctx(&db, &Store::memory());
    let mut conn = db.conn().await;
    let who = account(&mut conn, "9103").await;
    let row = db::insert(&mut conn, who, &new_avatar(&[3; 32]))
        .await
        .unwrap();
    jobs::enqueue(
        &mut conn,
        job::TRANSCODE,
        &json!({ "avatar_id": ids::to_text(row.avatar.id) }),
        5,
    )
    .await
    .unwrap();
    drop(conn);
    let handlers = Handlers::default().on(job::TRANSCODE, |_, _| async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok(())
    });
    for (want, state) in [
        (Outcome::Retrying, "processing"),
        (Outcome::Failed, "failed"),
    ] {
        let limits = Limits {
            lease: Duration::from_secs(60),
            timeout: Duration::from_millis(200),
            poll: Duration::from_millis(50),
        };
        let (_, outcome) = run_one(&ctx, &handlers, limits).await.unwrap().unwrap();
        assert_eq!(outcome, want);
        let mut conn = db.conn().await;
        let got = db::get(&mut conn, row.avatar.id).await.unwrap().unwrap();
        assert_eq!(
            (got.state.as_str(), got.error.is_some()),
            (state, state == "failed")
        );
        // The retry is due now, not after its backoff.
        sqlx::query("UPDATE jobs SET run_after = now()")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    db.close().await;
}
