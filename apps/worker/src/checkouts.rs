//! The `stripe.checkout_close` job (ADR 0104): closes a checkout at Stripe that shouldn't be paid any
//! more, because its account was closed or its hold ran out. One that was finished meanwhile is left
//! to the webhook.

use cyex_tv_db::jobs::Job;
use cyex_tv_db::polar_subscriptions;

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
