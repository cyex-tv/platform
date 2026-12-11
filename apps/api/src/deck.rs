//! cyex deck cosmetics on cyex.tv (ADR 0064): a small client for cyex-api's partner endpoints
//! (`GET /partner/users/{twitchId}`, `PUT /partner/users/{twitchId}/pick`, cyex badges spec v1,
//! "Partner"), and the two GraphQL operations built on it.
//!
//! - Only this API talks to cyex-api; the website never does.
//! - Every request is signed (`sign`): HMAC-SHA256 over method, path, timestamp, nonce and the
//!   body's SHA-256, keyed with `CYEX_PARTNER_SECRET`.
//! - cyex.tv vouches only for Twitch IDs linked to the signed-in account, checked on every call
//!   (`linked_twitch`), and limits calls per account (`Limits::deck`).
//! - Short timeouts (3 s), no retries: a pick that timed out is left for the person to try again.
//! - Without `CYEX_PARTNER_SECRET` nothing is called and the feature reports unavailable.

use std::sync::Arc;
use std::time::Duration;

use async_graphql::SimpleObject;
use axum::http::StatusCode;
use base64::Engine as _;
use cyex_tv_auth::Caller;
use cyex_tv_db::accounts::{self, Identity};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::Platform;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::errors::{self, db_error, forbidden, limited};
use crate::state::AppState;

/// Where cyex-api's badge API lives, unless `CYEX_PARTNER_URL` says otherwise.
pub const DEFAULT_URL: &str = "https://api.cyex.app/badges/v1";
/// The partner name cyex-api knows cyex.tv by (`X-Cyex-Partner`).
pub const PARTNER: &str = "cyextv";
/// How long one call to cyex-api may take.
pub const TIMEOUT: Duration = Duration::from_secs(3);
/// The largest answer read from cyex-api; past it the answer counts as broken.
const MAX_ANSWER: usize = 256 * 1024;
/// What the person reads when cyex-api is down, slow or not set up.
pub const UNREACHABLE: &str = "cyex deck can't be reached right now.";
/// The error code for a pick cyex-api refused; its own `message` goes with it.
pub const REFUSED: &str = "deck_refused";
/// Calls (reads and picks) per account in a minute.
pub const PER_MINUTE: u32 = 30;

/// SHA-256 of the empty string: the body hash of a `GET`.
pub const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Lowercase hex SHA-256 of `body`.
pub fn body_sha256(body: &[u8]) -> String {
    hex(&Sha256::digest(body))
}

/// The string that is signed: five lines, no trailing newline (spec, "Signing").
pub fn signed_string(
    method: &str,
    path: &str,
    timestamp: &str,
    nonce: &str,
    body: &[u8],
) -> String {
    format!(
        "{}\n{path}\n{timestamp}\n{nonce}\n{}",
        method.to_ascii_uppercase(),
        body_sha256(body)
    )
}

/// `X-Cyex-Signature`: `v1=` and the lowercase hex HMAC-SHA256 of `signed_string`.
pub fn sign(
    secret: &str,
    method: &str,
    path: &str,
    timestamp: &str,
    nonce: &str,
    body: &[u8],
) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(signed_string(method, path, timestamp, nonce, body).as_bytes());
    format!("v1={}", hex(&mac.finalize().into_bytes()))
}

