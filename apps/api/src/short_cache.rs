//! A small per-instance cache of answers that may be a little old: a search's total and the
//! header search (`search`). Off unless a lifetime is given (`AppState::with_search_caches`; the
//! api binary does), so tests and tools read the database every time.
//!
//! Nothing here is tied to events: an entry is simply used until it is `ttl` old. Only answers
//! that are the same for everyone are kept, and never anything a permission decides.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long a search's total is kept by the api binary (`CYEX_TV_SEARCH_TOTAL_CACHE_MS`).
pub const DEFAULT_TOTAL_TTL: Duration = Duration::from_secs(45);
/// How long a header search is kept by the api binary (`CYEX_TV_QUICK_SEARCH_CACHE_MS`).
pub const DEFAULT_QUICK_TTL: Duration = Duration::from_secs(10);
/// How long a trending rank is kept by the api binary (`CYEX_TV_TRENDING_CACHE_MS`).
pub const DEFAULT_TRENDING_TTL: Duration = Duration::from_secs(30);
/// How long a top-actors list is kept by the api binary (`CYEX_TV_TOP_ACTORS_CACHE_MS`).
pub const DEFAULT_TOP_ACTORS_TTL: Duration = Duration::from_secs(60);
/// Entries kept at most; past this, old ones go, then all of them.
pub const MAX_ENTRIES: usize = 4096;

type Entries<V> = HashMap<String, (Instant, V)>;

pub struct ShortCache<V> {
    ttl: Duration,
    max: usize,
    entries: Mutex<Entries<V>>,
}

impl<V: Clone> ShortCache<V> {
    /// A zero `ttl` turns the cache off: nothing is kept and nothing is found.
    pub fn new(ttl: Duration) -> Self {
        Self::bounded(ttl, MAX_ENTRIES)
    }

    pub fn bounded(ttl: Duration, max: usize) -> Self {
        Self {
            ttl,
            max: max.max(1),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn disabled() -> Self {
        Self::new(Duration::ZERO)
    }

    pub fn is_on(&self) -> bool {
        !self.ttl.is_zero()
    }

    fn entries(&self) -> MutexGuard<'_, Entries<V>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The value kept for `key`, when it is younger than `ttl`.
    pub fn get(&self, key: &str) -> Option<V> {
        if !self.is_on() {
            return None;
        }
        self.entries()
            .get(key)
            .filter(|(at, _)| at.elapsed() < self.ttl)
            .map(|(_, value)| value.clone())
    }

    /// Keeps `value` for `ttl` from now.
    pub fn put(&self, key: String, value: V) {
        if !self.is_on() {
            return;
        }
        let mut entries = self.entries();
        if entries.len() >= self.max && !entries.contains_key(&key) {
            let ttl = self.ttl;
            entries.retain(|_, (at, _)| at.elapsed() < ttl);
            if entries.len() >= self.max {
                entries.clear();
            }
        }
        entries.insert(key, (Instant::now(), value));
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<V: Clone> Default for ShortCache<V> {
    fn default() -> Self {
        Self::disabled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_kept_until_they_are_old() {
        let cache = ShortCache::new(Duration::from_millis(40));
        assert!(cache.is_on());
        assert_eq!(cache.get("pog"), None);
        cache.put("pog".to_owned(), 5_i64);
        cache.put("kek".to_owned(), 1);
        assert_eq!(cache.get("pog"), Some(5));
        assert_eq!(cache.get("kek"), Some(1));
        assert_eq!(cache.get("Pog"), None, "keys are exact");
        // A newer value replaces the old one.
        cache.put("pog".to_owned(), 6);
        assert_eq!(cache.get("pog"), Some(6));
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(cache.get("pog"), None, "too old to use");
    }

    #[test]
    fn a_zero_ttl_keeps_nothing() {
        let cache = ShortCache::disabled();
        assert!(!cache.is_on());
        cache.put("pog".to_owned(), 5_i64);
        assert_eq!(cache.get("pog"), None);
        assert!(cache.is_empty());
        assert!(!ShortCache::<i64>::default().is_on());
    }

    #[test]
    fn the_cache_stays_bounded() {
        let cache = ShortCache::bounded(Duration::from_secs(60), 8);
        for n in 0..100_i64 {
            cache.put(format!("k{n}"), n);
            assert!(cache.len() <= 8);
        }
        assert_eq!(cache.get("k99"), Some(99), "the newest is there");
    }
}
