//! The event WebSocket at `/v1/events` (ADR 0005). Every frame is `{ "op": …, "d": { … } }`.
//!
//! - On connect the server sends `hello` (`session_id`, `heartbeat_interval`, `max_subscriptions`).
//! - `subscribe` / `unsubscribe` take `topics`; the server answers `ack` with the topics taken and
//!   an `errors` map for the ones refused.
//! - Events arrive as `dispatch` (`id`, `type`, `data`). A `resync` dispatch means: refetch.
//! - Both sides send `heartbeat` every 20 s. A client silent for 60 s is closed.
//! - `resume` (`session_id`, `last_event_id`) on a new connection takes over the old session's
//!   topics and replays what was missed from the outbox, within 24 h; anything older gets
//!   `resync`. Sessions live in Postgres, so this works across restarts and instances; one that
//!   lived under 30 s isn't kept (`unknown_session`). The session ID is all it takes, so it is
//!   random. A connection resumes at most once (`already_resumed` after that), and not when the old
//!   and current topics together would pass the 500 limit (`too_many_topics`).
//! - Limits: 500 topics, 10 frames a second, 16 KB a frame. Breaking one ends the connection
//!   with `error`. A frame's topics past the 500th aren't taken (`too_many_topics` in `errors`),
//!   and a frame naming sets by their old ULID may wait up to a second for its lookup.
//! - On shutdown the server sends `reconnect` (with `retry_in_ms`, a random 0 to 15 s a client
//!   may wait before it reconnects, to spread the load) and closes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message as WsMessage, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chrono::{DateTime, Utc};
use cyex_tv_db::event_sessions::{self, Claim};
use cyex_tv_db::{ids, outbox};
use cyex_tv_hub::topics::{self, MAX_TOPICS, TopicError};
use cyex_tv_hub::{Delivery, Hub, Message, Subscription, wire};
use cyex_tv_shared::ratelimit::{Limiter, OpenCap, Peer, Rate, SOCKETS_PER_IP, client_ip};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::{Notify, watch};
use uuid::Uuid;

pub const HEARTBEAT: Duration = Duration::from_secs(20);
/// Three missed heartbeats.
pub const IDLE: Duration = Duration::from_secs(60);
pub const MAX_FRAME: usize = 16 * 1024;
/// Read buffer per connection (the library's default is 128 KiB).
pub const READ_BUFFER: usize = 16 * 1024;
pub const FRAMES_PER_SECOND: f64 = 10.0;
/// Resume replays at most this much; a longer gap gets `resync`.
pub const REPLAY_LIMIT: i64 = 5000;
pub const REPLAY_WINDOW: chrono::Duration = chrono::Duration::hours(24);
/// How often an open connection marks its session as in use.
pub const TOUCH_EVERY: Duration = Duration::from_secs(600);
/// A session is kept for a resume once its connection has lived this long, so opening and dropping
/// connections leaves no rows behind.
pub const MIN_SAVED_LIFE: Duration = Duration::from_secs(30);
/// A connection looks up sets by their old ULID at most this often.
pub const LOOKUP_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct EventsState {
    pub db: PgPool,
    pub hub: Hub,
    /// Flips to `true` on shutdown: every connection sends `reconnect`.
    pub stopping: watch::Receiver<bool>,
    /// New connections per IP.
    pub connects: Arc<Limiter>,
    /// Connections open at once per IP (`SOCKETS_PER_IP`).
    pub sockets: Arc<OpenCap>,
    /// Take the client IP from `CF-Connecting-IP` (`CYEX_TV_TRUST_CLOUDFLARE=true`).
    pub trust_cloudflare: bool,
    /// The socket tasks still running, so shutdown can wait for their last saves.
    pub open: Arc<OpenSockets>,
    /// How long a connection lives before its session is kept (`MIN_SAVED_LIFE`).
    pub min_saved_life: Duration,
}

