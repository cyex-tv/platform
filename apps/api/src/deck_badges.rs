//! cyex deck badges, read from this API (ADR 0101). They are still sold, reviewed and picked on
//! cyex.app; this keeps a copy of its public badge API (`/badges` and `/users`, cyex badges spec
//! v1) in memory and answers from it in cyex.tv's shapes.
//!
//! - One reader per instance (`run`): every `EVERY`, never per request, so cyex-api sees the same
//!   few calls however many clients ask here.
//! - Both lists are swapped together, and only when both read. While cyex-api is down the last
//!   copy keeps answering; before the first one, the answer is `503 unavailable`.
//! - Only public data is read. The signed partner calls (picks) are in `deck`.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::{ETAG, IF_NONE_MATCH};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    DeckBadgeCatalog, DeckBadgeFile, DeckBadgeFormat, DeckBadgeImage, DeckCatalogBadge, Platform,
    ShownDeckBadge, UserDeckBadges,
};
use serde::Deserialize;

use crate::state::AppState;

/// How often the copy is read again: the spec's shortest interval for a client.
pub const EVERY: Duration = Duration::from_secs(5 * 60);
/// How soon a failed read is tried again.
pub const RETRY: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(10);
/// The largest answer read; past it the answer counts as broken.
const MAX_ANSWER: usize = 16 * 1024 * 1024;
/// The badge whose picture is the wearer's own (cyex Plus).
const CUSTOM: &str = "custom";
const UNAVAILABLE: &str = "cyex deck badges aren't available right now. Try again in a minute.";

type Sizes = BTreeMap<String, String>;

#[derive(Deserialize)]
struct RawBadge {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    animated: bool,
    #[serde(default)]
    sizes: Option<Sizes>,
    #[serde(default, rename = "animatedSizes")]
    animated_sizes: Option<Sizes>,
}

#[derive(Deserialize)]
struct RawCatalog {
    badges: Vec<RawBadge>,
}

#[derive(Deserialize)]
struct RawShown {
    id: String,
    #[serde(default)]
    number: Option<u32>,
    #[serde(default)]
    sizes: Option<Sizes>,
}

#[derive(Deserialize)]
struct RawUsers {
    users: BTreeMap<String, Vec<RawShown>>,
}

/// One reading of both lists.
#[derive(Debug, PartialEq, Eq)]
struct Mirror {
    catalog: DeckBadgeCatalog,
    /// By Twitch user ID.
    users: BTreeMap<String, UserDeckBadges>,
}

/// Where the copy is read from, and the copy.
#[derive(Default)]
pub struct DeckBadges {
    copy: RwLock<Option<Arc<Mirror>>>,
}

/// Reads cyex-api's public badge API.
pub struct Reader {
    /// `https://api.cyex.app/badges/v1`, without a trailing slash.
    base: String,
    http: reqwest::Client,
    /// The `/users` answer the copy was made from: its tag and its content.
    users: Option<(String, Vec<u8>)>,
}

