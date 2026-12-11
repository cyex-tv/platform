//! Yearly stats (ADR 0066): after a Berlin year has ended, stores the numbers that only exist as
//! current state, once. Runs with the periodic clean-up, which also fires at start, so a New Year
//! the worker slept through is caught up. Nothing is written for years before 2027.

use chrono::{DateTime, Utc};
use cyex_tv_db::yearly_stats as db;
use sqlx::PgPool;

/// Snapshots the year that ended before `now`, when it has not been done. Returns the year this
/// call wrote.
pub async fn tick(
    db_pool: &PgPool,
    now: DateTime<Utc>,
) -> Result<Option<i32>, cyex_tv_db::DbError> {
    let Some(year) = db::year_to_snapshot(now) else {
        return Ok(None);
    };
    let mut conn = db_pool.acquire().await?;
    Ok(db::snapshot_year(&mut conn, year).await?.then_some(year))
}
