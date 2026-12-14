//! Site statistics (ADR 0072): every [`TICK_EVERY`] (and at start), recounts yesterday's and
//! today's daily totals, samples today's signed-in accounts, reads the totals and ranks the
//! emotes about hourly, and drops the visitor salts and marks of past days. The first run
//! backfills every day since the first account.

use std::time::Duration;

use chrono::{DateTime, Utc};
use cyex_tv_db::stats as db;
use sqlx::PgPool;

/// How often the statistics are recounted.
pub const TICK_EVERY: Duration = Duration::from_secs(10 * 60);

pub async fn tick(db_pool: &PgPool, now: DateTime<Utc>) -> Result<db::Rollup, cyex_tv_db::DbError> {
    let mut conn = db_pool.acquire().await?;
    db::rollup(&mut conn, now).await
}
