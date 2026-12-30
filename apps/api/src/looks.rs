//! What chatters show (badge, paint, name font), kept in memory per api instance (ADR 0111).
//!
//! Every viewer of a chat asks about the same chatters, so without this each viewer costs a
//! database read. An answer is kept until the chatter's `user.cosmetics_updated` drops it, which is
//! moments after the change, and for [`TTL`] at most: a subscription that runs out sends no event.
//! Chatters that show nothing are kept too, as most show nothing.
//!
//! It has a store of its own, so asking for a great many made-up IDs can only push out other
//! chatters, never a set or a channel. What isn't kept is read by [`READS`] lookups at a time
//! ([`Turns`]): however many come in, they hold that many database connections and no more.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use axum::http::StatusCode;
use cyex_tv_db::outbox::{self, Event};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{Platform, UserCosmetics};
use cyex_tv_shared::ratelimit::{Limiter, Rate};
use tokio::sync::{Semaphore, SemaphorePermit};
use uuid::Uuid;

use crate::short_cache::Store;

/// The longest an answer is kept.
pub const TTL: Duration = Duration::from_secs(30);
/// Chatters kept at most; past this, the oldest go.
pub const MAX_ENTRIES: usize = 65_536;
/// Bytes kept at most, keys included.
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// What one answer takes, about.
const ANSWER_BYTES: usize = 192;

/// Lookups that read the database at the same time.
pub const READS: usize = 4;
/// Lookups that wait for their turn; one more is told to come back.
pub const WAITING: usize = 256;
/// The longest a lookup waits for its turn.
const WAIT: Duration = Duration::from_secs(2);
/// What `Retry-After` says then, in seconds.
const RETRY_AFTER_SECS: u64 = 5;

/// How often one account's look may change. Each change goes to everyone in the chats it talks in.
const CHANGES_PER_MINUTE: u32 = 30;

/// A cap on how many lookups read at once, and on how many wait for it.
pub struct Turns {
    turns: Semaphore,
    waiting: Semaphore,
}

impl Turns {
    pub const fn new(at_once: usize, waiting: usize) -> Self {
        Self {
            turns: Semaphore::const_new(at_once),
            waiting: Semaphore::const_new(waiting),
        }
    }

    /// A turn, held until it is dropped; `503 busy` when too many wait already or it takes too long.
    pub async fn take(&self) -> ApiResult<SemaphorePermit<'_>> {
        if let Ok(turn) = self.turns.try_acquire() {
            return Ok(turn);
        }
        let _place = self.waiting.try_acquire().map_err(|_| busy())?;
        match tokio::time::timeout(WAIT, self.turns.acquire()).await {
            Ok(Ok(turn)) => Ok(turn),
            _ => Err(busy()),
        }
    }
}

fn busy() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "busy",
        "A lot of lookups are running right now. Try again in a few seconds.",
    )
    .retry_after(RETRY_AFTER_SECS)
}

/// A chatter's answer once it is read; `None` inside for one that shows nothing.
type Place = Arc<OnceLock<Option<UserCosmetics>>>;

pub struct Looks {
    ttl: Duration,
    kept: Mutex<Store<Place>>,
    turns: Turns,
    changes: Limiter,
}

