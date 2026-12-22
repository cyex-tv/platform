//! A short-lived cache, per api instance, of the public reads chat clients make (`/v1/sets/{id}`
//! and its `?since=` deltas, `/v1/sets/global`, `/v1/channels/{platform}/{id}`, `/v1/emotes/{id}`,
//! `/v1/cosmetics`).
//!
//! When an editor changes a set, every chat showing it gets the event and refetches the set about
//! a second later: thousands of identical reads of the largest answer at once. Here the first one
//! builds the answer (its JSON and `ETag`) and the others wait for it and share it; until the
//! entry is `ttl` old, later reads are served from it too. A `304` costs no database read at all.
//!
//! Entries are dropped as soon as this instance's feeder sees an event about them (the set, its
//! channel, the cosmetics catalog; every entry for events that may touch any read, such as an
//! emote change). Changes clients aren't told about (a set renamed, made private or deleted)
//! publish the internal `cache.forget` event naming the entries, which every instance's feeder
//! hands here too; the instance that made the change drops them at once as well.
//! Only reads made without a caller are cached, so every viewer would get the same answer.
//!
//! An entry's body is shared by every response (`Bytes`, never copied), and so is its gzipped
//! form, made the first time a client asks for one.

use std::collections::HashMap;
use std::future::Future;
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use bytes::Bytes;
use cyex_tv_db::outbox::{self, Event};
use cyex_tv_shared::error::ApiResult;
use tokio::sync::OnceCell;
use uuid::Uuid;

/// The default `ttl` for the api binary (`CYEX_TV_READ_CACHE_MS`).
pub const DEFAULT_TTL: Duration = Duration::from_secs(5);
/// Entries kept at most; past this, expired ones go, then all of them.
pub const MAX_ENTRIES: usize = 4096;

/// Bodies smaller than this are sent as they are: gzip saves little on them.
pub const GZIP_MIN_BYTES: usize = 1024;

/// A built answer: the JSON body and its `ETag` (a hash of the JSON, the same whichever way the
/// body is sent).
#[derive(Debug)]
pub struct Body {
    pub json: Bytes,
    pub etag: String,
    /// The gzipped body, once someone asked for it; `None` inside when it isn't worth sending.
    gzip: OnceLock<Option<Bytes>>,
}

impl Body {
    pub fn new(json: Vec<u8>, etag: String) -> Self {
        Self {
            json: Bytes::from(json),
            etag,
            gzip: OnceLock::new(),
        }
    }

    /// The body gzipped, for a client that accepts it: made on the first call and kept with
    /// the entry, so a cached read is compressed once however many clients fetch it. `None` for
    /// a body under [`GZIP_MIN_BYTES`], or one gzip doesn't make smaller.
    pub fn gzip(&self) -> Option<Bytes> {
        self.gzip
            .get_or_init(|| {
                if self.json.len() < GZIP_MIN_BYTES {
                    return None;
                }
                let mut encoder = flate2::write::GzEncoder::new(
                    Vec::with_capacity(self.json.len() / 4),
                    flate2::Compression::default(),
                );
                encoder.write_all(&self.json).ok()?;
                let packed = encoder.finish().ok()?;
                (packed.len() < self.json.len()).then(|| Bytes::from(packed))
            })
            .clone()
    }
}

/// The same answer: the same JSON and `ETag`. Whether the gzipped form was made yet is not part
/// of it.
impl PartialEq for Body {
    fn eq(&self, other: &Self) -> bool {
        self.json == other.json && self.etag == other.etag
    }
}

impl Eq for Body {}

/// `None`: nothing there (the read answers 404).
pub type Cached = Option<Arc<Body>>;

struct Slot {
    at: Instant,
    cell: OnceCell<Cached>,
}

pub struct ReadCache {
    ttl: Duration,
    slots: Mutex<HashMap<String, Arc<Slot>>>,
}

