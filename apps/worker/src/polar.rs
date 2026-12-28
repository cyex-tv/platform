//! The `polar.subscription_revoke` job (ADR 0049, 0104): ends a Polar or Stripe subscription (the
//! payload's `provider`; Polar when it names none) at once, so it
//! doesn't renew. Queued when an account is erased while its subscription is live, and when the
//! webhook's own revoke (after a refund, or of a second subscription of one account) failed or
//! timed out. With `"action": "cancel"` it only stops renewal at the period's end (an account
//! scheduled for deletion, when the api couldn't reach Polar). Each outcome is audited
//! (`shop.subscription_revoke`); a failure is retried with the jobs' backoff, and the last one is
//! audited as `failed` for staff.
//!
//! Needs the same `CYEX_TV_POLAR_*` and `CYEX_TV_STRIPE_*` settings as the api. Without a
//! provider's key its jobs wait and are retried.

use cyex_tv_db::jobs::Job;
use cyex_tv_db::{audit, polar_subscriptions};
use cyex_tv_polar::PolarError;
use cyex_tv_stripe::StripeError;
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
    let stripe = job.payload["provider"].as_str() == Some("stripe");
    let name = if stripe { "stripe" } else { "polar" };
    let cancel = job.payload["action"].as_str() == Some("cancel");
    // `cancel` stops renewing at the period's end (an account scheduled for deletion; undoable).
    // An error is whether the subscription is gone there already, and what was said.
    let result: Option<Result<(), (bool, String)>> = if stripe {
        match ctx.stripe.clone().filter(|s| s.checkout_ready()) {
            Some(stripe) => {
                let done = if cancel {
                    stripe.set_cancel_at_period_end(subscription, true).await
                } else {
                    stripe.cancel_now(subscription).await
                };
                Some(done.map_err(|e| {
                    let gone = matches!(e, StripeError::Api { status: 404, .. });
                    (gone, e.to_string())
                }))
            }
            None => None,
        }
    } else {
        match ctx.polar.clone().filter(|p| p.checkout_ready()) {
            Some(polar) => {
                let done = if cancel {
                    polar.set_cancel_at_period_end(subscription, true).await
                } else {
                    polar.revoke_subscription(subscription).await
                };
                Some(done.map_err(|e| {
                    let gone = matches!(e, PolarError::Api { status: 404, .. });
                    (gone, e.to_string())
                }))
            }
            None => None,
        }
    };
    let Some(result) = result else {
        if job.attempts >= job.max_attempts {
            record(&ctx, &job, &format!("{name}_not_set_up"), None).await?;
        }
        return Err(JobError::Retry(format!("{name} isn't configured")));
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
        Err((true, _)) => record(&ctx, &job, "already_gone", None).await,
        Err((false, err)) => {
            tracing::warn!(error = %err, provider = name, %subscription, attempt = job.attempts, "revoking a subscription failed");
            if job.attempts >= job.max_attempts {
                record(&ctx, &job, "failed", Some(err.clone())).await?;
            }
            Err(JobError::Retry(err))
        }
    }
}
