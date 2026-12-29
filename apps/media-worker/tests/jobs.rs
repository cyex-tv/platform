//! The jobs against a real Postgres, the in-memory store and the real ffmpeg.
//! Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

mod common;

use std::path::PathBuf;
use std::time::Duration;

use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, jobs};
use cyex_tv_media_worker::clean;
use cyex_tv_media_worker::jobs::{Media, handlers};
use cyex_tv_media_worker::run::Tools;
use cyex_tv_shared::model::Platform;
use cyex_tv_shared::offline_screens::{JOB_CONVERT, JOB_DELETE, JOB_FORGET_UPLOAD};
use cyex_tv_storage::{IMMUTABLE, Put, Store, offline_screen_key, upload_key};
use cyex_tv_worker::{Ctx, Limits, Outcome, run_one};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tokio::sync::watch;
use uuid::Uuid;

struct World {
    db: TestDb,
    store: Store,
    media: Media,
    stop: watch::Sender<bool>,
    _temp: tempfile::TempDir,
}

/// ffmpeg that isn't there, for jobs that must not need it.
fn no_tools() -> Tools {
    Tools {
        ffmpeg: PathBuf::from("/nowhere/ffmpeg"),
        ffprobe: PathBuf::from("/nowhere/ffprobe"),
        sandbox: None,
    }
}

impl World {
    async fn new(tools: Tools) -> Option<Self> {
        let db = TestDb::new().await?;
        let store = Store::memory();
        let temp = tempfile::tempdir().unwrap();
        let (stop, stopping) = watch::channel(false);
        let media = Media {
            store: store.clone(),
            tools,
            temp: temp.path().to_owned(),
            purge: None,
            stop: stopping,
        };
        Some(Self {
            db,
            store,
            media,
            stop,
            _temp: temp,
        })
    }

    fn pool(&self) -> &PgPool {
        &self.db.pool
    }

    async fn account(&self, name: &str) -> Uuid {
        let mut conn = self.db.conn().await;
        // Platform IDs are digits.
        let digits: String = name.bytes().map(|b| b.to_string()).collect();
        let profile = Profile {
            platform: Platform::Twitch,
            platform_user_id: &digits,
            login: name,
            display_name: name,
            avatar: None,
        };
        accounts::sign_in(&mut conn, profile)
            .await
            .unwrap()
            .account
            .id
    }

    /// A finalized upload of `bytes`, with its job.
    async fn upload(&self, account: Uuid, bytes: &[u8]) -> Uuid {
        let id = self
            .row(account, bytes.len(), "checking", "15 minutes")
            .await;
        self.stage(id, bytes).await;
        let mut conn = self.db.conn().await;
        jobs::enqueue(
            &mut conn,
            JOB_CONVERT,
            &json!({ "id": ids::to_text(id) }),
            3,
        )
        .await
        .unwrap();
        id
    }

    async fn stage(&self, id: Uuid, bytes: &[u8]) {
        let put = Put {
            content_type: "video/mp4",
            cache_control: None,
        };
        let key = upload_key(&ids::to_text(id));
        self.store
            .put(&key, bytes.to_vec().into(), put)
            .await
            .unwrap();
    }

    async fn row(&self, account: Uuid, bytes: usize, state: &str, expires_in: &str) -> Uuid {
        let id = ids::new_id();
        sqlx::query(
            "INSERT INTO offline_screens (id, account_id, state, declared_bytes, declared_mime, expires_at)
             VALUES ($1, $2, $3, $4, 'video/mp4', now() + $5::interval)",
        )
        .bind(id)
        .bind(account)
        .bind(state)
        .bind(bytes as i64)
        .bind(expires_in)
        .execute(self.pool())
        .await
        .unwrap();
        id
    }

    async fn run(&self) -> Option<Outcome> {
        let ctx = Ctx {
            db: self.pool().clone(),
            store: None,
            purge: None,
            polar: None,
            stripe: None,
        };
        run_one(&ctx, &handlers(&self.media), Limits::default())
            .await
            .unwrap()
            .map(|(_, outcome)| outcome)
    }

    /// Deletes a screen's row and runs the deletion of its files, queued with `payload`.
    async fn gone(&self, id: Uuid, payload: &Value) {
        sqlx::query("DELETE FROM offline_screens WHERE id = $1")
            .bind(id)
            .execute(self.pool())
            .await
            .unwrap();
        let mut conn = self.db.conn().await;
        jobs::enqueue(&mut conn, JOB_DELETE, payload, 3)
            .await
            .unwrap();
        drop(conn);
        assert_eq!(self.run().await, Some(Outcome::Done));
    }