impl Reader {
    /// From `CYEX_DECK_BADGES_URL` (default `deck::DEFAULT_URL`); `None` when it is `off`.
    pub fn from_source(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let url = get("CYEX_DECK_BADGES_URL")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| crate::deck::DEFAULT_URL.to_owned());
        if url.trim().eq_ignore_ascii_case("off") {
            return Ok(None);
        }
        Self::new(&url).map(Some)
    }

    pub fn new(url: &str) -> Result<Self, String> {
        let base = url.trim().trim_end_matches('/').to_owned();
        let parsed = reqwest::Url::parse(&base)
            .map_err(|_| "CYEX_DECK_BADGES_URL must be an http(s) URL or off".to_owned())?;
        if !matches!(parsed.scheme(), "https" | "http")
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err("CYEX_DECK_BADGES_URL must be an http(s) URL without a query".to_owned());
        }
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("cyex.tv (+https://cyex.tv)")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            base,
            http,
            users: None,
        })
    }

    /// `path`'s answer and tag; `None` when it is still the one tagged `etag`.
    async fn get(
        &self,
        path: &str,
        etag: Option<&str>,
    ) -> Result<Option<(String, Vec<u8>)>, String> {
        let mut req = self.http.get(format!("{}{path}", self.base));
        if let Some(etag) = etag {
            req = req.header(IF_NONE_MATCH, etag);
        }
        let mut resp = req.send().await.map_err(|e| e.to_string())?;
        if etag.is_some() && resp.status() == StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        if resp.status() != StatusCode::OK {
            return Err(format!("{path}: {}", resp.status()));
        }
        let tag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > MAX_ANSWER {
                return Err(format!("{path}: answer too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Some((tag, bytes)))
    }

    /// Reads both lists and swaps the copy. On an error the copy stays as it is.
    pub async fn refresh(&mut self, badges: &DeckBadges) -> Result<(), String> {
        let etag = self
            .users
            .as_ref()
            .map(|(tag, _)| tag.as_str())
            .filter(|tag| !tag.is_empty());
        let users = self.get("/users", etag).await?;
        // After the users, so the catalog knows every badge they show.
        let (_, catalog) = self
            .get("/badges", None)
            .await?
            .ok_or("/badges: no answer")?;
        let body = match (&users, &self.users) {
            (Some((_, body)), _) | (None, Some((_, body))) => body,
            (None, None) => return Err("/users: no answer".to_owned()),
        };
        let copy = shape(&self.base, &catalog, body)?;
        *badges.copy.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(copy));
        if users.is_some() {
            self.users = users;
        }
        Ok(())
    }
}

/// Keeps `badges` read, for as long as the process runs.
pub async fn run(mut reader: Reader, badges: Arc<DeckBadges>) {
    loop {
        let wait = match reader.refresh(&badges).await {
            Ok(()) => EVERY,
            Err(err) => {
                tracing::warn!(error = %err, "reading cyex deck badges failed");
                RETRY
            }
        };
        tokio::time::sleep(wait).await;
    }
}

/// The files of one ladder (pixel size to URL). Only pictures under `base`'s own `/img/` are kept.
fn files(base: &str, sizes: Option<Sizes>, is_static: bool) -> Vec<DeckBadgeFile> {
    let prefix = format!("{base}/img/");
    sizes
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(size, url)| {
            let size = size.parse::<u16>().ok().filter(|s| *s > 0)?;
            let path = url.strip_prefix(&prefix)?;
            let path = path.split_once('?').map_or(path, |(path, _)| path);
            let name = path.rsplit('/').next()?.to_owned();
            let format = match name.rsplit_once('.')?.1 {
                "png" => DeckBadgeFormat::Png,
                "webp" => DeckBadgeFormat::Webp,
                _ => return None,
            };
            Some(DeckBadgeFile {
                name,
                format,
                width: size,
                height: size,
                is_static,
                url,
                mime: format.mime().to_owned(),
            })
        })
        .collect()
}

/// A picture; `None` without a file.
fn image(
    base: &str,
    still: Option<Sizes>,
    animated: bool,
    moving: Option<Sizes>,
) -> Option<DeckBadgeImage> {
    let mut all = if animated {
        files(base, moving, false)
    } else {
        Vec::new()
    };
    let animated = !all.is_empty();
    all.extend(files(base, still, animated));
    // Stable: an animated file comes before the still one of its size.
    all.sort_by_key(|f| f.width);
    let largest = u32::from(all.last()?.width);
    Some(DeckBadgeImage {
        files: all,
        animated,
        width: largest,
        height: largest,
    })
}

fn shape(base: &str, catalog: &[u8], users: &[u8]) -> Result<Mirror, String> {
    let catalog: RawCatalog =
        serde_json::from_slice(catalog).map_err(|e| format!("/badges: {e}"))?;
    let users: RawUsers = serde_json::from_slice(users).map_err(|e| format!("/users: {e}"))?;
    let badges = catalog
        .badges
        .into_iter()
        .map(|b| {
            let name = if b.title.trim().is_empty() {
                b.id.clone()
            } else {
                b.title
            };
            DeckCatalogBadge {
                tooltip: name.clone(),
                name,
                image: image(base, b.sizes, b.animated, b.animated_sizes),
                id: b.id,
            }
        })
        .collect::<Vec<_>>();
    let users = users
        .users
        .into_iter()
        .filter_map(|(id, shown)| {
            let shown = shown
                .into_iter()
                .filter_map(|b| {
                    let image = image(base, b.sizes, false, None);
                    // Nothing to draw: a badge the catalog doesn't have, or `custom` without a picture.
                    let known = badges.iter().any(|k| k.id == b.id);
                    if !known || (b.id == CUSTOM && image.is_none()) {
                        return None;
                    }
                    Some(ShownDeckBadge {
                        badge_id: b.id,
                        number: b.number,
                        image,
                    })
                })
                .collect::<Vec<_>>();
            (!shown.is_empty()).then(|| {
                let user = UserDeckBadges {
                    platform_user_id: id.clone(),
                    badges: shown,
                };
                (id, user)
            })
        })
        .collect();
    Ok(Mirror {
        catalog: DeckBadgeCatalog { badges },
        users,
    })
}

impl DeckBadges {
    fn current(&self) -> ApiResult<Arc<Mirror>> {
        self.copy
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| ApiError::unavailable(UNAVAILABLE).retry_after(RETRY.as_secs()))
    }
}

/// Every deck badge.
pub fn catalog(state: &AppState) -> ApiResult<DeckBadgeCatalog> {
    Ok(state.deck_badges.current()?.catalog.clone())
}

