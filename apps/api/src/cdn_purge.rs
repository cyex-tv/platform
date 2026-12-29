//! Purges a changed set's or emote's public reads from Cloudflare, so the CDN never serves a stale
//! set, or an emote that was taken down, rejected or deleted.
//!
//! The reads in `routes::v1` are `public` and shared caches may keep them for up to a minute
//! (`max-age` plus `stale-while-revalidate`). The live events socket tells clients sooner, but a
//! client that refetches right after an event could be handed the old copy by the CDN. So every
//! event that changes a set also purges, by URL, what the CDN holds of it.
//!
//! This hangs off the same hub tap as the in-process read cache: every api instance sees every
//! outbox event, and the tap only does a cheap, non-blocking `try_send` into a bounded queue, so
//! a write is never slowed or failed by it. A background task collects what the queue holds for
//! one `window` (a burst for the same set becomes one purge), looks up the sets' public IDs and
//! sends the URLs to Cloudflare in batches of [`BATCH`]. A request times out after a few
//! seconds, is tried a few times, and is then given up with a warning: the CDN copy expires on
//! its own at the latest after its `max-age`.
//!
//! Without `CYEX_TV_CLOUDFLARE_ZONE_ID` and `CYEX_TV_CLOUDFLARE_PURGE_TOKEN` nothing runs.
//!
//! Not purgeable by URL: reads whose URL has a query (`?since=` deltas, pages), because
//! Cloudflare keys on the whole URL and the queries can't be listed. Those stay short-lived
//! (`max-age` 30 s). With several api instances each purges on its own; a repeat is harmless.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use cyex_tv_db::outbox::{self, Event};
use cyex_tv_hub::Hub;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

/// URLs per purge request.
pub const BATCH: usize = 30;
/// Changes waiting for the background task; past this they are dropped (and counted in a log).
const QUEUE: usize = 1024;
/// The most distinct changes one window collects; the rest wait for the next.
const MAX_PENDING: usize = 4096;

/// The Cloudflare API address, unless a test points elsewhere.
pub const DEFAULT_API: &str = "https://api.cloudflare.com/client/v4";

#[derive(Clone)]
pub struct CdnPurgeConfig {
    /// `https://api.cloudflare.com/client/v4`, without a trailing slash.
    pub api: String,
    pub zone_id: String,
    pub token: String,
    /// Where the public reads live (`CYEX_TV_PUBLIC_URL`, `https://api.cyex.tv`), without a
    /// trailing slash.
    pub public_url: String,
    /// How long changes are collected before they are purged: at most one purge per set per
    /// window.
    pub window: Duration,
    /// How long one request may take.
    pub timeout: Duration,
    /// Tries per batch, the first included.
    pub attempts: u32,
    /// The wait before the second try; doubled for each further one.
    pub retry_delay: Duration,
}

impl std::fmt::Debug for CdnPurgeConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CdnPurgeConfig")
            .field("api", &self.api)
            .field("zone_id", &self.zone_id)
            .field("token", &"<redacted>")
            .field("public_url", &self.public_url)
            .finish_non_exhaustive()
    }
}

impl CdnPurgeConfig {
    pub fn new(api: &str, zone_id: &str, token: &str, public_url: &str) -> Self {
        Self {
            api: api.trim_end_matches('/').to_owned(),
            zone_id: zone_id.trim().to_owned(),
            token: token.trim().to_owned(),
            public_url: public_url.trim_end_matches('/').to_owned(),
            window: Duration::from_secs(1),
            timeout: Duration::from_secs(5),
            attempts: 3,
            retry_delay: Duration::from_millis(500),
        }
    }

    /// From `CYEX_TV_CLOUDFLARE_ZONE_ID` and `CYEX_TV_CLOUDFLARE_PURGE_TOKEN`; `None` when either
    /// is missing or blank.
    pub fn from_env(get: impl Fn(&str) -> Option<String>, public_url: &str) -> Option<Self> {
        let zone = get("CYEX_TV_CLOUDFLARE_ZONE_ID").filter(|v| !v.trim().is_empty())?;
        let token = get("CYEX_TV_CLOUDFLARE_PURGE_TOKEN").filter(|v| !v.trim().is_empty())?;
        Some(Self::new(DEFAULT_API, &zone, &token, public_url))
    }
}

/// What a change touches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Set(Uuid),
    Global,
    /// `{platform}/{id}`, the tail of `/v1/channels/{platform}/{id}`.
    Channel(String),
    Emote(Uuid),
    /// An emote by the ID an event names it with, its Snowflake: the tail of `/v1/emotes/{id}`.
    EmoteId(String),
}