    /// The row as JSON; null when it is gone.
    async fn screen(&self, id: Uuid) -> Value {
        sqlx::query_scalar("SELECT to_jsonb(s) FROM offline_screens s WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .unwrap()
            .unwrap_or(Value::Null)
    }

    async fn current(&self, account: Uuid) -> Option<Uuid> {
        sqlx::query_scalar("SELECT current_offline_screen_id FROM accounts WHERE id = $1")
            .bind(account)
            .fetch_one(self.pool())
            .await
            .unwrap()
    }

    async fn block(&self, bytes: &[u8]) {
        sqlx::query("INSERT INTO offline_screen_blocked_hashes (sha256) VALUES ($1)")
            .bind(Sha256::digest(bytes).to_vec())
            .execute(self.pool())
            .await
            .unwrap();
    }

    fn folder_is_empty(&self) -> bool {
        std::fs::read_dir(&self.media.temp)
            .unwrap()
            .next()
            .is_none()
    }
}

fn sha_hex(bytes: &[u8]) -> String {
    cyex_tv_db::avatars::hex(&Sha256::digest(bytes))
}

/// A second of moving picture; `n` makes different ones.
fn clip(tools: &Tools, n: u32) -> Vec<u8> {
    let folder = common::folder();
    common::make(
        tools,
        folder.path(),
        &format!(
            "-f lavfi -i testsrc2=s=1280x720:r=10:d=1,hue=h={n} -c:v libx264 -preset ultrafast \
             -pix_fmt yuv420p a.mp4"
        ),
    );
    std::fs::read(folder.path().join("a.mp4")).unwrap()
}

#[tokio::test]
async fn an_upload_becomes_the_accounts_screen_and_is_shared_by_its_bytes() {
    let Some(tools) = common::tools() else { return };
    let Some(mut world) = World::new(tools.clone()).await else {
        return;
    };
    let bytes = clip(&tools, 0);
    let ann = world.account("ann").await;
    let id = world.upload(ann, &bytes).await;
    assert_eq!(world.run().await, Some(Outcome::Done));

    let row = world.screen(id).await;
    assert_eq!(row["state"], "ready", "{row}");
    assert_eq!(row["progress"], 100);
    assert_eq!(row["animated"], true);
    assert_eq!((&row["width"], &row["height"]), (&json!(1280), &json!(720)));
    assert_eq!(row["duration_ms"], 1000);
    assert_eq!(row["flashing"], false);
    assert_eq!(row["files"][0]["height"], 720);
    assert_eq!(row["use_when_ready"], false);
    assert_eq!(world.current(ann).await, Some(id));
    let sha = sha_hex(&bytes);
    assert_eq!(
        world.store.keys(),
        ["720.mp4", "frames.webp", "poster.webp"].map(|f| format!("offline-screens/{sha}/{f}")),
        "the upload itself is gone"
    );
    let video = world
        .store
        .get(&world.store.keys()[0])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(video.content_type.as_deref(), Some("video/mp4"));
    assert_eq!(video.cache_control.as_deref(), Some(IMMUTABLE));
    assert_eq!(row["files"][0]["bytes"], video.bytes.len());
    assert!(world.folder_is_empty());

    // The same bytes from someone else: no ffmpeg needed.
    world.media.tools = no_tools();
    let bob = world.account("bob").await;
    let again = world.upload(bob, &bytes).await;
    assert_eq!(world.run().await, Some(Outcome::Done));
    let copy = world.screen(again).await;
    assert_eq!(copy["state"], "ready");
    for field in [
        "files",
        "width",
        "height",
        "duration_ms",
        "animated",
        "flash_score",
    ] {
        assert_eq!(copy[field], row[field], "{field}");
    }
    assert_eq!(world.current(bob).await, Some(again));

    // Ann deletes hers: Bob's still needs the files. They go with his.
    for (screen, left) in [(id, 3), (again, 0)] {
        world.gone(screen, &json!({ "sha256": sha })).await;
        assert_eq!(world.store.keys().len(), left);
    }
    world.db.close().await;
}

/// The deletion a staff removal queued, on its turn only after they lifted the block and the
/// screen was uploaded again. An older one still says `force`.
#[tokio::test]
async fn a_late_removal_leaves_a_screen_uploaded_again_alone() {
    let Some(world) = World::new(no_tools()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let removed = world.row(ann, 3, "failed", "15 minutes").await;
    let again = world.row(ann, 3, "checking", "15 minutes").await;
    sqlx::query(
        "UPDATE offline_screens SET state = 'ready', sha256 = $2, width = 1280, height = 720
          WHERE id = $1",
    )
    .bind(again)
    .bind(Sha256::digest(b"abc").to_vec())
    .execute(world.pool())
    .await
    .unwrap();
    let sha = sha_hex(b"abc");
    let put = Put {
        content_type: "image/webp",
        cache_control: None,
    };
    let key = offline_screen_key(&sha, "poster.webp");
    world
        .store
        .put(&key, b"x".to_vec().into(), put)
        .await
        .unwrap();
    for (screen, left) in [(removed, 1), (again, 0)] {
        world
            .gone(screen, &json!({ "sha256": sha, "force": true }))
            .await;
        assert_eq!(world.store.keys().len(), left);
    }
    world.db.close().await;
}

#[tokio::test]
async fn the_history_keeps_three_and_drops_the_files_of_the_rest() {
    let Some(tools) = common::tools() else { return };
    let Some(world) = World::new(tools.clone()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let clips: Vec<Vec<u8>> = (0..4).map(|n| clip(&tools, n * 40)).collect();
    let mut screens = Vec::new();
    for bytes in &clips {
        screens.push(world.upload(ann, bytes).await);
        while world.run().await.is_some() {}
    }
    assert_eq!(world.screen(screens[0]).await, Value::Null);
    for id in &screens[1..] {
        assert_eq!(world.screen(*id).await["state"], "ready");
    }
    let gone = sha_hex(&clips[0]);
    assert!(!world.store.keys().iter().any(|key| key.contains(&gone)));
    assert_eq!(world.store.keys().len(), 9);

    // The same file once more takes the place of its older entry.
    let again = world.upload(ann, &clips[2]).await;
    while world.run().await.is_some() {}
    assert_eq!(world.screen(screens[2]).await, Value::Null);
    assert_eq!(world.screen(screens[1]).await["state"], "ready");
    assert_eq!(world.current(ann).await, Some(again));
    assert_eq!(world.store.keys().len(), 9);
    world.db.close().await;
}

#[tokio::test]
async fn refused_uploads_say_why_and_leave_nothing() {
    let Some(world) = World::new(no_tools()).await else {
        return;
    };
    let ann = world.account("ann").await;
    // Not a video at all.
    let text = world.upload(ann, b"#EXTM3U\nfile:///etc/passwd").await;
    assert_eq!(world.run().await, Some(Outcome::Done));
    let row = world.screen(text).await;
    assert_eq!(
        (&row["state"], &row["error_code"]),
        (&json!("failed"), &json!("unsupported_format"))
    );
    assert!(row["error"].as_str().unwrap().contains("supported"));
    // Removed by staff before, as an offline screen or as an emote.
    world.block(b"bad").await;
    let emote: [u8; 32] = Sha256::digest(b"taken down").into();
    let mut conn = world.db.conn().await;
    cyex_tv_db::blocklist::add(&mut conn, Some(&emote), None, "test: an emote", None)
        .await
        .unwrap();
    drop(conn);
    for bytes in [&b"bad"[..], b"taken down"] {
        let blocked = world.upload(ann, bytes).await;
        while world.run().await.is_some() {}
        assert_eq!(world.screen(blocked).await["error_code"], "blocked");
    }
    // Larger than it said.
    let grown = world.row(ann, 3, "checking", "15 minutes").await;
    world.stage(grown, b"more than three").await;
    let mut conn = world.db.conn().await;
    jobs::enqueue(
        &mut conn,
        JOB_CONVERT,
        &json!({ "id": ids::to_text(grown) }),
        3,
    )
    .await
    .unwrap();
    drop(conn);
    while world.run().await.is_some() {}
    assert_eq!(world.screen(grown).await["error_code"], "too_large");
    // Deleted before its turn.
    let deleted = world.upload(ann, b"deleted").await;
    sqlx::query("DELETE FROM offline_screens WHERE id = $1")
        .bind(deleted)
        .execute(world.pool())
        .await
        .unwrap();
    assert_eq!(world.run().await, Some(Outcome::Done));

    assert!(world.store.keys().is_empty(), "{:?}", world.store.keys());
    assert!(world.folder_is_empty());
    assert_eq!(world.current(ann).await, None);
    world.db.close().await;
}

#[tokio::test]
async fn a_stopped_account_ends_a_conversion_on_its_way() {
    let Some(tools) = common::tools() else { return };
    let Some(world) = World::new(tools.clone()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let id = world.upload(ann, &clip(&tools, 0)).await;
    sqlx::query(
        "INSERT INTO offline_screen_restrictions (id, account_id, reason) VALUES ($1, $2, 'test')",
    )
    .bind(ids::new_id())
    .bind(ann)
    .execute(world.pool())
    .await
    .unwrap();
    assert_eq!(world.run().await, Some(Outcome::Done));
    assert_eq!(world.screen(id).await["error_code"], "restricted");
    while world.run().await.is_some() {}
    assert!(world.store.keys().is_empty());
    assert_eq!(world.current(ann).await, None);
    world.db.close().await;
}

#[tokio::test]
async fn failures_around_a_file_are_tried_again_and_then_told() {
    // An ffmpeg that can't be started is never the file's fault.
    let Some(world) = World::new(no_tools()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let id = world.upload(ann, b"\0\0\0\x18ftypisom0000isomiso2").await;
    let due = "UPDATE jobs SET run_after = now()";
    for _ in 0..2 {
        assert_eq!(world.run().await, Some(Outcome::Retrying));
        assert_eq!(world.screen(id).await["state"], "checking");
        assert_eq!(
            world.store.keys().len(),
            1,
            "the upload stays for the next try"
        );
        sqlx::query(due).execute(world.pool()).await.unwrap();
    }
    assert_eq!(world.run().await, Some(Outcome::Failed));
    assert_eq!(world.screen(id).await["error_code"], "convert_failed");
    while world.run().await.is_some() {}
    assert!(world.store.keys().is_empty());
    world.db.close().await;
}

#[tokio::test]
async fn stopping_the_service_puts_the_job_back() {
    let Some(tools) = common::tools() else { return };
    let Some(world) = World::new(tools.clone()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let id = world.upload(ann, &clip(&tools, 0)).await;
    let stop = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        world.stop.send_replace(true);
    };
    let (outcome, ()) = tokio::join!(world.run(), stop);
    assert_eq!(outcome, Some(Outcome::Retrying));
    let attempts: i32 = sqlx::query_scalar("SELECT attempts FROM jobs WHERE kind = $1")
        .bind(JOB_CONVERT)
        .fetch_one(world.pool())
        .await
        .unwrap();
    assert_eq!(attempts, 0);
    assert_ne!(world.screen(id).await["state"], "failed");
    assert_eq!(world.store.keys().len(), 1);
    world.db.close().await;
}

/// The signed URL takes a file again after the upload was finished: it goes when the URL is over.
#[tokio::test]
async fn a_file_sent_after_the_upload_was_finished_goes() {
    let Some(world) = World::new(no_tools()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let done = world.row(ann, 3, "failed", "-5 minutes").await;
    let deleted = ids::new_id();
    let at_work = world.row(ann, 3, "converting", "-5 minutes").await;
    for (id, outcome, left) in [
        (done, Outcome::Done, 0),
        (deleted, Outcome::Done, 0),
        (at_work, Outcome::Retrying, 1),
    ] {
        world.stage(id, b"abc").await;
        let mut conn = world.db.conn().await;
        let payload = json!({ "id": ids::to_text(id) });
        jobs::enqueue(&mut conn, JOB_FORGET_UPLOAD, &payload, 3)
            .await
            .unwrap();
        drop(conn);
        assert_eq!(world.run().await, Some(outcome));
        assert_eq!(world.store.keys().len(), left);
    }
    world.db.close().await;
}

#[tokio::test]
async fn the_clean_up_ends_what_nobody_finishes() {
    let Some(world) = World::new(no_tools()).await else {
        return;
    };
    let ann = world.account("ann").await;
    let old = world.row(ann, 3, "uploading", "-1 hour").await;
    let fresh = world.row(ann, 3, "uploading", "-1 hour").await;
    let open = world.row(ann, 3, "uploading", "10 minutes").await;
    for id in [old, fresh, open] {
        world.stage(id, b"abc").await;
    }
    sqlx::query(
        "UPDATE offline_screens SET created_at = now() - interval '3 hours' WHERE id = ANY($1)",
    )
    .bind([old, open])
    .execute(world.pool())
    .await
    .unwrap();
    let stranded = world.row(ann, 3, "converting", "-1 hour").await;
    world.stage(stranded, b"abc").await;
    let waiting = world.upload(ann, b"abc").await;

    assert_eq!(clean::round(world.pool(), &world.store).await.unwrap(), 2);
    assert_eq!(world.screen(old).await, Value::Null);
    assert_eq!(
        world.screen(fresh).await["state"],
        "uploading",
        "its URL may still work"
    );
    assert_eq!(world.screen(open).await["state"], "uploading");
    assert_eq!(world.screen(stranded).await["error_code"], "convert_failed");
    assert_eq!(world.screen(waiting).await["state"], "checking");
    assert_eq!(world.store.keys().len(), 3);
    world.db.close().await;
}