/// Everyone on `platform` who shows a deck badge, by ID. Deck badges belong to Twitch users.
pub fn everyone(state: &AppState, platform: Platform) -> ApiResult<Vec<UserDeckBadges>> {
    let copy = state.deck_badges.current()?;
    Ok(match platform {
        Platform::Twitch => copy.users.values().cloned().collect(),
        _ => Vec::new(),
    })
}

/// What up to 100 chatters show, in the order asked; those showing none are left out.
pub fn users(
    state: &AppState,
    platform: Platform,
    raw_ids: &[String],
) -> ApiResult<Vec<UserDeckBadges>> {
    let wanted = crate::cosmetics::user_ids(raw_ids)?;
    let copy = state.deck_badges.current()?;
    if platform != Platform::Twitch {
        return Ok(Vec::new());
    }
    Ok(wanted
        .iter()
        .filter_map(|id| copy.users.get(id).cloned())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://api.cyex.app/badges/v1";
    const CATALOG: &str = r#"{ "badges": [
        { "id": "founder", "title": "cyex founder", "animated": true, "new_field": 1,
          "sizes": { "128": "https://api.cyex.app/badges/v1/img/founder/128.png?v=1a", "18": "https://api.cyex.app/badges/v1/img/founder/1x.png?v=1a" },
          "animatedSizes": { "18": "https://api.cyex.app/badges/v1/img/founder/1x.webp?v=1a" } },
        { "id": "supporter", "title": "", "animated": false,
          "sizes": { "18": "https://api.cyex.app/badges/v1/img/supporter/1x.png?v=2b", "36": "https://elsewhere.example/2x.png" } },
        { "id": "custom", "title": "cyex Plus", "animated": false, "images": null, "sizes": null } ] }"#;
    const USERS: &str = r#"{ "updated": "2026-12-26T12:00:00Z", "users": {
        "71": [ { "id": "founder", "number": 37 }, { "id": "custom", "sizes": { "18": "https://api.cyex.app/badges/v1/img/u/71/9f/1x.png" } } ],
        "72": [ { "id": "custom" }, { "id": "gone" } ] } }"#;

    fn copy() -> Mirror {
        shape(BASE, CATALOG.as_bytes(), USERS.as_bytes()).unwrap()
    }

    #[test]
    fn pictures_are_listed_like_a_cyex_tv_badges() {
        let badges = copy().catalog.badges;
        let founder = badges[0].image.as_ref().unwrap();
        assert!(founder.animated);
        assert_eq!((founder.width, founder.height), (128, 128));
        let seen: Vec<_> = founder
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.width, f.is_static, f.mime.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("1x.webp", 18, false, "image/webp"),
                ("1x.png", 18, true, "image/png"),
                ("128.png", 128, true, "image/png"),
            ]
        );
        assert_eq!(
            founder.files[0].url,
            "https://api.cyex.app/badges/v1/img/founder/1x.webp?v=1a"
        );
        // A still badge's files aren't a first frame, and other hosts' pictures are dropped.
        let still = badges[1].image.as_ref().unwrap();
        assert!(!still.animated);
        assert_eq!(still.files.len(), 1);
        assert!(!still.files[0].is_static);
        assert_eq!(badges[1].name, "supporter", "no title: its ID");
        assert_eq!(badges[2].image, None);
    }

    #[test]
    fn a_wearer_keeps_the_order_number_and_own_picture() {
        let users = copy().users;
        let shown = &users["71"].badges;
        assert_eq!(shown[0].badge_id, "founder");
        assert_eq!(shown[0].number, Some(37));
        assert_eq!(shown[0].image, None);
        assert_eq!(shown[1].badge_id, "custom");
        assert_eq!(shown[1].image.as_ref().unwrap().files[0].name, "1x.png");
        assert!(!users.contains_key("72"), "nothing to draw");
    }

    #[test]
    fn a_broken_answer_is_an_error() {
        assert!(shape(BASE, b"{}", USERS.as_bytes()).is_err());
        assert!(shape(BASE, CATALOG.as_bytes(), b"<html>").is_err());
    }

    #[test]
    fn the_address_is_configurable_and_can_be_off() {
        let base = |v: Option<&str>| {
            Reader::from_source(|k| {
                assert_eq!(k, "CYEX_DECK_BADGES_URL");
                v.map(str::to_owned)
            })
            .map(|r| r.map(|r| r.base))
        };
        assert_eq!(base(None).unwrap().as_deref(), Some(BASE));
        assert_eq!(base(Some(" ")).unwrap().as_deref(), Some(BASE));
        assert_eq!(base(Some("Off")).unwrap(), None);
        assert_eq!(
            base(Some("http://127.0.0.1:9/b/")).unwrap().as_deref(),
            Some("http://127.0.0.1:9/b")
        );
        assert!(base(Some("ftp://x")).is_err());
        assert!(base(Some("https://x/?a=1")).is_err());
    }
}
