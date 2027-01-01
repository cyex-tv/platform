//! The worker: runs queued jobs and the periodic clean-up.
//!
//! - Jobs are claimed with `FOR UPDATE SKIP LOCKED` and leased; a worker that dies loses its
//!   lease, and the job runs again elsewhere.
//! - A failed attempt is retried with exponential backoff (10 s, 20 s, 40 s, ... up to an hour),
//!   until the job's `max_attempts`. A handler can also fail a job for good.
//! - Each job runs under a time limit. Memory limits come from the container.
//! - Pictures are decoded and encoded in processes of their own ([`make_process`]).
//! - New jobs `NOTIFY cyex_tv_jobs`, so an idle worker starts at once; it also polls, in case a
//!   notification is missed.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chrono::Utc;
use cyex_tv_db::jobs::{self, Job};
use cyex_tv_db::{
    audit, channel_counts, emotes, event_sessions, files, idempotency, ids, notifications,
    oauth_states, outbox, privacy, search, sessions, shop,
};
use cyex_tv_shared::metrics::{self, Labels, Registry};
use cyex_tv_storage::Store;
use sqlx::PgPool;
use sqlx::postgres::PgListener;

pub mod avatars;
pub mod avif_backfill;
pub mod charge_dates;
pub mod checkouts;
pub mod cosmetics;
pub mod discord_role;
pub mod emote_sets;
pub mod make_process;
pub mod paint_avif;
pub mod polar;
pub mod purge;
pub mod remake;
pub mod stats;
pub mod subscriber_rewards;
pub mod transcode;
pub mod uploads;
pub mod webhooks;
pub mod yearly_stats;

/// How a job failed.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// Worth another try (a network error, a busy store).
    #[error("{0}")]
    Retry(String),
    /// Won't work however often it runs (a corrupt file, a missing row).
    #[error("{0}")]
    Permanent(String),
}

/// Sets a flag when dropped. Held across an encode on a thread of the worker: when the time limit
/// drops the job's future, the flag tells that thread to stop, so retries don't pile up threads.
#[derive(Default)]
pub struct CancelOnDrop(Arc<AtomicBool>);

impl CancelOnDrop {
    /// The flag the blocking work checks.
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// How a failed media step ends its job: a stopped or failed encoder is tried again, anything
/// else is the file's fault.
pub fn media_failure(err: cyex_tv_media::MediaError) -> JobError {
    use cyex_tv_media::MediaError;
    match err {
        MediaError::Encode(message) => JobError::Retry(message),
        MediaError::Cancelled => JobError::Retry("cancelled".into()),
        other => JobError::Permanent(other.to_string()),
    }
}

/// The media limits a cosmetic (badge or paint) transcode job runs under: the numbers the API
/// stored on it (the uploader's effective limits, `limits` in the payload), cut at the configured
/// ceiling, else the configured limits. Never re-derived from a role, which may have changed
/// since the upload. Emotes don't use this: their rules are fixed (`Limits::emote()`).
pub fn job_limits(
    kind: cyex_tv_media::config::MediaKind,
    payload: &serde_json::Value,
) -> cyex_tv_media::Limits {
    let stored = payload.get("limits");
    let get = |key: &str| {
        stored
            .and_then(|l| l.get(key))
            .and_then(serde_json::Value::as_u64)
    };
    cyex_tv_media::config::MediaConfig::current().effective(
        kind,
        cyex_tv_media::config::Overrides {
            max_bytes: get("max_bytes").and_then(|n| usize::try_from(n).ok()),
            max_side: get("max_side").and_then(|n| u32::try_from(n).ok()),
            max_frames: get("max_frames").and_then(|n| u32::try_from(n).ok()),
        },
    )
}

/// What handlers can reach.
#[derive(Clone)]
pub struct Ctx {
    pub db: PgPool,
    /// `None` when storage isn't configured; handlers that need it wait for it.
    pub store: Option<Store>,
    /// Cloudflare cache purging for takedowns; `None` without a token.
    pub purge: Option<purge::Purge>,
    /// cyex.tv's Polar account, for revoking subscriptions (`polar.subscription_revoke`) and
    /// archiving cart products;
    /// `None` (or no access token) leaves those jobs waiting.
    pub polar: Option<Arc<cyex_tv_polar::Polar>>,
    /// cyex.tv's Stripe account, for ending its subscriptions (ADR 0104).
    pub stripe: Option<Arc<cyex_tv_stripe::Stripe>>,
}

pub type JobFuture = Pin<Box<dyn Future<Output = Result<(), JobError>> + Send>>;
pub type Handler = Arc<dyn Fn(Ctx, Job) -> JobFuture + Send + Sync>;

/// Handlers by job kind, and where their outcomes are counted.
#[derive(Clone, Default)]
pub struct Handlers {
    map: HashMap<String, Handler>,
    metrics: Option<Registry>,
}

impl Handlers {
    pub fn on<F, Fut>(mut self, kind: &str, handler: F) -> Self
    where
        F: Fn(Ctx, Job) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), JobError>> + Send + 'static,
    {
        self.map.insert(
            kind.to_owned(),
            Arc::new(move |ctx, job| Box::pin(handler(ctx, job)) as JobFuture),
        );
        self
    }

    /// Counts finished attempts (`cyex_tv_jobs_finished_total`) and their duration.
    pub fn with_metrics(mut self, registry: Registry) -> Self {
        self.metrics = Some(registry);
        self
    }

