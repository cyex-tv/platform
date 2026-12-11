//! Name clash check for a channel's set: the names of a channel's 7TV, BTTV and FFZ channel sets
//! and of their global sets, read through the importer's [`Fetch`] (same host list, size cap and
//! timeouts). On demand only.
//!
//! - At most 6 outbound calls per check: a channel set and a global set per provider. BTTV and FFZ
//!   know Twitch channels only, so a Kick channel costs 7TV's two calls.
//! - Every answer is cached, failures too (so a down provider isn't asked again at once): channel
//!   sets for [`CHANNEL_TTL`] (the importer's 5 minutes), global sets for [`GLOBAL_TTL`] (an
//!   hour), the global ones shared by every account.
//! - Names compare exactly, case included (that is how chat matches them).
//! - Twitch's and Kick's own emotes are not read: neither has a public list that needs no token
//!   of the channel, and the app has no cheap path to them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cyex_tv_shared::model::Platform;
use serde_json::Value;

use super::Provider;
use super::providers::{BTTV_API, FFZ_API, Fetch, MAX_JSON_BYTES};

/// How long a channel's set is reused: as long as the importer reuses a lookup.
pub const CHANNEL_TTL: Duration = super::CACHE_TTL;
/// How long a global set is reused, for every account.
pub const GLOBAL_TTL: Duration = Duration::from_secs(3600);
/// The most names read from one set (a guard on odd answers).
const MAX_NAMES: usize = 20_000;

/// Which set of a provider a name is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, async_graphql::Enum)]
#[graphql(name = "NameClashScope")]
pub enum Scope {
    /// The channel's own set there.
    Channel,
    /// The provider's global set, shown in every channel.
    Global,
}

/// One set read: the names, or why not.
pub type Names = Result<Arc<HashSet<String>>, Unreadable>;

/// The provider couldn't be read (down, slow, or an answer that makes no sense). Not the same as
/// the channel having no set there, which is an empty set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

/// Where a name was found.
pub type Source = (Provider, Scope);

#[derive(Default)]
pub struct NameCache {
    entries: Mutex<HashMap<String, (Instant, Names)>>,
    /// Checks go one at a time, so two at once never ask a provider for the same set twice.
    turn: tokio::sync::Mutex<()>,
}

impl NameCache {
    fn get(&self, key: &str, ttl: Duration) -> Option<Names> {
        self.entries
            .lock()
            .ok()?
            .get(key)
            .filter(|(at, _)| at.elapsed() < ttl)
            .map(|(_, r)| r.clone())
    }

    fn put(&self, key: String, names: Names) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|_, (at, _)| at.elapsed() < GLOBAL_TTL);
            entries.insert(key, (Instant::now(), names));
        }
    }
}

/// Provider IDs go into URLs: letters and digits only.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A set read as it comes: the names of `value` at `path` (an array of objects), each under `key`.
fn collect(value: &Value, path: &[&str], key: &str, into: &mut HashSet<String>) {
    let mut at = value;
    for step in path {
        match at.get(step) {
            Some(next) => at = next,
            None => return,
        }
    }
    for item in at.as_array().into_iter().flatten() {
        if into.len() >= MAX_NAMES {
            return;
        }
        if let Some(name) = item.get(key).and_then(Value::as_str) {
            into.insert(name.to_owned());
        }
    }
}

async fn read_json(fetch: &dyn Fetch, url: &str) -> Result<Option<Value>, Unreadable> {
    let resp = fetch.get(url, MAX_JSON_BYTES).await.map_err(|err| {
        tracing::warn!(error = %err, "a name clash lookup couldn't reach its provider");
        Unreadable
    })?;
    match resp.status {
        // No account or channel there: an empty set.
        404 => Ok(None),
        200 => serde_json::from_slice(&resp.body)
            .map(Some)
            .map_err(|_| Unreadable),
        _ => Err(Unreadable),
    }
}

fn names_of(
    json: Result<Option<Value>, Unreadable>,
    read: impl Fn(&Value, &mut HashSet<String>),
) -> Names {
    let mut names = HashSet::new();
    if let Some(value) = json? {
        read(&value, &mut names);
    }
    Ok(Arc::new(names))
}

/// 7TV's channel set of a Twitch or Kick channel.
async fn seventv_channel(fetch: &dyn Fetch, platform: Platform, id: &str) -> Names {
    let which = match platform {
        Platform::Twitch => "twitch",
        Platform::Kick => "kick",
        // Sign-in only, no channel: `check` never asks.
        Platform::Discord => return Ok(Arc::new(HashSet::new())),
    };
    let url = format!("https://7tv.io/v3/users/{which}/{id}");
    names_of(read_json(fetch, &url).await, |v, into| {
        collect(v, &["emote_set", "emotes"], "name", into);
    })
}

async fn seventv_global(fetch: &dyn Fetch) -> Names {
    names_of(
        read_json(fetch, "https://7tv.io/v3/emote-sets/global").await,
        |v, into| collect(v, &["emotes"], "name", into),
    )
}