fn target_of_key(key: &str) -> Option<Target> {
    if key == crate::read_cache::GLOBAL_SET_KEY {
        return Some(Target::Global);
    }
    if let Some(id) = key.strip_prefix("set:") {
        return cyex_tv_db::ids::from_text(id).map(Target::Set);
    }
    if let Some(id) = key.strip_prefix("emote:") {
        return cyex_tv_db::ids::from_text(id).map(Target::Emote);
    }
    let rest = key.strip_prefix("channel:")?;
    let (platform, id) = rest.split_once(':')?;
    let plain = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    (plain(platform) && plain(id)).then(|| Target::Channel(format!("{platform}/{id}")))
}

/// What `event` changes in the public reads: the set it names, its topics' sets and channels, for
/// `emote.updated` the emote too, and for a `cache.forget` the keys it lists. Events that change
/// no such read give nothing.
pub fn targets(event: &Event) -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    let mut add = |target: Option<Target>| {
        if let Some(target) = target
            && !out.contains(&target)
        {
            out.push(target);
        }
    };
    match event.event_type.as_str() {
        "set.emote_added"
        | "set.emote_removed"
        | "set.emote_renamed"
        | "channel.active_set_changed"
        | "global.set_changed"
        | "personal.updated"
        | "emote.updated" => {
            for topic in &event.topics {
                add(target_of_key(topic));
            }
            if let Some(set) = event.set_id {
                add(Some(Target::Set(set)));
            }
            if event.event_type == "global.set_changed" {
                add(Some(Target::Global));
            }
            if event.event_type == "emote.updated" {
                let id = event.payload.get("emote_id").and_then(Value::as_str);
                add(id
                    .filter(|id| cyex_tv_db::public_ids::parse(id).is_some())
                    .map(|id| Target::EmoteId(id.to_owned())));
            }
        }
        outbox::CACHE_FORGET => {
            for key in outbox::forget_keys(event) {
                add(target_of_key(&key));
            }
        }
        _ => {}
    }
    out
}

/// How a row's public URLs name it: by ULID and by Snowflake (the API takes both).
fn names_of(id: Uuid, public: Option<i64>) -> Vec<String> {
    let mut names = vec![cyex_tv_db::ids::to_text(id)];
    names.extend(public.map(|public| public.to_string()));
    names
}

/// The public URLs of a set read: the set itself and its emotes.
fn set_urls(base: &str, id: Uuid, public: Option<i64>) -> Vec<String> {
    let names = names_of(id, public);
    let mut urls = Vec::new();
    for name in names {
        urls.push(format!("{base}/v1/sets/{name}"));
        urls.push(format!("{base}/v1/sets/{name}/emotes"));
    }
    urls
}

/// Every URL to purge for `targets`; `publics` has the sets' and emotes' Snowflakes.
pub fn urls_for(base: &str, targets: &[Target], publics: &HashMap<Uuid, i64>) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    for target in targets {
        match target {
            Target::Set(id) => urls.extend(set_urls(base, *id, publics.get(id).copied())),
            Target::Global => urls.push(format!("{base}/v1/sets/global")),
            Target::Channel(path) => urls.push(format!("{base}/v1/channels/{path}")),
            Target::Emote(id) => urls.extend(
                names_of(*id, publics.get(id).copied())
                    .into_iter()
                    .map(|name| format!("{base}/v1/emotes/{name}")),
            ),
            Target::EmoteId(name) => urls.push(format!("{base}/v1/emotes/{name}")),
        }
    }
    let mut seen = HashSet::new();
    urls.retain(|u| seen.insert(u.clone()));
    urls
}

/// Gives sets' and emotes' Snowflakes by their IDs.
pub type Resolver = Arc<
    dyn Fn(Vec<Uuid>) -> Pin<Box<dyn Future<Output = HashMap<Uuid, i64>> + Send>> + Send + Sync,
>;

/// The handle the hub tap holds. Cheap to clone.
#[derive(Clone)]
pub struct CdnPurger {
    queue: mpsc::Sender<Target>,
}

