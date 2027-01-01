//! The `subscription.charge_sync` job (ADR 0117): sets the next charge of an account's renewing
//! subscription to the day everything it has runs out, at Stripe or Polar. Queued in the
//! transaction that gave or took days ([`charge_dates::ask`]).
//!
//! The date is worked out here, not in the job, so a job that runs twice or late sets the same date
//! again or none. The provider is asked where the subscription stands first: one that renewed
//! already, was canceled or ended is left alone. No database connection is held while it answers;
//! a lease on the subscription keeps two jobs from setting different dates at once. Each move is
//! audited (`shop.charge_moved`). Without an answer the job is tried again; a date the provider
//! refuses for good is audited (`shop.charge_move_refused`) and the charge stays where it is, with
//! the days still to come after it.

use chrono::{DateTime, SecondsFormat, Utc};
use cyex_tv_db::charge_dates::{self, Charge, Move, Work};
use cyex_tv_db::jobs::{self, Job};
use cyex_tv_db::polar_subscriptions::{self, PolarSubscriptionRow};
use cyex_tv_db::subscriptions::Plan;
use cyex_tv_db::{audit, ids};
use cyex_tv_polar::{Polar, PolarError};
use cyex_tv_stripe::{Stripe, StripeError};
use serde_json::{Value, json};
use sqlx::pool::PoolConnection;
use sqlx::{Connection, PgPool, Postgres};

use crate::{Ctx, JobError};

pub const KIND: &str = charge_dates::SYNC_JOB;

/// Tries a date the provider refuses gets before it is given up.
const REFUSED_TRIES: i32 = 5;
/// The switch of plan a move took away at the provider and still has to put back, in the payload.
const SWITCH: &str = "switch_to";
/// The move a try is about to ask for, in the payload.
const INTENDED: &str = "move";
/// Two dates this close are the same charge: providers keep whole seconds.
const SAME: chrono::Duration = chrono::Duration::minutes(1);

fn retry(err: impl std::fmt::Display) -> JobError {
    JobError::Retry(err.to_string())
}

async fn conn(db: &PgPool) -> Result<PoolConnection<Postgres>, JobError> {
    db.acquire().await.map_err(retry)
}

enum Provider {
    Stripe(std::sync::Arc<Stripe>),
    Polar(std::sync::Arc<Polar>),
}

/// Where the subscription stands at its provider.
struct Now {
    /// It will charge again: it runs and isn't set to end.
    renews: bool,
    due: Option<DateTime<Utc>>,
    /// What the plan it switches to at the renewal is sold as.
    switch: Option<String>,
    stripe: Option<cyex_tv_stripe::Subscription>,
}

/// A provider that didn't do what was asked.
struct Failed {
    message: String,
    /// It answered that it won't: asking again changes nothing.
    refused: bool,
}

fn refused(status: u16) -> bool {
    matches!(status, 400 | 402 | 404 | 422)
}

impl From<StripeError> for Failed {
    fn from(err: StripeError) -> Self {
        Self {
            refused: matches!(err, StripeError::Api { status, .. } if refused(status)),
            message: err.to_string(),
        }
    }
}

impl From<PolarError> for Failed {
    fn from(err: PolarError) -> Self {
        Self {
            refused: matches!(err, PolarError::Api { status, .. } if refused(status)),
            message: err.to_string(),
        }
    }
}

fn instant(raw: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw?)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

fn exact(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Micros, true)
}

/// The move an earlier try of the job asked the provider for.
fn intended(payload: &Value) -> Option<Move> {
    Some(Move {
        to: instant(payload[INTENDED]["to"].as_str())?,
        from: instant(payload[INTENDED]["from"].as_str()),
    })
}

fn runs(status: &str) -> bool {
    matches!(status, "active" | "trialing")
}

impl Provider {
    fn of(ctx: &Ctx, name: &str) -> Option<Self> {
        if name == "stripe" {
            let stripe = ctx.stripe.clone().filter(|s| s.checkout_ready())?;
            Some(Self::Stripe(stripe))
        } else {
            let polar = ctx.polar.clone().filter(|p| p.checkout_ready())?;
            Some(Self::Polar(polar))
        }
    }

    async fn now(&self, subscription: &str) -> Result<Now, Failed> {
        Ok(match self {
            Self::Stripe(stripe) => {
                let now = stripe.subscription(subscription).await?;
                let next = stripe.scheduled_price(&now).await?;
                Now {
                    renews: runs(&now.status) && !now.canceling,
                    due: now
                        .period_end
                        .and_then(|at| DateTime::from_timestamp(at, 0)),
                    switch: next.map(|(price, _)| price),
                    stripe: Some(now),
                }
            }
            Self::Polar(polar) => {
                let now = polar.subscription(subscription).await?;
                Now {
                    renews: runs(&now.status) && !now.canceling,
                    due: instant(now.period_end.as_deref()),
                    switch: now.next_product,
                    stripe: None,
                }
            }
        })
    }

