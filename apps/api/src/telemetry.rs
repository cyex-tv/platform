//! What the API counts in memory for the statistics page (ADR 0072, amended 2026/12/22): API
//! answers by status and time, emote searches and the ones that found nothing, rate-limit
//! rejections and open live connections. Nothing is written per request: counters are atomics
//! (or one small bounded map for search texts), and `flush` writes them to `daily_stats` and
//! `search_misses` about once a minute from a background task (`main`), and once more at exit.
//!
//! Load: a request costs a few relaxed atomic additions; a search that found nothing one short
//! lock on a map that holds at most [`MISS_DISTINCT_MAX`] texts. A flush is a handful of
//! statements a minute, however much traffic there was.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use chrono::Utc;
use cyex_tv_db::stats as db;
use cyex_tv_shared::stats::LATENCY_BOUNDS_MS;
use sqlx::PgPool;
use std::sync::Arc;

/// The longest search text kept.
pub const MISS_TEXT_MAX: usize = 64;
/// Texts one flush writes: the most searched ones of the minute.
pub const MISS_KEEP: usize = 500;
/// Distinct texts held between flushes; past it only texts already held are counted, so
/// a flood of random searches can't grow the map.
pub const MISS_DISTINCT_MAX: usize = 5_000;

/// Buckets of the latency histogram: one per bound, and the overflow.
const BUCKETS: usize = LATENCY_BOUNDS_MS.len() + 1;

/// A search text as it is counted: trimmed, lower case, white space collapsed to single spaces,
/// at most [`MISS_TEXT_MAX`] characters; none when empty.
pub fn normalize_query(text: &str) -> Option<String> {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    let lower: String = out.to_lowercase().chars().take(MISS_TEXT_MAX).collect();
    let lower = lower.trim_end().to_owned();
    (!lower.is_empty()).then_some(lower)
}

/// The bucket a time in milliseconds is counted in.
pub fn latency_bucket(ms: f64) -> usize {
    LATENCY_BOUNDS_MS
        .iter()
        .position(|bound| ms <= f64::from(*bound))
        .unwrap_or(LATENCY_BOUNDS_MS.len())
}

/// What was counted since the last flush.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub counts: Vec<(String, i64)>,
    pub misses: Vec<(String, i64)>,
}

#[derive(Default)]
pub struct Telemetry {
    requests: AtomicU64,
    errors_5xx: AtomicU64,
    latency: [AtomicU64; BUCKETS],
    searches: AtomicU64,
    searches_empty: AtomicU64,
    misses: Mutex<HashMap<String, u64>>,
}

impl Telemetry {
    /// One answered request.
    pub fn record(&self, status: u16, ms: f64) {
        self.requests.fetch_add(1, Ordering::Relaxed);
        if status >= 500 {
            self.errors_5xx.fetch_add(1, Ordering::Relaxed);
        }
        self.latency[latency_bucket(ms)].fetch_add(1, Ordering::Relaxed);
    }

    /// One emote search by text; `found` is whether it had any result.
    pub fn search(&self, text: &str, found: bool) {
        self.searches.fetch_add(1, Ordering::Relaxed);
        if found {
            return;
        }
        self.searches_empty.fetch_add(1, Ordering::Relaxed);
        let Some(text) = normalize_query(text) else {
            return;
        };
        let mut misses = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = misses.get_mut(&text) {
            *n += 1;
        } else if misses.len() < MISS_DISTINCT_MAX {
            misses.insert(text, 1);
        }
    }

    /// Empties the counters into what a flush writes: the sums, and the [`MISS_KEEP`] texts
    /// searched most.
    pub fn take(&self) -> Taken {
        let mut counts = Vec::new();
        let mut put = |key: String, n: u64| {
            if n > 0 {
                counts.push((key, i64::try_from(n).unwrap_or(i64::MAX)));
            }
        };
        put(
            "live_requests".into(),
            self.requests.swap(0, Ordering::Relaxed),
        );
        put(
            "live_errors_5xx".into(),
            self.errors_5xx.swap(0, Ordering::Relaxed),
        );
        put(
            "live_searches".into(),
            self.searches.swap(0, Ordering::Relaxed),
        );
        put(
            "live_searches_empty".into(),
            self.searches_empty.swap(0, Ordering::Relaxed),
        );
        put(
            "live_rate_limited".into(),
            cyex_tv_shared::ratelimit::take_rejected(),
        );
        for (i, bucket) in self.latency.iter().enumerate() {
            put(format!("live_lat_{i}"), bucket.swap(0, Ordering::Relaxed));
        }
        let held = std::mem::take(&mut *self.misses.lock().unwrap_or_else(PoisonError::into_inner));
        let mut misses: Vec<(String, i64)> = held
            .into_iter()
            .map(|(text, n)| (text, i64::try_from(n).unwrap_or(i64::MAX)))
            .collect();
        misses.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        misses.truncate(MISS_KEEP);
        Taken { counts, misses }
    }

