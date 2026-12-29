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
//! form, made the first time a client asks for one. A big set's body is only kept gzipped
//! ([`Packing`]): 10.000 emotes are about 60 MB of JSON and 4 to 5 MB gzipped. Building one is
//! dear, so it is also kept past its entry for as long as nothing about the set changed
//! ([`ReadCache::same_set`]).
//!
//! The cache is bounded in entries and in bytes ([`MAX_BYTES`]): old entries go whenever a new one
//! comes in, then the oldest until the rest fits.

use std::future::Future;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use cyex_tv_db::outbox::{self, Event};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{EmoteSet, Platform};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc, Decompress, FlushDecompress};
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::short_cache::{Store, kept_key};

/// The default `ttl` for the api binary (`CYEX_TV_READ_CACHE_MS`).
pub const DEFAULT_TTL: Duration = Duration::from_secs(5);
/// Entries kept at most; past this, the oldest go. Most are small: a channel, a chatter.
pub const MAX_ENTRIES: usize = 16_384;
/// Bytes of bodies and keys kept at most; past this, the oldest entries go. One body may take a
/// quarter of it; a bigger one is built each time (for everyone asking at that moment).
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

/// How long a big set's body is kept while the set's facts, its version among them, are the same.
/// What they don't show (an emote's channel count, its tags and approvals, the name of who added it)
/// may be this old, unless a change names the set ([`ReadCache::forget`]).
const SETS_TTL: Duration = Duration::from_secs(60);
/// Bytes of big sets' bodies kept that way, besides [`MAX_BYTES`]. One may take a quarter of it,
/// which is about 16.000 emotes.
const SETS_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Bodies smaller than this are sent as they are: gzip saves little on them.
pub const GZIP_MIN_BYTES: usize = 1024;

/// A built answer: the JSON body and its `ETag` (a hash of the JSON, the same whichever way the
/// body is sent).
#[derive(Debug)]
pub struct Body {
    /// The JSON; empty for a body that is only kept gzipped. [`Self::plain`] has it either way.
    pub json: Bytes,
    pub etag: String,
    /// The gzipped body, once someone asked for it; `None` inside when it isn't worth sending.
    gzip: OnceLock<Option<Bytes>>,
    packed: Option<Packed>,
    /// For a whole set: the start of its full resync, up to where the set goes.
    resync: Option<Bytes>,
}

/// JSON as raw deflate that ends at a whole byte and isn't closed, so it can stand between other
/// blocks.
#[derive(Debug)]
struct Packed {
    deflate: Bytes,
    crc: Crc,
    len: u64,
}

/// A gzip header without a name or a time.
const GZIP_START: [u8; 10] = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
/// The most bytes [`Pieces`] unpacks at a time.
const PIECE: usize = 64 * 1024;

/// `text` as a deflate block of its own, not compressed; `None` when it is too long for one.
fn stored(text: &[u8], last: bool) -> Option<Vec<u8>> {
    let len = u16::try_from(text.len()).ok()?;
    let mut block = Vec::with_capacity(5 + text.len() + 8);
    block.push(u8::from(last));
    block.extend_from_slice(&len.to_le_bytes());
    block.extend_from_slice(&(!len).to_le_bytes());
    block.extend_from_slice(text);
    Some(block)
}

/// The end of a gzip body whose last text is `text`; `crc` is that of the whole JSON.
fn closed(text: &[u8], crc: &Crc) -> Option<Vec<u8>> {
    let mut end = stored(text, true)?;
    end.extend_from_slice(&crc.sum().to_le_bytes());
    end.extend_from_slice(&crc.amount().to_le_bytes());
    Some(end)
}

