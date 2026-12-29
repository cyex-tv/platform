//! Reads new outbox events and publishes them to a [`Hub`].
//!
//! Event IDs come from a sequence, and a transaction that took a lower ID can commit after a
//! higher one is already visible (ADR 0005, `crates/db/src/outbox.rs`). So the feeder reads on from
//! the highest ID it has seen and remembers the ones it passed: each is looked for again until its
//! event is there, for up to [`LATE_WAIT`]. After that it is taken as rolled back (sequences skip
//! IDs on rollback). A start remembers the ones missing just below the newest event likewise.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cyex_tv_db::{DbError, outbox};
use sqlx::PgPool;
use sqlx::postgres::PgListener;

use crate::Hub;

/// How often the outbox is read without a notification.
pub const POLL: Duration = Duration::from_secs(1);
/// How long a missing event ID holds the watermark back and is looked for at every read; after
/// that, once per [`POLL`].
pub const GAP_WAIT: Duration = Duration::from_secs(5);
/// How long a missing event ID is looked for: longer than any transaction that writes events.
pub const LATE_WAIT: Duration = Duration::from_secs(10 * 60);
/// Missing event IDs remembered at most; past it the lowest are given up.
pub const MISSING_MAX: usize = 20_000;
/// How many IDs up to the newest event a start looks for missing ones among.
pub const LOOK_BACK: i64 = 1000;
/// Events read per query.
pub const BATCH: i64 = 1000;
/// How long to wait before trying to start again when the database can't be reached.
pub const START_RETRY: Duration = Duration::from_secs(2);

pub struct Feeder {
    /// The highest event ID read.
    read_to: i64,
    /// The IDs below it that had no event yet, with when each was first missed.
    missing: BTreeMap<i64, Instant>,
    /// When every missing ID was last looked for, not only the ones just missed.
    all_looked_for: Instant,
    gap_wait: Duration,
}

impl Feeder {
    /// Starts after `watermark`: older events are for resume, not for live delivery.
    pub fn new(watermark: i64) -> Self {
        Self {
            read_to: watermark,
            missing: BTreeMap::new(),
            all_looked_for: Instant::now(),
            gap_wait: GAP_WAIT,
        }
    }

    /// Starts after the newest event there is now. A transaction that is still open may have
    /// taken a lower ID: its event arrives when it commits, like any other late one.
    pub async fn after_newest(db: &PgPool) -> Result<Self, DbError> {
        let mut conn = db.acquire().await?;
        let (newest, missing) = outbox::latest_and_missing(&mut conn, LOOK_BACK).await?;
        let mut feeder = Self::new(newest);
        let now = Instant::now();
        feeder
            .missing
            .extend(missing.into_iter().map(|id| (id, now)));
        Ok(feeder)
    }

    /// For tests: a shorter wait before a missing ID is passed.
    pub fn with_gap_wait(mut self, wait: Duration) -> Self {
        self.gap_wait = wait;
        self
    }

    /// Every ID at or below this one has been seen, or was missing for the gap wait.
    pub fn watermark(&self) -> i64 {
        self.missing
            .iter()
            .find(|(_, since)| since.elapsed() < self.gap_wait)
            .map_or(self.read_to, |(id, _)| id - 1)
    }

    /// Reads once and publishes what's new. Returns how many events were published, and whether
    /// a batch was full (so there may be more).
    pub async fn tick(&mut self, db: &PgPool, hub: &Hub) -> Result<(usize, bool), DbError> {
        let wanted = self.wanted();
        let mut conn = db.acquire().await?;
        let late = if wanted.is_empty() {
            Vec::new()
        } else {
            outbox::among(&mut conn, &wanted, BATCH).await?
        };
        let new = outbox::after(&mut conn, self.read_to, BATCH).await?;
        drop(conn);
        let full = [&late, &new]
            .iter()
            .any(|events| i64::try_from(events.len()).unwrap_or(i64::MAX) >= BATCH);
        let published = late.len() + new.len();
        for event in late {
            self.missing.remove(&event.id);
            hub.publish(Arc::new(event));
        }
        for event in new {
            self.passed_to(event.id);
            hub.publish(Arc::new(event));
        }
        Ok((published, full))
    }

    /// The missing IDs to look for now: once per [`POLL`] all of them, at the reads between the ones
    /// just missed. Gives up the ones that were missing for too long.
    fn wanted(&mut self) -> Vec<i64> {
        self.missing.retain(|_, since| since.elapsed() < LATE_WAIT);
        if self.all_looked_for.elapsed() >= POLL {
            self.all_looked_for = Instant::now();
            return self.missing.keys().copied().collect();
        }
        self.missing
            .iter()
            .filter(|(_, since)| since.elapsed() < self.gap_wait)
            .map(|(id, _)| *id)
            .take(BATCH as usize)
            .collect()
    }

    /// Moves on to `id`, remembering the IDs in between.
    fn passed_to(&mut self, id: i64) {
        let from = (self.read_to + 1).max(id.saturating_sub(MISSING_MAX as i64));
        if from < id {
            tracing::debug!(from, to = id - 1, "event IDs are missing");
        }
        let now = Instant::now();
        self.missing.extend((from..id).map(|id| (id, now)));
        while self.missing.len() > MISSING_MAX {
            self.missing.pop_first();
        }
        self.read_to = id;
    }
}

/// Finds where to start and opens the listener.
async fn start(db: &PgPool) -> Result<(Feeder, PgListener), DbError> {
    let feeder = Feeder::after_newest(db).await?;
    let mut listener = PgListener::connect_with(db).await?;
    listener.listen(outbox::NOTIFY_CHANNEL).await?;
    Ok((feeder, listener))
}

/// Runs until `shutdown`: wakes on `NOTIFY cyex_tv_events` or every [`POLL`]. A database that
/// can't be reached at start is retried every [`START_RETRY`], so a blip during boot doesn't
/// leave live updates off until the next restart.
pub async fn run(db: PgPool, hub: Hub, shutdown: impl Future<Output = ()>) -> Result<(), DbError> {
    tokio::pin!(shutdown);
    let (mut feeder, mut listener) = loop {
        // A database that doesn't answer can hold an attempt for the pool's acquire timeout:
        // shutdown doesn't wait for it.
        let attempt = tokio::select! {
            () = &mut shutdown => return Ok(()),
            attempt = start(&db) => attempt,
        };
        match attempt {
            Ok(started) => break started,
            Err(err) => {
                tracing::warn!(error = %err, "event feeder couldn't start; retrying");
                tokio::select! {
                    () = &mut shutdown => return Ok(()),
                    () = tokio::time::sleep(START_RETRY) => {}
                }
            }
        }
    };
    tracing::info!(
        from = feeder.read_to,
        missing = feeder.missing.len(),
        "event feeder started"
    );
    loop {
        loop {
            match feeder.tick(&db, &hub).await {
                Ok((_, true)) => continue,
                Ok((_, false)) => break,
                Err(err) => {
                    tracing::warn!(error = %err, "event feeder read failed");
                    break;
                }
            }
        }
        tokio::select! {
            () = &mut shutdown => return Ok(()),
            note = listener.recv() => {
                if let Err(err) = note {
                    tracing::warn!(error = %err, "event listener dropped; it reconnects on the next recv");
                    tokio::time::sleep(POLL).await;
                }
            }
            () = tokio::time::sleep(POLL) => {}
        }
    }
}