    pub fn kinds(&self) -> Vec<String> {
        let mut kinds: Vec<String> = self.map.keys().cloned().collect();
        kinds.sort();
        kinds
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long a claim lasts before another worker may take the job.
    pub lease: Duration,
    /// How long one attempt may run. Keep it below `lease`.
    pub timeout: Duration,
    /// How often an idle worker looks for jobs without a notification.
    pub poll: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            lease: Duration::from_secs(300),
            timeout: Duration::from_secs(120),
            poll: Duration::from_secs(10),
        }
    }
}

/// The wait before attempt `attempts + 1`: 10 s doubling, at most an hour.
pub fn backoff(attempts: i32) -> Duration {
    let exp = u32::try_from(attempts.saturating_sub(1))
        .unwrap_or(0)
        .min(9);
    Duration::from_secs((10u64 << exp).min(3600))
}

/// What happened to one job.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Will run again.
    Retrying,
    Failed,
}

impl Outcome {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Retrying => "retrying",
            Self::Failed => "failed",
        }
    }
}

/// The queue's gauges, read at scrape time: jobs not done, by kind and state. Alert when `due`
/// stays high.
pub async fn queue_metrics(db: &PgPool) -> String {
    let mut out = String::new();
    let mut conn = match db.acquire().await {
        Ok(conn) => conn,
        Err(err) => {
            tracing::warn!(error = %err, "metrics: no database connection");
            metrics::gauge(
                &mut out,
                "cyex_tv_metrics_db_up",
                "Whether the scrape reached the database.",
                &[(vec![], 0.0)],
            );
            return out;
        }
    };
    metrics::gauge(
        &mut out,
        "cyex_tv_metrics_db_up",
        "Whether the scrape reached the database.",
        &[(vec![], 1.0)],
    );
    match jobs::counts(&mut conn).await {
        Ok(rows) => {
            let samples: Vec<(Labels, f64)> = rows
                .into_iter()
                .map(|(kind, state, n)| (vec![("kind", kind), ("state", state)], n as f64))
                .collect();
            metrics::gauge(
                &mut out,
                "cyex_tv_jobs",
                "Jobs not done, by kind and state (due, waiting, running, failed).",
                &samples,
            );
        }
        Err(err) => tracing::warn!(error = %err, "metrics: job counts failed"),
    }
    out
}

fn chrono(d: Duration) -> chrono::Duration {
    chrono::Duration::from_std(d).unwrap_or(chrono::Duration::hours(1))
}

/// The queue's own jobs: transcodes, file deletions and cosmetics. Webhook deliveries run in
/// their own lanes (`webhook_handlers`, `run_lane`), so a slow receiver never holds these up.
pub fn main_handlers() -> Handlers {
    Handlers::default()
        .on(transcode::KIND, transcode::run)
        .on(purge::KIND, purge::run)
        .on(cosmetics::KIND, cosmetics::run)
        .on(polar::KIND, polar::run)
        .on(charge_dates::KIND, charge_dates::run)
        .on(checkouts::KIND, checkouts::run)
        .on(avatars::TRANSCODE, avatars::transcode)
        .on(avatars::DELETE, avatars::delete)
        .on(subscriber_rewards::KIND, subscriber_rewards::run)
        .on(avif_backfill::KIND, avif_backfill::run)
        .on(emotes::CLEAR_JOB, emote_sets::clear)
        .on(emotes::ANNOUNCE_JOB, emote_sets::announce)
        .on(emotes::RESTORE_JOB, emote_sets::restore)
}

/// Whether a job of `kind` makes a picture's files.
fn makes_pictures(kind: &str) -> bool {
    matches!(kind, transcode::KIND | avatars::TRANSCODE | cosmetics::KIND)
}

/// Webhook deliveries only (ADR 0034), for `webhooks::LANES` lanes of `run_lane`.
pub fn webhook_handlers() -> Handlers {
    Handlers::default().on(webhooks::KIND, webhooks::run)
}

/// The larger AVIF sizes of paints only (ADR 0096), for their own lane: they take minutes.
pub fn paint_avif_handlers() -> Handlers {
    Handlers::default().on(paint_avif::KIND, paint_avif::run)
}

/// How often an idle lane looks for work.
pub const LANE_POLL: Duration = Duration::from_secs(1);

/// Runs the jobs of `handlers`' kinds, one at a time, until `stop` turns true. Several lanes run
/// side by side; each claims its own job (`FOR UPDATE SKIP LOCKED`).
pub async fn run_lane(
    ctx: Ctx,
    handlers: Handlers,
    limits: Limits,
    mut stop: tokio::sync::watch::Receiver<bool>,
) {
    loop {
        loop {
            if *stop.borrow() {
                return;
            }
            match run_one(&ctx, &handlers, limits).await {
                Ok(Some(_)) => continue,
                Ok(None) => break,
                Err(err) => {
                    tracing::error!(error = %err, "job lane error");
                    break;
                }
            }
        }
        tokio::select! {
            changed = stop.changed() => if changed.is_err() || *stop.borrow() { return },
            () = tokio::time::sleep(LANE_POLL) => {}
        }
    }
}

