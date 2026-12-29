//! Live updates (ADR 0005): one fan-out used by both sockets, the events service's
//! `/v1/events` and the api's GraphQL `events` subscription.
//!
//! - [`feeder`] reads `events_outbox` when `NOTIFY cyex_tv_events` says something is new (and
//!   polls, in case a notification is lost) and publishes each event to the [`Hub`].
//! - The [`Hub`] knows which subscriber watches which topic and hands each event to every
//!   subscriber of any of its topics, once.
//! - A subscriber that can't keep up isn't waited for: its queue fills, it is marked lagged, and
//!   it gets a `resync` (refetch) instead of the events it missed.

pub mod feeder;
pub mod topics;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use chrono::SecondsFormat;
use cyex_tv_db::outbox::Event;
use cyex_tv_shared::model::{self, EventType};
use serde_json::{Value, json};
use tokio::sync::mpsc;

/// Events queued per subscriber before it counts as lagging.
pub const QUEUE: usize = 1024;

/// What the topics all of a hub's subscribers hold may come to together: one for each topic of each
/// subscriber, and [`TOPIC`] for each different one. The limits per connection and per address
/// bound one client, this one bounds the service's memory, at up to 75 bytes each.
pub const MAX_HELD: usize = 500_000;
/// The same for the events service, which does nothing else: a chat window with the extension
/// holds about 460 topics, most of them shared by everyone in that chat.
pub const MAX_HELD_BY_EVENTS: usize = 3_000_000;
/// What a topic takes beside its place in each subscriber's list.
const TOPIC: usize = 3;

/// One event for one subscriber, with the topic it came by.
#[derive(Clone, Debug)]
pub struct Delivery {
    pub event: Arc<Event>,
    pub topic: String,
    /// The wire frame for this event and topic, built by the first subscriber that needs it and
    /// shared by every other subscriber of the same delivery.
    pub rendered: Rendered,
}

/// A frame rendered once and cloned cheaply (a reference-counted buffer) to every subscriber.
pub type Rendered = Arc<OnceLock<bytes::Bytes>>;

/// What a subscriber receives.
#[derive(Clone, Debug)]
pub enum Message {
    Event(Delivery),
    /// Events were dropped because the subscriber was slow: refetch what you show.
    Lagged,
}

struct Sub {
    topics: HashSet<Arc<str>>,
    tx: mpsc::Sender<Delivery>,
    lagged: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    subs: HashMap<u64, Sub>,
    /// Who watches a topic. Its text is kept once, and shared with every subscriber's list.
    by_topic: HashMap<Arc<str>, HashSet<u64>>,
    /// What the topics of all of `subs` come to, as [`MAX_HELD`] counts them.
    held: usize,
}

impl Inner {
    fn add<'a>(&mut self, id: u64, topics: impl IntoIterator<Item = &'a str>) -> usize {
        let Some(sub) = self.subs.get_mut(&id) else {
            return 0;
        };
        for topic in topics {
            let name = match self.by_topic.get_key_value(topic) {
                Some((name, _)) => name.clone(),
                None => {
                    self.held += TOPIC;
                    Arc::from(topic)
                }
            };
            self.by_topic.entry(name.clone()).or_default().insert(id);
            self.held += usize::from(sub.topics.insert(name));
        }
        sub.topics.len()
    }

    /// Takes `id` off a topic it holds.
    fn leave(&mut self, id: u64, topic: &str) {
        self.held -= 1;
        if let Some(ids) = self.by_topic.get_mut(topic) {
            ids.remove(&id);
            if ids.is_empty() {
                self.by_topic.remove(topic);
                self.held -= TOPIC;
            }
        }
    }
}

/// The hub holds as much as it may ([`MAX_HELD`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// Called with every published event, whatever its topics (for example to drop cached reads).
pub type Tap = Arc<dyn Fn(&Event) + Send + Sync>;

/// The fan-out. Cheap to clone.
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Mutex<Inner>>,
    taps: Arc<Mutex<Vec<Tap>>>,
    max_held: usize,
}

impl Default for Hub {
    fn default() -> Self {
        Self::holding(MAX_HELD)
    }
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    // Nothing here panics while holding the lock; if something did, the map is still usable.
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
    pub fn new() -> Self {
        Self::default()
    }

    /// A hub whose subscribers' topics come to `max_held` at most, counted as [`MAX_HELD`] says.
    pub fn holding(max_held: usize) -> Self {
        Self {
            inner: Arc::default(),
            taps: Arc::default(),
            max_held,
        }
    }

    /// A new subscriber with no topics yet.
    pub fn subscriber(&self) -> Subscription {
        let (tx, rx) = mpsc::channel(QUEUE);
        let lagged = Arc::new(AtomicBool::new(false));
        let mut inner = lock(&self.inner);
        inner.next += 1;
        let id = inner.next;
        inner.subs.insert(
            id,
            Sub {
                topics: HashSet::new(),
                tx,
                lagged: lagged.clone(),
            },
        );
        Subscription {
            id,
            hub: self.clone(),
            rx,
            lagged,
        }
    }

