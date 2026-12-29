//! A small per-instance cache of answers that may be a little old: a search's total and the
//! header search (`search`). Off unless a lifetime is given (`AppState::with_search_caches`; the
//! api binary does), so tests and tools read the database every time.
//!
//! Nothing here is tied to events: an entry is simply used until it is `ttl` old. Only answers
//! that are the same for everyone are kept, and never anything a permission decides.
//!
//! [`Store`] is what holds the entries, here and in the read cache: bounded in entries and in
//! bytes, and it gives up old entries whenever a new one comes in.

use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};

/// How long a search's total is kept by the api binary (`CYEX_TV_SEARCH_TOTAL_CACHE_MS`).
pub const DEFAULT_TOTAL_TTL: Duration = Duration::from_secs(45);
/// How long a header search is kept by the api binary (`CYEX_TV_QUICK_SEARCH_CACHE_MS`).
pub const DEFAULT_QUICK_TTL: Duration = Duration::from_secs(10);
/// How long the trending top of a window is kept by the api binary (`CYEX_TV_TRENDING_CACHE_MS`).
pub const DEFAULT_TRENDING_TTL: Duration = Duration::from_secs(30);
/// How long a top-actors list is kept by the api binary (`CYEX_TV_TOP_ACTORS_CACHE_MS`).
pub const DEFAULT_TOP_ACTORS_TTL: Duration = Duration::from_secs(60);
/// Entries kept at most; past this, the oldest go.
pub const MAX_ENTRIES: usize = 4096;
/// Bytes one cache keeps at most, keys included; past this, the oldest entries go.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

/// The longest key kept as it is, in bytes.
const KEY_MAX: usize = 200;
/// What an entry takes besides its keys and value, about.
const ENTRY_BYTES: usize = 160;

/// `key` as it is kept: a longer one by its start and a hash. That comes to more than [`KEY_MAX`]
/// bytes, so it is never another key's text.
pub(crate) fn kept_key(key: &str) -> Cow<'_, str> {
    if key.len() <= KEY_MAX {
        return Cow::Borrowed(key);
    }
    let cut = (0..=KEY_MAX - 50)
        .rev()
        .find(|at| key.is_char_boundary(*at))
        .unwrap_or(0);
    let hash: String = Sha256::digest(key.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Cow::Owned(format!("{}#{hash}", &key[..cut]))
}

struct Entry<V> {
    at: Instant,
    bytes: usize,
    value: V,
}

/// Values by key, each with its size. An entry goes when it is `ttl` old, or when it is the
/// oldest and the space is needed.
pub(crate) struct Store<V> {
    ttl: Duration,
    max_entries: usize,
    max_bytes: usize,
    by_key: BTreeMap<String, Entry<V>>,
    /// Every key with when it was put in, oldest first. One that was dropped or replaced since
    /// stays here until its turn.
    by_age: VecDeque<(Instant, String)>,
    bytes: usize,
}

impl<V> Store<V> {
    pub(crate) fn new(ttl: Duration, max_entries: usize, max_bytes: usize) -> Self {
        Self {
            ttl,
            max_entries: max_entries.max(1),
            max_bytes,
            by_key: BTreeMap::new(),
            by_age: VecDeque::new(),
            bytes: 0,
        }
    }

    /// The value under `key`, when it is young enough.
    pub(crate) fn get(&self, key: &str) -> Option<&V> {
        self.by_key
            .get(key)
            .filter(|e| e.at.elapsed() < self.ttl)
            .map(|e| &e.value)
    }

    /// Keeps `value`, of about `bytes`, under `key` from now. One that would take more than a
    /// quarter of the space isn't kept.
    pub(crate) fn put(&mut self, key: &str, value: V, bytes: usize) {
        self.remove(key);
        let now = Instant::now();
        let bytes = Self::weight(key, bytes);
        if bytes <= self.max_bytes / 4 {
            self.bytes += bytes;
            self.by_age.push_back((now, key.to_owned()));
            self.by_key.insert(
                key.to_owned(),
                Entry {
                    at: now,
                    bytes,
                    value,
                },
            );
        }
        self.make_room(now);
    }

    /// Counts the entry under `key` at `bytes` from now on, as [`Self::put`] does.
    pub(crate) fn resize(&mut self, key: &str, bytes: usize) {
        let bytes = Self::weight(key, bytes);
        if bytes > self.max_bytes / 4 {
            self.remove(key);
            return;
        }
        if let Some(entry) = self.by_key.get_mut(key) {
            self.bytes = self.bytes - entry.bytes + bytes;
            entry.bytes = bytes;
        }
        self.make_room(Instant::now());
    }

    pub(crate) fn remove(&mut self, key: &str) {
        if let Some(entry) = self.by_key.remove(key) {
            self.bytes -= entry.bytes;
        }
    }