/// Claims and runs one job. `None` when nothing is due.
pub async fn run_one(
    ctx: &Ctx,
    handlers: &Handlers,
    limits: Limits,
) -> Result<Option<(i64, Outcome)>, cyex_tv_db::DbError> {
    let kinds = handlers.kinds();
    if kinds.is_empty() {
        return Ok(None);
    }
    let mut conn = ctx.db.acquire().await?;
    // The webhook lanes give each channel its turn; the others take the next due job.
    let lease = chrono(limits.lease);
    let claimed = if kinds == [webhooks::KIND] {
        cyex_tv_db::webhooks::claim(&mut conn, lease).await?
    } else {
        jobs::claim(&mut conn, &kinds, lease).await?
    };
    let Some(job) = claimed else {
        return Ok(None);
    };
    drop(conn);
    let id = job.id;
    let attempts = job.attempts;
    let kind = job.kind.clone();
    let job_payload = job.payload.clone();
    let Some(handler) = handlers.map.get(&job.kind).cloned() else {
        return Ok(None);
    };

    let started = std::time::Instant::now();
    let result = match tokio::time::timeout(limits.timeout, handler(ctx.clone(), job)).await {
        Ok(result) => result,
        Err(_) => {
            let message = format!("timed out after {} s", limits.timeout.as_secs());
            // Once can be a busy server. A picture that is too slow twice stays too slow, and
            // everything else waits while it is tried.
            Err(if makes_pictures(&kind) && attempts >= 2 {
                JobError::Permanent(message)
            } else {
                JobError::Retry(message)
            })
        }
    };
    let mut conn = ctx.db.acquire().await?;
    let outcome = match result {
        Ok(()) => {
            jobs::complete(&mut conn, id).await?;
            Outcome::Done
        }
        Err(err) => {
            let permanent = matches!(err, JobError::Permanent(_));
            let state = jobs::fail(
                &mut conn,
                id,
                &err.to_string(),
                chrono(backoff(attempts)),
                permanent,
            )
            .await?;
            tracing::warn!(job = id, %kind, attempts, error = %err, %state, "job failed");
            if state == "failed" {
                if let Err(err) = job_failed_for_good(&ctx.db, &kind, &job_payload).await {
                    tracing::warn!(job = id, error = %err, "telling uploaders of a failed job failed");
                }
                Outcome::Failed
            } else {
                Outcome::Retrying
            }
        }
    };
    let elapsed = started.elapsed();
    if let Some(registry) = &handlers.metrics {
        let labels: Labels = vec![
            ("kind", kind.clone()),
            ("outcome", outcome.label().to_owned()),
        ];
        registry.inc(
            "cyex_tv_jobs_finished_total",
            "Job attempts finished, by kind and outcome (done, retrying, failed).",
            &labels,
        );
        registry.observe(
            "cyex_tv_job_duration_seconds",
            "Time one job attempt took, by kind and outcome.",
            &labels,
            elapsed.as_secs_f64(),
        );
    }
    tracing::info!(job = id, %kind, ?outcome, ms = elapsed.as_millis() as u64, "job finished");
    Ok(Some((id, outcome)))
}