async fn bttv_channel(fetch: &dyn Fetch, id: &str) -> Names {
    let url = format!("{BTTV_API}/cached/users/twitch/{id}");
    names_of(read_json(fetch, &url).await, |v, into| {
        collect(v, &["channelEmotes"], "code", into);
        collect(v, &["sharedEmotes"], "code", into);
    })
}

async fn bttv_global(fetch: &dyn Fetch) -> Names {
    let url = format!("{BTTV_API}/cached/emotes/global");
    names_of(read_json(fetch, &url).await, |v, into| {
        for item in v.as_array().into_iter().flatten() {
            if let Some(name) = item.get("code").and_then(Value::as_str) {
                into.insert(name.to_owned());
            }
        }
    })
}

/// FFZ answers with `sets` by ID; `wanted` says which of them count.
fn ffz_sets(v: &Value, wanted: &[String], into: &mut HashSet<String>) {
    let Some(sets) = v.get("sets").and_then(Value::as_object) else {
        return;
    };
    for id in wanted {
        if let Some(set) = sets.get(id) {
            collect(set, &["emoticons"], "name", into);
        }
    }
}

fn ffz_ids(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_u64())
            .map(|n| n.to_string())
            .collect(),
        Some(n) => n.as_u64().map(|n| vec![n.to_string()]).unwrap_or_default(),
        None => Vec::new(),
    }
}

async fn ffz_channel(fetch: &dyn Fetch, id: &str) -> Names {
    let url = format!("{FFZ_API}/room/id/{id}");
    names_of(read_json(fetch, &url).await, |v, into| {
        let wanted = ffz_ids(v.get("room").and_then(|r| r.get("set")));
        ffz_sets(v, &wanted, into);
    })
}

async fn ffz_global(fetch: &dyn Fetch) -> Names {
    let url = format!("{FFZ_API}/set/global");
    names_of(read_json(fetch, &url).await, |v, into| {
        let wanted = ffz_ids(v.get("default_sets"));
        ffz_sets(v, &wanted, into);
    })
}

/// What a check found out about the other providers.
#[derive(Debug, Default)]
pub struct Found {
    /// Each set that could be read.
    pub read: Vec<(Source, Arc<HashSet<String>>)>,
    /// Providers with at least one set that couldn't be read.
    pub unreadable: Vec<Provider>,
}

impl NameCache {
    /// Reads, or reuses, the channel and global sets of every provider that knows `platform`'s
    /// channel `id`.
    pub async fn check(&self, fetch: &dyn Fetch, platform: Platform, id: &str) -> Found {
        let _turn = self.turn.lock().await;
        let mut found = Found::default();
        // Discord is sign-in only: it has no channel and no emote sets anywhere.
        if platform == Platform::Discord || !safe_id(id) {
            return found;
        }
        let twitch = platform == Platform::Twitch;
        let providers: Vec<Provider> = Provider::ALL
            .into_iter()
            .filter(|p| *p == Provider::SevenTv || twitch)
            .collect();
        for provider in providers {
            for scope in [Scope::Channel, Scope::Global] {
                let (key, ttl) = match scope {
                    Scope::Channel => (
                        format!("{}|{}|{id}", provider.as_str(), platform_key(platform)),
                        CHANNEL_TTL,
                    ),
                    Scope::Global => (format!("{}|global", provider.as_str()), GLOBAL_TTL),
                };
                let names = match self.get(&key, ttl) {
                    Some(hit) => hit,
                    None => {
                        let read = match (provider, scope) {
                            (Provider::SevenTv, Scope::Channel) => {
                                seventv_channel(fetch, platform, id).await
                            }
                            (Provider::SevenTv, Scope::Global) => seventv_global(fetch).await,
                            (Provider::Bttv, Scope::Channel) => bttv_channel(fetch, id).await,
                            (Provider::Bttv, Scope::Global) => bttv_global(fetch).await,
                            (Provider::Ffz, Scope::Channel) => ffz_channel(fetch, id).await,
                            (Provider::Ffz, Scope::Global) => ffz_global(fetch).await,
                        };
                        self.put(key, read.clone());
                        read
                    }
                };
                match names {
                    Ok(set) => found.read.push(((provider, scope), set)),
                    Err(Unreadable) if !found.unreadable.contains(&provider) => {
                        found.unreadable.push(provider);
                    }
                    Err(Unreadable) => {}
                }
            }
        }
        found
    }
}

fn platform_key(platform: Platform) -> &'static str {
    match platform {
        Platform::Twitch => "twitch",
        Platform::Kick => "kick",
        Platform::Discord => "discord",
    }
}