impl Looks {
    /// A zero `ttl` keeps nothing: every lookup reads.
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            kept: Mutex::new(Store::new(ttl, MAX_ENTRIES, MAX_BYTES)),
            turns: Turns::new(READS, WAITING),
            changes: Limiter::new(Rate::per_minute(CHANGES_PER_MINUTE)),
        }
    }

    fn kept(&self) -> MutexGuard<'_, Store<Place>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What `users` show, for those showing anything, by ID. `read` gets the ones that aren't kept
    /// and answers for those showing something. `users` are platform IDs, each once.
    pub async fn find<F, Fut>(
        &self,
        platform: Platform,
        users: &[String],
        read: F,
    ) -> ApiResult<Vec<UserCosmetics>>
    where
        F: FnOnce(Vec<String>) -> Fut,
        Fut: Future<Output = ApiResult<Vec<UserCosmetics>>>,
    {
        let mut out = Vec::new();
        let missing = self.look(platform, users, &mut out);
        if !missing.is_empty() {
            let _turn = self.turns.take().await?;
            // Everyone in a chat asks at once: whoever waited finds the answer here.
            let missing = self.look(platform, &missing, &mut out);
            if !missing.is_empty() {
                // Taken before the read: a change meanwhile drops the place, so what was read
                // before the change isn't kept.
                let places = self.reserve(platform, &missing);
                let mut found: HashMap<String, UserCosmetics> = read(missing.clone())
                    .await?
                    .into_iter()
                    .map(|look| (look.platform_user_id.clone(), look))
                    .collect();
                for (user, place) in missing.iter().zip(places) {
                    let look = found.remove(user);
                    // Set already when another lookup read it meanwhile.
                    let _ = place.set(look.clone());
                    out.extend(look);
                }
            }
        }
        out.sort_by(|a, b| a.platform_user_id.cmp(&b.platform_user_id));
        Ok(out)
    }

    /// Adds the kept answers to `out` and returns who has none.
    fn look(
        &self,
        platform: Platform,
        users: &[String],
        out: &mut Vec<UserCosmetics>,
    ) -> Vec<String> {
        let kept = self.kept();
        users
            .iter()
            .filter(|user| {
                let answer = kept
                    .get(&outbox::user_topic(platform, user))
                    .and_then(|place| place.get());
                out.extend(answer.cloned().flatten());
                answer.is_none()
            })
            .cloned()
            .collect()
    }

    fn reserve(&self, platform: Platform, users: &[String]) -> Vec<Place> {
        let mut kept = self.kept();
        users
            .iter()
            .map(|user| {
                let key = outbox::user_topic(platform, user);
                if let Some(place) = kept.get(&key) {
                    return place.clone();
                }
                let place = Place::default();
                if !self.ttl.is_zero() {
                    kept.put(&key, place.clone(), ANSWER_BYTES);
                }
                place
            })
            .collect()
    }

    /// Takes one of the changes `account` may make to its look, whoever makes it and with whatever
    /// app. `Err` holds how long until the next.
    pub fn change(&self, account: Uuid) -> Result<(), Duration> {
        self.changes.check(&account.to_string())
    }

    /// Drops what `event` may have changed.
    pub fn on_event(&self, event: &Event) {
        match event.event_type.as_str() {
            "user.cosmetics_updated" => {
                let mut kept = self.kept();
                for topic in &event.topics {
                    kept.remove(topic);
                }
            }
            // One made subscriber-only is hidden for some, and a deleted one for everybody.
            "cosmetic.updated" | "cosmetic.deleted" | "resync" => self.kept().clear(),
            _ => {}
        }
    }
}