    /// Calls `tap` with every event published from now on, before subscribers get it.
    pub fn tap(&self, tap: Tap) {
        self.taps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tap);
    }

    /// Hands `event` to every subscriber of any of its topics, once each.
    pub fn publish(&self, event: Arc<Event>) {
        let taps: Vec<Tap> = self
            .taps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for tap in &taps {
            tap(&event);
        }
        let inner = lock(&self.inner);
        let mut seen: HashSet<u64> = HashSet::new();
        for topic in &event.topics {
            let Some(ids) = inner.by_topic.get(topic.as_str()) else {
                continue;
            };
            let rendered = Rendered::default();
            for id in ids {
                if !seen.insert(*id) {
                    continue;
                }
                let Some(sub) = inner.subs.get(id) else {
                    continue;
                };
                if sub
                    .tx
                    .try_send(Delivery {
                        event: event.clone(),
                        topic: topic.clone(),
                        rendered: rendered.clone(),
                    })
                    .is_err()
                {
                    sub.lagged.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    /// Subscribers and topics watched, for metrics and tests.
    pub fn stats(&self) -> (usize, usize) {
        let inner = lock(&self.inner);
        (inner.subs.len(), inner.by_topic.len())
    }
}

/// One subscriber: a connection, or one GraphQL subscription. Leaves the hub when dropped.
pub struct Subscription {
    id: u64,
    hub: Hub,
    rx: mpsc::Receiver<Delivery>,
    lagged: Arc<AtomicBool>,
}

impl Subscription {
    /// Adds topics. Returns how many this subscriber watches now.
    pub fn subscribe<'a>(&self, topics: impl IntoIterator<Item = &'a str>) -> usize {
        lock(&self.hub.inner).add(self.id, topics)
    }

    /// [`Self::subscribe`] for topics a client names: refused, with nothing added, when the hub
    /// is full.
    pub fn try_subscribe<'a>(
        &self,
        topics: impl IntoIterator<Item = &'a str>,
    ) -> Result<usize, Full> {
        let new: Vec<&str> = topics.into_iter().collect();
        let mut inner = lock(&self.hub.inner);
        let unknown = new.iter().filter(|t| !inner.by_topic.contains_key(**t));
        let more = new.len() + unknown.count() * TOPIC;
        if inner.held.saturating_add(more) > self.hub.max_held {
            return Err(Full);
        }
        Ok(inner.add(self.id, new))
    }

    pub fn unsubscribe<'a>(&self, topics: impl IntoIterator<Item = &'a str>) -> usize {
        let mut inner = lock(&self.hub.inner);
        for topic in topics {
            let held = inner
                .subs
                .get_mut(&self.id)
                .is_some_and(|sub| sub.topics.remove(topic));
            if held {
                inner.leave(self.id, topic);
            }
        }
        inner.subs.get(&self.id).map_or(0, |s| s.topics.len())
    }

    /// The topics watched, sorted.
    pub fn topics(&self) -> Vec<String> {
        let inner = lock(&self.hub.inner);
        let mut out: Vec<String> = inner
            .subs
            .get(&self.id)
            .map(|s| s.topics.iter().map(|t| t.to_string()).collect())
            .unwrap_or_default();
        out.sort();
        out
    }

    /// The next message. `None` only if the hub is gone.
    pub async fn recv(&mut self) -> Option<Message> {
        if self.lagged.swap(false, Ordering::Relaxed) {
            // Throw away what's queued: the client refetches anyway.
            while self.rx.try_recv().is_ok() {}
            return Some(Message::Lagged);
        }
        self.rx.recv().await.map(Message::Event)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let mut inner = lock(&self.hub.inner);
        if let Some(sub) = inner.subs.remove(&self.id) {
            for topic in &sub.topics {
                inner.leave(self.id, topic);
            }
        }
    }
}

/// The event type as stored (`set.emote_added`), back as the enum.
pub fn event_type(name: &str) -> Option<EventType> {
    serde_json::from_value(Value::String(name.to_owned())).ok()
}

