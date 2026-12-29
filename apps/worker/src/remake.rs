//! Makes emotes uploaded before the 256 px size (`8x`) again from their stored originals, so they
//! get it too (ADR 0012, amendment 2026/12/23). Runs by itself after a deploy, newest first, a few
//! at a time, last in line and only while no emote is waiting, so uploads never queue behind it.
//!
//! The place it has reached is kept in memory only: a restart starts at the newest again and finds
//! nothing to do where it already was. An emote that can't be made again keeps the files it has,
//! and is tried once more after the next restart.

use cyex_tv_db::{DbError, files, ids, jobs};
use cyex_tv_media::encode::EMOTE_DETAIL;
use serde_json::json;
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::transcode;

/// How often the worker looks whether it can queue more.
pub const TICK_EVERY: std::time::Duration = std::time::Duration::from_secs(10);
/// Emotes queued at once.
pub const BATCH: i64 = 3;

/// How far it has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Remake {
    before: Option<Uuid>,
    done: bool,
}

impl Remake {
    /// Every emote that can have the size has been queued.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Queues the next few emotes, unless some are still waiting. Answers how many.
    pub async fn tick(&mut self, db: &PgPool) -> Result<usize, DbError> {
        if self.done {
            return Ok(0);
        }
        let mut conn = db.acquire().await?;
        if jobs::active(&mut conn, transcode::KIND).await? {
            return Ok(0);
        }
        let height = i32::try_from(EMOTE_DETAIL.px).unwrap_or(i32::MAX);
        let page = files::without_detail_before(&mut conn, self.before, height, BATCH).await?;
        for id in &page {
            let payload = json!({ "file_id": ids::to_text(*id) });
            jobs::enqueue(&mut conn, transcode::KIND, &payload, 3).await?;
            self.before = Some(*id);
        }
        self.done = page.is_empty();
        Ok(page.len())
    }
}