/// The key of a set read; the same text as the set's event topic.
pub fn set_key(id: Uuid) -> String {
    outbox::set_topic(id)
}

/// The key of a set's delta read (`GET /v1/sets/{id}?since=`): the set's key, `#`, and what was
/// asked. Whatever drops the set's entry drops every one of these with it ([`drop_entry`]).
pub fn set_changes_key(id: Uuid, since: i64) -> String {
    format!("{}#since={since}", set_key(id))
}

/// Drops `key`'s entry, and for a set's key the entries made from it (`<key>#...`, its deltas):
/// they show the same set, so they are never kept past a change to it.
fn drop_entry(slots: &mut HashMap<String, Arc<Slot>>, key: &str) {
    slots.remove(key);
    if key.starts_with("set:") && !key.contains('#') {
        let derived = format!("{key}#");
        slots.retain(|k, _| !k.starts_with(&derived));
    }
}

pub const GLOBAL_SET_KEY: &str = "set:global";
pub const COSMETICS_KEY: &str = outbox::COSMETICS_TOPIC;
/// Not a read-cache entry: the live announcement (`site`), dropped by the same event.
pub const ANNOUNCEMENT_KEY: &str = "announcement";
/// Not a read-cache entry: the live standing settings (`standing`, ADR 0070), dropped the same way.
pub const STANDING_KEY: &str = "standing";
/// Not a read-cache entry: the scripts switched off for emote names (`name_settings`, ADR 0071).
pub const NAMES_KEY: &str = "names";

pub fn emote_key(id: Uuid) -> String {
    format!("emote:{}", cyex_tv_db::ids::to_text(id))
}

