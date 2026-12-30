//! The `stripe.checkout_close` job (ADR 0104): closes a checkout at Stripe that shouldn't be paid any
//! more, because its account was closed. One that was finished meanwhile is left to the webhook.
//!
//! Also [`release_lapsed_holds`]: the checkouts redeem codes are held for, once their time ran out.

use std::time::Duration;

use cyex_tv_db::jobs::Job;
use cyex_tv_db::{DbError, codes, polar_subscriptions};
use cyex_tv_stripe::Stripe;
use sqlx::PgPool;

use crate::{Ctx, JobError};

pub const KIND: &str = polar_subscriptions::CLOSE_CHECKOUT_JOB;

/// Stripe closes a checkout by itself after a day.
const RUNS_OUT_HOURS: i64 = 25;

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let Some(checkout) = job.payload["checkout_id"].as_str() else {
        return Err(JobError::Permanent("no checkout_id".into()));
    };
    if chrono::Utc::now() - job.created_at > chrono::Duration::hours(RUNS_OUT_HOURS) {
        return Ok(());
    }
    let Some(stripe) = ctx.stripe.clone().filter(|s| s.checkout_ready()) else {
        return Err(JobError::Retry("stripe isn't configured".into()));
    };
    match stripe.close_checkout(checkout).await {
        Ok(closed) => {
            tracing::info!(%checkout, closed, "closed a checkout nobody should pay any more");
            Ok(())
        }
        Err(err) => Err(JobError::Retry(err.to_string())),
    }
}

/// How often lapsed code holds are released.
pub const HOLDS_EVERY: Duration = Duration::from_secs(60);
/// Holds released per round, at most. More wait for the next one.
pub const HOLDS_BATCH: i64 = 100;
/// How much longer a finished checkout's hold lasts while its webhook is missing.
pub const FINISHED_HOLD_HOURS: i64 = 1;

/// Closes at Stripe the checkouts of code holds that ran out, and frees their code. One that was
/// finished keeps its code reserved for [`FINISHED_HOLD_HOURS`] more, for the webhook still to
/// come; one Stripe can't close or tell about now is tried again next round. No connection is held
/// while Stripe answers, and two workers may run it at once. Returns how many were released.
pub async fn release_lapsed_holds(db: &PgPool, stripe: &Stripe) -> Result<u64, DbError> {
    let mut conn = db.acquire().await?;
    let lapsed = codes::lapsed_holds(&mut conn, HOLDS_BATCH).await?;
    drop(conn);
    let mut released = 0;
    for hold in lapsed {
        let checkout = hold.checkout_id.as_str();
        match stripe.close_checkout(checkout).await {
            Ok(true) => match release(db, &hold.provider, checkout).await {
                Ok(()) => released += 1,
                Err(err) => {
                    tracing::error!(error = %err, %checkout, "releasing a code hold failed");
                }
            },
            Ok(false) => {
                tracing::warn!(%checkout, "a lapsed code hold's checkout was finished; waiting for its webhook");
                if let Err(err) = extend(db, checkout).await {
                    tracing::error!(error = %err, %checkout, "extending a code hold failed");
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, %checkout, "closing a held code's checkout failed");
            }
        }
    }
    Ok(released)
}

/// Keeps a finished checkout's code reserved until its webhook gives it.
async fn extend(db: &PgPool, checkout: &str) -> Result<(), DbError> {
    let mut conn = db.acquire().await?;
    let until = chrono::Utc::now() + chrono::Duration::hours(FINISHED_HOLD_HOURS);
    codes::extend_hold_of(&mut conn, checkout, until).await?;
    Ok(())
}

/// Marks a closed checkout and ends the hold that still belongs to it. A newer hold of the same
/// account on the code has another checkout, so it stays.
async fn release(db: &PgPool, provider: &str, checkout: &str) -> Result<(), DbError> {
    let mut tx = db.begin().await?;
    polar_subscriptions::close_checkout(&mut tx, provider, checkout).await?;
    codes::cancel_hold_of(&mut tx, checkout).await?;
    tx.commit().await?;
    Ok(())
}
