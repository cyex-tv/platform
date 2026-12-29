//! The queue's jobs (ADR 0093): `offline_screen.convert` (`{ "id" }`),
//! `offline_screen.delete` (`{ "sha256" }`) and `offline_screen.forget_upload` (`{ "id" }`).
//!
//! A conversion can run twice, as when the worker dies on the way: nothing public exists before
//! its last step, which stores the files and marks the row in one go under the hash's lock, and
//! the upload itself is deleted only after that.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cyex_tv_db::avatars::hex;
use cyex_tv_db::jobs::{self as queue, Job};
use cyex_tv_db::offline_screen_jobs::{self as db, Facts, Upload, Wanted};
use cyex_tv_db::{DbError, blocklist, ids};
use cyex_tv_shared::offline_screens::{
    JOB_CONVERT, JOB_DELETE, JOB_FORGET_UPLOAD, MAX_BYTES, all_files, failure,
};
use cyex_tv_storage::files::FileError;
use cyex_tv_storage::{Put, Store, cache_control_for, offline_screen_key, upload_key};
use cyex_tv_worker::purge::Purge;
use cyex_tv_worker::{Ctx, Handlers, JobError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use tokio::sync::watch;
use uuid::Uuid;

use crate::convert::{self, Screen, Stage};
use crate::run::Tools;
use crate::{Failure, INPUT};

/// How often progress is written, and a deleted or stopped upload noticed.
const REPORT_EVERY: Duration = Duration::from_secs(2);

/// What the jobs work with.
#[derive(Clone)]
pub struct Media {
    /// The media bucket.
    pub store: Store,
    pub tools: Tools,
    /// Each job gets its own folder in here, gone when it ends.
    pub temp: PathBuf,
    /// Its `cdn_url` is the bucket's public address. `None` without a purge token.
    pub purge: Option<Purge>,
    /// Turns true when the service stops; a conversion then goes back into the queue.
    pub stop: watch::Receiver<bool>,
}

/// The three kinds, and nothing else: no other worker takes them, and this one takes no others.
pub fn handlers(media: &Media) -> Handlers {
    let (converting, deleting, forgetting) = (media.clone(), media.clone(), media.clone());
    Handlers::default()
        .on(JOB_CONVERT, move |ctx, job| {
            convert(ctx, converting.clone(), job)
        })
        .on(JOB_DELETE, move |ctx, job| {
            delete(ctx, deleting.clone(), job)
        })
        .on(JOB_FORGET_UPLOAD, move |ctx, job| {
            forget_upload(ctx, forgetting.clone(), job)
        })
}

/// The upload a job names.
fn upload_of(job: &Job) -> Result<Uuid, JobError> {
    job.payload
        .get("id")
        .and_then(Value::as_str)
        .and_then(|text| ids::from_text(text).or_else(|| Uuid::parse_str(text).ok()))
        .ok_or_else(|| JobError::Permanent("the job has no valid id".into()))
}

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

impl From<DbError> for Failure {
    fn from(err: DbError) -> Self {
        Self::Retry(err.to_string())
    }
}

impl From<sqlx::Error> for Failure {
    fn from(err: sqlx::Error) -> Self {
        Self::Retry(err.to_string())
    }
}

async fn stopped(mut stop: watch::Receiver<bool>) {
    // A closed channel means nobody will ever ask to stop.
    if stop.wait_for(|stop| *stop).await.is_err() {
        std::future::pending::<()>().await;
    }
}

pub async fn convert(ctx: Ctx, media: Media, job: Job) -> Result<(), JobError> {
    let id = upload_of(&job)?;
    let started = std::time::Instant::now();
    let done = tokio::select! {
        done = work(&ctx.db, &media, id) => done,
        // Dropping the work kills ffmpeg and removes the job's folder.
        () = stopped(media.stop.clone()) => {
            let mut conn = ctx.db.acquire().await.map_err(retry)?;
            queue::give_back_attempt(&mut conn, job.id).await.map_err(retry)?;
            return Err(JobError::Retry("the worker is stopping".into()));
        }
    };
    let outcome = match done {
        Ok(()) => {
            let seconds = started.elapsed().as_secs();
            tracing::info!(screen = %ids::to_text(id), seconds, "offline screen ready");
            Ok(())
        }
        Err(Failure::Cancelled) => {
            tracing::info!(screen = %ids::to_text(id), "upload gone or finished before; nothing to do");
            Ok(())
        }
        Err(Failure::File(code)) => {
            tracing::info!(screen = %ids::to_text(id), code, "upload refused");
            give_up(&ctx.db, id, code).await.map_err(retry)?;
            // A refused file is a normal day; one we couldn't convert deserves a look.
            if code == failure::CONVERT_FAILED {
                Err(JobError::Permanent("the file couldn't be converted".into()))
            } else {
                Ok(())
            }
        }
        Err(Failure::Retry(message)) => {
            if job.attempts < job.max_attempts {
                return Err(JobError::Retry(message));
            }
            give_up(&ctx.db, id, failure::CONVERT_FAILED)
                .await
                .map_err(retry)?;
            Err(JobError::Retry(message))
        }
    };
    discard_upload(&media.store, id).await;
    outcome
}

async fn give_up(pool: &PgPool, id: Uuid, code: &str) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    db::fail(&mut tx, id, code).await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes the uploaded bytes. One left behind is caught by the bucket's own rule for `uploads/`.
pub async fn discard_upload(store: &Store, id: Uuid) {
    if let Err(err) = store.delete(&upload_key(&ids::to_text(id))).await {
        tracing::warn!(screen = %ids::to_text(id), error = %err, "deleting an upload failed");
    }
}

async fn work(pool: &PgPool, media: &Media, id: Uuid) -> Result<(), Failure> {
    let mut conn = pool.acquire().await?;
    let Some(upload) = db::begin(&mut conn, id).await? else {
        return Err(Failure::Cancelled);
    };
    drop(conn);
    // Removed when dropped, however this ends.
    let folder = tempfile::Builder::new()
        .prefix(crate::clean::FOLDER_PREFIX)
        .tempdir_in(&media.temp)?;
    let (stage, seen) = watch::channel(Stage::Checking);
    let made = async {
        fetch(media, &upload, folder.path()).await?;
        let sha256 = hash(folder.path().join(INPUT)).await?;
        let mut conn = pool.acquire().await?;
        if !db::set_hash(&mut conn, id, &sha256).await? {
            return Err(Failure::Cancelled);
        }
        if blocked(&mut conn, &sha256).await? {
            return Err(Failure::file(failure::BLOCKED));
        }
        drop(conn);
        if publish(pool, media, &upload, &sha256, None).await? {
            tracing::info!(screen = %ids::to_text(id), "the same bytes were converted before");
            return Ok(None);
        }
        let screen = convert::convert(&media.tools, folder.path(), &stage).await?;
        Ok(Some((sha256, screen)))
    };
    let made = tokio::select! {
        made = made => made?,
        why = watch_row(pool, id, seen) => return Err(why),
    };
    // Not raced with the row's watcher: it takes the row's lock itself.
    if let Some((sha256, screen)) = made {
        publish(
            pool,
            media,
            &upload,
            &sha256,
            Some((folder.path(), &screen)),
        )
        .await?;
    }
    Ok(())
}

/// Whether staff removed an offline screen, or took down an emote, made from this file.
async fn blocked(conn: &mut PgConnection, sha256: &[u8]) -> Result<bool, DbError> {
    Ok(db::is_blocked(conn, sha256).await? || blocklist::blocks_file(conn, sha256).await?)
}

async fn fetch(media: &Media, upload: &Upload, folder: &Path) -> Result<(), Failure> {
    let declared = u64::try_from(upload.declared_bytes)
        .unwrap_or(0)
        .min(MAX_BYTES);
    let key = upload_key(&ids::to_text(upload.id));
    match media
        .store
        .get_to_file(&key, &folder.join(INPUT), declared)
        .await
    {
        Ok(Some(_)) => Ok(()),
        Ok(None) => {
            tracing::warn!(%key, "the uploaded object is missing");
            Err(Failure::file(failure::UNREADABLE))
        }
        Err(FileError::TooLarge(_)) => Err(Failure::file(failure::TOO_LARGE)),
        Err(err) => Err(Failure::Retry(err.to_string())),
    }
}

async fn hash(path: PathBuf) -> Result<[u8; 32], Failure> {
    tokio::task::spawn_blocking(move || {
        let mut file = std::fs::File::open(path)?;
        let mut hasher = Sha256::new();
        std::io::copy(&mut file, &mut hasher)?;
        Ok(hasher.finalize().into())
    })
    .await
    .map_err(|err| Failure::Retry(err.to_string()))?
}

/// Writes the progress every 2 seconds, and returns once the work is for nothing.
async fn watch_row(pool: &PgPool, id: Uuid, stage: watch::Receiver<Stage>) -> Failure {
    let mut tick = tokio::time::interval(REPORT_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let converting = match *stage.borrow() {
            Stage::Checking => None,
            Stage::Converting(percent) => Some(i16::from(percent.min(99))),
        };
        let wanted = async {
            let mut conn = pool.acquire().await?;
            db::progress(&mut conn, id, converting).await
        };
        match wanted.await {
            Ok(Wanted::Yes) => {}
            Ok(Wanted::Gone) => return Failure::Cancelled,
            Ok(Wanted::Restricted) => return Failure::file(failure::RESTRICTED),
            // The conversion goes on; the last step asks again.
            Err(err) => tracing::warn!(error = %err, "writing progress failed"),
        }
    }
}

/// Finishes an upload under the hash's lock: with files made just now (stored first), or, with
/// `None`, with those of an earlier screen of the same bytes. False when there is no such screen.
async fn publish(
    pool: &PgPool,
    media: &Media,
    upload: &Upload,
    sha256: &[u8],
    made: Option<(&Path, &Screen)>,
) -> Result<bool, Failure> {
    let mut tx = pool.begin().await?;
    db::lock_content(&mut tx, sha256).await?;
    // Staff may have blocked it since: the same lock covers their removal.
    if blocked(&mut tx, sha256).await? {
        return Err(Failure::file(failure::BLOCKED));
    }
    let facts = match made {
        None => match db::finished_before(&mut tx, sha256).await? {
            Some(facts) => facts,
            None => return Ok(false),
        },
        Some((folder, screen)) => {
            // Asked before the files go up, so a deleted upload leaves none behind.
            match db::progress(&mut tx, upload.id, None).await? {
                Wanted::Yes => {}
                Wanted::Gone => return Err(Failure::Cancelled),
                Wanted::Restricted => return Err(Failure::file(failure::RESTRICTED)),
            }
            store_files(&media.store, sha256, folder, screen).await?;
            facts(screen)
        }
    };
    if !db::finish(&mut tx, upload, sha256, &facts).await? {
        tx.rollback().await?;
        let mut conn = pool.acquire().await?;
        db::queue_delete(&mut conn, sha256).await?;
        return Err(Failure::Cancelled);
    }
    tx.commit().await?;
    Ok(true)
}

fn facts(screen: &Screen) -> Facts {
    let side = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
    let files: Vec<Value> = screen
        .files
        .iter()
        .filter_map(|f| Some(json!({ "height": f.height?, "bytes": f.bytes })))
        .collect();
    Facts {
        animated: screen.animated,
        width: side(screen.width),
        height: side(screen.height),
        duration_ms: screen.duration_ms.map(side),
        flashing: screen.flashing(),
        flash_score: screen.flash_score,
        files: Value::Array(files),
    }
}

async fn store_files(
    store: &Store,
    sha256: &[u8],
    folder: &Path,
    screen: &Screen,
) -> Result<(), Failure> {
    for file in &screen.files {
        let key = offline_screen_key(&hex(sha256), &file.name);
        let put = Put {
            content_type: match file.height {
                Some(_) => "video/mp4",
                None => "image/webp",
            },
            cache_control: cache_control_for(&key),
        };
        store
            .put_file(&key, &folder.join(&file.name), file.bytes, put)
            .await
            .map_err(|err| Failure::Retry(err.to_string()))?;
    }
    Ok(())
}

/// Deletes a hash's files, unless a screen uses them. After a staff removal none does; one that
/// runs late, when staff lifted the block and the screen was uploaded again, leaves them alone.
pub async fn delete(ctx: Ctx, media: Media, job: Job) -> Result<(), JobError> {
    let sha256 = job
        .payload
        .get("sha256")
        .and_then(Value::as_str)
        .and_then(unhex)
        .ok_or_else(|| JobError::Permanent("the job has no valid sha256".into()))?;
    let sha_hex = hex(&sha256);
    let mut tx = ctx.db.begin().await.map_err(retry)?;
    db::lock_content(&mut tx, &sha256).await.map_err(retry)?;
    if db::in_use(&mut tx, &sha256).await.map_err(retry)? {
        tracing::info!(sha256 = %sha_hex, "offline screen still in use; files kept");
        return Ok(());
    }
    let keys: Vec<String> = all_files()
        .iter()
        .map(|name| offline_screen_key(&sha_hex, name))
        .collect();
    for key in &keys {
        media.store.delete(key).await.map_err(retry)?;
    }
    match &media.purge {
        Some(purge) => purge.purge_folder(&keys).await?,
        None => {
            tracing::warn!(sha256 = %sha_hex, "no Cloudflare purge token; cached copies expire on their own");
        }
    }
    tx.commit().await.map_err(retry)?;
    tracing::info!(sha256 = %sha_hex, "offline screen files deleted");
    Ok(())
}

/// Runs when an upload's signed URL is over. Until then it took the file again, also after the
/// screen was made or deleted, so what lies there now goes; a conversion still at it goes first.
async fn forget_upload(ctx: Ctx, media: Media, job: Job) -> Result<(), JobError> {
    let id = upload_of(&job)?;
    let mut conn = ctx.db.acquire().await.map_err(retry)?;
    if db::in_work(&mut conn, id).await.map_err(retry)? {
        return Err(JobError::Retry(
            "the upload is still being worked on".into(),
        ));
    }
    drop(conn);
    media
        .store
        .delete(&upload_key(&ids::to_text(id)))
        .await
        .map_err(retry)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..32)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
        .collect()
}