impl ReadCache {
    /// A zero `ttl` turns the cache off: every read builds its answer.
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            slots: Mutex::new(HashMap::new()),
        }
    }

    pub fn disabled() -> Self {
        Self::new(Duration::ZERO)
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    fn slots(&self) -> MutexGuard<'_, HashMap<String, Arc<Slot>>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The answer for `key`: a fresh entry's, the one being built right now, or `load`'s. A
    /// failed `load` is not kept; the next read tries again.
    pub async fn get_or_load<F, Fut>(&self, key: &str, load: F) -> ApiResult<Cached>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = ApiResult<Cached>>,
    {
        if self.ttl.is_zero() {
            return load().await;
        }
        let slot = {
            let mut slots = self.slots();
            match slots.get(key) {
                Some(slot) if slot.at.elapsed() < self.ttl => slot.clone(),
                _ => self.insert(&mut slots, key, OnceCell::new()),
            }
        };
        slot.cell.get_or_try_init(load).await.cloned()
    }

    /// A fresh entry's answer when it is built already; never waits and never loads. For a bulk
    /// read, which loads what is missing in one go and hands it to [`Self::put`].
    pub fn peek(&self, key: &str) -> Option<Cached> {
        if self.ttl.is_zero() {
            return None;
        }
        let slots = self.slots();
        let slot = slots.get(key).filter(|s| s.at.elapsed() < self.ttl)?;
        slot.cell.get().cloned()
    }

    /// Keeps an answer built elsewhere (a bulk read) for `ttl` from now, as `get_or_load` would
    /// have. A fresh entry already there (maybe being built right now) is left as it is.
    pub fn put(&self, key: &str, value: Cached) {
        if self.ttl.is_zero() {
            return;
        }
        let mut slots = self.slots();
        if slots.get(key).is_some_and(|s| s.at.elapsed() < self.ttl) {
            return;
        }
        self.insert(&mut slots, key, OnceCell::new_with(Some(value)));
    }

    /// A new slot for `key`, making room past [`MAX_ENTRIES`] (expired ones first, then all).
    fn insert(
        &self,
        slots: &mut HashMap<String, Arc<Slot>>,
        key: &str,
        cell: OnceCell<Cached>,
    ) -> Arc<Slot> {
        if slots.len() >= MAX_ENTRIES {
            let ttl = self.ttl;
            slots.retain(|_, s| s.at.elapsed() < ttl);
            if slots.len() >= MAX_ENTRIES {
                slots.clear();
            }
        }
        let slot = Arc::new(Slot {
            at: Instant::now(),
            cell,
        });
        slots.insert(key.to_owned(), slot.clone());
        slot
    }

    /// Drops one entry, and with a set's entry its deltas. Reads already waiting on it still get
    /// it; new ones build afresh.
    pub fn forget(&self, key: &str) {
        drop_entry(&mut self.slots(), key);
    }

    pub fn clear(&self) {
        self.slots().clear();
    }

    pub fn len(&self) -> usize {
        self.slots().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drops what `event` may have changed: the entries named by its topics and its set, or
    /// everything for an event that may touch any read.
    pub fn on_event(&self, event: &Event) {
        match event.event_type.as_str() {
            // Only the chatter's own picks, which aren't cached; a new set changes no read.
            "user.cosmetics_updated" | "set.created" => {}
            "set.emote_added"
            | "set.emote_removed"
            | "set.emote_renamed"
            | "channel.active_set_changed"
            | "personal.updated"
            | "cosmetic.created"
            | "cosmetic.updated"
            | "cosmetic.released"
            | "cosmetic.deleted" => {
                let mut slots = self.slots();
                for topic in &event.topics {
                    drop_entry(&mut slots, topic);
                }
                if let Some(set) = event.set_id {
                    drop_entry(&mut slots, &set_key(set));
                    slots.remove(GLOBAL_SET_KEY);
                }
            }
            outbox::CACHE_FORGET => {
                let mut slots = self.slots();
                for key in outbox::forget_keys(event) {
                    drop_entry(&mut slots, &key);
                }
            }
            // `emote.updated`, `resync`, and anything new.
            _ => self.clear(),
        }
    }
}

impl Default for ReadCache {
    fn default() -> Self {
        Self::disabled()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn body(text: &str) -> Cached {
        Some(Arc::new(Body::new(
            text.as_bytes().to_vec(),
            format!("\"{text}\""),
        )))
    }

    fn event(kind: &str, topics: &[&str], set_id: Option<Uuid>) -> Event {
        Event {
            id: 1,
            event_type: kind.to_owned(),
            topics: topics.iter().map(|t| (*t).to_owned()).collect(),
            set_id,
            payload: serde_json::Value::Null,
            created_at: chrono::Utc::now(),
        }
    }

    #[tokio::test]
    async fn a_put_answer_is_what_a_later_read_gets() {
        let cache = ReadCache::new(Duration::from_secs(60));
        assert!(cache.peek("set:1").is_none());
        cache.put("set:1", body("bulk"));
        cache.put("set:2", None);
        assert_eq!(cache.peek("set:1"), Some(body("bulk")));
        assert_eq!(cache.peek("set:2"), Some(None));
        let got = cache
            .get_or_load("set:1", || async { panic!("served from the bulk read") })
            .await
            .unwrap();
        assert_eq!(got, body("bulk"));
        // A fresh entry isn't replaced.
        cache.put("set:1", body("later"));
        assert_eq!(cache.peek("set:1"), Some(body("bulk")));
        // Off: nothing is kept.
        let off = ReadCache::disabled();
        off.put("set:1", body("bulk"));
        assert!(off.peek("set:1").is_none());
    }

    #[tokio::test]
    async fn concurrent_reads_build_once() {
        let cache = Arc::new(ReadCache::new(Duration::from_secs(60)));
        let builds = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for _ in 0..50 {
            let cache = cache.clone();
            let builds = builds.clone();
            tasks.push(tokio::spawn(async move {
                cache
                    .get_or_load("set:a", || async {
                        builds.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        Ok(body("a"))
                    })
                    .await
                    .unwrap()
            }));
        }
        for t in tasks {
            assert_eq!(t.await.unwrap(), body("a"));
        }
        assert_eq!(builds.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn entries_expire_and_failures_are_not_kept() {
        let cache = ReadCache::new(Duration::from_millis(500));
        let got = cache.get_or_load("k", || async { Ok(body("1")) }).await;
        assert_eq!(got.unwrap(), body("1"));
        let got = cache.get_or_load("k", || async { Ok(body("2")) }).await;
        assert_eq!(got.unwrap(), body("1"));
        tokio::time::sleep(Duration::from_millis(600)).await;
        let got = cache.get_or_load("k", || async { Ok(body("3")) }).await;
        assert_eq!(got.unwrap(), body("3"));

        let failed = cache
            .get_or_load("e", || async {
                Err(cyex_tv_shared::error::ApiError::internal())
            })
            .await;
        assert!(failed.is_err());
        let got = cache.get_or_load("e", || async { Ok(None) }).await;
        assert_eq!(got.unwrap(), None);
    }

    #[tokio::test]
    async fn a_zero_ttl_never_caches() {
        let cache = ReadCache::disabled();
        cache
            .get_or_load("k", || async { Ok(body("1")) })
            .await
            .unwrap();
        let got = cache.get_or_load("k", || async { Ok(body("2")) }).await;
        assert_eq!(got.unwrap(), body("2"));
        assert!(cache.is_empty());
    }

    #[tokio::test]
    async fn events_drop_what_they_change() {
        let cache = ReadCache::new(Duration::from_secs(60));
        let set = cyex_tv_db::ids::new_id();
        let other = cyex_tv_db::ids::new_id();
        for key in [
            set_key(set),
            set_key(other),
            GLOBAL_SET_KEY.to_owned(),
            "channel:twitch:1".to_owned(),
            COSMETICS_KEY.to_owned(),
        ] {
            cache
                .get_or_load(&key, || async { Ok(body("x")) })
                .await
                .unwrap();
        }
        assert_eq!(cache.len(), 5);
        cache.on_event(&event("user.cosmetics_updated", &["user:twitch:1"], None));
        assert_eq!(cache.len(), 5);
        cache.on_event(&event(
            "set.emote_added",
            &[&set_key(set), "channel:twitch:1"],
            Some(set),
        ));
        let mut left: Vec<String> = cache.slots().keys().cloned().collect();
        left.sort();
        let mut want = vec![set_key(other), COSMETICS_KEY.to_owned()];
        want.sort();
        assert_eq!(left, want);
        cache.on_event(&event("cosmetic.updated", &[COSMETICS_KEY], None));
        assert_eq!(cache.len(), 1);
        let mut forget = event(outbox::CACHE_FORGET, &[outbox::INTERNAL_TOPIC], None);
        forget.payload = serde_json::json!({ "keys": [set_key(other), "nope"] });
        cache.on_event(&forget);
        assert!(cache.is_empty());
        for key in [set_key(set), set_key(other)] {
            cache
                .get_or_load(&key, || async { Ok(body("x")) })
                .await
                .unwrap();
        }
        cache.on_event(&event("emote.updated", &["emote:x"], None));
        assert!(cache.is_empty());
    }

    /// A set's delta reads go whenever the set's own entry goes, so a second change inside
    /// the entry's lifetime is never answered from the first one's entry.
    #[tokio::test]
    async fn a_sets_delta_reads_are_dropped_with_the_set() {
        let cache = ReadCache::new(Duration::from_secs(60));
        let set = cyex_tv_db::ids::new_id();
        let other = cyex_tv_db::ids::new_id();
        let delta = set_changes_key(set, 41);
        assert_eq!(delta, format!("{}#since=41", set_key(set)));
        let fill = || async {
            for key in [
                set_key(set),
                set_changes_key(set, 40),
                set_changes_key(set, 41),
                set_key(other),
                set_changes_key(other, 41),
            ] {
                cache
                    .get_or_load(&key, || async { Ok(body("nothing yet")) })
                    .await
                    .unwrap();
            }
        };
        let left = || {
            let mut keys: Vec<String> = cache.slots().keys().cloned().collect();
            keys.sort();
            keys
        };
        let mut others = vec![set_key(other), set_changes_key(other, 41)];
        others.sort();

        // The first change: clients at version 41 ask what changed and share the answer.
        fill().await;
        cache.on_event(&event("set.emote_added", &[&set_key(set)], Some(set)));
        assert_eq!(left(), others, "only the other set's entries are left");
        let first = cache
            .get_or_load(&delta, || async { Ok(body("one change")) })
            .await
            .unwrap();
        assert_eq!(first, body("one change"));
        // The second change, well inside the entry's lifetime: the entry is gone again, and
        // the read is built afresh.
        cache.on_event(&event("set.emote_removed", &[&set_key(set)], Some(set)));
        let second = cache
            .get_or_load(&delta, || async { Ok(body("two changes")) })
            .await
            .unwrap();
        assert_eq!(second, body("two changes"));

        // An event that names the set only by its topic.
        fill().await;
        cache.on_event(&event("set.emote_renamed", &[&set_key(set)], None));
        assert_eq!(left(), others);
        // A change clients aren't told about (renamed, hidden, deleted): `cache.forget`.
        fill().await;
        let mut forget = event(outbox::CACHE_FORGET, &[outbox::INTERNAL_TOPIC], None);
        forget.payload = serde_json::json!({ "keys": [set_key(set)] });
        cache.on_event(&forget);
        assert_eq!(left(), others);
        // The instance that made the change drops them at once.
        fill().await;
        cache.forget(&set_key(set));
        assert_eq!(left(), others);
        // Dropping one delta leaves the set and its other deltas.
        fill().await;
        cache.forget(&delta);
        assert_eq!(cache.len(), 4);
        assert!(cache.peek(&set_key(set)).is_some());
        assert!(cache.peek(&set_changes_key(set, 40)).is_some());
    }

    #[test]
    fn a_body_is_gzipped_once_and_small_ones_never() {
        use std::io::Read;

        let json = format!("[{}]", vec![r#"{"name":"wave","id":"1"}"#; 200].join(","));
        let big = Body::new(json.clone().into_bytes(), "\"big\"".to_owned());
        let packed = big.gzip().expect("a big body is gzipped");
        assert!(packed.len() < json.len() / 4, "{} bytes", packed.len());
        let mut unpacked = String::new();
        flate2::read::GzDecoder::new(&packed[..])
            .read_to_string(&mut unpacked)
            .unwrap();
        assert_eq!(unpacked, json);
        // Made once: later calls hand out the same buffer, and the plain body is shared too.
        assert_eq!(big.gzip().unwrap().as_ptr(), packed.as_ptr());
        assert_eq!(big.json.clone().as_ptr(), big.json.as_ptr());
        // Whether it was made yet doesn't change what the answer is.
        assert_eq!(big, Body::new(json.into_bytes(), "\"big\"".to_owned()));

        let small = Body::new(vec![b'x'; GZIP_MIN_BYTES - 1], "\"small\"".to_owned());
        assert_eq!(small.gzip(), None);
        // Nothing gained: sent as it is. (Bytes that don't compress.)
        let mut noise = Vec::with_capacity(4096);
        let mut x: u32 = 0x9e37_79b9;
        while noise.len() < 4096 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            noise.extend_from_slice(&x.to_le_bytes());
        }
        assert_eq!(Body::new(noise, "\"noise\"".to_owned()).gzip(), None);
    }

    #[tokio::test]
    async fn the_cache_stays_bounded() {
        let cache = ReadCache::new(Duration::from_secs(60));
        for i in 0..(MAX_ENTRIES + 10) {
            cache
                .get_or_load(&format!("k{i}"), || async { Ok(None) })
                .await
                .unwrap();
        }
        assert!(cache.len() <= MAX_ENTRIES);
    }
}