fn text(payload: &Value, key: &str) -> Option<String> {
    payload.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The set's ID as clients know it: its Snowflake, which the outbox stores in the payload (ADR
/// 0027); events from before that carry only the row's ULID.
fn set_id(event: &Event) -> Option<String> {
    text(&event.payload, "set_id").or_else(|| event.set_id.map(cyex_tv_db::ids::to_text))
}

fn is_cosmetic(event_type: &str) -> bool {
    event_type.starts_with("cosmetic.")
}

/// The JSON the event WebSocket sends as a dispatch's `data`. Cosmetic events (ADR 0015) add
/// `cosmetic_kind`, `cosmetic_id` and, for created and updated, the whole `cosmetic` as the
/// catalog has it; `user.cosmetics_updated` adds `badge_id`, `paint_id` and `font_id`; a
/// `personal.updated` about someone's event sets (ADR 0044) adds `event_set_ids`, all they hold now.
pub fn wire(event: &Event, topic: &str) -> Value {
    let mut out = json!({
        "topic": topic,
        "set_id": set_id(event),
        "emote_id": text(&event.payload, "emote_id"),
        "name": text(&event.payload, "name"),
        "created_at": event.created_at.to_rfc3339_opts(SecondsFormat::Millis, true),
    });
    if is_cosmetic(&event.event_type) {
        out["cosmetic_kind"] = json!(text(&event.payload, "cosmetic_kind"));
        out["cosmetic_id"] = json!(text(&event.payload, "cosmetic_id"));
        if let Some(cosmetic) = event.payload.get("cosmetic") {
            out["cosmetic"] = cosmetic.clone();
        }
    } else if event.event_type == "user.cosmetics_updated" {
        out["badge_id"] = json!(text(&event.payload, "badge_id"));
        out["paint_id"] = json!(text(&event.payload, "paint_id"));
        out["font_id"] = json!(text(&event.payload, "font_id"));
    } else if let Some(held) = event.payload.get("event_set_ids") {
        out["event_set_ids"] = held.clone();
    }
    out
}

/// The same event as the GraphQL `Event` type.
pub fn model_event(event: &Event, topic: &str) -> model::Event {
    model::Event {
        id: event.id.to_string(),
        event_type: event_type(&event.event_type).unwrap_or(EventType::Resync),
        topic: topic.to_owned(),
        set_id: set_id(event),
        emote_id: text(&event.payload, "emote_id"),
        name: text(&event.payload, "name"),
        created_at: event
            .created_at
            .to_rfc3339_opts(SecondsFormat::Millis, true),
        cosmetic_kind: text(&event.payload, "cosmetic_kind")
            .as_deref()
            .and_then(model::CosmeticKind::parse),
        cosmetic_id: text(&event.payload, "cosmetic_id"),
        badge_id: text(&event.payload, "badge_id"),
        paint_id: text(&event.payload, "paint_id"),
        font_id: text(&event.payload, "font_id"),
    }
}

/// The `resync` event, for a subscriber that lagged or resumed from too far back.
pub fn resync(topic: &str) -> model::Event {
    model::Event {
        id: "0".to_owned(),
        event_type: EventType::Resync,
        topic: topic.to_owned(),
        set_id: None,
        emote_id: None,
        name: None,
        created_at: chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        cosmetic_kind: None,
        cosmetic_id: None,
        badge_id: None,
        paint_id: None,
        font_id: None,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    fn event(id: i64, topics: &[&str]) -> Arc<Event> {
        Arc::new(Event {
            id,
            event_type: "set.emote_added".to_owned(),
            topics: topics.iter().map(|t| (*t).to_owned()).collect(),
            set_id: None,
            payload: json!({ "emote_id": "E1", "name": "Pog" }),
            created_at: Utc::now(),
        })
    }

    async fn next(sub: &mut Subscription) -> Option<Message> {
        tokio::time::timeout(std::time::Duration::from_millis(50), sub.recv())
            .await
            .ok()
            .flatten()
    }

    #[tokio::test]
    async fn events_reach_their_subscribers_once() {
        let hub = Hub::new();
        let mut a = hub.subscriber();
        let mut b = hub.subscriber();
        assert_eq!(a.subscribe(["set:1", "channel:twitch:1"]), 2);
        b.subscribe(["set:2"]);

        // On two of `a`'s topics at once: delivered once.
        hub.publish(event(1, &["set:1", "channel:twitch:1"]));
        let Some(Message::Event(d)) = next(&mut a).await else {
            panic!("a got nothing")
        };
        assert_eq!((d.event.id, d.topic.as_str()), (1, "set:1"));
        assert!(next(&mut a).await.is_none());
        assert!(next(&mut b).await.is_none());

        hub.publish(event(2, &["set:2"]));
        assert!(matches!(next(&mut b).await, Some(Message::Event(_))));
        assert!(next(&mut a).await.is_none());
    }

    #[tokio::test]
    async fn unsubscribing_and_dropping_clean_up() {
        let hub = Hub::new();
        let mut a = hub.subscriber();
        a.subscribe(["set:1", "set:2"]);
        assert_eq!(a.unsubscribe(["set:1"]), 1);
        assert_eq!(a.topics(), ["set:2"]);
        hub.publish(event(1, &["set:1"]));
        assert!(next(&mut a).await.is_none());
        assert_eq!(hub.stats(), (1, 1));
        drop(a);
        assert_eq!(hub.stats(), (0, 0));
    }

    #[test]
    fn a_full_hub_takes_no_more_topics_until_some_are_given_back() {
        // A topic takes 3 and 1 more for each who watches it: room for three alone.
        let hub = Hub::holding(3 * (TOPIC + 1));
        let a = hub.subscriber();
        let b = hub.subscriber();
        assert_eq!(a.try_subscribe(["set:1", "set:2"]), Ok(2));
        // Refused whole: nothing of it is added.
        assert_eq!(b.try_subscribe(["set:1", "set:3"]), Err(Full));
        assert!(b.topics().is_empty());
        // Topics others watch too take little.
        assert_eq!(b.try_subscribe(["set:1", "set:2"]), Ok(2));
        assert_eq!(b.try_subscribe(["set:3"]), Err(Full));
        assert_eq!(a.unsubscribe(["set:1", "set:9"]), 1);
        assert_eq!(b.try_subscribe(["set:3"]), Err(Full));
        assert_eq!(b.unsubscribe(["set:1"]), 1);
        assert_eq!(b.try_subscribe(["set:3"]), Ok(2));
        drop(a);
        assert_eq!(b.try_subscribe(["set:4"]), Ok(3));
        drop(b);
        assert_eq!(lock(&hub.inner).held, 0);
    }

    #[tokio::test]
    async fn a_slow_subscriber_gets_a_resync() {
        let hub = Hub::new();
        let mut slow = hub.subscriber();
        slow.subscribe(["set:1"]);
        for i in 0..(QUEUE as i64 + 10) {
            hub.publish(event(i + 1, &["set:1"]));
        }
        assert!(matches!(next(&mut slow).await, Some(Message::Lagged)));
        // The backlog was thrown away; new events flow again.
        assert!(next(&mut slow).await.is_none());
        hub.publish(event(99_999, &["set:1"]));
        assert!(matches!(next(&mut slow).await, Some(Message::Event(_))));
    }

    #[test]
    fn events_have_both_shapes() {
        let e = event(7, &["set:1"]);
        let w = wire(&e, "set:1");
        assert_eq!(w["emote_id"], "E1");
        assert_eq!(w["topic"], "set:1");
        let m = model_event(&e, "set:1");
        assert_eq!(
            (m.id.as_str(), m.event_type),
            ("7", EventType::SetEmoteAdded)
        );
        assert_eq!(event_type("nope"), None);
        assert_eq!(resync("set:1").event_type, EventType::Resync);
        assert!(w.get("cosmetic_id").is_none());
    }

    #[test]
    fn cosmetic_events_carry_their_fields() {
        let mut created = (*event(8, &["cosmetics"])).clone();
        created.event_type = "cosmetic.created".to_owned();
        created.payload = json!({
            "cosmetic_kind": "paint", "cosmetic_id": "P1", "cosmetic": { "id": "P1", "name": "Dawn" }
        });
        let w = wire(&created, "cosmetics");
        assert_eq!(
            (w["cosmetic_kind"].as_str(), w["cosmetic_id"].as_str()),
            (Some("paint"), Some("P1"))
        );
        assert_eq!(w["cosmetic"]["name"], "Dawn");
        let m = model_event(&created, "cosmetics");
        assert_eq!(m.event_type, EventType::CosmeticCreated);
        assert_eq!(m.cosmetic_kind, Some(model::CosmeticKind::Paint));

        let mut selected = (*event(9, &["user:twitch:1"])).clone();
        selected.event_type = "user.cosmetics_updated".to_owned();
        selected.payload = json!({ "badge_id": "B1", "paint_id": null, "font_id": "retro" });
        let w = wire(&selected, "user:twitch:1");
        assert_eq!(w["badge_id"], "B1");
        assert!(w["paint_id"].is_null());
        assert_eq!(w["font_id"], "retro");
        assert!(w.get("cosmetic").is_none());
        let m = model_event(&selected, "user:twitch:1");
        assert_eq!((m.badge_id.as_deref(), m.paint_id), (Some("B1"), None));
        assert_eq!(m.font_id.as_deref(), Some("retro"));
    }

    #[test]
    fn a_change_of_someones_event_sets_carries_all_they_hold() {
        let mut held = (*event(10, &["user:twitch:1"])).clone();
        held.event_type = "personal.updated".to_owned();
        held.payload = json!({ "set_id": "S1", "event_set_ids": ["S1", "S2"] });
        assert_eq!(
            wire(&held, "user:twitch:1")["event_set_ids"],
            json!(["S1", "S2"])
        );
        // Another change of a personal set says nothing about them.
        held.payload = json!({ "set_id": "S1", "emote_id": "E1", "name": "a" });
        assert!(wire(&held, "user:twitch:1").get("event_set_ids").is_none());
    }
}