impl CdnPurger {
    /// Starts the background task and taps `hub`. `resolve` gives sets' and emotes' Snowflakes (a
    /// read by public ID is cached under that URL). Needs a Tokio runtime.
    pub fn start(
        config: CdnPurgeConfig,
        hub: &Hub,
        resolve: Resolver,
    ) -> Result<Self, reqwest::Error> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder().timeout(config.timeout).build()?;
        let (queue, rx) = mpsc::channel(QUEUE);
        tokio::spawn(run(rx, config, http, resolve));
        let purger = Self { queue };
        let tapped = purger.clone();
        hub.tap(Arc::new(move |event: &Event| tapped.on_event(event)));
        Ok(purger)
    }

    /// Queues what `event` changed. Never waits and never fails: when the queue is full the
    /// change is dropped, and the CDN copy expires on its own.
    pub fn on_event(&self, event: &Event) {
        for target in targets(event) {
            if self.queue.try_send(target).is_err() {
                tracing::warn!("CDN purge queue is full or closed; a change was not purged");
            }
        }
    }
}

async fn run(
    mut rx: mpsc::Receiver<Target>,
    config: CdnPurgeConfig,
    http: reqwest::Client,
    resolve: Resolver,
) {
    while let Some(first) = rx.recv().await {
        let mut pending: Vec<Target> = vec![first];
        let mut seen: HashSet<Target> = pending.iter().cloned().collect();
        tokio::time::sleep(config.window).await;
        while pending.len() < MAX_PENDING
            && let Ok(target) = rx.try_recv()
        {
            if seen.insert(target.clone()) {
                pending.push(target);
            }
        }
        let rows: Vec<Uuid> = pending
            .iter()
            .filter_map(|t| match t {
                Target::Set(id) | Target::Emote(id) => Some(*id),
                _ => None,
            })
            .collect();
        let publics = if rows.is_empty() {
            HashMap::new()
        } else {
            resolve(rows).await
        };
        let urls = urls_for(&config.public_url, &pending, &publics);
        for batch in urls.chunks(BATCH) {
            if let Err(err) = send(&http, &config, batch).await {
                tracing::warn!(error = %err, urls = batch.len(), "CDN purge failed; giving up, the cached copies expire on their own");
            }
        }
    }
}