/// A new nonce: 16 random bytes as base64url, 22 characters of `A-Z a-z 0-9 _ -`.
pub fn nonce() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// A Twitch user ID as cyex-api takes it: 1 to 20 digits.
pub fn twitch_id_ok(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `twitch_id` is one of `identities`' Twitch identities: the only IDs cyex.tv vouches for.
pub fn linked_twitch(identities: &[Identity], twitch_id: &str) -> bool {
    identities
        .iter()
        .any(|i| i.platform == Platform::Twitch && i.platform_user_id == twitch_id)
}

#[derive(Clone)]
pub struct DeckConfig {
    /// `https://api.cyex.app/badges/v1`, without a trailing slash.
    pub url: reqwest::Url,
    secret: Zeroizing<String>,
    pub timeout: Duration,
}

impl std::fmt::Debug for DeckConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeckConfig")
            .field("url", &self.url.as_str())
            .field("secret", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl DeckConfig {
    pub fn new(url: &str, secret: &str) -> Result<Self, String> {
        let url = reqwest::Url::parse(url.trim().trim_end_matches('/'))
            .map_err(|_| "CYEX_PARTNER_URL must be an http(s) URL".to_owned())?;
        if !matches!(url.scheme(), "https" | "http") || url.query().is_some() {
            return Err("CYEX_PARTNER_URL must be an http(s) URL without a query".to_owned());
        }
        Ok(Self {
            url,
            secret: Zeroizing::new(secret.trim().to_owned()),
            timeout: TIMEOUT,
        })
    }

    /// From `CYEX_PARTNER_URL` (default `DEFAULT_URL`) and `CYEX_PARTNER_SECRET`; `None` when the
    /// secret is missing or blank (the feature is then unavailable).
    pub fn from_source(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let Some(secret) = get("CYEX_PARTNER_SECRET").filter(|v| !v.trim().is_empty()) else {
            return Ok(None);
        };
        let url = get("CYEX_PARTNER_URL")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_URL.to_owned());
        Self::new(&url, &secret).map(Some)
    }
}

/// What went wrong talking to cyex-api.
#[derive(Debug)]
pub enum DeckError {
    /// Down, slow, not set up there, or an answer that doesn't read.
    Unreachable(String),
    /// A refused pick: cyex-api's own message, shown as is.
    Refused(String),
    /// Over cyex-api's limit for cyex.tv.
    Busy(Option<u64>),
}

impl From<DeckError> for ApiError {
    fn from(err: DeckError) -> Self {
        match err {
            DeckError::Unreachable(why) => {
                tracing::warn!(why = %why, "cyex deck partner call failed");
                ApiError::unavailable(UNREACHABLE)
            }
            DeckError::Refused(message) => ApiError::new(StatusCode::CONFLICT, REFUSED, message),
            DeckError::Busy(wait) => {
                errors::rate_limited("cyex deck is busy. Try again in a minute.")
                    .retry_after(wait.unwrap_or(60))
            }
        }
    }
}

/// A picture ladder as the spec sends it: pixel size to URL.
type Sizes = std::collections::BTreeMap<String, String>;

#[derive(Debug, Deserialize)]
struct RawBadge {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    number: Option<i64>,
    #[serde(default)]
    animated: bool,
    #[serde(default)]
    sizes: Option<Sizes>,
    #[serde(default, rename = "animatedSizes")]
    animated_sizes: Option<Sizes>,
}

#[derive(Debug, Default, Deserialize)]
struct RawEquipped {
    #[serde(default)]
    custom: bool,
    #[serde(default)]
    main: Option<String>,
    #[serde(default)]
    shown: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPlusBadge {
    #[serde(default)]
    status: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPlus {
    #[serde(default)]
    active: bool,
    #[serde(default)]
    badge: Option<RawPlusBadge>,
    #[serde(default, rename = "liveSizes")]
    live_sizes: Option<Sizes>,
}

#[derive(Debug, Deserialize)]
struct RawUser {
    badges: Vec<RawBadge>,
    #[serde(default)]
    equipped: RawEquipped,
    #[serde(default)]
    plus: RawPlus,
}

/// One picture of a deck badge at one size.
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct DeckImage {
    /// Pixels: 18, 36, 72, 128, 256 or 512.
    pub size: i32,
    pub url: String,
}

/// A one-time cyex deck badge the person owns.
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct DeckBadge {
    /// cyex-api's badge id (`founder`, `supporter`, …).
    pub id: String,
    /// Its title, e.g. `cyex founder`; with `number`, show `cyex founder #37`.
    pub title: String,
    /// On numbered badges only.
    pub number: Option<i32>,
    pub animated: bool,
    /// The still pictures, smallest first.
    pub images: Vec<DeckImage>,
    /// The animated pictures (WebP), smallest first; empty for still badges.
    pub animated_images: Vec<DeckImage>,
}

/// cyex Plus, as status only: the picture and uploads stay in the deck and on cyex.app.
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct DeckPlus {
    /// The plan is active now.
    pub active: bool,
    /// The newest picture's review: `none`, `pending`, `approved`, `rejected` or `removed`.
    pub status: String,
    /// The person shows their cyex Plus badge (only the deck changes this).
    pub shown: bool,
    /// The picture chat shows now (approved, plan active), smallest first; empty otherwise.
    pub live: Vec<DeckImage>,
}

/// One Twitch identity's cyex deck cosmetics.
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct DeckCosmetics {
    /// The cyex deck link is set up on this server. False: nothing else is filled in, and the
    /// website hides the cyex deck side.
    pub available: bool,
    /// The Twitch user ID these belong to; null when none was asked for.
    pub twitch_id: Option<String>,
    /// The one-time badges owned, in store order (the list to pick from).
    pub badges: Vec<DeckBadge>,
    /// The picked one-time badge, or null for none.
    pub picked: Option<String>,
    /// What chat shows now, in order: at most the pick, then `custom` (cyex Plus).
    pub shown: Vec<String>,
    pub plus: DeckPlus,
}

impl DeckCosmetics {
    /// Nothing to show: the feature is off, or no Twitch identity was asked for.
    pub fn empty(available: bool) -> Self {
        Self {
            available,
            twitch_id: None,
            badges: Vec::new(),
            picked: None,
            shown: Vec::new(),
            plus: DeckPlus {
                active: false,
                status: "none".to_owned(),
                shown: false,
                live: Vec::new(),
            },
        }
    }
}

fn ladder(sizes: Option<Sizes>) -> Vec<DeckImage> {
    let mut out: Vec<DeckImage> = sizes
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, url)| {
            let size = k.parse::<i32>().ok()?;
            (url.starts_with("https://") || url.starts_with("http://"))
                .then_some(DeckImage { size, url })
        })
        .collect();
    out.sort_by_key(|i| i.size);
    out
}

fn shape(twitch_id: &str, raw: RawUser) -> DeckCosmetics {
    DeckCosmetics {
        available: true,
        twitch_id: Some(twitch_id.to_owned()),
        badges: raw
            .badges
            .into_iter()
            .filter(|b| b.id != "custom")
            .map(|b| DeckBadge {
                title: if b.title.trim().is_empty() {
                    b.id.clone()
                } else {
                    b.title
                },
                id: b.id,
                number: b.number.and_then(|n| i32::try_from(n).ok()),
                animated: b.animated,
                images: ladder(b.sizes),
                animated_images: ladder(b.animated_sizes),
            })
            .collect(),
        picked: raw.equipped.main,
        shown: raw.equipped.shown.into_iter().take(2).collect(),
        plus: DeckPlus {
            active: raw.plus.active,
            status: raw
                .plus
                .badge
                .and_then(|b| b.status)
                .unwrap_or_else(|| "none".to_owned()),
            shown: raw.equipped.custom,
            live: ladder(raw.plus.live_sizes),
        },
    }
}

/// cyex-api's partner endpoints.
pub struct DeckPartner {
    cfg: DeckConfig,
    http: reqwest::Client,
}

impl DeckPartner {
    pub fn new(cfg: DeckConfig) -> Result<Self, reqwest::Error> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .connect_timeout(cfg.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("cyex.tv (+https://cyex.tv)")
            .build()?;
        Ok(Self { cfg, http })
    }

    /// The full path of `tail` under the base URL, as it is sent and signed.
    fn path(&self, tail: &str) -> String {
        format!("{}{tail}", self.cfg.url.path().trim_end_matches('/'))
    }

    async fn call(
        &self,
        method: reqwest::Method,
        tail: &str,
        body: Option<String>,
    ) -> Result<Value, DeckError> {
        let path = self.path(tail);
        let mut url = self.cfg.url.clone();
        url.set_path(&path);
        let body = body.unwrap_or_default();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| DeckError::Unreachable(e.to_string()))?
            .as_secs()
            .to_string();
        let nonce = nonce();
        let signature = sign(
            &self.cfg.secret,
            method.as_str(),
            &path,
            &timestamp,
            &nonce,
            body.as_bytes(),
        );
        let mut req = self
            .http
            .request(method.clone(), url)
            .header("X-Cyex-Partner", PARTNER)
            .header("X-Cyex-Timestamp", &timestamp)
            .header("X-Cyex-Nonce", &nonce)
            .header("X-Cyex-Signature", signature)
            .header("Accept", "application/json");
        if method != reqwest::Method::GET {
            req = req.header("Content-Type", "application/json").body(body);
        }
        let mut resp = req
            .send()
            .await
            .map_err(|e| DeckError::Unreachable(e.to_string()))?;
        let status = resp.status();
        let retry = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let mut bytes = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| DeckError::Unreachable(e.to_string()))?
        {
            if bytes.len() + chunk.len() > MAX_ANSWER {
                return Err(DeckError::Unreachable("answer too large".to_owned()));
            }
            bytes.extend_from_slice(&chunk);
        }
        let json: Option<Value> = serde_json::from_slice(&bytes).ok();
        if status.is_success() {
            return json.ok_or_else(|| DeckError::Unreachable(format!("{status}: not JSON")));
        }
        let code = json
            .as_ref()
            .and_then(|j| j.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let message = json
            .as_ref()
            .and_then(|j| j.get("message"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|m| !m.is_empty() && m.chars().count() <= 300)
            .map(str::to_owned);
        match status.as_u16() {
            // A refused pick: its message is meant for the person (spec, "Errors").
            400 | 409 => {
                Err(DeckError::Refused(message.unwrap_or_else(|| {
                    "cyex deck didn't take that pick.".to_owned()
                })))
            }
            429 => Err(DeckError::Busy(retry)),
            // 401/403 mean a wrong secret, clock or setup here; 503 not set up there. All the same to the person.
            _ => Err(DeckError::Unreachable(format!("{status} {code}"))),
        }
    }

    /// The badges `twitch_id` owns, the pick and cyex Plus.
    pub async fn user(&self, twitch_id: &str) -> Result<DeckCosmetics, DeckError> {
        let v = self
            .call(
                reqwest::Method::GET,
                &format!("/partner/users/{twitch_id}"),
                None,
            )
            .await?;
        let raw: RawUser =
            serde_json::from_value(v).map_err(|e| DeckError::Unreachable(e.to_string()))?;
        Ok(shape(twitch_id, raw))
    }

    /// Picks `badge` (or none) for `twitch_id`; the answer is already changed. Never retried.
    pub async fn pick(
        &self,
        twitch_id: &str,
        badge: Option<&str>,
    ) -> Result<DeckCosmetics, DeckError> {
        // Serialized once: the exact bytes sent are the ones signed.
        let body = serde_json::json!({ "badge": badge }).to_string();
        let v = self
            .call(
                reqwest::Method::PUT,
                &format!("/partner/users/{twitch_id}/pick"),
                Some(body),
            )
            .await?;
        let raw: RawUser =
            serde_json::from_value(v).map_err(|e| DeckError::Unreachable(e.to_string()))?;
        Ok(shape(twitch_id, raw))
    }
}

/// The account's own Twitch identity `twitch_id`, or `forbidden`; and one call of its limit.
async fn vouch(state: &AppState, caller: &Caller, twitch_id: &str) -> ApiResult<()> {
    if !twitch_id_ok(twitch_id) {
        return Err(errors::bad("bad_request", "That isn't a Twitch user ID."));
    }
    let mut conn = errors::conn(state).await?;
    let ids = accounts::identities(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    if !linked_twitch(&ids, twitch_id) {
        return Err(forbidden(
            "That Twitch account isn't linked to your cyex.tv account.",
        ));
    }
    limited(
        &state.limits.deck,
        &format!("a:{}", cyex_tv_db::ids::to_text(caller.account_id)),
        "Too many cyex deck requests. Try again in a minute.",
    )
}

/// `myDeckCosmetics`: availability alone without `twitch_id`, else that identity's cosmetics.
pub async fn my_deck(
    state: &AppState,
    caller: &Caller,
    twitch_id: Option<&str>,
) -> ApiResult<DeckCosmetics> {
    let Some(deck) = state.deck.as_ref() else {
        return Ok(DeckCosmetics::empty(false));
    };
    let Some(twitch_id) = twitch_id.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(DeckCosmetics::empty(true));
    };
    vouch(state, caller, twitch_id).await?;
    Ok(deck.user(twitch_id).await?)
}

/// `pickDeckBadge`: picks `badge` (null or empty: none) for one of the account's Twitch identities.
pub async fn pick_deck(
    state: &AppState,
    caller: &Caller,
    twitch_id: &str,
    badge: Option<&str>,
) -> ApiResult<DeckCosmetics> {
    let Some(deck) = state.deck.clone() else {
        return Err(ApiError::unavailable(UNREACHABLE));
    };
    let twitch_id = twitch_id.trim();
    vouch(state, caller, twitch_id).await?;
    let badge = badge.map(str::trim).filter(|b| !b.is_empty());
    if badge.is_some_and(|b| b.len() > 64) {
        return Err(errors::bad("bad_badge", "That isn't a cyex deck badge."));
    }
    Ok(deck.pick(twitch_id, badge).await?)
}

/// For `AppState::deck`.
pub type Deck = Option<Arc<DeckPartner>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked_example_from_the_spec() {
        let body = br#"{"badge":"founder"}"#;
        assert_eq!(body.len(), 19);
        assert_eq!(
            body_sha256(body),
            "336282d96b6445bd2edbbdea4ac58741388a6e44f78c7a85db72575517ebb2d9"
        );
        assert_eq!(
            signed_string(
                "PUT",
                "/badges/v1/partner/users/12345/pick",
                "1796990400",
                "Q2hlY2sgbm9uY2UgMDE",
                body
            ),
            "PUT\n/badges/v1/partner/users/12345/pick\n1796990400\nQ2hlY2sgbm9uY2UgMDE\n336282d96b6445bd2edbbdea4ac58741388a6e44f78c7a85db72575517ebb2d9"
        );
        assert_eq!(
            sign(
                "example-partner-secret-0123456789abcdef",
                "PUT",
                "/badges/v1/partner/users/12345/pick",
                "1796990400",
                "Q2hlY2sgbm9uY2UgMDE",
                body
            ),
            "v1=d9651596427168a45cad42499e08c427187eff341235244ef2a091ca990944f8"
        );
    }

    #[test]
    fn get_hashes_the_empty_body() {
        assert_eq!(body_sha256(b""), EMPTY_SHA256);
    }

    #[test]
    fn nonces_fit_the_spec_and_differ() {
        let a = nonce();
        let b = nonce();
        assert_ne!(a, b);
        assert!((16..=64).contains(&a.len()));
        assert!(
            a.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        );
    }

    fn identity(platform: Platform, id: &str) -> Identity {
        Identity {
            platform,
            platform_user_id: id.to_owned(),
            account_id: uuid::Uuid::nil(),
            login: "someone".to_owned(),
            display_name: "someone".to_owned(),
            avatar: None,
            linked_at: chrono::Utc::now(),
            refreshed_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn only_linked_twitch_identities_count() {
        let ids = [
            identity(Platform::Kick, "555"),
            identity(Platform::Twitch, "12345"),
        ];
        assert!(linked_twitch(&ids, "12345"));
        // A Kick ID with the same digits, another person's ID, nothing linked.
        assert!(!linked_twitch(&ids, "555"));
        assert!(!linked_twitch(&ids, "1234"));
        assert!(!linked_twitch(&[], "12345"));
    }

    #[test]
    fn twitch_ids_are_digits() {
        assert!(twitch_id_ok("1"));
        assert!(twitch_id_ok("12345678901234567890"));
        assert!(!twitch_id_ok(""));
        assert!(!twitch_id_ok("123456789012345678901"));
        assert!(!twitch_id_ok("12a"));
        assert!(!twitch_id_ok("../1"));
    }

    #[test]
    fn config_needs_the_secret() {
        let none = DeckConfig::from_source(|_| None).unwrap();
        assert!(none.is_none());
        let blank =
            DeckConfig::from_source(|k| (k == "CYEX_PARTNER_SECRET").then(|| "  ".to_owned()))
                .unwrap();
        assert!(blank.is_none());
        let set = DeckConfig::from_source(|k| {
            (k == "CYEX_PARTNER_SECRET").then(|| "test-only-value".to_owned())
        })
        .unwrap()
        .unwrap();
        assert_eq!(set.url.as_str(), DEFAULT_URL);
        assert_eq!(set.timeout, Duration::from_secs(3));
        assert!(!format!("{set:?}").contains("test-only-value"));
    }

    #[test]
    fn signed_path_includes_the_base_path() {
        let cfg = DeckConfig::new("https://api.cyex.app/badges/v1/", "x").unwrap();
        let deck = DeckPartner::new(cfg).unwrap();
        assert_eq!(
            deck.path("/partner/users/12345/pick"),
            "/badges/v1/partner/users/12345/pick"
        );
    }

    #[test]
    fn answer_is_shaped_for_the_website() {
        let raw: RawUser = serde_json::from_value(serde_json::json!({
            "badges": [
                { "animated": false, "id": "founder", "number": 37, "title": "cyex founder",
                  "sizes": { "36": "https://x/2x.png", "18": "https://x/1x.png", "72": "https://x/4x.png" } },
                { "animated": true, "id": "spark", "title": "Spark",
                  "sizes": { "18": "https://x/s1.png" }, "animatedSizes": { "18": "https://x/s1.webp" } }
            ],
            "equipped": { "custom": true, "main": "founder", "shown": ["founder", "custom"] },
            "plus": { "active": true, "badge": { "id": 812, "status": "approved" },
                      "liveSizes": { "18": "https://x/u1.png" }, "extra": 1 }
        }))
        .unwrap();
        let out = shape("12345", raw);
        assert_eq!(out.badges[0].number, Some(37));
        assert_eq!(
            out.badges[0]
                .images
                .iter()
                .map(|i| i.size)
                .collect::<Vec<_>>(),
            [18, 36, 72]
        );
        assert_eq!(out.badges[1].animated_images[0].url, "https://x/s1.webp");
        assert_eq!(out.picked.as_deref(), Some("founder"));
        assert_eq!(out.shown, ["founder", "custom"]);
        assert!(out.plus.active && out.plus.shown);
        assert_eq!(out.plus.status, "approved");
    }

    #[test]
    fn unknown_user_is_empty_not_an_error() {
        let raw: RawUser = serde_json::from_value(serde_json::json!({
            "badges": [], "equipped": { "custom": true, "main": null, "shown": [] },
            "plus": { "active": false, "badge": { "status": "none" }, "live": null, "liveSizes": null }
        }))
        .unwrap();
        let out = shape("1", raw);
        assert!(out.badges.is_empty() && out.picked.is_none() && out.plus.live.is_empty());
    }

    /// A one-shot HTTP server answering `status` with `body`, for the error mapping.
    async fn answer_once(status: u16, body: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(reply.as_bytes()).await;
        });
        format!("http://{addr}/badges/v1")
    }

    #[tokio::test]
    async fn refused_pick_passes_the_message_through() {
        let url = answer_once(
            409,
            r#"{"error":"not_owned","message":"You don't have that badge."}"#,
        )
        .await;
        let deck = DeckPartner::new(DeckConfig::new(&url, "x").unwrap()).unwrap();
        match deck.pick("12345", Some("founder")).await {
            Err(DeckError::Refused(m)) => assert_eq!(m, "You don't have that badge."),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn unavailable_there_is_unreachable_here() {
        let url = answer_once(503, r#"{"error":"unavailable","message":"x"}"#).await;
        let deck = DeckPartner::new(DeckConfig::new(&url, "x").unwrap()).unwrap();
        let err = deck.user("12345").await.unwrap_err();
        assert!(matches!(err, DeckError::Unreachable(_)));
        let api: ApiError = err.into();
        assert_eq!(api.code, "unavailable");
        assert_eq!(api.message, UNREACHABLE);
    }

    #[tokio::test]
    async fn a_slow_deck_times_out() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (_sock, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let mut cfg = DeckConfig::new(&format!("http://{addr}/badges/v1"), "x").unwrap();
        cfg.timeout = Duration::from_millis(200);
        let deck = DeckPartner::new(cfg).unwrap();
        assert!(matches!(
            deck.user("1").await,
            Err(DeckError::Unreachable(_))
        ));
    }
}