/// What a job that ran out of attempts leaves behind. For a transcode: the file shows as failed
/// (the emote stops saying "processing") and each uploader gets one `emote.failed` notification.
/// Safe to call twice: only the call that marks the file tells anyone. For a profile picture: it
/// shows as failed, unless the job said why itself.
async fn job_failed_for_good(
    db: &PgPool,
    kind: &str,
    payload: &serde_json::Value,
) -> Result<(), cyex_tv_db::DbError> {
    if kind == avatars::TRANSCODE {
        let Some(id) = payload
            .get("avatar_id")
            .and_then(serde_json::Value::as_str)
            .and_then(ids::from_text)
        else {
            return Ok(());
        };
        let mut conn = db.acquire().await?;
        return match cyex_tv_db::avatars::get(&mut conn, id).await? {
            Some(a) if a.state != "failed" => {
                cyex_tv_db::avatars::set_failed(&mut conn, id, AVATAR_FAILED).await
            }
            _ => Ok(()),
        };
    }
    if kind != transcode::KIND {
        return Ok(());
    }
    let Some(file_id) = payload
        .get("file_id")
        .and_then(serde_json::Value::as_str)
        .and_then(ids::from_text)
    else {
        return Ok(());
    };
    let mut tx = db.begin().await?;
    if files::mark_failed(&mut tx, file_id).await? {
        for (emote_id, owner, name) in emotes::live_for_file(&mut tx, file_id).await? {
            let Some(owner) = owner else { continue };
            notifications::create(
                &mut tx,
                owner,
                "emote.failed",
                &serde_json::json!({ "emote_id": ids::to_text(emote_id), "name": name }),
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// What a profile picture says when its files couldn't be made in time.
const AVATAR_FAILED: &str = "This picture couldn't be processed. Try another one.";

/// Fails the jobs whose lease ran out on their last attempt (the worker died or was killed
/// during it, so no handler reported). Without this they would sit as `running` for good.
/// Returns how many.
pub async fn sweep_exhausted(db: &PgPool) -> Result<u64, cyex_tv_db::DbError> {
    let mut conn = db.acquire().await?;
    let swept = jobs::sweep_exhausted(&mut conn).await?;
    for (id, kind, payload) in &swept {
        tracing::warn!(job = id, %kind, "job failed: lease expired after last attempt");
        if let Err(err) = job_failed_for_good(db, kind, payload).await {
            tracing::warn!(job = id, error = %err, "telling uploaders of a failed job failed");
        }
    }
    Ok(swept.len() as u64)
}

/// Shop orders left pending this long are failed (`expired`); a late payment is still taken.
pub const PENDING_ORDER_HOURS: i64 = 24;
/// Handled payment webhook events are forgotten after this many days.
pub const PAYMENT_EVENT_DAYS: i64 = 90;

/// Fails shop orders pending for more than a day, each with an audit row
/// (`shop.order_expired`), in batches. Returns how many.
pub async fn expire_orders(db: &PgPool) -> Result<u64, cyex_tv_db::DbError> {
    let before = Utc::now() - chrono::Duration::hours(PENDING_ORDER_HOURS);
    let mut n = 0;
    loop {
        let mut tx = db.begin().await?;
        let expired = shop::expire_pending(&mut tx, before, 500).await?;
        for order in &expired {
            audit::write(
                &mut tx,
                &audit::NewEntry {
                    actor: None,
                    action: "shop.order_expired",
                    target_kind: "shop_order",
                    target_id: &ids::to_text(order.id),
                    before: Some(serde_json::json!({ "status": "pending" })),
                    after: Some(serde_json::json!({
                        "status": "failed",
                        "reason": shop::failed::EXPIRED,
                        "provider_transaction_id": order.provider_transaction_id,
                    })),
                },
            )
            .await?;
        }
        tx.commit().await?;
        n += expired.len() as u64;
        if expired.len() < 500 {
            return Ok(n);
        }
    }
}

/// A staff refund left as requested this long is put back to paid (see [`revert_refunds`]).
pub const REFUND_REQUEST_HOURS: i64 = 1;

/// Staff refunds stuck as requested for over an hour (the api stopped between asking the
/// provider and finishing) are paid again, each with an audit row (`shop.refund_request_reverted`), so
/// staff can refund them again. A refund it did take still arrives through its webhook.
pub async fn revert_refunds(db: &PgPool) -> Result<u64, cyex_tv_db::DbError> {
    let before = Utc::now() - chrono::Duration::hours(REFUND_REQUEST_HOURS);
    let mut n = 0;
    loop {
        let mut tx = db.begin().await?;
        let reverted = shop::revert_refund_requests(&mut tx, before, 500).await?;
        for order in &reverted {
            audit::write(
                &mut tx,
                &audit::NewEntry {
                    actor: None,
                    action: "shop.refund_request_reverted",
                    target_kind: "shop_order",
                    target_id: &ids::to_text(order.id),
                    before: Some(serde_json::json!({ "status": "refund_requested" })),
                    after: Some(serde_json::json!({
                        "status": "paid",
                        "provider_transaction_id": order.provider_transaction_id,
                    })),
                },
            )
            .await?;
        }
        tx.commit().await?;
        n += reverted.len() as u64;
        if reverted.len() < 500 {
            return Ok(n);
        }
    }
}

/// Cart products archived at Polar per clean-up, at most.
pub const ARCHIVE_BATCH: i64 = 200;

/// Archives at Polar the one-off products of cart orders past checkout (paid, refunded or
/// failed; ADR 0073), so they can't be bought again. A product Polar refuses to archive (a 4xx
/// other than 408 and 429: gone, say) is marked done with an audit row
/// (`shop.cart_product_archive_failed`); anything else is tried again at the next clean-up.
/// Returns how many were archived.
pub async fn archive_cart_products(
    db: &PgPool,
    polar: &cyex_tv_polar::Polar,
) -> Result<u64, cyex_tv_db::DbError> {
    if !polar.checkout_ready() {
        return Ok(0);
    }
    let mut conn = db.acquire().await?;
    let orders = shop::to_archive(&mut conn, ARCHIVE_BATCH).await?;
    drop(conn);
    let mut n = 0;
    for order in orders {
        let Some(product) = order.polar_product_id.as_deref() else {
            continue;
        };
        let result = polar.archive_product(product).await;
        let mut tx = db.begin().await?;
        match result {
            Ok(()) => {
                shop::mark_archived(&mut tx, order.id).await?;
                n += 1;
            }
            Err(cyex_tv_polar::PolarError::Api { status, code })
                if (400..500).contains(&status) && !matches!(status, 408 | 429) =>
            {
                tracing::warn!(%product, status, %code, "polar refused to archive a cart product");
                shop::mark_archived(&mut tx, order.id).await?;
                audit::write(
                    &mut tx,
                    &audit::NewEntry {
                        actor: None,
                        action: "shop.cart_product_archive_failed",
                        target_kind: "shop_order",
                        target_id: &ids::to_text(order.id),
                        before: None,
                        after: Some(serde_json::json!({
                            "polar_product_id": product,
                            "status": status,
                            "error": code,
                        })),
                    },
                )
                .await?;
            }
            Err(err) => {
                tracing::warn!(error = %err, %product, "archiving a cart product failed; tried again later");
            }
        }
        tx.commit().await?;
    }
    Ok(n)
}

/// Accounts erased per clean-up, at most. More wait for the next one.
pub const ERASE_BATCH: i64 = 50;

/// Erases the accounts whose 30-day undo window has passed (ADR 0019), each in its own
/// transaction with its events and audit row (`privacy::erase_account`); their files go through
/// `files.delete`. One that fails is logged and tried again at the next clean-up. Returns how many
/// were erased.
pub async fn erase_due_accounts(db: &PgPool) -> Result<u64, cyex_tv_db::DbError> {
    let mut conn = db.acquire().await?;
    let due = privacy::due_for_erase(&mut conn, ERASE_BATCH).await?;
    let mut erased = 0;
    for account_id in due {
        let mut tx = sqlx::Connection::begin(&mut *conn).await?;
        match privacy::erase_account(&mut tx, account_id).await {
            Ok(done) => {
                tx.commit().await?;
                erased += 1;
                tracing::info!(
                    account = %ids::to_text(account_id),
                    emotes_deleted = done.emotes_deleted,
                    files_deleted = done.files_deleted,
                    "account erased"
                );
            }
            Err(err) => {
                tx.rollback().await?;
                tracing::error!(account = %ids::to_text(account_id), error = %err, "erasing an account failed");
            }
        }
    }
    Ok(erased)
}

/// Old set edits that one clean-up takes out of the audit log.
const SET_EDITS_BATCH: i64 = 20_000;

/// Removes what has expired: sessions, sign-ins never finished, outbox events past the replay
/// window (48 h, ADR 0005), event socket sessions after 24 h, finished jobs after a week, shop
/// orders pending for a day (failed, see [`expire_orders`]), payment webhook events after 90
/// days, idempotency keys after 24 h and set change rows after 7 days or 1.000 versions
/// (ADR 0035), ordinary set edits in the audit log after 400 days ([`privacy::prune_set_edits`]),
/// and wrong redeem codes counted per account and address after an hour. Erases
/// accounts deleted over 30 days ago ([`erase_due_accounts`]). Puts staff refunds stuck for an
/// hour back to paid ([`revert_refunds`]). Queues the deletion of files no emote is left to use
/// ([`purge::queue_unused`]), and puts removals that gave up back in the queue
/// ([`retry_removals`]). Also refreshes
/// the search ranking, the trending counts and every stored channel count.
pub async fn clean_up(db: &PgPool) -> Result<(), cyex_tv_db::DbError> {
    let mut conn = db.acquire().await?;
    // Every step runs on its own: one that fails is logged by name and the rest still run; the
    // run reports an error at the end if any failed (see [`Steps`]).
    let mut steps = Steps::default();
    steps.record(
        "channel_samples",
        cyex_tv_db::sampling::prune(&mut conn).await,
    );
    let sessions = steps
        .record("sessions", sessions::delete_expired(&mut conn).await)
        .unwrap_or(0);
    steps.record(
        "account_seen",
        cyex_tv_db::seen::delete_old(&mut conn).await,
    );
    steps.record(
        "ip_restrictions",
        cyex_tv_db::ip_restrictions::delete_old(&mut conn).await,
    );
    steps.record(
        "issued_tokens",
        cyex_tv_db::issued_tokens::delete_expired(&mut conn).await,
    );
    let states = steps
        .record(
            "oauth_states",
            oauth_states::delete_expired(&mut conn).await,
        )
        .unwrap_or(0);
    // Trending (ADR 0004): count channel adds from the outbox first, then it may be pruned. If
    // counting fails, the outbox is left alone, so nothing is pruned before it is counted.
    let trending = steps.record("trending", search::rollup_channel_adds(&mut conn).await);
    let events = if trending.is_some() {
        steps
            .record(
                "outbox",
                outbox::delete_older_than(&mut conn, Utc::now() - chrono::Duration::hours(48))
                    .await,
            )
            .unwrap_or(0)
    } else {
        0
    };
    let trending = trending.unwrap_or(0);
    // Delta sync (ADR 0035): a week of set changes, at most the last 1.000 versions of a set.
    let set_changes = steps
        .record(
            "set_changes",
            cyex_tv_db::sets::prune_changes(
                &mut conn,
                Utc::now() - chrono::Duration::days(cyex_tv_db::sets::CHANGES_KEEP_DAYS),
                cyex_tv_db::sets::CHANGES_KEEP_VERSIONS,
            )
            .await,
        )
        .unwrap_or(0);
    let done = steps
        .record(
            "jobs",
            jobs::delete_done_before(&mut conn, Utc::now() - chrono::Duration::days(7)).await,
        )
        .unwrap_or(0);
    let sockets = steps
        .record(
            "event_sessions",
            event_sessions::delete_older_than(&mut conn, Utc::now() - chrono::Duration::hours(24))
                .await,
        )
        .unwrap_or(0);
    let payment_events = steps
        .record(
            "payment_events",
            shop::delete_events_before(
                &mut conn,
                Utc::now() - chrono::Duration::days(PAYMENT_EVENT_DAYS),
            )
            .await,
        )
        .unwrap_or(0);
    let idempotency_keys = steps
        .record(
            "idempotency_keys",
            idempotency::delete_older_than(
                &mut conn,
                Utc::now() - chrono::Duration::hours(idempotency::KEEP_HOURS),
            )
            .await,
        )
        .unwrap_or(0);
    // Search ranking (ADR 0004): channels showing each emote.
    let ranked = steps
        .record("popularity", search::refresh_popularity(&mut conn).await)
        .unwrap_or(0);
    // Stored channel counts, all of them (the minutely refresh only does the queued ones).
    let counts_reconciled = steps
        .record(
            "channel_counts",
            channel_counts::reconcile_all(&mut conn).await,
        )
        .unwrap_or(0);
    // Developer platform (ADR 0033, 0034): key usage past the 30 days shown, and deliveries
    // whose job was lost.
    let key_usage = steps
        .record(
            "api_key_usage",
            cyex_tv_db::api_keys::delete_usage_before(
                &mut conn,
                Utc::now().date_naive() - chrono::Duration::days(31),
            )
            .await,
        )
        .unwrap_or(0);
    // What developer apps did per day (ADR 0100).
    steps.record(
        "developer_app_usage",
        cyex_tv_db::developer_apps::delete_usage_before(
            &mut conn,
            Utc::now().date_naive()
                - chrono::Duration::days(cyex_tv_db::developer_apps::USAGE_KEEP_DAYS),
        )
        .await,
    );
    let stale_deliveries = steps
        .record(
            "stale_deliveries",
            cyex_tv_db::webhooks::fail_stale(&mut conn).await,
        )
        .unwrap_or(0);
    let redeem_failures = steps
        .record(
            "redeem_failures",
            privacy::prune_redeem_failures(&mut conn).await,
        )
        .unwrap_or(0);
    let set_edits = steps
        .record(
            "set_edits",
            privacy::prune_set_edits(&mut conn, SET_EDITS_BATCH).await,
        )
        .unwrap_or(0);
    steps.record("removals", retry_removals(&mut conn).await);
    drop(conn);
    let unused_files = steps
        .record("unused_files", purge::queue_unused(db).await)
        .unwrap_or(0);
    let orders_expired = steps.record("orders", expire_orders(db).await).unwrap_or(0);
    let refunds_reverted = steps
        .record("refunds", revert_refunds(db).await)
        .unwrap_or(0);
    let accounts_erased = steps
        .record("erase_accounts", erase_due_accounts(db).await)
        .unwrap_or(0);
    tracing::info!(
        sessions,
        states,
        trending,
        events,
        set_changes,
        done,
        sockets,
        payment_events,
        idempotency_keys,
        orders_expired,
        refunds_reverted,
        accounts_erased,
        ranked,
        counts_reconciled,
        key_usage,
        stale_deliveries,
        redeem_failures,
        set_edits,
        unused_files,
        "cleaned up"
    );
    steps.finish()
}

/// Puts the removals that ran out of attempts back in the queue: what was taken down must go, and
/// the store or the CDN may answer again. An error in the log says that they were stuck.
async fn retry_removals(conn: &mut sqlx::PgConnection) -> Result<(), cyex_tv_db::DbError> {
    for (kind, failed) in jobs::requeue_failed(conn, &jobs::REMOVALS).await? {
        tracing::error!(%kind, failed, "removal jobs had given up; queued again");
    }
    let revokes = cyex_tv_db::polar_subscriptions::requeue_failed_revokes(conn).await?;
    if revokes > 0 {
        tracing::error!(
            failed = revokes,
            "subscription revokes had given up; queued again"
        );
    }
    let charges = cyex_tv_db::charge_dates::requeue_failed(conn).await?;
    if charges > 0 {
        tracing::error!(
            failed = charges,
            "moving charge dates had given up; queued again"
        );
    }
    Ok(())
}

/// The worker's own database statement timeout: its clean-up runs statements that take far
/// longer than a request may (`CYEX_TV_DB_STATEMENT_TIMEOUT_MS` is the api's 5 s).
pub const WORKER_STATEMENT_TIMEOUT_VAR: &str = "CYEX_TV_WORKER_DB_STATEMENT_TIMEOUT_MS";

/// The default of [`WORKER_STATEMENT_TIMEOUT_VAR`].
pub const WORKER_STATEMENT_TIMEOUT: Duration = Duration::from_secs(120);

/// Reads [`WORKER_STATEMENT_TIMEOUT_VAR`] (milliseconds) from `get`; the default when unset.
pub fn worker_statement_timeout(get: impl Fn(&str) -> Option<String>) -> Result<Duration, String> {
    match get(WORKER_STATEMENT_TIMEOUT_VAR) {
        None => Ok(WORKER_STATEMENT_TIMEOUT),
        Some(raw) => raw
            .trim()
            .parse::<u64>()
            .map(Duration::from_millis)
            .map_err(|err| format!("{WORKER_STATEMENT_TIMEOUT_VAR}: {err}")),
    }
}

/// The outcome of the steps of one clean-up run. A step that fails is logged with its name and
/// the others still run; [`Steps::finish`] then reports one error naming every step that failed.
#[derive(Default)]
struct Steps {
    failed: Vec<&'static str>,
}

impl Steps {
    /// The step's result, or `None` after logging its error.
    fn record<T, E: std::fmt::Display>(
        &mut self,
        step: &'static str,
        result: Result<T, E>,
    ) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(err) => {
                tracing::error!(step, error = %err, "clean-up step failed");
                self.failed.push(step);
                None
            }
        }
    }

    fn finish(self) -> Result<(), cyex_tv_db::DbError> {
        if self.failed.is_empty() {
            return Ok(());
        }
        Err(cyex_tv_db::DbError::Sqlx(sqlx::Error::Protocol(format!(
            "clean-up steps failed: {}",
            self.failed.join(", ")
        ))))
    }
}

/// How often the queued channel counts are recounted ([`refresh_channel_counts`]).
pub const CHANNEL_COUNTS_EVERY: Duration = Duration::from_secs(60);

/// Recounts the emotes queued since the last round (a set member added or removed, a channel's
/// active set switched, an account blocked or deleted). Returns how many counts changed.
pub async fn refresh_channel_counts(db: &PgPool) -> Result<u64, cyex_tv_db::DbError> {
    let mut conn = db.acquire().await?;
    channel_counts::refresh_queued(&mut conn).await
}

/// The clean-up of the worker's loop, every `every` and first at once, until `stop` turns true or
/// its sender is gone.
async fn clean_up_every(ctx: Ctx, every: Duration, mut stop: tokio::sync::watch::Receiver<bool>) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            changed = stop.changed() => if changed.is_err() || *stop.borrow() { return },
            _ = ticks.tick() => clean_up_all(&ctx).await,
        }
    }
}