/// One purge request, tried up to `attempts` times.
async fn send(
    http: &reqwest::Client,
    config: &CdnPurgeConfig,
    urls: &[String],
) -> Result<(), String> {
    let endpoint = format!("{}/zones/{}/purge_cache", config.api, config.zone_id);
    let mut delay = config.retry_delay;
    let mut last = String::new();
    for attempt in 1..=config.attempts.max(1) {
        if attempt > 1 {
            tokio::time::sleep(delay).await;
            delay *= 2;
        }
        let result = http
            .post(&endpoint)
            .bearer_auth(&config.token)
            .json(&json!({ "files": urls }))
            .send()
            .await;
        last = match result {
            Ok(response) => {
                let status = response.status();
                let body: Value = response.json().await.unwrap_or(Value::Null);
                if status.is_success() && body["success"] != false {
                    return Ok(());
                }
                // A rejected token or request won't get better by trying again.
                if status.is_client_error() && status.as_u16() != 429 {
                    return Err(format!("answered {status}"));
                }
                format!("answered {status}")
            }
            Err(err) => format!("request failed: {}", err.without_url()),
        };
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::post;

    use super::*;

    type Seen = Arc<Mutex<Vec<(String, Vec<String>)>>>;

    #[derive(Clone)]
    struct Fake {
        seen: Seen,
        /// Answers `500` for this many requests first.
        failures: Arc<AtomicUsize>,
    }

    async fn purge(
        State(fake): State<Fake>,
        headers: HeaderMap,
        axum::Json(body): axum::Json<Value>,
    ) -> (StatusCode, axum::Json<Value>) {
        // One of the failures asked for is used up, if any are left.
        let mut left = fake.failures.load(Ordering::SeqCst);
        let fail = loop {
            if left == 0 {
                break false;
            }
            match fake
                .failures
                .compare_exchange(left, left - 1, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => break true,
                Err(now) => left = now,
            }
        };
        if fail {
            return (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({})));
        }
        let auth = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let files = body["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap().to_owned())
            .collect();
        fake.seen.lock().unwrap().push((auth, files));
        (StatusCode::OK, axum::Json(json!({ "success": true })))
    }

    async fn fake_cloudflare(failures: usize) -> (String, Fake) {
        let fake = Fake {
            seen: Seen::default(),
            failures: Arc::new(AtomicUsize::new(failures)),
        };
        let app = Router::new()
            .route("/zones/zone1/purge_cache", post(purge))
            .with_state(fake.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}"), fake)
    }

    fn event(kind: &str, topics: &[&str], set_id: Option<Uuid>) -> Event {
        Event {
            id: 1,
            event_type: kind.to_owned(),
            topics: topics.iter().map(|t| (*t).to_owned()).collect(),
            set_id,
            payload: Value::Null,
            created_at: chrono::Utc::now(),
        }
    }

    fn config(api: &str) -> CdnPurgeConfig {
        let mut config =
            CdnPurgeConfig::new(api, "zone1", "test-purge-credential", "https://api.test/");
        config.window = Duration::from_millis(60);
        config.retry_delay = Duration::from_millis(10);
        config.timeout = Duration::from_millis(500);
        config
    }

    fn resolver(map: HashMap<Uuid, i64>) -> Resolver {
        Arc::new(move |ids| {
            let map = map.clone();
            Box::pin(async move {
                ids.into_iter()
                    .filter_map(|i| map.get(&i).map(|p| (i, *p)))
                    .collect()
            })
        })
    }

    async fn wait_for(seen: &Seen, calls: usize) {
        for _ in 0..100 {
            if seen.lock().unwrap().len() >= calls {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[test]
    fn nothing_runs_without_both_settings() {
        let get = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        let url = "https://api.cyex.tv";
        assert!(CdnPurgeConfig::from_env(get(&[]), url).is_none());
        assert!(
            CdnPurgeConfig::from_env(get(&[("CYEX_TV_CLOUDFLARE_ZONE_ID", "z")]), url).is_none()
        );
        assert!(
            CdnPurgeConfig::from_env(get(&[("CYEX_TV_CLOUDFLARE_PURGE_TOKEN", "t")]), url)
                .is_none()
        );
        assert!(
            CdnPurgeConfig::from_env(
                get(&[
                    ("CYEX_TV_CLOUDFLARE_ZONE_ID", "z"),
                    ("CYEX_TV_CLOUDFLARE_PURGE_TOKEN", "  ")
                ]),
                url
            )
            .is_none()
        );
        let both = CdnPurgeConfig::from_env(
            get(&[
                ("CYEX_TV_CLOUDFLARE_ZONE_ID", "z"),
                ("CYEX_TV_CLOUDFLARE_PURGE_TOKEN", "t"),
            ]),
            "https://api.cyex.tv/",
        )
        .unwrap();
        assert_eq!(both.public_url, "https://api.cyex.tv");
        assert!(
            !format!("{both:?}").contains("\"t\""),
            "the token is redacted"
        );
    }

    #[test]
    fn a_set_change_names_the_urls_of_its_reads() {
        let set = cyex_tv_db::ids::new_id();
        let ulid = cyex_tv_db::ids::to_text(set);
        let change = event(
            "set.emote_added",
            &[
                &format!("set:{ulid}"),
                "channel:twitch:123",
                "user:twitch:9",
            ],
            Some(set),
        );
        let found = targets(&change);
        assert_eq!(
            found,
            vec![Target::Set(set), Target::Channel("twitch/123".into())]
        );
        let urls = urls_for("https://api.test", &found, &HashMap::from([(set, 777)]));
        assert_eq!(
            urls,
            vec![
                format!("https://api.test/v1/sets/{ulid}"),
                format!("https://api.test/v1/sets/{ulid}/emotes"),
                "https://api.test/v1/sets/777".to_owned(),
                "https://api.test/v1/sets/777/emotes".to_owned(),
                "https://api.test/v1/channels/twitch/123".to_owned(),
            ]
        );

        let global = event("global.set_changed", &["global"], Some(set));
        assert!(targets(&global).contains(&Target::Global));
        let mut forget = event(outbox::CACHE_FORGET, &[outbox::INTERNAL_TOPIC], None);
        forget.payload = json!({ "keys": ["set:global", format!("set:{ulid}"), "announcement"] });
        assert_eq!(targets(&forget), vec![Target::Global, Target::Set(set)]);
        // Events that change no set read.
        assert!(targets(&event("user.cosmetics_updated", &["user:twitch:1"], None)).is_empty());
        assert!(targets(&event("emote.updated", &["emote:x"], None)).is_empty());
    }

    #[test]
    fn an_emote_change_names_the_urls_of_its_sets_and_of_the_emote() {
        let (set, emote) = (cyex_tv_db::ids::new_id(), cyex_tv_db::ids::new_id());
        let mut change = event("emote.updated", &["channel:kick:5"], Some(set));
        change.payload = json!({ "set_id": "777", "emote_id": "42", "name": null });
        let found = targets(&change);
        assert_eq!(
            found,
            vec![
                Target::Channel("kick/5".into()),
                Target::Set(set),
                Target::EmoteId("42".into())
            ]
        );
        let urls = urls_for("https://api.test", &found, &HashMap::from([(set, 777)]));
        for url in [
            "https://api.test/v1/sets/777",
            "https://api.test/v1/channels/kick/5",
            "https://api.test/v1/emotes/42",
        ] {
            assert!(urls.iter().any(|u| u == url), "{url} is missing: {urls:?}");
        }

        // An emote that left every set is named by its cache key: both of its addresses go.
        let mut forget = event(outbox::CACHE_FORGET, &[outbox::INTERNAL_TOPIC], None);
        forget.payload = json!({ "keys": [crate::read_cache::emote_key(emote)] });
        let found = targets(&forget);
        assert_eq!(found, vec![Target::Emote(emote)]);
        assert_eq!(
            urls_for("https://api.test", &found, &HashMap::from([(emote, 42)])),
            vec![
                format!(
                    "https://api.test/v1/emotes/{}",
                    cyex_tv_db::ids::to_text(emote)
                ),
                "https://api.test/v1/emotes/42".to_owned()
            ]
        );
    }

    #[tokio::test]
    async fn changes_are_purged_in_batches_and_coalesced() {
        let (api, fake) = fake_cloudflare(0).await;
        let hub = Hub::new();
        let set = cyex_tv_db::ids::new_id();
        let ulid = cyex_tv_db::ids::to_text(set);
        CdnPurger::start(config(&api), &hub, resolver(HashMap::from([(set, 42)]))).unwrap();
        // A burst for the same set, then others, in one window.
        let change = Arc::new(event(
            "set.emote_added",
            &[&format!("set:{ulid}")],
            Some(set),
        ));
        for _ in 0..20 {
            hub.publish(change.clone());
        }
        let mut channels = Vec::new();
        for n in 0..40 {
            channels.push(format!("channel:twitch:{n}"));
        }
        let topics: Vec<&str> = channels.iter().map(String::as_str).collect();
        hub.publish(Arc::new(event("channel.active_set_changed", &topics, None)));
        wait_for(&fake.seen, 2).await;
        tokio::time::sleep(Duration::from_millis(150)).await;

        let seen = fake.seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 2, "44 URLs in batches of 30");
        assert!(seen.iter().all(|(auth, files)| {
            auth == "Bearer test-purge-credential" && files.len() <= BATCH
        }));
        let all: Vec<&String> = seen.iter().flat_map(|(_, f)| f).collect();
        assert_eq!(all.len(), 44, "four set URLs once, forty channels");
        let set_read = format!("https://api.test/v1/sets/{ulid}");
        assert_eq!(all.iter().filter(|u| **u == &set_read).count(), 1);
        assert!(all.iter().any(|u| *u == "https://api.test/v1/sets/42"));
    }

    #[tokio::test]
    async fn a_set_is_purged_once_per_window_and_again_after_it() {
        let (api, fake) = fake_cloudflare(0).await;
        let hub = Hub::new();
        let set = cyex_tv_db::ids::new_id();
        CdnPurger::start(config(&api), &hub, resolver(HashMap::new())).unwrap();
        let change = Arc::new(event("set.emote_removed", &[], Some(set)));
        hub.publish(change.clone());
        hub.publish(change.clone());
        wait_for(&fake.seen, 1).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(fake.seen.lock().unwrap().len(), 1);
        hub.publish(change);
        wait_for(&fake.seen, 2).await;
        assert_eq!(fake.seen.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_failed_request_is_retried_then_given_up_without_touching_the_publisher() {
        // Fails twice, the third try goes through.
        let (api, fake) = fake_cloudflare(2).await;
        let hub = Hub::new();
        let set = cyex_tv_db::ids::new_id();
        CdnPurger::start(config(&api), &hub, resolver(HashMap::new())).unwrap();
        hub.publish(Arc::new(event("set.emote_added", &[], Some(set))));
        wait_for(&fake.seen, 1).await;
        assert_eq!(fake.seen.lock().unwrap().len(), 1);

        // Always failing, and an address nobody listens on: publishing returns at once and
        // nothing panics.
        let (api, fake) = fake_cloudflare(100).await;
        let down = Hub::new();
        CdnPurger::start(config(&api), &down, resolver(HashMap::new())).unwrap();
        let dead = Hub::new();
        CdnPurger::start(
            config("http://127.0.0.1:1"),
            &dead,
            resolver(HashMap::new()),
        )
        .unwrap();
        let started = std::time::Instant::now();
        for hub in [&down, &dead] {
            for _ in 0..5000 {
                hub.publish(Arc::new(event("set.emote_added", &[], Some(set))));
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "publishing never waits for the purge"
        );
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(fake.seen.lock().unwrap().is_empty());
    }
}
