//! What tidies up behind the jobs.

use std::path::Path;
use std::time::Duration;

use cyex_tv_db::offline_screen_jobs as db;
use cyex_tv_db::{DbError, ids};
use cyex_tv_shared::offline_screens::failure;
use cyex_tv_storage::{Store, upload_key};
use sqlx::PgPool;

/// The start of the name of every job's folder.
pub const FOLDER_PREFIX: &str = "offline-screen-";
/// Uploads handled per round; the rest wait for the next.
const BATCH: i64 = 200;
/// No signed upload URL lives this long, so nothing arrives after its upload is cleaned up.
const URLS_DEAD_AFTER_HOURS: i64 = 2;

/// One round: uploads never finalized (their bytes, then their row), and uploads whose worker
/// was killed on the last try, which fail so their owner can start again. Returns how many.
pub async fn round(pool: &PgPool, store: &Store) -> Result<u64, DbError> {
    let mut handled = 0;
    // Jobs a killed worker left running on their last attempt; the main worker does this hourly.
    cyex_tv_worker::sweep_exhausted(pool).await?;
    let mut conn = pool.acquire().await?;
    let before = chrono::Utc::now() - chrono::Duration::hours(URLS_DEAD_AFTER_HOURS);
    for id in db::abandoned(&mut conn, before, BATCH).await? {
        // Bytes first: an object that can't be deleted keeps its row for the next round.
        if let Err(err) = store.delete(&upload_key(&ids::to_text(id))).await {
            tracing::warn!(error = %err, "deleting an abandoned upload failed");
            continue;
        }
        db::forget(&mut conn, id).await?;
        handled += 1;
    }
    for id in db::stranded(&mut conn).await? {
        tracing::warn!(screen = %ids::to_text(id), "no job is left for this upload");
        db::fail(&mut conn, id, failure::CONVERT_FAILED).await?;
        crate::jobs::discard_upload(store, id).await;
        handled += 1;
    }
    Ok(handled)
}

/// Removes job folders a killed worker left behind. Only ones older than any job may run.
pub fn leftovers(temp: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(temp)? {
        let entry = entry?;
        let old = entry
            .metadata()?
            .modified()?
            .elapsed()
            .is_ok_and(|age| age > Duration::from_secs(3600));
        if old
            && entry
                .file_name()
                .to_string_lossy()
                .starts_with(FOLDER_PREFIX)
        {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}