/// A strong `ETag` of a body's hash.
fn tag(hash: &[u8]) -> String {
    let hex: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

/// Builds a body from its JSON a part at a time and keeps only the gzipped form.
pub struct Packing {
    deflate: DeflateEncoder<Vec<u8>>,
    crc: Crc,
    hash: Sha256,
    len: u64,
}

impl Default for Packing {
    fn default() -> Self {
        Self {
            deflate: DeflateEncoder::new(GZIP_START.to_vec(), Compression::new(3)),
            crc: Crc::new(),
            hash: Sha256::new(),
            len: 0,
        }
    }
}

impl Packing {
    pub fn add(&mut self, json: &[u8]) -> io::Result<()> {
        self.crc.update(json);
        self.hash.update(json);
        self.len += json.len() as u64;
        self.deflate.write_all(json)
    }

    /// The body of a set, with the start of its full resync.
    pub fn finish(mut self, resync: Bytes) -> io::Result<Body> {
        // Ends at a whole byte, and leaves the stream open.
        self.deflate.flush()?;
        let mut gzip = std::mem::take(self.deflate.get_mut());
        let end = gzip.len();
        gzip.extend(closed(&[], &self.crc).unwrap_or_default());
        gzip.shrink_to_fit();
        let gzip = Bytes::from(gzip);
        Ok(Body {
            json: Bytes::new(),
            etag: tag(&self.hash.finalize()),
            packed: Some(Packed {
                deflate: gzip.slice(GZIP_START.len()..end),
                crc: self.crc,
                len: self.len,
            }),
            gzip: OnceLock::from(Some(gzip)),
            resync: Some(resync),
        })
    }
}

/// A body's JSON as it is sent, with a text before and after it. A packed one is unpacked a piece
/// at a time, so no answer holds all of it.
pub struct Pieces {
    before: Option<Bytes>,
    json: Option<Bytes>,
    unpacking: Option<Unpacking>,
    after: Option<Bytes>,
}

struct Unpacking {
    deflate: Bytes,
    left: u64,
    state: Decompress,
}

impl Unpacking {
    fn piece(&mut self) -> io::Result<Bytes> {
        let most = usize::try_from(self.left).map_or(PIECE, |left| left.min(PIECE));
        let mut out = Vec::with_capacity(most);
        while out.len() < most {
            let (read, made) = (self.state.total_in(), out.len());
            self.state
                .decompress_vec(&self.deflate, &mut out, FlushDecompress::None)?;
            let read = usize::try_from(self.state.total_in() - read).unwrap_or(usize::MAX);
            if read == 0 && out.len() == made {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.deflate = self.deflate.slice(read.min(self.deflate.len())..);
        }
        self.left = self.left.saturating_sub(out.len() as u64);
        Ok(Bytes::from(out))
    }
}

impl Iterator for Pieces {
    type Item = io::Result<Bytes>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(text) = self.before.take().or_else(|| self.json.take()) {
            return Some(Ok(text));
        }
        if let Some(unpacking) = &mut self.unpacking {
            if unpacking.left > 0 {
                let piece = unpacking.piece();
                if piece.is_err() {
                    self.unpacking = None;
                    self.after = None;
                }
                return Some(piece);
            }
            self.unpacking = None;
        }
        self.after.take().map(Ok)
    }
}

impl Body {
    pub fn new(json: Vec<u8>, etag: String) -> Self {
        Self {
            json: Bytes::from(json),
            etag,
            gzip: OnceLock::new(),
            packed: None,
            resync: None,
        }
    }

    /// A body with a hash of it as its `ETag`.
    pub fn hashed(json: Vec<u8>) -> Self {
        let etag = tag(&Sha256::digest(&json));
        Self::new(json, etag)
    }

    /// [`Self::hashed`] for a whole set, with the start of its full resync.
    pub fn of_set(json: Vec<u8>, resync: Bytes) -> Self {
        Self {
            resync: Some(resync),
            ..Self::hashed(json)
        }
    }

    /// Whether the JSON is there only gzipped.
    pub fn is_packed(&self) -> bool {
        self.packed.is_some()
    }

    /// The start of the full resync this set's body goes into; `None` for anything but a set.
    pub fn resync(&self) -> Option<&Bytes> {
        self.resync.as_ref()
    }

    /// The JSON between two texts, to be sent as it is.
    pub fn plain(&self, before: Bytes, after: Bytes) -> Pieces {
        let some = |text: Bytes| (!text.is_empty()).then_some(text);
        Pieces {
            before: some(before),
            json: some(self.json.clone()),
            unpacking: self.packed.as_ref().map(|packed| Unpacking {
                deflate: packed.deflate.clone(),
                left: packed.len,
                state: Decompress::new(false),
            }),
            after: some(after),
        }
    }

    /// A packed body between two short texts, gzipped as one without packing it again. `None` for
    /// any other body.
    pub fn gzip_between(&self, before: &[u8], after: &[u8]) -> Option<[Bytes; 3]> {
        let packed = self.packed.as_ref()?;
        let mut crc = Crc::new();
        crc.update(before);
        crc.combine(&packed.crc);
        crc.update(after);
        let mut start = GZIP_START.to_vec();
        start.extend(stored(before, false)?);
        let end = closed(after, &crc)?;
        Some([start.into(), packed.deflate.clone(), end.into()])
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

/// What a body takes in the cache, with room for its gzipped form.
fn weight(body: &Body) -> usize {
    match &body.packed {
        Some(packed) => packed.deflate.len(),
        None => body.json.len() + body.json.len() / 4,
    }
}

fn bytes_of(answer: &Cached) -> usize {
    answer.as_deref().map_or(0, weight)
}

#[derive(Default)]
struct Slot {
    cell: OnceCell<Cached>,
}

pub struct ReadCache {
    ttl: Duration,
    slots: Mutex<Store<Arc<Slot>>>,
    /// Big sets' bodies, each with the facts it was built for.
    sets: Mutex<Store<(EmoteSet, Arc<Body>)>>,
}

/// A place taken for an answer a bulk read is about to find ([`ReadCache::reserve`]).
pub struct Reserved {
    key: String,
    slot: Arc<Slot>,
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

/// A platform's own ID of a user or channel in text from a request: digits, on every platform.
/// The only text from outside that goes into a key, so none can be the key of another read.
pub fn platform_id(text: &str) -> Option<&str> {
    let id = text.trim();
    let digits = !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit());
    digits.then_some(id)
}

/// The key of `GET /v1/channels/{platform}/{id}`: the channel's event topic. `None` when no
/// channel can have the ID.
pub fn channel_key(platform: Platform, id: &str) -> Option<String> {
    Some(outbox::channel_topic(platform, platform_id(id)?))
}

/// The key of `GET /v1/users/{platform}/{id}`: the user's event topic. `None` when no user can
/// have the ID.
pub fn user_key(platform: Platform, id: &str) -> Option<String> {
    Some(outbox::user_topic(platform, platform_id(id)?))
}

/// The key of what a chatter shows in chat (`POST /v1/personal-sets/lookup`), made from the
/// chatter's event topic: `personal.updated` drops it. `None` when no user can have the ID.
pub fn chatter_sets_key(platform: Platform, id: &str) -> Option<String> {
    Some(format!("{}#sets", user_key(platform, id)?))
}

/// Drops `key`'s entry and the ones made from it (`<key>#...`: a set's deltas, a chatter's sets):
/// they show the same thing, so they are never kept past a change to it.
fn drop_entry(slots: &mut Store<Arc<Slot>>, key: &str) {
    slots.remove(&kept_key(key));
    if !key.contains('#') {
        slots.remove_starting(&format!("{key}#"));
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
            slots: Mutex::new(Store::new(ttl, MAX_ENTRIES, MAX_BYTES)),
            sets: Mutex::new(Store::new(SETS_TTL, MAX_ENTRIES, SETS_MAX_BYTES)),
        }
    }

    fn sets(&self) -> MutexGuard<'_, Store<(EmoteSet, Arc<Body>)>> {
        self.sets.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The body kept for a big set, when its facts are still `facts`. They have its version, which
    /// every change to its slots raises, and to whether, how and under which name an emote shows,
    /// and how many emotes it shows.
    pub fn same_set(&self, id: Uuid, facts: &EmoteSet) -> Option<Arc<Body>> {
        self.sets()
            .get(&set_key(id))
            .filter(|(kept, _)| kept == facts)
            .map(|(_, body)| body.clone())
    }

    /// Keeps the body built for a big set with these facts.
    pub fn keep_set(&self, id: Uuid, facts: EmoteSet, body: Arc<Body>) {
        if !self.ttl.is_zero() {
            let bytes = weight(&body);
            self.sets().put(&set_key(id), (facts, body), bytes);
        }
    }

    pub fn disabled() -> Self {
        Self::new(Duration::ZERO)
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    fn slots(&self) -> MutexGuard<'_, Store<Arc<Slot>>> {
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
        let Reserved { key, slot } = self.reserve(key);
        let build = async {
            let answer = load().await?;
            self.weigh(&key, &slot, &answer);
            ApiResult::Ok(answer)
        };
        slot.cell.get_or_try_init(|| build).await.cloned()
    }

    /// A fresh entry's answer when it is built already; never waits and never loads. For a bulk
    /// read, which loads what is missing in one go and hands it to [`Self::fill`].
    pub fn peek(&self, key: &str) -> Option<Cached> {
        if self.ttl.is_zero() {
            return None;
        }
        self.slots()
            .get(&kept_key(key))
            .and_then(|slot| slot.cell.get().cloned())
    }

    /// Takes a place for the answer to `key` before a bulk read looks for it: a change that drops
    /// the entry meanwhile then isn't undone by what the read found before it.
    pub fn reserve(&self, key: &str) -> Reserved {
        let key = kept_key(key).into_owned();
        let mut slots = self.slots();
        let slot = match slots.get(&key) {
            Some(slot) => slot.clone(),
            None => {
                let slot = Arc::new(Slot::default());
                slots.put(&key, slot.clone(), 0);
                slot
            }
        };
        drop(slots);
        Reserved { key, slot }
    }

    /// Keeps what the bulk read found for a place it took.
    pub fn fill(&self, place: Reserved, answer: Cached) {
        self.weigh(&place.key, &place.slot, &answer);
        // Set already when another read found it meanwhile: the same answer.
        let _ = place.slot.cell.set(answer);
    }

    /// Keeps an answer built elsewhere for `ttl` from now, as `get_or_load` would have. A fresh
    /// entry already there (maybe being built right now) is left as it is.
    pub fn put(&self, key: &str, value: Cached) {
        if self.ttl.is_zero() {
            return;
        }
        let key = kept_key(key);
        let mut slots = self.slots();
        if slots.get(&key).is_some() {
            return;
        }
        let bytes = bytes_of(&value);
        let slot = Slot {
            cell: OnceCell::new_with(Some(value)),
        };
        slots.put(&key, Arc::new(slot), bytes);
    }

    /// Counts the answer built for `slot`, which gives up the entry when that is more than one may
    /// take. Whoever waits on the slot still gets it.
    fn weigh(&self, key: &str, slot: &Arc<Slot>, answer: &Cached) {
        let mut slots = self.slots();
        if slots.get(key).is_some_and(|kept| Arc::ptr_eq(kept, slot)) {
            slots.resize(key, bytes_of(answer));
        }
    }

    /// Drops one entry and the ones made from it (a set's deltas). Reads already waiting on it
    /// still get it; new ones build afresh.
    pub fn forget(&self, key: &str) {
        drop_entry(&mut self.slots(), key);
        self.sets().remove(&kept_key(key));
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
                    self.sets().remove(&kept_key(&key));
                }
            }
            // `emote.updated`, `resync`, and anything new. Big sets' bodies stay but for a resync:
            // packing all of them again for every emote changed anywhere is too much.
            kind => {
                self.clear();
                if kind == "resync" {
                    self.sets().clear();
                }
            }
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

    #[test]
    fn a_packed_body_is_the_same_json_whichever_way_it_is_sent() {
        use std::io::Read;

        let unzipped = |parts: &[Bytes]| {
            let mut text = String::new();
            flate2::read::GzDecoder::new(&parts.concat()[..])
                .read_to_string(&mut text)
                .unwrap();
            text
        };
        let sent = |pieces: Pieces| {
            let pieces: Vec<Bytes> = pieces.map(Result::unwrap).collect();
            assert!(pieces.iter().all(|p| p.len() <= PIECE));
            String::from_utf8(pieces.concat()).unwrap()
        };
        // Shorter than a piece, and many of them.
        for emotes in [0, 3, 40_000] {
            let mut json = String::new();
            let mut packing = Packing::default();
            for n in 0..emotes {
                let part = format!(r#"{{"name":"wave{n}","at":{}}}"#, n * 7919);
                packing.add(part.as_bytes()).unwrap();
                json.push_str(&part);
            }
            let body = packing.finish(Bytes::from_static(b"{\"set\":")).unwrap();
            assert!(body.is_packed());
            assert_eq!(body.etag, Body::hashed(json.clone().into_bytes()).etag);
            assert_eq!(unzipped(&[body.gzip().unwrap()]), json);
            assert_eq!(sent(body.plain(Bytes::new(), Bytes::new())), json);

            let before = body.resync().unwrap().clone();
            let whole = format!("{{\"set\":{json},\"since\":5}}");
            let after = Bytes::from_static(b",\"since\":5}");
            assert_eq!(
                unzipped(&body.gzip_between(&before, &after).unwrap()),
                whole
            );
            assert_eq!(sent(body.plain(before, after)), whole);
        }
        // One that isn't packed is sent as it is.
        let body = Body::hashed(b"[1]".to_vec());
        assert!(body.gzip_between(b"", b"").is_none());
        let (before, after) = (Bytes::from_static(b"<"), Bytes::from_static(b">"));
        assert_eq!(sent(body.plain(before, after)), "<[1]>");
    }

    #[test]
    fn a_packed_body_that_is_cut_off_is_an_error() {
        let mut packing = Packing::default();
        packing.add(&[b'x'; 1000]).unwrap();
        let mut body = packing.finish(Bytes::new()).unwrap();
        if let Some(packed) = &mut body.packed {
            packed.len += 1;
        }
        let pieces: Vec<_> = body.plain(Bytes::new(), Bytes::from_static(b"}")).collect();
        assert!(pieces.last().is_some_and(Result::is_err));
    }

    /// A body of `n` bytes.
    fn sized(n: usize) -> Cached {
        Some(Arc::new(Body::new(vec![b'x'; n], "\"x\"".to_owned())))
    }

    #[tokio::test]
    async fn the_cache_stays_within_its_bytes_and_keeps_the_newest() {
        let cache = ReadCache::new(Duration::from_secs(60));
        for i in 0..20 {
            cache
                .get_or_load(&format!("set:{i}"), || async { Ok(sized(8 * 1024 * 1024)) })
                .await
                .unwrap();
            assert!(cache.slots().bytes() <= MAX_BYTES);
        }
        assert!(cache.len() >= 5, "{} are kept", cache.len());
        assert!(cache.peek("set:19").is_some());
        assert!(cache.peek("set:0").is_none());
        // An answer past a quarter of the space is given to whoever asked, and not kept.
        let big = cache
            .get_or_load("set:big", || async { Ok(sized(MAX_BYTES / 4)) })
            .await
            .unwrap();
        assert_eq!(big.map(|b| b.json.len()), Some(MAX_BYTES / 4));
        assert!(cache.peek("set:big").is_none());
        assert!(cache.peek("set:19").is_some(), "the others stay");
    }

    #[tokio::test]
    async fn old_entries_go_when_a_new_one_comes_in() {
        let cache = ReadCache::new(Duration::from_millis(100));
        for i in 0..20 {
            cache.put(&format!("set:{i}"), sized(1000));
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        cache.put("set:new", sized(1000));
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn a_key_holds_an_id_and_no_other_text() {
        let keys = |id: &str| {
            [
                channel_key(Platform::Twitch, id),
                user_key(Platform::Twitch, id),
                chatter_sets_key(Platform::Twitch, id),
            ]
        };
        assert_eq!(
            keys(" 501 "),
            [
                Some("channel:twitch:501".to_owned()),
                Some("user:twitch:501".to_owned()),
                Some("user:twitch:501#sets".to_owned()),
            ]
        );
        for text in [
            "501#sets",
            "501#",
            "501:1",
            "501 1",
            "-501",
            "x501",
            "\u{ff15}\u{ff10}\u{ff11}",
            "999999999999999999999",
            "#sets",
            "",
        ] {
            assert_eq!(keys(text), [None, None, None], "{text}");
        }
    }

    #[tokio::test]
    async fn a_long_key_is_kept_short() {
        let cache = ReadCache::new(Duration::from_secs(60));
        let key = format!("channel:twitch:{}", "9".repeat(5_000));
        cache.put(&key, body("x"));
        assert_eq!(cache.peek(&key), Some(body("x")));
        assert!(cache.slots().keys().all(|k| k.len() < 300));
        cache.forget(&key);
        assert!(cache.is_empty());
    }

    /// A chatter's sets go with `personal.updated`, also when the change came while they were read.
    #[tokio::test]
    async fn a_chatters_sets_are_dropped_with_their_topic() {
        let cache = ReadCache::new(Duration::from_secs(60));
        let key = chatter_sets_key(Platform::Twitch, "501").unwrap();
        let changed = event("personal.updated", &["user:twitch:501"], None);
        cache.fill(cache.reserve(&key), body("before"));
        cache.put(
            &chatter_sets_key(Platform::Twitch, "5011").unwrap(),
            body("someone else"),
        );
        assert_eq!(cache.peek(&key), Some(body("before")));
        cache.on_event(&changed);
        assert!(cache.peek(&key).is_none());
        assert_eq!(cache.len(), 1);

        let place = cache.reserve(&key);
        assert!(cache.peek(&key).is_none(), "nothing found yet");
        cache.on_event(&changed);
        cache.fill(place, body("read before the change"));
        assert!(cache.peek(&key).is_none());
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