/// One round of [`clean_up_every`]: [`clean_up`], and what needs the store or a payment provider.
async fn clean_up_all(ctx: &Ctx) {
    match sweep_exhausted(&ctx.db).await {
        Ok(0) => {}
        Ok(n) => tracing::warn!(failed = n, "jobs out of attempts failed"),
        Err(err) => tracing::error!(error = %err, "sweeping exhausted jobs failed"),
    }
    if let Err(err) = clean_up(&ctx.db).await {
        tracing::error!(error = %err, "clean-up failed");
    }
    match yearly_stats::tick(&ctx.db, Utc::now()).await {
        Ok(None) => {}
        Ok(Some(year)) => tracing::info!(year, "yearly stats snapshot written"),
        Err(err) => tracing::error!(error = %err, "yearly stats snapshot failed"),
    }
    if let Some(store) = &ctx.store {
        match uploads::clean_up(&ctx.db, store).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(removed = n, "direct uploads cleaned up"),
            Err(err) => tracing::error!(error = %err, "cleaning up direct uploads failed"),
        }
    }
    if let Some(polar) = &ctx.polar {
        match archive_cart_products(&ctx.db, polar).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(archived = n, "cart products archived at polar"),
            Err(err) => tracing::error!(error = %err, "archiving cart products failed"),
        }
    }
}