/// The names of `ours` that also appear in another set, exactly (case-sensitive), each with the
/// sets it appears in. Ours keep their order; the sources are sorted and without repeats.
pub fn clashes<'a>(
    ours: &'a [String],
    others: &[(Source, Arc<HashSet<String>>)],
) -> Vec<(&'a str, Vec<Source>)> {
    let mut by_name: BTreeMap<usize, Vec<Source>> = BTreeMap::new();
    for (position, name) in ours.iter().enumerate() {
        for (source, names) in others {
            if names.contains(name) {
                by_name.entry(position).or_default().push(*source);
            }
        }
    }
    by_name
        .into_iter()
        .map(|(position, mut sources)| {
            sources.sort_by_key(|(p, s)| (p.as_str(), *s));
            sources.dedup();
            (ours[position].as_str(), sources)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::providers::StaticFetch;

    fn set(names: &[&str]) -> Arc<HashSet<String>> {
        Arc::new(names.iter().map(|n| (*n).to_owned()).collect())
    }

    #[test]
    fn names_match_exactly_with_case() {
        let ours = vec![
            "Kappa".to_owned(),
            "kappa".to_owned(),
            "PogU".to_owned(),
            "Mine".to_owned(),
        ];
        let others = vec![
            (
                (Provider::SevenTv, Scope::Channel),
                set(&["Kappa", "Other"]),
            ),
            (
                (Provider::Bttv, Scope::Global),
                set(&["kappa", "Kappa", "pogu"]),
            ),
            ((Provider::Ffz, Scope::Channel), set(&["PogU "])),
        ];
        let found = clashes(&ours, &others);
        assert_eq!(
            found,
            vec![
                (
                    "Kappa",
                    vec![
                        (Provider::SevenTv, Scope::Channel),
                        (Provider::Bttv, Scope::Global)
                    ]
                ),
                ("kappa", vec![(Provider::Bttv, Scope::Global)]),
            ]
        );
    }

    #[test]
    fn no_clash_is_an_empty_answer() {
        let ours = vec!["Mine".to_owned()];
        let others = vec![((Provider::SevenTv, Scope::Global), set(&["Kappa"]))];
        assert!(clashes(&ours, &others).is_empty());
        assert!(clashes(&[], &others).is_empty());
    }

    fn fetch() -> StaticFetch {
        StaticFetch::new()
            .get("https://7tv.io/v3/users/twitch/42", 200, r#"{"emote_set":{"emotes":[{"name":"Wave"},{"name":"Kappa"}]}}"#)
            .get("https://7tv.io/v3/emote-sets/global", 200, r#"{"emotes":[{"name":"EZ"}]}"#)
            .get("https://api.betterttv.net/3/cached/users/twitch/42", 200, r#"{"channelEmotes":[{"code":"cheer"}],"sharedEmotes":[{"code":"Shared"}]}"#)
            .get("https://api.betterttv.net/3/cached/emotes/global", 200, r#"[{"code":":tf:"}]"#)
            .get("https://api.frankerfacez.com/v1/room/id/42", 200, r#"{"room":{"set":7},"sets":{"7":{"emoticons":[{"name":"ZrehplaR"}]},"8":{"emoticons":[{"name":"nope"}]}}}"#)
            .get("https://api.frankerfacez.com/v1/set/global", 200, r#"{"default_sets":[3],"sets":{"3":{"emoticons":[{"name":"LilZ"}]}}}"#)
    }

    #[tokio::test]
    async fn a_check_reads_six_sets_once_and_reuses_them() {
        let fetch = fetch();
        let cache = NameCache::default();
        let found = cache.check(&fetch, Platform::Twitch, "42").await;
        assert_eq!(fetch.calls().len(), 6);
        assert!(found.unreadable.is_empty());
        let has = |source: Source, name: &str| {
            found
                .read
                .iter()
                .any(|(s, n)| *s == source && n.contains(name))
        };
        assert!(has((Provider::SevenTv, Scope::Channel), "Wave"));
        assert!(has((Provider::Bttv, Scope::Channel), "Shared"));
        assert!(has((Provider::Ffz, Scope::Channel), "ZrehplaR"));
        assert!(!has((Provider::Ffz, Scope::Channel), "nope"));
        assert!(has((Provider::Ffz, Scope::Global), "LilZ"));
        // A second check, and another channel's: only what is not cached is asked.
        cache.check(&fetch, Platform::Twitch, "42").await;
        assert_eq!(fetch.calls().len(), 6);
        cache.check(&fetch, Platform::Twitch, "43").await;
        assert_eq!(
            fetch.calls().len(),
            9,
            "three channel sets, the globals reused"
        );
    }

    #[tokio::test]
    async fn a_kick_channel_asks_only_7tv_and_a_down_provider_is_named() {
        let fetch = StaticFetch::new().get(
            "https://7tv.io/v3/emote-sets/global",
            200,
            r#"{"emotes":[]}"#,
        );
        let cache = NameCache::default();
        let found = cache.check(&fetch, Platform::Kick, "9").await;
        assert_eq!(fetch.calls().len(), 2);
        // 7TV has no such user: an empty channel set, not a failure.
        assert!(found.unreadable.is_empty());
        let down = StaticFetch::offline();
        let found = NameCache::default()
            .check(&down, Platform::Twitch, "42")
            .await;
        assert_eq!(
            found.unreadable,
            vec![Provider::SevenTv, Provider::Bttv, Provider::Ffz]
        );
    }
}