/// Counts the socket tasks that are running. axum's graceful shutdown does not wait for upgraded
/// connections (they run on their own task), so `main` waits here before it returns.
#[derive(Default)]
pub struct OpenSockets {
    count: AtomicUsize,
    idle: Notify,
}

/// Held by a socket task while it runs.
pub struct OpenSocket(Arc<OpenSockets>);

impl OpenSockets {
    pub fn enter(self: &Arc<Self>) -> OpenSocket {
        self.count.fetch_add(1, Ordering::SeqCst);
        OpenSocket(self.clone())
    }

    pub fn running(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    /// Waits until no socket task is running, for at most `limit`. Returns how many still run.
    pub async fn wait_idle(&self, limit: Duration) -> usize {
        let wait = async {
            loop {
                let notified = self.idle.notified();
                if self.running() == 0 {
                    return;
                }
                notified.await;
            }
        };
        let _ = tokio::time::timeout(limit, wait).await;
        self.running()
    }
}

impl Drop for OpenSocket {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

/// How long shutdown waits for the sockets' last saves.
pub const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);

/// New connections allowed per IP.
pub const CONNECTS: Rate = Rate::per_minute(60);

impl EventsState {
    pub fn new(db: PgPool, hub: Hub, stopping: watch::Receiver<bool>) -> Self {
        Self {
            db,
            hub,
            stopping,
            connects: Arc::new(Limiter::new(CONNECTS)),
            sockets: Arc::new(OpenCap::new(SOCKETS_PER_IP)),
            trust_cloudflare: false,
            open: Arc::new(OpenSockets::default()),
            min_saved_life: MIN_SAVED_LIFE,
        }
    }

    /// How long a connection lives before its session is kept. Tests resume short ones.
    pub fn saving_sessions_after(mut self, life: Duration) -> Self {
        self.min_saved_life = life;
        self
    }

    pub fn with_connect_rate(mut self, rate: Rate) -> Self {
        self.connects = Arc::new(Limiter::new(rate));
        self
    }

    /// Connections one IP may hold open at once.
    pub fn with_sockets_per_ip(mut self, max: u32) -> Self {
        self.sockets = Arc::new(OpenCap::new(max));
        self
    }

    pub fn trusting_cloudflare(mut self, trust: bool) -> Self {
        self.trust_cloudflare = trust;
        self
    }
}

pub fn router(state: EventsState) -> Router {
    Router::new()
        .route("/v1/events", get(upgrade))
        .with_state(state)
}

async fn upgrade(
    State(state): State<EventsState>,
    Peer(peer): Peer,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let ip = client_ip(&headers, peer, state.trust_cloudflare);
    if let Err(wait) = state.connects.check(&ip) {
        let secs = wait.as_secs().max(1).to_string();
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(RETRY_AFTER, secs)],
            axum::Json(json!({ "error": "rate_limited", "message": "Too many new connections. Try again shortly." })),
        )
            .into_response();
    }
    let Some(slot) = state.sockets.try_take(&ip) else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(RETRY_AFTER, "30".to_owned())],
            axum::Json(json!({ "error": "rate_limited", "message": "Too many open connections from this address. Close some and try again." })),
        )
            .into_response();
    };
    // The read buffer defaults to 128 KiB a connection; frames are at most 16 KiB.
    let running = state.open.enter();
    ws.read_buffer_size(READ_BUFFER)
        .max_message_size(MAX_FRAME)
        .max_frame_size(MAX_FRAME)
        .on_upgrade(move |socket| async move {
            Connection::new(state, socket).run().await;
            drop(slot);
            drop(running);
        })
}

#[derive(Deserialize)]
struct Frame {
    op: String,
    #[serde(default)]
    d: Value,
}

#[derive(Deserialize)]
struct TopicsBody {
    topics: Vec<String>,
}

#[derive(Deserialize)]
struct ResumeBody {
    session_id: String,
    last_event_id: Value,
}

fn frame(op: &str, d: Value) -> WsMessage {
    WsMessage::Text(json!({ "op": op, "d": d }).to_string().into())
}