impl Default for Looks {
    fn default() -> Self {
        Self::new(Duration::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn event(kind: &str, topics: &[&str]) -> Event {
        Event {
            id: 1,
            event_type: kind.to_owned(),
            topics: topics.iter().map(|t| (*t).to_owned()).collect(),
            set_id: None,
            payload: serde_json::json!({}),
            created_at: chrono::Utc::now(),
        }
    }

    fn ids(from: usize, count: usize) -> Vec<String> {
        (from..from + count).map(|i| i.to_string()).collect()
    }

    fn wearing(user: &str, badge: &str) -> UserCosmetics {
        UserCosmetics {
            platform_user_id: user.to_owned(),
            badge_id: Some(badge.to_owned()),
            paint_id: None,
            font_id: None,
        }
    }

    async fn badge(looks: &Looks, user: &str, now: &str) -> Option<String> {
        looks
            .find(Platform::Twitch, &[user.to_owned()], |ids| async move {
                Ok(ids.iter().map(|id| wearing(id, now)).collect())
            })
            .await
            .unwrap()
            .pop()
            .and_then(|look| look.badge_id)
    }

    #[tokio::test]
    async fn a_whole_chat_asking_about_the_same_people_is_a_few_reads() {
        let looks = Arc::new(Looks::new(TTL));
        let reads = Arc::new(AtomicUsize::new(0));
        let viewers: Vec<_> = (0..200)
            .map(|_| {
                let (looks, reads) = (looks.clone(), reads.clone());
                tokio::spawn(async move {
                    looks
                        .find(Platform::Twitch, &ids(1, 100), |ids| async move {
                            reads.fetch_add(1, Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(5)).await;
                            Ok(vec![wearing(&ids[0], "b")])
                        })
                        .await
                        .unwrap()
                })
            })
            .collect();
        for viewer in viewers {
            assert_eq!(viewer.await.unwrap(), vec![wearing("1", "b")]);
        }
        assert!(reads.load(Ordering::SeqCst) <= READS);
    }

    #[tokio::test]
    async fn a_change_shows_on_the_next_lookup() {
        let looks = Looks::new(TTL);
        assert_eq!(badge(&looks, "7", "old").await.as_deref(), Some("old"));
        assert_eq!(badge(&looks, "7", "new").await.as_deref(), Some("old"));
        // Someone else's change, and the same ID elsewhere, leave it.
        looks.on_event(&event(
            "user.cosmetics_updated",
            &["user:twitch:77", "user:kick:7"],
        ));
        assert_eq!(badge(&looks, "7", "new").await.as_deref(), Some("old"));
        looks.on_event(&event("user.cosmetics_updated", &["user:twitch:7"]));
        assert_eq!(badge(&looks, "7", "new").await.as_deref(), Some("new"));
        looks.on_event(&event("cosmetic.updated", &["cosmetics"]));
        assert_eq!(badge(&looks, "7", "newer").await.as_deref(), Some("newer"));
    }

    #[tokio::test]
    async fn a_change_during_the_read_is_not_covered_up() {
        let looks = Looks::new(TTL);
        let user = ["7".to_owned()];
        looks
            .find(Platform::Twitch, &user, |_| async {
                looks.on_event(&event("user.cosmetics_updated", &["user:twitch:7"]));
                Ok(vec![wearing("7", "old")])
            })
            .await
            .unwrap();
        assert_eq!(badge(&looks, "7", "new").await.as_deref(), Some("new"));
    }

    #[tokio::test]
    async fn a_failed_read_is_not_kept() {
        let looks = Looks::new(TTL);
        let failed = looks
            .find(Platform::Twitch, &["7".to_owned()], |_| async {
                Err(ApiError::internal())
            })
            .await;
        assert!(failed.is_err());
        assert_eq!(badge(&looks, "7", "b").await.as_deref(), Some("b"));
    }

    #[tokio::test]
    async fn switched_off_every_lookup_reads() {
        let looks = Looks::default();
        assert_eq!(badge(&looks, "7", "a").await.as_deref(), Some("a"));
        assert_eq!(badge(&looks, "7", "b").await.as_deref(), Some("b"));
    }

    /// Lookups for IDs nobody asked about before, far faster than they can be read.
    #[tokio::test]
    async fn a_flood_holds_a_few_connections_and_is_turned_away() {
        let looks = Arc::new(Looks::new(TTL));
        // A chat people are in.
        badge(&looks, "7", "b").await;
        let (open, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let flood: Vec<_> = (0..5000)
            .map(|n| {
                let (looks, open, most) = (looks.clone(), open.clone(), most.clone());
                tokio::spawn(async move {
                    looks
                        .find(Platform::Twitch, &ids(1000 + n * 100, 100), |_| async {
                            most.fetch_max(
                                open.fetch_add(1, Ordering::SeqCst) + 1,
                                Ordering::SeqCst,
                            );
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            open.fetch_sub(1, Ordering::SeqCst);
                            Ok(Vec::new())
                        })
                        .await
                        .err()
                        .map(|e| e.code)
                })
            })
            .collect();
        tokio::task::yield_now().await;
        // What is kept still answers at once, without a turn.
        let asked = std::time::Instant::now();
        assert_eq!(badge(&looks, "7", "x").await.as_deref(), Some("b"));
        assert!(asked.elapsed() < Duration::from_millis(40));
        let mut turned_away = 0;
        for one in flood {
            if let Some(code) = one.await.unwrap() {
                assert_eq!(code, "busy");
                turned_away += 1;
            }
        }
        assert_eq!(most.load(Ordering::SeqCst), READS);
        assert!(turned_away >= 5000 - READS - WAITING);
        // And it is over with the flood.
        assert_eq!(badge(&looks, "8", "c").await.as_deref(), Some("c"));
    }

    #[tokio::test]
    async fn made_up_ids_do_not_fill_the_memory() {
        let looks = Looks::new(TTL);
        for n in 0..(MAX_ENTRIES / 100 + 100) {
            looks
                .find(Platform::Kick, &ids(n * 100, 100), |_| async {
                    Ok(Vec::new())
                })
                .await
                .unwrap();
        }
        let kept = looks.kept();
        assert!(kept.len() <= MAX_ENTRIES);
        assert!(kept.bytes() <= MAX_BYTES);
    }

    #[test]
    fn one_account_changes_its_look_only_so_often() {
        let looks = Looks::default();
        let (spammer, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let taken = (0..1000).filter(|_| looks.change(spammer).is_ok()).count();
        assert!((30..=31).contains(&taken), "{taken}");
        assert!(looks.change(other).is_ok());
    }
}