    /// Puts what a failed flush couldn't write back.
    pub fn restore(&self, taken: Taken) {
        for (key, n) in taken.counts {
            let n = u64::try_from(n).unwrap_or(0);
            match key.as_str() {
                "live_requests" => self.requests.fetch_add(n, Ordering::Relaxed),
                "live_errors_5xx" => self.errors_5xx.fetch_add(n, Ordering::Relaxed),
                "live_searches" => self.searches.fetch_add(n, Ordering::Relaxed),
                "live_searches_empty" => self.searches_empty.fetch_add(n, Ordering::Relaxed),
                "live_rate_limited" => {
                    cyex_tv_shared::ratelimit::add_rejected(n);
                    0
                }
                other => {
                    if let Some(i) = other
                        .strip_prefix("live_lat_")
                        .and_then(|i| i.parse::<usize>().ok())
                        .filter(|i| *i < BUCKETS)
                    {
                        self.latency[i].fetch_add(n, Ordering::Relaxed)
                    } else {
                        0
                    }
                }
            };
        }
        let mut misses = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        for (text, n) in taken.misses {
            let n = u64::try_from(n).unwrap_or(0);
            if let Some(held) = misses.get_mut(&text) {
                *held += n;
            } else if misses.len() < MISS_DISTINCT_MAX {
                misses.insert(text, n);
            }
        }
    }

    /// Writes the counters to today's row (Berlin day), with a sample of the open live
    /// connections for the day's peak and average. On a failure the counters are put back.
    pub async fn flush(
        &self,
        pool: &PgPool,
        connections: usize,
    ) -> Result<(), cyex_tv_db::DbError> {
        let taken = self.take();
        let day = db::berlin_day(Utc::now());
        let connections = i64::try_from(connections).unwrap_or(i64::MAX);
        let write = async {
            let mut conn = pool.acquire().await?;
            let mut counts = taken.counts.clone();
            counts.push(("live_ws_sum".into(), connections));
            counts.push(("live_ws_samples".into(), 1));
            db::add_counts(&mut conn, day, &counts).await?;
            db::raise_to(&mut conn, day, "live_ws_peak", connections).await?;
            db::add_misses(&mut conn, day, &taken.misses).await
        };
        match write.await {
            Ok(()) => Ok(()),
            Err(err) => {
                self.restore(taken);
                Err(err)
            }
        }
    }
}

/// Middleware: counts every answer by status and time (`Telemetry::record`).
pub async fn track(State(telemetry): State<Arc<Telemetry>>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let response = next.run(req).await;
    telemetry.record(
        response.status().as_u16(),
        started.elapsed().as_secs_f64() * 1000.0,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_trimmed_lowercased_and_cut() {
        assert_eq!(
            normalize_query("  PogChamp   Gold "),
            Some("pogchamp gold".into())
        );
        assert_eq!(normalize_query("   "), None);
        assert_eq!(normalize_query(""), None);
        let long = "A".repeat(200);
        assert_eq!(
            normalize_query(&long).unwrap().chars().count(),
            MISS_TEXT_MAX
        );
    }

    #[test]
    fn times_land_in_the_bucket_of_their_bound() {
        assert_eq!(latency_bucket(0.2), 0);
        assert_eq!(latency_bucket(5.0), 0);
        assert_eq!(latency_bucket(5.1), 1);
        assert_eq!(latency_bucket(4999.0), 9);
        assert_eq!(latency_bucket(60_000.0), 10);
    }

    #[test]
    fn requests_are_counted_by_status_and_time() {
        let t = Telemetry::default();
        t.record(200, 3.0);
        t.record(503, 700.0);
        t.record(500, 700.0);
        let taken = t.take();
        let get = |k: &str| {
            taken
                .counts
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, n)| *n)
        };
        assert_eq!(get("live_requests"), Some(3));
        assert_eq!(get("live_errors_5xx"), Some(2));
        assert_eq!(get("live_lat_0"), Some(1));
        assert_eq!(get("live_lat_7"), Some(2));
        // Taking empties the counters.
        // (The refusal count is process-wide, so other tests may add to it.)
        assert!(
            t.take()
                .counts
                .iter()
                .all(|(k, _)| k == "live_rate_limited")
        );
    }

    #[test]
    fn searches_that_found_nothing_are_counted_by_normalized_text() {
        let t = Telemetry::default();
        t.search("Nope", false);
        t.search(" nope ", false);
        t.search("kappa", true);
        t.search("   ", false);
        let taken = t.take();
        assert_eq!(taken.misses, vec![("nope".to_owned(), 2)]);
        let get = |k: &str| {
            taken
                .counts
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, n)| *n)
        };
        assert_eq!(get("live_searches"), Some(4));
        assert_eq!(get("live_searches_empty"), Some(3));
    }

    #[test]
    fn the_map_and_a_flush_are_bounded() {
        let t = Telemetry::default();
        for i in 0..(MISS_DISTINCT_MAX + 100) {
            t.search(&format!("text {i}"), false);
        }
        // A text already held is still counted once the map is full.
        t.search("text 0", false);
        let taken = t.take();
        assert_eq!(taken.misses.len(), MISS_KEEP);
        assert_eq!(taken.misses[0], ("text 0".to_owned(), 2));
        // Everything searched, held or not, is in the plain count.
        let all = taken
            .counts
            .iter()
            .find(|(k, _)| k == "live_searches_empty")
            .map(|(_, n)| *n);
        assert_eq!(all, Some(i64::try_from(MISS_DISTINCT_MAX + 101).unwrap()));
    }

    #[test]
    fn a_failed_flush_puts_the_counts_back() {
        let t = Telemetry::default();
        t.record(200, 1.0);
        t.search("x", false);
        let taken = t.take();
        t.restore(taken);
        let again = t.take();
        assert!(
            again
                .counts
                .iter()
                .any(|(k, n)| k == "live_requests" && *n == 1)
        );
        assert_eq!(again.misses, vec![("x".to_owned(), 1)]);
    }
}
