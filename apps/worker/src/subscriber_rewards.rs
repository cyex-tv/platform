//! Subscriber rewards (ADR 0050): the `subscriber_rewards.run` job gives every launched reward
//! to whoever qualifies (or one pushed reward), and the scheduler tick queues a run at 00:00 and
//! 12:00 Europe/Berlin. A slot missed while the worker was down is the latest due slot at start,
//! so it is caught up at once.

use chrono::Utc;
use cyex_tv_db::jobs::Job;
use cyex_tv_db::subscriber_rewards as db;
use sqlx::PgPool;

use crate::{Ctx, JobError};

pub const KIND: &str = db::RUN_JOB;

/// How often the scheduler looks for a due slot.
pub const TICK_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let id = job.payload["run_id"]
        .as_str()
        .and_then(cyex_tv_db::ids::from_text)
        .ok_or_else(|| JobError::Permanent("no run_id".into()))?;
    let last_try = job.attempts >= job.max_attempts;
    match db::execute(&ctx.db, id, last_try).await {
        Ok(Some(outcome)) => {
            tracing::info!(
                run = %id,
                launched = outcome.launched,
                given = outcome.given,
                accounts = outcome.accounts,
                "subscriber rewards given"
            );
            Ok(())
        }
        // Not open any more (done, or failed as stuck): nothing to do.
        Ok(None) if !open(&ctx.db, id).await => Ok(()),
        // Another run holds the lock.
        Ok(None) => Err(JobError::Retry(
            "another subscriber reward run is going".into(),
        )),
        Err(err) => Err(JobError::Retry(err.to_string())),
    }
}

async fn open(db: &PgPool, id: sqlx::types::Uuid) -> bool {
    let Ok(mut conn) = db.acquire().await else {
        return true;
    };
    db::get_run(&mut conn, id)
        .await
        .ok()
        .flatten()
        .is_some_and(|r| r.state == "queued" || r.state == "running")
}

/// The scheduler's tick: queues the run of the latest due slot when it has none.
pub async fn tick(db: &PgPool) -> Result<bool, cyex_tv_db::DbError> {
    let mut conn = db.acquire().await?;
    Ok(db::tick(&mut conn, Utc::now()).await?.is_some())
}