/// [`checkouts::release_lapsed_holds`] every [`checkouts::HOLDS_EVERY`], first at once.
async fn release_holds_every(db: PgPool, stripe: Arc<cyex_tv_stripe::Stripe>) {
    let mut ticks = tokio::time::interval(checkouts::HOLDS_EVERY);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        match checkouts::release_lapsed_holds(&db, &stripe).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(released = n, "lapsed code holds released"),
            Err(err) => tracing::error!(error = %err, "releasing lapsed code holds failed"),
        }
    }
}

/// Runs jobs until `shutdown` resolves, recounts the queued channel counts every
/// [`CHANNEL_COUNTS_EVERY`], queues the subscriber reward runs and counts the site statistics
/// every [`stats::TICK_EVERY`]. The clean-up of every `clean_every` runs beside the jobs, so slow
/// ones never hold it up; a round under way at shutdown is finished. Lapsed code holds are released
/// beside them too, when Stripe is configured.
pub async fn run(
    ctx: Ctx,
    handlers: Handlers,
    limits: Limits,
    clean_every: Duration,
    shutdown: impl Future<Output = ()>,
) -> Result<(), cyex_tv_db::DbError> {
    let mut listener = PgListener::connect_with(&ctx.db).await?;
    listener.listen(jobs::NOTIFY_CHANNEL).await?;
    let (stop_cleaning, cleaning_stop) = tokio::sync::watch::channel(false);
    let cleaning = tokio::spawn(clean_up_every(ctx.clone(), clean_every, cleaning_stop));
    // Held codes' checkouts (ADR 0055). Stopped where it is at shutdown: every step can be redone.
    let holds = ctx
        .stripe
        .clone()
        .filter(|s| s.checkout_ready())
        .map(|stripe| tokio::spawn(release_holds_every(ctx.db.clone(), stripe)));
    let mut counter = tokio::time::interval(CHANNEL_COUNTS_EVERY);
    counter.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Subscriber rewards (ADR 0050): the first tick is at once, so a missed slot is caught up.
    let mut rewards = tokio::time::interval(subscriber_rewards::TICK_EVERY);
    rewards.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut launches = tokio::time::interval(subscriber_rewards::LAUNCHES_EVERY);
    launches.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Site statistics (ADR 0072): the first tick is at once, so the backfill runs on start.
    let mut site_stats = tokio::time::interval(stats::TICK_EVERY);
    site_stats.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Emotes from before the 256 px size, made again a few at a time while nothing else waits.
    let mut remake = remake::Remake::default();
    let mut remakes = tokio::time::interval(remake::TICK_EVERY);
    remakes.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Paints from before the larger AVIF sizes, one at a time.
    let mut paints = paint_avif::Backfill::default();
    let mut paint_ticks = tokio::time::interval(remake::TICK_EVERY);
    paint_ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    tokio::pin!(shutdown);
    loop {
        // Drain what's due.
        loop {
            match run_one(&ctx, &handlers, limits).await {
                Ok(Some(_)) => continue,
                Ok(None) => break,
                Err(err) => {
                    tracing::error!(error = %err, "job loop error");
                    break;
                }
            }
        }
        tokio::select! {
            () = &mut shutdown => {
                if let Some(holds) = holds {
                    holds.abort();
                }
                let _ = stop_cleaning.send(true);
                let _ = cleaning.await;
                return Ok(());
            }
            _ = counter.tick() => {
                match refresh_channel_counts(&ctx.db).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(changed = n, "channel counts refreshed"),
                    Err(err) => tracing::error!(error = %err, "refreshing channel counts failed"),
                }
            }
            _ = rewards.tick() => {
                match subscriber_rewards::tick(&ctx.db).await {
                    Ok(false) => {}
                    Ok(true) => tracing::info!("subscriber reward run queued"),
                    Err(err) => tracing::error!(error = %err, "queueing the subscriber reward run failed"),
                }
            }
            _ = launches.tick() => {
                match subscriber_rewards::launches(&ctx.db).await {
                    Ok(false) => {}
                    Ok(true) => tracing::info!("subscriber reward launch queued"),
                    Err(err) => tracing::error!(error = %err, "queueing a launched subscriber reward failed"),
                }
            }
            _ = site_stats.tick() => {
                match stats::tick(&ctx.db, Utc::now()).await {
                    Ok(done) if done.backfilled => tracing::info!("site statistics backfilled"),
                    Ok(_) => {}
                    Err(err) => tracing::error!(error = %err, "counting site statistics failed"),
                }
            }
            _ = remakes.tick(), if ctx.store.is_some() && !remake.is_done() => {
                match remake.tick(&ctx.db).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(queued = n, "emotes queued to be made again"),
                    Err(err) => tracing::error!(error = %err, "queueing emotes to be made again failed"),
                }
            }
            _ = paint_ticks.tick(), if ctx.store.is_some() && !paints.is_done() => {
                if let Err(err) = paints.tick(&ctx.db).await {
                    tracing::error!(error = %err, "queueing paints for avif failed");
                }
            }
            note = listener.recv() => {
                if let Err(err) = note {
                    tracing::warn!(error = %err, "job listener dropped; it reconnects on the next recv");
                }
            }
            () = tokio::time::sleep(limits.poll) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_clean_up_step_does_not_stop_the_rest() {
        let mut steps = Steps::default();
        let mut ran = Vec::new();
        for (name, fails) in [("a", false), ("b", true), ("c", false), ("d", true)] {
            let result: Result<u64, String> = if fails { Err("boom".into()) } else { Ok(1) };
            if steps.record(name, result).is_some() {
                ran.push(name);
            }
        }
        // Every step was tried, the successful ones counted, and the run still reports failure.
        assert_eq!(ran, ["a", "c"]);
        let err = steps.finish().unwrap_err().to_string();
        assert!(err.contains("b, d"), "{err}");
        assert!(Steps::default().finish().is_ok());
    }

    #[test]
    fn the_worker_statement_timeout_defaults_to_two_minutes() {
        assert_eq!(
            worker_statement_timeout(|_| None),
            Ok(Duration::from_secs(120))
        );
        let set = |v: &'static str| move |_: &str| Some(v.to_owned());
        assert_eq!(
            worker_statement_timeout(set(" 30000 ")),
            Ok(Duration::from_secs(30))
        );
        assert!(worker_statement_timeout(set("soon")).is_err());
    }

    #[test]
    fn a_job_decodes_under_the_limits_stored_on_it_cut_at_the_ceiling() {
        use cyex_tv_media::config::{MediaConfig, MediaKind};
        use serde_json::json;
        let config = MediaConfig::current();
        // Nothing stored (a job from before): the configured limits.
        assert_eq!(job_limits(MediaKind::Badge, &json!({})), config.badge);
        // Stored: those, whatever a role says now.
        let stored =
            json!({ "limits": { "max_bytes": 1_000_000, "max_side": 4096, "max_frames": 200 } });
        let l = job_limits(MediaKind::Badge, &stored);
        assert_eq!(
            (l.max_bytes, l.max_side, l.max_frames),
            (1_000_000, 4096, 200)
        );
        assert_eq!(l.max_total_pixels, config.badge.max_total_pixels);
        // A number past the ceiling (a tampered job, or a ceiling lowered since) is cut.
        let wild = json!({ "limits": { "max_bytes": 1u64 << 40, "max_side": 90_000, "max_frames": 90_000 } });
        let l = job_limits(MediaKind::Badge, &wild);
        let ceiling = config.ceiling(MediaKind::Badge);
        assert_eq!(
            (l.max_bytes, l.max_side, l.max_frames),
            (ceiling.max_bytes, ceiling.max_side, ceiling.max_frames)
        );
        // Lowered works.
        let low = job_limits(MediaKind::Paint, &json!({ "limits": { "max_side": 64 } }));
        assert_eq!(low.max_side, 64);
    }

    #[test]
    fn backoff_doubles_up_to_an_hour() {
        assert_eq!(backoff(0), Duration::from_secs(10));
        assert_eq!(backoff(1), Duration::from_secs(10));
        assert_eq!(backoff(2), Duration::from_secs(20));
        assert_eq!(backoff(4), Duration::from_secs(80));
        assert_eq!(backoff(9), Duration::from_secs(2560));
        assert_eq!(backoff(10), Duration::from_secs(3600));
        assert_eq!(backoff(1000), Duration::from_secs(3600));
    }

    #[tokio::test]
    async fn the_time_limit_sets_the_cancel_flag() {
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let slow = async move {
            let _held = cancel;
            tokio::time::sleep(Duration::from_secs(5)).await;
        };
        assert!(
            tokio::time::timeout(Duration::from_millis(20), slow)
                .await
                .is_err()
        );
        assert!(flag.load(Ordering::Relaxed));
    }

    #[test]
    fn a_cancelled_encode_is_retried() {
        use cyex_tv_media::MediaError;
        assert!(matches!(
            media_failure(MediaError::Cancelled),
            JobError::Retry(_)
        ));
        assert!(matches!(
            media_failure(MediaError::Invalid("x".into())),
            JobError::Permanent(_)
        ));
    }

    #[test]
    fn deliveries_never_share_the_main_queue() {
        // Transcodes and deletions must never wait behind webhook deliveries.
        assert!(!main_handlers().kinds().contains(&webhooks::KIND.to_owned()));
        let main = main_handlers().kinds();
        for kind in [
            transcode::KIND,
            purge::KIND,
            cosmetics::KIND,
            avatars::TRANSCODE,
            avatars::DELETE,
            subscriber_rewards::KIND,
        ] {
            assert!(main.contains(&kind.to_owned()), "{kind}");
        }
        assert_eq!(webhook_handlers().kinds(), [webhooks::KIND]);
        // Nor behind the minutes a paint's larger AVIF sizes take.
        assert!(!main.contains(&paint_avif::KIND.to_owned()));
        assert_eq!(paint_avif_handlers().kinds(), [paint_avif::KIND]);
        const { assert!(webhooks::LANES >= 2) };
    }

    #[test]
    fn handlers_list_their_kinds() {
        let h = Handlers::default()
            .on("b", |_, _| async { Ok(()) })
            .on("a", |_, _| async { Ok(()) });
        assert_eq!(h.kinds(), ["a", "b"]);
    }
}
