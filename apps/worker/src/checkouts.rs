//! The `stripe.checkout_close` job (ADR 0104): closes a checkout at Stripe that shouldn't be paid any
//! more, because its account was closed or its code turned off. One that was finished meanwhile is
//! left to the webhook, except that a trial promised not to renew stops renewing at once.
//!
//! Also [`release_lapsed_holds`]: the checkouts redeem codes are held for, once their time ran out.

use std::time::Duration;

use cyex_tv_db::jobs::Job;
use cyex_tv_db::{DbError, codes, polar_subscriptions};
use cyex_tv_stripe::Stripe;
use futures_util::future::join_all;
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
    close(&ctx.db, &stripe, checkout)
        .await
        .map_err(JobError::Retry)
}

/// Closes a checkout at Stripe. One that was finished may be of a code deleted since, which
/// [`release_lapsed_holds`] doesn't see: its renewal is stopped here, should the webhook never come.
pub async fn close(db: &PgPool, stripe: &Stripe, checkout: &str) -> Result<(), String> {
    let closed = stripe
        .close_checkout(checkout)
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!(%checkout, closed, "closed a checkout nobody should pay any more");
    if closed {
        return Ok(());
    }
    let mut conn = db.acquire().await.map_err(|e| e.to_string())?;
    let trial = codes::unconfirmed_trial(&mut conn, checkout)
        .await
        .map_err(|e| e.to_string())?;
    drop(conn);
    match trial.filter(|t| t.auto_renew != Some(true)) {
        Some(trial) => stop_renewal(db, stripe, &trial).await,
        None => Ok(()),
    }
}

/// How often lapsed code holds are released.
pub const HOLDS_EVERY: Duration = Duration::from_secs(60);
/// Holds released per round, at most. More wait for the next one.
pub const HOLDS_BATCH: i64 = 100;
/// Checkouts closed at the same time.
const HOLDS_AT_ONCE: usize = 5;
/// How much longer a finished checkout's hold lasts while its webhook is missing.
pub const FINISHED_HOLD_HOURS: i64 = 1;

/// Closes at Stripe the checkouts of code holds that ran out, and frees their code. One that was
/// finished keeps its code reserved for [`FINISHED_HOLD_HOURS`] more, for the webhook still to
/// come, and stops renewing now if that was promised; one Stripe can't close or tell about now is tried again next round. No connection is held
/// while Stripe answers, and two workers may run it at once. The round ends early when Stripe
/// answers none of [`HOLDS_AT_ONCE`]. Returns how many were released.
pub async fn release_lapsed_holds(db: &PgPool, stripe: &Stripe) -> Result<u64, DbError> {
    let mut conn = db.acquire().await?;
    let lapsed = codes::lapsed_holds(&mut conn, HOLDS_BATCH).await?;
    drop(conn);
    let mut released = 0;
    for holds in lapsed.chunks(HOLDS_AT_ONCE) {
        let done = join_all(holds.iter().map(|hold| settle(db, stripe, hold))).await;
        released += done.iter().filter(|d| **d == Settled::Released).count() as u64;
        if holds.len() == HOLDS_AT_ONCE && done.iter().all(|d| *d == Settled::NoAnswer) {
            break;
        }
    }
    Ok(released)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Settled {
    Released,
    Kept,
    NoAnswer,
}

/// Closes the checkout of one lapsed hold and frees its code, or keeps it when it was finished.
async fn settle(db: &PgPool, stripe: &Stripe, hold: &codes::LapsedHold) -> Settled {
    let checkout = hold.checkout_id.as_str();
    match stripe.close_checkout(checkout).await {
        Ok(true) => match release(db, &hold.provider, checkout).await {
            Ok(()) => Settled::Released,
            Err(err) => {
                tracing::error!(error = %err, %checkout, "releasing a code hold failed");
                Settled::Kept
            }
        },
        Ok(false) => {
            tracing::error!(%checkout, "a code's checkout was finished, but its webhook hasn't arrived: check the webhook at Stripe");
            // Without the webhook nobody else would ask for this before the first charge.
            if hold.auto_renew != Some(true)
                && let Err(err) = stop_renewal(db, stripe, hold).await
            {
                tracing::error!(error = %err, %checkout, "stopping a trial's renewal failed");
            }
            if let Err(err) = extend(db, checkout).await {
                tracing::error!(error = %err, %checkout, "extending a code hold failed");
            }
            Settled::Kept
        }
        Err(err) => {
            tracing::warn!(error = %err, %checkout, "closing a held code's checkout failed");
            Settled::NoAnswer
        }
    }
}

/// Stops the renewal of a finished trial that was promised not to renew. When Stripe doesn't take
/// it now, the job that does the same after a webhook keeps trying.
async fn stop_renewal(
    db: &PgPool,
    stripe: &Stripe,
    hold: &codes::LapsedHold,
) -> Result<(), String> {
    let session = stripe
        .checkout(&hold.checkout_id)
        .await
        .map_err(|e| e.to_string())?;
    let subscription = cyex_tv_stripe::id_of(&session["subscription"])
        .ok_or("the finished checkout names no subscription")?;
    let Err(err) = stripe.set_cancel_at_period_end(&subscription, true).await else {
        return Ok(());
    };
    tracing::warn!(error = %err, %subscription, "stopping a trial's renewal is left to the job");
    let mut conn = db.acquire().await.map_err(|e| e.to_string())?;
    polar_subscriptions::queue_revoke_at(
        &mut conn,
        &hold.provider,
        hold.account_id,
        &subscription,
        "trial_no_renew",
        "cancel",
        None,
        chrono::Duration::zero(),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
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
