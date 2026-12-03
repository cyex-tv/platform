//! The `polar.subscription_revoke` job (ADR 0049): ends a Polar subscription at once, so it
//! doesn't renew. Queued when an account is erased while its subscription is live, and when the
//! webhook's own revoke (after a refund, or of a second subscription of one account) failed or
//! timed out. With `"action": "cancel"` it only stops renewal at the period's end (an account
//! scheduled for deletion, when the api couldn't reach Polar). Each outcome is audited
//! (`shop.subscription_revoke`); a failure is retried with the jobs' backoff, and the last one is
//! audited as `failed` for staff.
//!
//! Needs the same `CYEX_TV_POLAR_*` settings as the api. Without an access token the job waits
//! and is retried.

use cyex_tv_db::jobs::Job;
use cyex_tv_db::{audit, polar_subscriptions};
use cyex_tv_polar::PolarError;
use serde_json::json;

use crate::{Ctx, JobError};

pub const KIND: &str = polar_subscriptions::REVOKE_JOB;

async fn record(
    ctx: &Ctx,
    job: &Job,
    outcome: &str,
    error: Option<String>,
) -> Result<(), JobError> {
    let retry = |err: cyex_tv_db::DbError| JobError::Retry(err.to_string());
    let mut tx = ctx
        .db
        .begin()
        .await
        .map_err(|e| JobError::Retry(e.to_string()))?;
    let account = job.payload["account_id"].as_str().unwrap_or_default();
    audit::write(
        &mut tx,
        &audit::NewEntry {
            actor: None,
            action: "shop.subscription_revoke",
            target_kind: "account",
            target_id: account,
            before: None,
            after: Some(json!({
                "polar_subscription_id": job.payload["polar_subscription_id"],
                "polar_order_id": job.payload["polar_order_id"],
                "reason": job.payload["reason"],
                "outcome": outcome,
                "via": "worker",
                "attempt": job.attempts,
                "error": error,
            })),
        },
    )
    .await
    .map_err(retry)?;
    tx.commit()
        .await
        .map_err(|e| JobError::Retry(e.to_string()))
}

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let Some(subscription) = job.payload["polar_subscription_id"].as_str() else {
        return Err(JobError::Permanent("no polar_subscription_id".into()));
    };
    let Some(polar) = ctx.polar.clone().filter(|p| p.checkout_ready()) else {
        if job.attempts >= job.max_attempts {
            record(&ctx, &job, "polar_not_set_up", None).await?;
        }
        return Err(JobError::Retry("Polar isn't configured".into()));
    };
    let cancel = job.payload["action"].as_str() == Some("cancel");
    let result = if cancel {
        // Stop renewing at the period's end (an account scheduled for deletion; undoable).
        polar.set_cancel_at_period_end(subscription, true).await
    } else {
        polar.revoke_subscription(subscription).await
    };
    match result {
        Ok(()) => {
            record(
                &ctx,
                &job,
                if cancel { "canceled" } else { "revoked" },
                None,
            )
            .await
        }
        // Already ended there.
        Err(PolarError::Api { status: 404, .. }) => record(&ctx, &job, "already_gone", None).await,
        Err(err) => {
            tracing::warn!(error = %err, %subscription, attempt = job.attempts, "revoking a polar subscription failed");
            if job.attempts >= job.max_attempts {
                record(&ctx, &job, "failed", Some(err.to_string())).await?;
            }
            Err(JobError::Retry(err.to_string()))
        }
    }
}
