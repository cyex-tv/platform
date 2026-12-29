//! The `polar.subscription_revoke` job (ADR 0049, 0104): ends a Polar or Stripe subscription (the
//! payload's `provider`; Polar when it names none) at once, so it
//! doesn't renew. Queued when an account is erased while its subscription is live, and when the
//! webhook's own revoke (after a refund, or of a second subscription of one account) failed or
//! timed out. With `"action": "cancel"` it only stops renewal at the period's end (an account
//! blocked for good or scheduled for deletion, a trial that doesn't renew). A closed account's
//! subscription whose last payment failed ends at once instead: the provider would keep trying to
//! take that payment. Each outcome is audited
//! (`shop.subscription_revoke`); a failure is retried with the jobs' backoff, and the last one is
//! audited as `failed` for staff.
//!
//! Needs the same `CYEX_TV_POLAR_*` and `CYEX_TV_STRIPE_*` settings as the api. Without a
//! provider's key its jobs wait for one, however long that takes.

use cyex_tv_db::jobs::{self, Job};
use cyex_tv_db::{audit, ids, polar_subscriptions};
use cyex_tv_polar::PolarError;
use cyex_tv_stripe::StripeError;
use serde_json::json;

use crate::{Ctx, JobError};

pub const KIND: &str = polar_subscriptions::REVOKE_JOB;

/// Tries without the provider set up that are counted: with them the wait between tries grows to
/// an hour. Later ones are given back, so the job doesn't run out before it is there.
const COUNTED_NOT_SET_UP: i32 = 10;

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
    let closed = cancel
        && job.payload["reason"]
            .as_str()
            .is_some_and(polar_subscriptions::of_closed_account);
    let mut failed = false;
    if cancel
        && let Some(account) = job.payload["account_id"].as_str().and_then(ids::from_text)
        && let Some(reason) = job.payload["reason"].as_str()
    {
        let retry = |err: String| JobError::Retry(err);
        let mut conn = ctx.db.acquire().await.map_err(|e| retry(e.to_string()))?;
        let wanted = polar_subscriptions::still_wanted(&mut conn, account, reason)
            .await
            .map_err(|e| retry(e.to_string()))?;
        if closed {
            failed = polar_subscriptions::payment_failed(&mut conn, subscription)
                .await
                .map_err(|e| retry(e.to_string()))?;
        }
        drop(conn);
        if !wanted {
            return record(&ctx, &job, "not_needed", None).await;
        }
    }
    // `cancel` stops renewing at the period's end (an account scheduled for deletion; undoable).
    // An error is what to record when the subscription has ended there already or is set to, and
    // what was said. Stripe's client takes both as done. A success says whether it ended at once.
    let result: Option<Result<bool, (Option<&str>, String)>> = if stripe {
        match ctx.stripe.clone().filter(|s| s.checkout_ready()) {
            Some(stripe) => {
                let done = if closed {
                    stripe.stop_charging(subscription).await
                } else if cancel {
                    let set = stripe.set_cancel_at_period_end(subscription, true).await;
                    set.map(|()| false)
                } else {
                    stripe.cancel_now(subscription).await.map(|()| true)
                };
                Some(done.map_err(|e| {
                    let gone = matches!(e, StripeError::Api { status: 404, .. });
                    (gone.then_some("already_gone"), e.to_string())
                }))
            }
            None => None,
        }
    } else {
        match ctx.polar.clone().filter(|p| p.checkout_ready()) {
            Some(polar) => {
                let done = if closed {
                    polar.stop_charging(subscription, failed).await
                } else if cancel {
                    let set = polar.set_cancel_at_period_end(subscription, true).await;
                    set.map(|()| false)
                } else {
                    polar.revoke_subscription(subscription).await.map(|()| true)
                };
                Some(done.map_err(|e| {
                    let over = match &e {
                        PolarError::Api { status: 404, .. } => Some("already_gone"),
                        e if e.already_canceled() => Some("already_canceled"),
                        _ => None,
                    };
                    (over, e.to_string())
                }))
            }
            None => None,
        }
    };
    let Some(result) = result else {
        tracing::error!(%subscription, provider = name, reason = %job.payload["reason"], "the payment provider isn't set up in the worker: a subscription that should end still renews");
        // Once, for staff.
        if job.attempts == COUNTED_NOT_SET_UP {
            record(&ctx, &job, &format!("{name}_not_set_up"), None).await?;
        }
        if job.attempts > COUNTED_NOT_SET_UP {
            let mut conn = ctx
                .db
                .acquire()
                .await
                .map_err(|e| JobError::Retry(e.to_string()))?;
            jobs::give_back_attempt(&mut conn, job.id)
                .await
                .map_err(|e| JobError::Retry(e.to_string()))?;
        }
        return Err(JobError::Retry(format!("{name} isn't configured")));
    };
    match result {
        Ok(ended) => {
            let outcome = if ended { "revoked" } else { "canceled" };
            record(&ctx, &job, outcome, None).await
        }
        Err((Some(over), _)) => record(&ctx, &job, over, None).await,
        Err((None, err)) => {
            tracing::warn!(error = %err, provider = name, %subscription, attempt = job.attempts, "revoking a subscription failed");
            if job.attempts >= job.max_attempts {
                record(&ctx, &job, "failed", Some(err.clone())).await?;
            }
            Err(JobError::Retry(err))
        }
    }
}