    /// Sets the date. Returns how new the provider's state is then, by the clock its events are
    /// compared with.
    async fn charge_next_at(
        &self,
        subscription: &str,
        now: &Now,
        to: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>, Failed> {
        match self {
            Self::Stripe(stripe) => {
                let asked = Utc::now();
                if let Some(now) = &now.stripe {
                    stripe.charge_next_at(now, to.timestamp()).await?;
                }
                Ok(Some(asked))
            }
            Self::Polar(polar) => {
                if now.switch.is_some() {
                    polar.clear_pending_update(subscription).await?;
                }
                let until = to.to_rfc3339_opts(SecondsFormat::Secs, true);
                let done = polar.charge_next_at(subscription, &until).await?;
                Ok(instant(done.modified_at.as_deref()))
            }
        }
    }

    fn plan_of(&self, product: &str) -> Plan {
        let yearly = match self {
            Self::Stripe(s) => s.cfg.yearly_price_id.as_deref(),
            Self::Polar(p) => p.cfg.subscription_yearly_product_id.as_deref(),
        };
        if yearly == Some(product) {
            Plan::Yearly
        } else {
            Plan::Monthly
        }
    }

    /// Plans the switch of plan again for the renewal at its new date.
    async fn switch_to(&self, subscription: &str, product: &str) -> Result<(), Failed> {
        match self {
            Self::Stripe(s) => {
                let yearly = self.plan_of(product) == Plan::Yearly;
                s.schedule_price_change(subscription, product, yearly)
                    .await?;
            }
            Self::Polar(p) => p.schedule_product_change(subscription, product).await?,
        }
        Ok(())
    }
}

async fn record(
    conn: &mut sqlx::PgConnection,
    row: &PolarSubscriptionRow,
    action: &str,
    after: Value,
) -> Result<(), cyex_tv_db::DbError> {
    audit::write(
        conn,
        &audit::NewEntry {
            actor: None,
            action,
            target_kind: "account",
            target_id: &ids::to_text(row.account_id),
            before: Some(json!({
                "provider": row.provider,
                "polar_subscription_id": row.polar_subscription_id,
                "next_charge_at": row.current_period_end.map(text),
            })),
            after: Some(after),
        },
    )
    .await
    .map(|_| ())
}

fn text(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub async fn run(ctx: Ctx, job: Job) -> Result<(), JobError> {
    let Some(account) = job.payload["account_id"].as_str().and_then(ids::from_text) else {
        return Err(JobError::Permanent("no account_id".into()));
    };
    let mut db = conn(&ctx.db).await?;
    let (row, free_until, lease) =
        match charge_dates::begin(&mut db, account).await.map_err(retry)? {
            Work::Nothing => return Ok(()),
            Work::Later(wait) => {
                // Queued again rather than failed: waiting for something else is no try.
                charge_dates::queue(&mut db, account, wait)
                    .await
                    .map_err(retry)?;
                return Ok(());
            }
            Work::Ready {
                row,
                free_until,
                lease,
            } => (*row, free_until, lease),
        };
    drop(db);
    let done = sync(&ctx, &job, &row, free_until).await;
    // Whoever is next needn't wait for the lease to run out. It does, should this fail.
    if let Ok(mut db) = ctx.db.acquire().await
        && let Err(err) = charge_dates::let_go(&mut db, row.id, lease).await
    {
        tracing::warn!(error = %err, "giving back the lease of a charge date failed");
    }
    done
}

async fn sync(
    ctx: &Ctx,
    job: &Job,
    row: &PolarSubscriptionRow,
    free_until: DateTime<Utc>,
) -> Result<(), JobError> {
    let Some(subscription) = row.polar_subscription_id.as_deref() else {
        return Ok(());
    };
    let Some(provider) = Provider::of(ctx, &row.provider) else {
        return Err(JobError::Retry(format!(
            "{} isn't configured",
            row.provider
        )));
    };
    let now = provider
        .now(subscription)
        .await
        .map_err(|e| retry(e.message))?;
    let planned = job.payload[SWITCH].as_str().map(str::to_owned);
    let switch = now.switch.clone().or(planned.clone());
    // An earlier try moved the charge, and we didn't get to keep that.
    let moved_before = intended(&job.payload)
        .filter(|m| now.renews && now.due.is_some_and(|due| (due - m.to).abs() < SAME));
    let wanted = moved_before.or_else(|| {
        Charge {
            due: now.due.filter(|_| now.renews)?,
            moved: row.charge_moved(),
            free_until,
            now: Utc::now(),
        }
        .next()
    });
    let Some(made) = wanted else {
        return Ok(());
    };
    let seen_at = if moved_before.is_some() {
        None
    } else {
        // Kept before the provider is asked: its answer may not reach us.
        let mut payload = job.payload.clone();
        payload[INTENDED] = json!({ "to": exact(made.to), "from": made.from.map(exact) });
        payload[SWITCH] = json!(switch);
        let mut db = conn(&ctx.db).await?;
        jobs::set_payload(&mut db, job.id, &payload)
            .await
            .map_err(retry)?;
        drop(db);
        match provider.charge_next_at(subscription, &now, made.to).await {
            Ok(seen_at) => seen_at,
            Err(err) => {
                tracing::warn!(error = %err.message, provider = %row.provider, %subscription, attempt = job.attempts, "moving a charge failed");
                if err.refused && job.attempts >= REFUSED_TRIES {
                    return give_up(
                        ctx,
                        &provider,
                        row,
                        subscription,
                        switch.as_deref(),
                        made,
                        err,
                    )
                    .await;
                }
                return Err(retry(err.message));
            }
        }
    };
    let mut db = conn(&ctx.db).await?;
    let mut tx = db.begin().await.map_err(retry)?;
    charge_dates::finish(&mut tx, row.id, made, seen_at)
        .await
        .map_err(retry)?;
    record(
        &mut tx,
        row,
        "shop.charge_moved",
        json!({
            "next_charge_at": text(made.to),
            "moved_from": made.from.map(text),
            "free_until": text(free_until),
        }),
    )
    .await
    .map_err(retry)?;
    tx.commit().await.map_err(retry)?;
    drop(db);
    // Put back already, when only telling us of that failed.
    let switch = switch.filter(|_| !(moved_before.is_some() && now.switch.is_some()));
    match switch {
        Some(product) => put_back(ctx, &provider, row, subscription, &product, Some(made.to)).await,
        None => Ok(()),
    }
}

/// Plans the switch of plan again that moving the charge took away.
async fn put_back(
    ctx: &Ctx,
    provider: &Provider,
    row: &PolarSubscriptionRow,
    subscription: &str,
    product: &str,
    at: Option<DateTime<Utc>>,
) -> Result<(), JobError> {
    provider
        .switch_to(subscription, product)
        .await
        .map_err(|e| retry(e.message))?;
    let mut db = conn(&ctx.db).await?;
    polar_subscriptions::set_pending(&mut db, row.id, Some((provider.plan_of(product), at)))
        .await
        .map_err(retry)
}

/// The provider won't take the date: the charge stays where it is, and the days come after what it
/// pays for. Staff see it in the audit log.
async fn give_up(
    ctx: &Ctx,
    provider: &Provider,
    row: &PolarSubscriptionRow,
    subscription: &str,
    switch: Option<&str>,
    wanted: Move,
    err: Failed,
) -> Result<(), JobError> {
    if let Some(product) = switch {
        put_back(
            ctx,
            provider,
            row,
            subscription,
            product,
            row.current_period_end,
        )
        .await?;
    }
    let mut db = conn(&ctx.db).await?;
    record(
        &mut db,
        row,
        "shop.charge_move_refused",
        json!({ "wanted": text(wanted.to), "error": err.message }),
    )
    .await
    .map_err(retry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_try_remembers_what_it_asked_for() {
        let to = instant(Some("2027-03-03T10:00:00.123456Z")).unwrap();
        let from = instant(Some("2027-02-01T10:00:00Z"));
        let payload = json!({ INTENDED: { "to": exact(to), "from": from.map(exact) } });
        assert_eq!(intended(&payload), Some(Move { to, from }));
        let back = json!({ INTENDED: { "to": exact(to), "from": null } });
        assert_eq!(intended(&back), Some(Move { to, from: None }));
        assert_eq!(intended(&json!({ "account_id": "x" })), None);
    }

    #[test]
    fn only_a_clear_no_counts_as_refused() {
        for no in [400, 402, 404, 422] {
            assert!(refused(no), "{no}");
        }
        // A missing right, a lock, a limit or an outage can pass.
        for later in [401, 403, 408, 409, 429, 500, 503] {
            assert!(!refused(later), "{later}");
        }
    }
}
