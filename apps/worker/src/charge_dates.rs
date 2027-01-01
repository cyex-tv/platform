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
//!
//! What is asked for is kept on the subscription first ([`charge_dates::intend`]): an answer may get
//! lost, and the next job may be another one. Each job settles what it finds there. That includes a
//! switch of plan: a move takes it away at the provider, and it is planned again there unless its
//! person changed their mind or cancelled. One the provider refuses for good is audited
//! (`shop.plan_switch_refused`) and gone.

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
use sqlx::types::Uuid;
use sqlx::{Connection, PgPool, Postgres};

use crate::{Ctx, JobError};

pub const KIND: &str = charge_dates::SYNC_JOB;

/// Tries a date or a switch of plan the provider refuses gets before it is given up.
const REFUSED_TRIES: i32 = 5;
/// How often the provider refused to plan a switch again, in the payload.
const SWITCH_REFUSED: &str = "switch_refused";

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

    /// The plan a product to switch to is. One that isn't sold any more is the other plan than the
    /// one there is (`now`).
    fn plan_of(&self, product: &str, now: Plan) -> Plan {
        let (monthly, yearly) = match self {
            Self::Stripe(s) => (&s.cfg.monthly_price_id, &s.cfg.yearly_price_id),
            Self::Polar(p) => (
                &p.cfg.subscription_product_id,
                &p.cfg.subscription_yearly_product_id,
            ),
        };
        if yearly.as_deref() == Some(product) {
            Plan::Yearly
        } else if monthly.as_deref() == Some(product) || now == Plan::Yearly {
            Plan::Monthly
        } else {
            Plan::Yearly
        }
    }

    /// Plans a switch of plan for the next renewal.
    async fn switch_to(&self, subscription: &str, product: &str, plan: Plan) -> Result<(), Failed> {
        match self {
            Self::Stripe(s) => {
                s.schedule_price_change(subscription, product, plan == Plan::Yearly)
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

pub async fn run(ctx: Ctx, mut job: Job) -> Result<(), JobError> {
    let Some(account) = job.payload["account_id"].as_str().and_then(ids::from_text) else {
        return Err(JobError::Permanent("no account_id".into()));
    };
    let mut db = conn(&ctx.db).await?;
    let (row, free_until, lease) =
        match charge_dates::begin(&mut db, account).await.map_err(retry)? {
            Work::Nothing => return Ok(()),
            Work::Later(wait) => {
                // Queued again rather than failed: waiting for something else is no try.
                charge_dates::queue_again(&mut db, &job.payload, wait)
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
    let done = sync(&ctx, &mut job, &row, free_until).await;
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
    job: &mut Job,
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
    // Made before, and we didn't get to record it: the answer got lost, or we stopped. One that
    // wasn't made is over, or the charge a month later could pass for it.
    let (made_before, never_made) = match row.intended() {
        Some(made) if now.due.is_some_and(|due| made.reached(due)) => (Some(made), false),
        other => (None, other.is_some()),
    };
    if never_made {
        let mut db = conn(&ctx.db).await?;
        charge_dates::give_up(&mut db, row.id)
            .await
            .map_err(retry)?;
    }
    let Some(due) = now.due.filter(|_| now.renews) else {
        // Its event says so too, and lets go of a switch of plan that waits.
        return Ok(());
    };
    if let Some(made) = made_before {
        keep(ctx, row, made, None, free_until).await?;
    }
    let moved = match made_before {
        Some(made) => made.from.map(|from| (from, made.to)),
        None => row.charge_moved_from.zip(row.charge_moved_to),
    };
    let wanted = Charge {
        due,
        moved,
        free_until,
        now: Utc::now(),
    }
    .next()
    // The provider said no to this job for good.
    .filter(|_| job.payload[charge_dates::REFUSED].is_null());
    if let Some(made) = wanted {
        let switch = now.switch.as_deref().or(row.charge_switch_to.as_deref());
        let mut db = conn(&ctx.db).await?;
        let renews = charge_dates::intend(&mut db, row.id, made, switch)
            .await
            .map_err(retry)?;
        drop(db);
        if !renews {
            return Ok(());
        }
        match provider.charge_next_at(subscription, &now, made.to).await {
            Ok(seen_at) => keep(ctx, row, made, seen_at, free_until).await?,
            Err(err) => {
                tracing::warn!(error = %err.message, provider = %row.provider, %subscription, attempt = job.attempts, "moving a charge failed");
                if !err.refused || job.attempts < REFUSED_TRIES {
                    return Err(retry(err.message));
                }
                give_up(ctx, job, row, made, &err).await?;
            }
        }
    }
    put_back(ctx, job, &provider, row.id, subscription).await
}

/// Records a move the provider made.
async fn keep(
    ctx: &Ctx,
    row: &PolarSubscriptionRow,
    made: Move,
    seen_at: Option<DateTime<Utc>>,
    free_until: DateTime<Utc>,
) -> Result<(), JobError> {
    let mut db = conn(&ctx.db).await?;
    let mut tx = db.begin().await.map_err(retry)?;
    let news = charge_dates::finish(&mut tx, row.id, made, seen_at)
        .await
        .map_err(retry)?;
    if news {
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
    }
    tx.commit().await.map_err(retry)
}

/// The provider won't take the date: the charge stays where it is, and the days come after what it
/// pays for. Staff see it in the audit log. The job remembers it, for when it is tried again for
/// the switch of plan.
async fn give_up(
    ctx: &Ctx,
    job: &mut Job,
    row: &PolarSubscriptionRow,
    wanted: Move,
    err: &Failed,
) -> Result<(), JobError> {
    job.payload[charge_dates::REFUSED] = json!(true);
    let mut db = conn(&ctx.db).await?;
    let mut tx = db.begin().await.map_err(retry)?;
    jobs::set_payload(&mut tx, job.id, &job.payload)
        .await
        .map_err(retry)?;
    charge_dates::give_up(&mut tx, row.id)
        .await
        .map_err(retry)?;
    record(
        &mut tx,
        row,
        "shop.charge_move_refused",
        json!({ "wanted": text(wanted.to), "error": err.message }),
    )
    .await
    .map_err(retry)?;
    tx.commit().await.map_err(retry)
}

/// Plans a switch of plan again that a move took away at the provider, this one or one before. Both
/// our row and the provider are read anew first: its person may have taken the switch back, or
/// cancelled.
async fn put_back(
    ctx: &Ctx,
    job: &mut Job,
    provider: &Provider,
    id: Uuid,
    subscription: &str,
) -> Result<(), JobError> {
    let mut db = conn(&ctx.db).await?;
    let row = polar_subscriptions::get(&mut db, id).await.map_err(retry)?;
    drop(db);
    let Some((row, product)) = row
        .filter(|r| runs(&r.status) && !r.cancel_at_period_end)
        .and_then(|r| r.charge_switch_to.clone().map(|product| (r, product)))
    else {
        return Ok(());
    };
    let now = provider
        .now(subscription)
        .await
        .map_err(|e| retry(e.message))?;
    if !now.renews {
        return Ok(());
    }
    // There already, when only telling us of that failed.
    let product = now.switch.clone().unwrap_or(product);
    let plan = provider.plan_of(&product, Plan::from_db(&row.plan));
    let planned = match now.switch {
        Some(_) => Ok(()),
        None => provider.switch_to(subscription, &product, plan).await,
    };
    let refused = match planned {
        Ok(()) => None,
        Err(err) if err.refused => Some(err),
        Err(err) => return Err(retry(err.message)),
    };
    let mut db = conn(&ctx.db).await?;
    if let Some(err) = &refused {
        let times = job.payload[SWITCH_REFUSED].as_i64().unwrap_or(0) + 1;
        if times < i64::from(REFUSED_TRIES) {
            job.payload[SWITCH_REFUSED] = json!(times);
            jobs::set_payload(&mut db, job.id, &job.payload)
                .await
                .map_err(retry)?;
            return Err(retry(&err.message));
        }
    }
    let mut tx = db.begin().await.map_err(retry)?;
    let pending = refused.is_none().then_some((plan, now.due));
    polar_subscriptions::set_pending(&mut tx, id, pending)
        .await
        .map_err(retry)?;
    if let Some(err) = refused {
        tracing::error!(error = %err.message, provider = %row.provider, %subscription, "a switch of plan is lost");
        record(
            &mut tx,
            &row,
            "shop.plan_switch_refused",
            json!({ "product": product, "plan": plan.as_str(), "error": err.message }),
        )
        .await
        .map_err(retry)?;
    }
    tx.commit().await.map_err(retry)
}

#[cfg(test)]
mod tests {
    use super::*;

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