    /// Drops every entry whose key starts with `start`.
    pub(crate) fn remove_starting(&mut self, start: &str) {
        let keys: Vec<String> = self
            .by_key
            .range(start.to_owned()..)
            .map(|(key, _)| key)
            .take_while(|key| key.starts_with(start))
            .cloned()
            .collect();
        for key in keys {
            self.remove(&key);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.by_key.clear();
        self.by_age.clear();
        self.bytes = 0;
    }

    pub(crate) fn len(&self) -> usize {
        self.by_key.len()
    }

    #[cfg(test)]
    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> {
        self.by_key.keys()
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    fn weight(key: &str, bytes: usize) -> usize {
        ENTRY_BYTES + 2 * key.len() + bytes
    }

    /// Drops what is too old, then the oldest until the rest fits.
    fn make_room(&mut self, now: Instant) {
        while let Some((at, _)) = self.by_age.front() {
            let old = now.saturating_duration_since(*at) >= self.ttl;
            let full = self.by_key.len() > self.max_entries
                || self.bytes > self.max_bytes
                || self.by_age.len() > 2 * self.max_entries;
            if !old && !full {
                return;
            }
            if let Some((at, key)) = self.by_age.pop_front()
                && self.by_key.get(&key).is_some_and(|e| e.at == at)
            {
                self.remove(&key);
            }
        }
    }
}

/// How long `value` is as JSON, which stands for what it takes in memory.
fn json_len<V: Serialize>(value: &V) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    match serde_json::to_writer(&mut count, value) {
        Ok(()) => count.0,
        // What can't be measured isn't kept.
        Err(_) => MAX_BYTES,
    }
}

pub struct ShortCache<V> {
    ttl: Duration,
    entries: Mutex<Store<V>>,
}

impl<V: Clone + Serialize> ShortCache<V> {
    /// A zero `ttl` turns the cache off: nothing is kept and nothing is found.
    pub fn new(ttl: Duration) -> Self {
        Self::bounded(ttl, MAX_ENTRIES)
    }

    pub fn bounded(ttl: Duration, max: usize) -> Self {
        Self {
            ttl,
            entries: Mutex::new(Store::new(ttl, max, MAX_BYTES)),
        }
    }

    pub fn disabled() -> Self {
        Self::new(Duration::ZERO)
    }

    pub fn is_on(&self) -> bool {
        !self.ttl.is_zero()
    }

    fn entries(&self) -> MutexGuard<'_, Store<V>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The value kept for `key`, when it is younger than `ttl`.
    pub fn get(&self, key: &str) -> Option<V> {
        if !self.is_on() {
            return None;
        }
        self.entries().get(&kept_key(key)).cloned()
    }

    /// Keeps `value` for `ttl` from now, unless it takes more than a quarter of [`MAX_BYTES`].
    pub fn put(&self, key: String, value: V) {
        if !self.is_on() {
            return;
        }
        // Twice its JSON: the strings, and the structs around them.
        let bytes = std::mem::size_of::<V>() + 2 * json_len(&value);
        self.entries().put(&kept_key(&key), value, bytes);
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<V: Clone + Serialize> Default for ShortCache<V> {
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

    #[test]
    fn the_oldest_go_when_the_bytes_run_out() {
        let cache = ShortCache::new(Duration::from_secs(60));
        let value = "x".repeat(MAX_BYTES / 20);
        for n in 0..30 {
            cache.put(format!("k{n}"), value.clone());
            assert!(cache.entries().bytes() <= MAX_BYTES);
        }
        assert!(cache.len() >= 5, "{} are kept", cache.len());
        assert_eq!(cache.get("k0"), None);
        assert_eq!(cache.get("k29"), Some(value));
        // A quarter of the space is the most one value may take, and it drops nothing else.
        let before = cache.len();
        cache.put("big".to_owned(), "x".repeat(MAX_BYTES / 4));
        assert_eq!(cache.get("big"), None);
        assert_eq!(cache.len(), before);
    }

    #[test]
    fn old_entries_go_as_soon_as_one_comes_in() {
        let cache = ShortCache::new(Duration::from_millis(40));
        for n in 0..50_i64 {
            cache.put(format!("k{n}"), n);
        }
        std::thread::sleep(Duration::from_millis(80));
        cache.put("new".to_owned(), 1);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn a_long_key_is_kept_by_its_hash() {
        let cache = ShortCache::new(Duration::from_secs(60));
        let (long, other) = ("猫".repeat(100_000), format!("{}x", "猫".repeat(99_999)));
        cache.put(long.clone(), 1_i64);
        assert_eq!(cache.get(&long), Some(1));
        assert_eq!(cache.get(&other), None);
        assert!(cache.entries().keys().all(|k| k.len() < 300));
        // The text a long key is kept under is no key of its own.
        let kept = kept_key(&long).into_owned();
        assert_eq!(cache.get(&kept), None);
        assert_eq!(kept_key("pog"), "pog");
    }
}