fn dispatch_text(id: &str, event_type: &str, data: Value) -> String {
    json!({ "op": "dispatch", "d": { "id": id, "type": event_type, "data": data } }).to_string()
}

fn dispatch(id: &str, event_type: &str, data: Value) -> WsMessage {
    WsMessage::Text(dispatch_text(id, event_type, data).into())
}

/// The `dispatch` frame for a live delivery, under the client's own name for the topic when it
/// has one (`alias`). Without an alias the frame is the same for every subscriber, so it is
/// built once per delivery and the buffer shared.
fn live_frame(d: &Delivery, alias: Option<&str>) -> WsMessage {
    let Some(alias) = alias else {
        let bytes = d.rendered.get_or_init(|| {
            bytes::Bytes::from(dispatch_text(
                &d.event.id.to_string(),
                &d.event.event_type,
                wire(&d.event, &d.topic),
            ))
        });
        return match Utf8Bytes::try_from(bytes.clone()) {
            Ok(text) => WsMessage::Text(text),
            Err(_) => unreachable!("a rendered frame is JSON text"),
        };
    };
    dispatch(
        &d.event.id.to_string(),
        &d.event.event_type,
        wire(&d.event, alias),
    )
}

fn resync() -> WsMessage {
    dispatch(
        "0",
        "resync",
        json!({ "created_at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true) }),
    )
}

/// A `resume` that didn't take over a session, and why.
fn resume_refused(code: &str) -> WsMessage {
    frame("ack", json!({ "op": "resume", "error": code }))
}

/// A token bucket: `FRAMES_PER_SECOND` on average, bursts up to the same.
struct Bucket {
    tokens: f64,
    at: Instant,
}

impl Bucket {
    fn new() -> Self {
        Self {
            tokens: FRAMES_PER_SECOND,
            at: Instant::now(),
        }
    }

    fn take(&mut self) -> bool {
        let now = Instant::now();
        let refill = now.duration_since(self.at).as_secs_f64() * FRAMES_PER_SECOND;
        self.tokens = (self.tokens + refill).min(FRAMES_PER_SECOND);
        self.at = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// `reconnect` tells a client to wait a random time under this before it reconnects, so a
/// deploy does not bring every client back in the same second.
pub const RECONNECT_SPREAD_MS: u64 = 15_000;

/// A random wait in `0..RECONNECT_SPREAD_MS` for one `reconnect` frame.
fn retry_in_ms() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // A freshly seeded hasher is a random number; no extra dependency for this.
    spread(
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish(),
    )
}

fn spread(random: u64) -> u64 {
    random % RECONNECT_SPREAD_MS
}

/// Topic changes are saved this long after the first one, not on each: a client that
/// subscribes to a hundred channels in a burst writes once. A crash loses at most this much,
/// which resume already tolerates (it replays from the last event the client saw).
pub const SAVE_DELAY: Duration = Duration::from_secs(1);

/// Write-behind timing for one connection's saved topics: when a save is due, kept apart from
/// the database so it can be tested with plain instants.
#[derive(Default)]
struct SaveBehind {
    /// When the oldest unsaved change was made.
    dirty_since: Option<Instant>,
}

impl SaveBehind {
    /// A change was made; the save is due `SAVE_DELAY` after the first unsaved one.
    fn changed(&mut self, now: Instant) {
        self.dirty_since.get_or_insert(now);
    }

    /// When the save is due, if there is one pending.
    fn deadline(&self) -> Option<Instant> {
        self.dirty_since.map(|at| at + SAVE_DELAY)
    }

    fn pending(&self) -> bool {
        self.dirty_since.is_some()
    }

    fn saved(&mut self) {
        self.dirty_since = None;
    }
}

/// Why a connection ends.
enum End {
    /// The client closed or the socket broke.
    Gone,
    Error(&'static str, &'static str),
    Reconnect,
}

/// A new session's ID: random, since knowing it is enough to resume the session. (Our other IDs
/// count up within a millisecond.)
fn new_session_id() -> Uuid {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    uuid::Builder::from_random_bytes(bytes).into_uuid()
}

/// Whether a topic names a set by its old ULID (ADR 0027), which has to be looked up.
fn is_legacy(topic: &str) -> bool {
    topic.strip_prefix("set:").is_some_and(ids::is_ulid)
}

/// `topic` as stored, from what [`Connection::stored_topics`] found.
fn stored_form(found: &HashMap<String, String>, topic: &str) -> String {
    found
        .get(topic)
        .map_or_else(|| topic.to_owned(), Clone::clone)
}

struct Connection {
    state: EventsState,
    socket: WebSocket,
    session: Uuid,
    sub: Subscription,
    /// Event IDs sent by a resume replay, so the live queue doesn't repeat them.
    replayed: HashSet<i64>,
    /// A session was taken over already; a connection resumes once.
    resumed: bool,
    /// Set topics subscribed by the set's old ULID (ADR 0027): the topic as stored, by
    /// Snowflake, to the name the client used, which its events are sent under.
    aliases: HashMap<String, String>,
    opened: Instant,
    last_heard: Instant,
    last_touch: Instant,
    /// The last lookup of sets by their old ULID.
    last_lookup: Option<Instant>,
    bucket: Bucket,
    /// Topic changes not yet written to the database.
    unsaved: SaveBehind,
    /// The stamp of this connection's last write of its session row; `None` before the first.
    stamp: Option<DateTime<Utc>>,
    /// A `resume` on another connection took the session: this one writes it no more.
    lost: bool,
    /// Set by `resume` until the takeover is written.
    takeover: bool,
}

impl Connection {
    fn new(state: EventsState, socket: WebSocket) -> Self {
        let sub = state.hub.subscriber();
        Self {
            session: new_session_id(),
            sub,
            state,
            socket,
            replayed: HashSet::new(),
            resumed: false,
            aliases: HashMap::new(),
            opened: Instant::now(),
            last_heard: Instant::now(),
            last_touch: Instant::now(),
            last_lookup: None,
            bucket: Bucket::new(),
            unsaved: SaveBehind::default(),
            stamp: None,
            lost: false,
            takeover: false,
        }
    }

    /// The `dispatch` frame for a live delivery. A topic sent under its stored name has the same
    /// frame for every subscriber, so it is built once and shared; one under an alias (the
    /// client's own name for it) is built for this connection.
    fn live_frame(&self, d: &Delivery) -> WsMessage {
        live_frame(d, self.aliases.get(&d.topic).map(String::as_str))
    }

    async fn send(&mut self, msg: WsMessage) -> Result<(), End> {
        self.socket.send(msg).await.map_err(|_| End::Gone)
    }

    async fn run(mut self) {
        let hello = frame(
            "hello",
            json!({
                "session_id": ids::to_text(self.session),
                "heartbeat_interval": HEARTBEAT.as_millis() as u64,
                "max_subscriptions": MAX_TOPICS,
            }),
        );
        if self.send(hello).await.is_err() {
            return;
        }
        // `serve` only ever returns through `Err(End)`: an endless loop until something ends it.
        let end = self.serve().await.err().unwrap_or(End::Gone);
        // Whatever ended the connection, the last topics are written before it is gone.
        self.flush().await;
        let close = match end {
            End::Gone => return,
            End::Error(code, message) => {
                let _ = self
                    .send(frame("error", json!({ "code": code, "message": message })))
                    .await;
                Some(CloseFrame {
                    code: 4000,
                    reason: code.into(),
                })
            }
            End::Reconnect => {
                let _ = self
                    .send(frame("reconnect", json!({ "retry_in_ms": retry_in_ms() })))
                    .await;
                Some(CloseFrame {
                    code: 1012,
                    reason: "restarting".into(),
                })
            }
        };
        let _ = self.socket.send(WsMessage::Close(close)).await;
    }

    async fn serve(&mut self) -> Result<(), End> {
        let mut beat = tokio::time::interval(HEARTBEAT);
        beat.tick().await;
        let mut stopping = self.state.stopping.clone();
        loop {
            let save_due = self.save_due();
            tokio::select! {
                () = async {
                    match save_due {
                        Some(at) => tokio::time::sleep_until(at.into()).await,
                        None => std::future::pending().await,
                    }
                } => self.flush().await,
                incoming = self.socket.recv() => {
                    match incoming {
                        Some(Ok(WsMessage::Text(text))) => self.on_frame(text.as_str()).await?,
                        Some(Ok(WsMessage::Binary(_))) => {
                            return Err(End::Error("bad_frame", "Frames are JSON text."));
                        }
                        Some(Ok(WsMessage::Ping(_) | WsMessage::Pong(_))) => {
                            self.last_heard = Instant::now();
                        }
                        Some(Ok(WsMessage::Close(_))) | None => return Err(End::Gone),
                        Some(Err(_)) => {
                            return Err(End::Error("frame_too_large", "Frames are at most 16 KB."));
                        }
                    }
                }
                message = self.sub.recv() => {
                    match message {
                        Some(Message::Event(d)) => {
                            if self.replayed.remove(&d.event.id) {
                                continue;
                            }
                            let msg = self.live_frame(&d);
                            self.send(msg).await?;
                        }
                        Some(Message::Lagged) => self.send(resync()).await?,
                        None => return Err(End::Reconnect),
                    }
                }
                _ = beat.tick() => {
                    if self.last_heard.elapsed() > IDLE {
                        return Err(End::Error("timeout", "No heartbeat for 60 s."));
                    }
                    self.send(frame("heartbeat", json!({}))).await?;
                    if self.last_touch.elapsed() > TOUCH_EVERY {
                        self.last_touch = Instant::now();
                        if let Some(stamp) = self.stamp.filter(|_| !self.lost)
                            && let Ok(mut conn) = self.state.db.acquire().await
                        {
                            match event_sessions::touch(&mut conn, self.session, stamp).await {
                                Ok(Some(at)) => self.stamp = Some(at),
                                Ok(None) => self.lost = true,
                                Err(_) => {}
                            }
                        }
                    }
                }
                changed = stopping.changed() => {
                    if changed.is_err() || *stopping.borrow() {
                        return Err(End::Reconnect);
                    }
                }
            }
        }
    }

    async fn on_frame(&mut self, text: &str) -> Result<(), End> {
        self.last_heard = Instant::now();
        if text.len() > MAX_FRAME {
            return Err(End::Error("frame_too_large", "Frames are at most 16 KB."));
        }
        if !self.bucket.take() {
            return Err(End::Error("rate_limited", "At most 10 frames a second."));
        }
        let Ok(frame_in) = serde_json::from_str::<Frame>(text) else {
            return Err(End::Error(
                "bad_frame",
                "Frames are {\"op\": …, \"d\": {…}}.",
            ));
        };
        match frame_in.op.as_str() {
            "heartbeat" => Ok(()),
            "subscribe" | "unsubscribe" => {
                let Ok(body) = serde_json::from_value::<TopicsBody>(frame_in.d) else {
                    return Err(End::Error(
                        "bad_frame",
                        "`d.topics` must be a list of strings.",
                    ));
                };
                self.change(&frame_in.op, body.topics).await
            }
            "resume" => {
                let Ok(body) = serde_json::from_value::<ResumeBody>(frame_in.d) else {
                    return Err(End::Error(
                        "bad_frame",
                        "`resume` takes `session_id` and `last_event_id`.",
                    ));
                };
                self.resume(body).await
            }
            _ => Err(End::Error("unknown_op", "Unknown op.")),
        }
    }

    /// When a new session's row may be written at the earliest; `None` once it has one.
    fn kept_from(&self) -> Option<Instant> {
        (self.stamp.is_none() && !self.takeover).then(|| self.opened + self.state.min_saved_life)
    }

    /// When the waiting change is due to be written, if there is one.
    fn save_due(&self) -> Option<Instant> {
        let due = self.unsaved.deadline()?;
        Some(self.kept_from().map_or(due, |from| due.max(from)))
    }

    /// Writes the topics now if a change is waiting and the session is one to keep.
    async fn flush(&mut self) {
        let young = self.kept_from().is_some_and(|from| Instant::now() < from);
        if self.unsaved.pending() && !young {
            self.save().await;
        }
    }

    /// The topics as stored (a set by its Snowflake) for the ones a client sent, in one lookup. A
    /// set's old ULID is looked up, at most once per `LOOKUP_EVERY`: a client that sends more waits
    /// here. An unknown one, or a failed lookup, stays as it is and hears nothing.
    async fn stored_topics(&mut self, requested: &[String]) -> HashMap<String, String> {
        if !requested.iter().any(|t| is_legacy(t)) {
            return HashMap::new();
        }
        if let Some(at) = self.last_lookup {
            tokio::time::sleep_until((at + LOOKUP_EVERY).into()).await;
        }
        self.last_lookup = Some(Instant::now());
        match self.state.db.acquire().await {
            Ok(mut conn) => outbox::public_topics(&mut conn, requested)
                .await
                .unwrap_or_default(),
            Err(_) => HashMap::new(),
        }
    }

    async fn save(&mut self) {
        self.unsaved.saved();
        if self.lost {
            return;
        }
        let topics = self.sub.topics();
        let claim = match (self.takeover, self.stamp) {
            (true, _) => Claim::Takeover,
            (false, Some(at)) => Claim::Stamp(at),
            (false, None) => Claim::New,
        };
        if let Ok(mut conn) = self.state.db.acquire().await {
            match event_sessions::save(&mut conn, self.session, &topics, claim).await {
                Ok(Some(at)) => {
                    self.stamp = Some(at);
                    self.takeover = false;
                }
                // A resume on another connection owns the session now: leave its row alone.
                Ok(None) => self.lost = true,
                Err(err) => tracing::warn!(error = %err, "saving an event session failed"),
            }
        }
        self.last_touch = Instant::now();
    }

    async fn change(&mut self, op: &str, mut requested: Vec<String>) -> Result<(), End> {
        let mut errors: BTreeMap<String, &'static str> = BTreeMap::new();
        if requested.len() > MAX_TOPICS {
            for topic in requested.split_off(MAX_TOPICS) {
                errors.insert(topic, TopicError::TooMany.code());
            }
        }
        // As the client named them (for the ack), and as stored (for the hub).
        let mut taken: Vec<String> = Vec::new();
        let mut stored: Vec<String> = Vec::new();
        if op == "subscribe" {
            let current: HashSet<String> = self.sub.topics().into_iter().collect();
            let found = self.stored_topics(&requested).await;
            let mut room = MAX_TOPICS.saturating_sub(current.len());
            for topic in requested {
                if !topics::is_valid(&topic) {
                    errors.insert(topic, TopicError::Invalid.code());
                    continue;
                }
                let inner = stored_form(&found, &topic);
                if current.contains(&inner) || stored.contains(&inner) {
                    taken.push(topic);
                } else if room == 0 {
                    errors.insert(topic, TopicError::TooMany.code());
                } else {
                    room -= 1;
                    if inner != topic {
                        self.aliases.insert(inner.clone(), topic.clone());
                    }
                    stored.push(inner);
                    taken.push(topic);
                }
            }
            taken.dedup();
            if self
                .sub
                .try_subscribe(stored.iter().map(String::as_str))
                .is_err()
            {
                // Those held already stay; the new ones can be asked for again later.
                for topic in std::mem::take(&mut taken) {
                    if current.contains(&stored_form(&found, &topic)) {
                        taken.push(topic);
                    } else {
                        self.aliases.remove(&stored_form(&found, &topic));
                        errors.insert(topic, TopicError::Full.code());
                    }
                }
            }
        } else {
            let found = self.stored_topics(&requested).await;
            for topic in &requested {
                let inner = stored_form(&found, topic);
                self.aliases.remove(&inner);
                stored.push(inner);
            }
            self.sub.unsubscribe(stored.iter().map(String::as_str));
            taken = requested;
        }
        self.unsaved.changed(Instant::now());
        self.send(frame(
            "ack",
            json!({ "op": op, "topics": taken, "errors": errors }),
        ))
        .await
    }

    async fn resume(&mut self, body: ResumeBody) -> Result<(), End> {
        if self.resumed {
            return self.send(resume_refused("already_resumed")).await;
        }
        let last = match &body.last_event_id {
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.parse().ok(),
            _ => None,
        };
        let (Some(old), Some(last)) = (ids::from_text(&body.session_id), last) else {
            return Err(End::Error(
                "bad_frame",
                "Bad `session_id` or `last_event_id`.",
            ));
        };
        let Ok(mut conn) = self.state.db.acquire().await else {
            return self.send(resync()).await;
        };
        let topics = match event_sessions::topics(&mut conn, old, REPLAY_WINDOW).await {
            Ok(Some((topics, _))) => topics,
            _ => {
                drop(conn);
                return self.send(resume_refused("unknown_session")).await;
            }
        };
        // The old topics join the current ones, so together they stay within the limit.
        let current: HashSet<String> = self.sub.topics().into_iter().collect();
        let added = topics.iter().filter(|t| !current.contains(*t)).count();
        if current.len() + added > MAX_TOPICS {
            drop(conn);
            return self.send(resume_refused(TopicError::TooMany.code())).await;
        }
        // Take over the old session; live events start queueing now, before the replay reads.
        if self
            .sub
            .try_subscribe(topics.iter().map(String::as_str))
            .is_err()
        {
            drop(conn);
            return self.send(resume_refused(TopicError::Full.code())).await;
        }
        self.resumed = true;
        self.session = old;
        self.takeover = true;
        self.stamp = None;
        // Its own earlier row (this connection's new session) is not written any more.
        self.lost = false;
        let oldest = outbox::oldest_id(&mut conn).await.ok().flatten();
        // A gap older than the outbox is a resync anyway: don't read the replay for it.
        let too_old = oldest.is_some_and(|o| o > last + 1);
        let missed = if too_old {
            None
        } else {
            Some(outbox::since(&mut conn, last, &topics, REPLAY_LIMIT).await)
        };
        drop(conn);
        self.save().await;
        self.send(frame(
            "ack",
            json!({ "op": "resume", "session_id": ids::to_text(old), "topics": topics }),
        ))
        .await?;

        let window_start = chrono::Utc::now() - REPLAY_WINDOW;
        let events = match missed {
            Some(Ok(events)) => events,
            _ => return self.send(resync()).await,
        };
        if i64::try_from(events.len()).unwrap_or(i64::MAX) >= REPLAY_LIMIT
            || events.first().is_some_and(|e| e.created_at < window_start)
        {
            return self.send(resync()).await;
        }
        let wanted: HashSet<&String> = topics.iter().collect();
        for event in events {
            let topic = event
                .topics
                .iter()
                .find(|t| wanted.contains(t))
                .cloned()
                .unwrap_or_default();
            self.replayed.insert(event.id);
            let topic = self.aliases.get(&topic).unwrap_or(&topic);
            let msg = dispatch(
                &event.id.to_string(),
                &event.event_type,
                wire(&event, topic),
            );
            self.send(msg).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> Arc<cyex_tv_db::outbox::Event> {
        Arc::new(cyex_tv_db::outbox::Event {
            id: 42,
            event_type: "set.emote_added".into(),
            topics: vec!["set:abc".into()],
            set_id: None,
            payload: json!({ "emote_id": "e1", "name": "kappa" }),
            created_at: chrono::Utc::now(),
        })
    }

    fn text(msg: &WsMessage) -> String {
        match msg {
            WsMessage::Text(t) => t.as_str().to_owned(),
            other => panic!("not text: {other:?}"),
        }
    }

    #[tokio::test]
    async fn every_subscriber_gets_the_same_bytes_from_one_shared_frame() {
        let hub = Hub::new();
        let mut subs: Vec<Subscription> = (0..3).map(|_| hub.subscriber()).collect();
        for s in &subs {
            s.subscribe(["set:abc"]);
        }
        let ev = event();
        hub.publish(ev.clone());
        let mut got = Vec::new();
        for s in &mut subs {
            let Some(Message::Event(d)) = s.recv().await else {
                panic!("no event");
            };
            got.push(d);
        }
        let frames: Vec<String> = got.iter().map(|d| text(&live_frame(d, None))).collect();
        // Exactly what the per-subscriber build produced before.
        let expected = text(&dispatch("42", "set.emote_added", wire(&ev, "set:abc")));
        assert!(frames.iter().all(|f| *f == expected), "{frames:?}");
        // Built once: all three deliveries point at one buffer.
        let ptrs: HashSet<*const u8> = got
            .iter()
            .map(|d| d.rendered.get().unwrap().as_ptr())
            .collect();
        assert_eq!(ptrs.len(), 1);
    }

    #[tokio::test]
    async fn an_alias_gets_its_own_frame_and_leaves_the_shared_one_alone() {
        let hub = Hub::new();
        let mut sub = hub.subscriber();
        sub.subscribe(["set:abc"]);
        let ev = event();
        hub.publish(ev.clone());
        let Some(Message::Event(d)) = sub.recv().await else {
            panic!("no event");
        };
        let aliased = text(&live_frame(&d, Some("set:OLD")));
        assert_eq!(
            aliased,
            text(&dispatch("42", "set.emote_added", wire(&ev, "set:OLD")))
        );
        assert!(d.rendered.get().is_none());
    }

    #[tokio::test]
    async fn shutdown_waits_for_running_sockets_but_only_so_long() {
        let open = Arc::new(OpenSockets::default());
        assert_eq!(open.wait_idle(Duration::from_millis(50)).await, 0);
        let held = open.enter();
        // Still running at the limit: the wait ends and says so.
        assert_eq!(open.wait_idle(Duration::from_millis(50)).await, 1);
        // Finishing while waited for ends the wait early.
        let waiter = tokio::spawn({
            let open = open.clone();
            async move { open.wait_idle(Duration::from_secs(30)).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        drop(held);
        assert_eq!(waiter.await.unwrap(), 0);
    }

    #[test]
    fn saves_wait_for_the_delay_after_the_first_change_and_a_burst_counts_once() {
        let t0 = Instant::now();
        let mut s = SaveBehind::default();
        assert!(!s.pending());
        assert_eq!(s.deadline(), None);
        s.changed(t0);
        // More changes in the burst do not push the save back.
        s.changed(t0 + Duration::from_millis(400));
        s.changed(t0 + Duration::from_millis(900));
        assert!(s.pending());
        assert_eq!(s.deadline(), Some(t0 + SAVE_DELAY));
        s.saved();
        assert!(!s.pending());
        assert_eq!(s.deadline(), None);
        // The next change starts a new delay from its own time.
        let later = t0 + Duration::from_secs(10);
        s.changed(later);
        assert_eq!(s.deadline(), Some(later + SAVE_DELAY));
    }

    #[test]
    fn the_reconnect_wait_stays_under_the_spread_and_varies() {
        assert_eq!(spread(u64::MAX), u64::MAX % RECONNECT_SPREAD_MS);
        assert!(spread(RECONNECT_SPREAD_MS) == 0);
        let waits: HashSet<u64> = (0..50).map(|_| retry_in_ms()).collect();
        assert!(waits.iter().all(|w| *w < RECONNECT_SPREAD_MS));
        assert!(waits.len() > 1, "{waits:?}");
    }

    #[test]
    fn the_bucket_allows_ten_a_second() {
        let mut b = Bucket::new();
        for _ in 0..10 {
            assert!(b.take());
        }
        assert!(!b.take());
    }
}
