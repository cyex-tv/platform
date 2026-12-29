//! The three providers an account can import its own emotes from (ADR 0043), behind [`Fetch`] so
//! tests and the dev server answer for them. Each lookup returns only emotes the account owns
//! there, already mapped to what they become here ([`Candidate`]); everything else in the
//! provider's answer is dropped and never stored.
//!
//! - 7TV: `users.userByConnection(platform, platformId) { ownedEmotes }` on `7tv.io/v4/gql`, for
//!   every linked Twitch and Kick account. An emote counts when its `ownerId` is the 7TV user
//!   found for that connection.
//! - BTTV: `/3/cached/users/twitch/<id>`, Twitch only: the channel's own emotes (uploaded by the
//!   channel's BTTV user) and any shared rows whose uploader is the same Twitch account. Emotes the
//!   account uploaded and only shared into other channels aren't reachable without BTTV's private
//!   API, which the note says.
//! - FFZ: `/v1/user/id/<twitchId>`, then `/v1/emotes?owner=<name>&private=on` page by page; an
//!   emote counts when its `owner._id` is that FFZ user.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use cyex_tv_db::emotes::{TOO_WIDE_FOR_PERSONAL, too_wide_for_personal};
use cyex_tv_shared::model::{ApprovalState, Platform};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Provider;

/// How long one provider call may take.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// How long connecting may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
/// The biggest provider answer read (an FFZ page of 200 emotes is well under it).
pub const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;
/// FFZ pages read at most (200 emotes each): past the 1000 an import takes.
pub const FFZ_MAX_PAGES: u32 = 6;
/// What every provider call says it is.
pub const USER_AGENT: &str = "cyex.tv emote import (+https://cyex.tv; imports a user's own emotes)";

pub const SEVENTV_GQL: &str = "https://7tv.io/v4/gql";
pub const BTTV_API: &str = "https://api.betterttv.net/3";
pub const FFZ_API: &str = "https://api.frankerfacez.com/v1";

/// The hosts pictures are downloaded from; anything else is refused.
pub const IMAGE_HOSTS: &[&str] = &["cdn.7tv.app", "cdn.betterttv.net", "cdn.frankerfacez.com"];
/// The hosts lookups go to.
pub const API_HOSTS: &[&str] = &["7tv.io", "api.betterttv.net", "api.frankerfacez.com"];

/// What the BTTV source says, always.
pub const BTTV_NOTE: &str = "Only the emotes in your own BTTV channel can be found. Emotes you uploaded and only shared into other channels aren't visible to us, because BTTV doesn't offer a public way to list them.";

/// An answer from a provider.
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub body: Bytes,
}

#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum FetchError {
    /// Couldn't reach it, it timed out, or the answer was too big.
    #[error("{0}")]
    Unavailable(String),
    /// A URL outside the allowed hosts.
    #[error("refused: {0}")]
    Refused(String),
}

/// How the import reaches the providers. [`HttpFetch`] in production; [`StaticFetch`] in tests
/// and the dev server.
#[async_trait]
pub trait Fetch: Send + Sync {
    async fn get(&self, url: &str, max_bytes: usize) -> Result<Response, FetchError>;
    async fn post_json(&self, url: &str, body: &Value) -> Result<Response, FetchError>;
}

/// `https://` on one of `hosts`, no credentials, no port.
pub fn allowed(url: &str, hosts: &[&str]) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.port().is_none()
        && parsed.host_str().is_some_and(|h| hosts.contains(&h))
}

/// The real providers over HTTPS: a descriptive User-Agent, short timeouts, no redirects, only
/// the provider hosts, and answers read up to a cap.
pub struct HttpFetch {
    client: reqwest::Client,
}

impl HttpFetch {
    pub fn new() -> Result<Self, reqwest::Error> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .user_agent(USER_AGENT)
            .build()?;
        Ok(Self { client })
    }

    async fn read(resp: reqwest::Response, max_bytes: usize) -> Result<Response, FetchError> {
        let status = resp.status().as_u16();
        if resp.content_length().is_some_and(|n| n > max_bytes as u64) {
            return Err(FetchError::Unavailable("the answer is too big".into()));
        }
        let mut body = Vec::new();
        let mut resp = resp;
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|err| FetchError::Unavailable(err.to_string()))?
        {
            if body.len() + chunk.len() > max_bytes {
                return Err(FetchError::Unavailable("the answer is too big".into()));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Response {
            status,
            body: body.into(),
        })
    }
}

#[async_trait]
impl Fetch for HttpFetch {
    async fn get(&self, url: &str, max_bytes: usize) -> Result<Response, FetchError> {
        let mut hosts = IMAGE_HOSTS.to_vec();
        hosts.extend_from_slice(API_HOSTS);
        if !allowed(url, &hosts) {
            return Err(FetchError::Refused(url.to_owned()));
        }
        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|err| FetchError::Unavailable(err.to_string()))?;
        Self::read(resp, max_bytes).await
    }

    async fn post_json(&self, url: &str, body: &Value) -> Result<Response, FetchError> {
        if !allowed(url, API_HOSTS) {
            return Err(FetchError::Refused(url.to_owned()));
        }
        let resp = self
            .client
            .post(url)
            .json(body)
            .send()
            .await
            .map_err(|err| FetchError::Unavailable(err.to_string()))?;
        Self::read(resp, MAX_JSON_BYTES).await
    }
}

/// Canned answers by URL, for tests and the dev server: a GET answers by its exact URL, a POST by
/// its URL and a piece of text its body must contain (the platform ID asked for). Anything else
/// answers 404. With `offline`, every call fails as if the provider were down.
#[derive(Default)]
pub struct StaticFetch {
    pub offline: bool,
    gets: HashMap<String, Response>,
    posts: Vec<(String, String, Response)>,
    calls: std::sync::Mutex<Vec<String>>,
}

impl StaticFetch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call fails: no provider can be reached.
    pub fn offline() -> Self {
        Self {
            offline: true,
            ..Self::default()
        }
    }

    pub fn get(mut self, url: &str, status: u16, body: impl Into<Bytes>) -> Self {
        self.gets.insert(
            url.to_owned(),
            Response {
                status,
                body: body.into(),
            },
        );
        self
    }

    pub fn post(mut self, url: &str, body_contains: &str, status: u16, body: Value) -> Self {
        self.posts.push((
            url.to_owned(),
            body_contains.to_owned(),
            Response {
                status,
                body: serde_json::to_vec(&body).unwrap_or_default().into(),
            },
        ));
        self
    }

    /// The calls made so far, as `GET url` or `POST url`.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn log(&self, line: String) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(line);
        }
    }
}

fn not_found() -> Response {
    Response {
        status: 404,
        body: Bytes::from_static(br#"{"message":"not found"}"#),
    }
}

#[async_trait]
impl Fetch for StaticFetch {
    async fn get(&self, url: &str, max_bytes: usize) -> Result<Response, FetchError> {
        self.log(format!("GET {url}"));
        if self.offline {
            return Err(FetchError::Unavailable("offline".into()));
        }
        let resp = self.gets.get(url).cloned().unwrap_or_else(not_found);
        if resp.body.len() > max_bytes {
            return Err(FetchError::Unavailable("the answer is too big".into()));
        }
        Ok(resp)
    }

    async fn post_json(&self, url: &str, body: &Value) -> Result<Response, FetchError> {
        self.log(format!("POST {url}"));
        if self.offline {
            return Err(FetchError::Unavailable("offline".into()));
        }
        let text = body.to_string();
        Ok(self
            .posts
            .iter()
            .find(|(u, needle, _)| u == url && text.contains(needle.as_str()))
            .map(|(_, _, r)| r.clone())
            .unwrap_or_else(not_found))
    }
}

/// One emote the account may bring in, as it will be here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub external_id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub animated: bool,
    /// The provider's size of the picture, when it says.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Where it stands there, in plain words.
    pub origin_listing: String,
    pub origin_personal: String,
    /// What it gets here.
    pub listing: ApprovalState,
    pub personal: ApprovalState,
    /// Why personal use is decided already (a provider denial, the 3:1 rule).
    pub personal_reason: Option<String>,
    pub private: bool,
    pub zero_width: bool,
    /// Plain notes for the person importing (private, NSFW, wide, a modifier imported plain).
    pub notes: Vec<String>,
    /// A picture for the preview, on the provider's CDN.
    pub preview_url: String,
    /// The best original, downloaded at import time.
    pub image_url: String,
    /// The next best sources, tried in order when `image_url` can't be downloaded or read.
    pub fallback_urls: Vec<String>,
    /// Ticked in the preview: every emote that can come (private ones too, imported private).
    pub checked: bool,
}

impl Candidate {
    /// Applies the 3:1 rule to the size the picture turned out to have: personal use is denied
    /// for anything wider, whatever the provider decided (ADR 0043).
    pub fn apply_shape(&mut self, width: u32, height: u32) {
        if too_wide_for_personal(width, height) {
            self.personal = ApprovalState::Denied;
            self.personal_reason = Some(TOO_WIDE_FOR_PERSONAL.to_owned());
            if !self.notes.iter().any(|n| n.contains("3:1")) {
                self.notes.push(WIDE_NOTE.to_owned());
            }
        }
    }
}

impl Candidate {
    /// It was here before: whatever the provider says, a moderator decides again, so deleting an
    /// emote and importing it anew never undoes a verdict. The 3:1 rule still holds.
    pub fn starts_over(&mut self) {
        self.listing = ApprovalState::Pending;
        if self.personal_reason.as_deref() != Some(TOO_WIDE_FOR_PERSONAL) {
            self.personal = ApprovalState::Pending;
            self.personal_reason = None;
        }
    }
}

pub const WIDE_NOTE: &str =
    "Wider than 3:1, so it can't be a personal emote here. It can still go in channel sets.";

/// What a lookup found: the account's own emotes there and a note to show with them.
#[derive(Clone, Debug, Default)]
pub struct Lookup {
    pub candidates: Vec<Candidate>,
    pub note: Option<String>,
}

/// Why a provider can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupError {
    /// None of the account's linked Twitch or Kick accounts has an account there.
    NoAccount,
    /// The provider needs a platform the account hasn't linked (BTTV and FFZ: Twitch).
    NotLinked,
    /// The provider couldn't be reached or answered something we can't read.
    Unavailable,
}

/// A linked, verified platform account of the importing account.
#[derive(Clone, Debug)]
pub struct Linked {
    pub platform: Platform,
    pub platform_user_id: String,
}

/// Provider IDs go into URLs: letters and digits only.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Looks up what `linked` owns on `provider`.
pub async fn lookup(
    fetch: &dyn Fetch,
    provider: Provider,
    linked: &[Linked],
) -> Result<Lookup, LookupError> {
    match provider {
        Provider::SevenTv => seventv(fetch, linked).await,
        Provider::Bttv => bttv(fetch, twitch_of(linked)?).await,
        Provider::Ffz => ffz(fetch, twitch_of(linked)?).await,
    }
}

fn twitch_of(linked: &[Linked]) -> Result<&str, LookupError> {
    linked
        .iter()
        .find(|l| l.platform == Platform::Twitch)
        .map(|l| l.platform_user_id.as_str())
        .ok_or(LookupError::NotLinked)
}

fn parse<T: for<'de> Deserialize<'de>>(resp: &Response) -> Result<T, LookupError> {
    serde_json::from_slice(&resp.body).map_err(|err| {
        tracing::warn!(error = %err, "an import provider answered something unreadable");
        LookupError::Unavailable
    })
}

fn reached(result: Result<Response, FetchError>) -> Result<Response, LookupError> {
    match result {
        Ok(r) if r.status == 429 || r.status >= 500 => Err(LookupError::Unavailable),
        Ok(r) => Ok(r),
        Err(err) => {
            tracing::warn!(error = %err, "an import provider couldn't be reached");
            Err(LookupError::Unavailable)
        }
    }
}

// 7TV

const SEVENTV_QUERY: &str = "query($platform: Platform!, $id: String!) { users { userByConnection(platform: $platform, platformId: $id) { id connections { platform platformId } ownedEmotes { id ownerId defaultName tags imagesPending deleted flags { publicListed private nsfw defaultZeroWidth approvedPersonal deniedPersonal animated } images { url mime scale width height frameCount } } } } }";

#[derive(Deserialize)]
struct StvAnswer {
    data: Option<StvData>,
}
#[derive(Deserialize)]
struct StvData {
    users: StvUsers,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StvUsers {
    user_by_connection: Option<StvUser>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StvUser {
    id: String,
    #[serde(default)]
    connections: Vec<StvConnection>,
    #[serde(default)]
    owned_emotes: Vec<StvEmote>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StvConnection {
    platform: String,
    platform_id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StvEmote {
    id: String,
    owner_id: String,
    default_name: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    images_pending: bool,
    #[serde(default)]
    deleted: bool,
    #[serde(default)]
    flags: StvFlags,
    #[serde(default)]
    images: Vec<StvImage>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StvFlags {
    public_listed: bool,
    private: bool,
    nsfw: bool,
    default_zero_width: bool,
    approved_personal: bool,
    denied_personal: bool,
    animated: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StvImage {
    url: String,
    mime: String,
    scale: u32,
    width: u32,
    height: u32,
    #[serde(default)]
    frame_count: u32,
}

async fn seventv(fetch: &dyn Fetch, linked: &[Linked]) -> Result<Lookup, LookupError> {
    let mut found_user = false;
    let mut out: Vec<Candidate> = Vec::new();
    for l in linked {
        let platform = match l.platform {
            Platform::Twitch => "TWITCH",
            Platform::Kick => "KICK",
            // Not a channel: nothing to look up on a streaming platform.
            Platform::Discord => continue,
        };
        let body = json!({
            "query": SEVENTV_QUERY,
            "variables": { "platform": platform, "id": l.platform_user_id },
        });
        let resp = reached(fetch.post_json(SEVENTV_GQL, &body).await)?;
        if resp.status != 200 {
            return Err(LookupError::Unavailable);
        }
        let answer: StvAnswer = parse(&resp)?;
        let Some(user) = answer
            .data
            .ok_or(LookupError::Unavailable)?
            .users
            .user_by_connection
        else {
            continue;
        };
        // The user must really hold this connection.
        if !user
            .connections
            .iter()
            .any(|c| c.platform == platform && c.platform_id == l.platform_user_id)
        {
            continue;
        }
        found_user = true;
        for emote in user.owned_emotes {
            if emote.owner_id != user.id || out.iter().any(|c| c.external_id == emote.id) {
                continue;
            }
            if let Some(c) = seventv_candidate(emote) {
                out.push(c);
            }
        }
    }
    if !found_user {
        return Err(LookupError::NoAccount);
    }
    Ok(Lookup {
        candidates: out,
        note: None,
    })
}

/// The sources of a 7TV emote, best first. 7TV keeps no original: v4 `images` lists its own
/// encodes at scales 1 to 4 (GIF, WebP and AVIF for animations, `_static` PNG, WebP and AVIF
/// first frames). For an animation the 4x animated WebP is the best (8-bit alpha; its GIF has
/// 1-bit alpha, so its edges are jagged), then the 4x GIF, then the same at 3x; for a still image
/// the 4x PNG (lossless), then the 4x WebP. Their AVIF is one more re-encode, so it is never picked.
fn seventv_images(images: &[StvImage], animated: bool) -> Vec<&StvImage> {
    let pick = |scale: u32, mime: &str, moving: bool| {
        images.iter().find(|i| {
            i.scale == scale
                && i.mime == mime
                && (i.frame_count > 1) == moving
                && !(moving && i.url.contains("_static"))
        })
    };
    let order: &[(u32, &str)] = if animated {
        &[
            (4, "image/webp"),
            (4, "image/gif"),
            (3, "image/webp"),
            (3, "image/gif"),
        ]
    } else {
        &[
            (4, "image/png"),
            (4, "image/webp"),
            (3, "image/png"),
            (3, "image/webp"),
        ]
    };
    order
        .iter()
        .filter_map(|(scale, mime)| pick(*scale, mime, animated))
        .collect()
}

pub(crate) fn seventv_candidate(e: StvEmote) -> Option<Candidate> {
    if e.deleted || e.images_pending || !safe_id(&e.id) {
        return None;
    }
    let animated = e.flags.animated || e.images.iter().any(|i| i.frame_count > 1);
    let sources: Vec<&StvImage> = seventv_images(&e.images, animated)
        .into_iter()
        .filter(|i| allowed(&i.url, IMAGE_HOSTS))
        .collect();
    let (&image, rest) = sources.split_first()?;
    let fallback_urls: Vec<String> = rest.iter().map(|i| i.url.clone()).collect();
    let preview = e
        .images
        .iter()
        .find(|i| {
            i.scale == 2
                && i.mime == "image/webp"
                && (i.frame_count > 1) == animated
                && allowed(&i.url, IMAGE_HOSTS)
        })
        .map_or_else(|| image.url.clone(), |i| i.url.clone());
    let f = &e.flags;
    let mut notes = Vec::new();
    let listing = if f.public_listed && !f.nsfw {
        ApprovalState::Approved
    } else {
        ApprovalState::Pending
    };
    if f.nsfw {
        notes.push(
            "Marked NSFW on 7TV, so a moderator reviews its public listing here first.".to_owned(),
        );
    }
    if f.private {
        notes.push(
            "Private on 7TV. It comes in private, so only you can use it until you change that."
                .to_owned(),
        );
    }
    let (personal, personal_reason) = if f.denied_personal {
        (
            ApprovalState::Denied,
            Some("Denied for personal use on 7TV.".to_owned()),
        )
    } else if f.approved_personal {
        (ApprovalState::Approved, None)
    } else {
        (ApprovalState::Pending, None)
    };
    let mut c = Candidate {
        external_id: e.id,
        name: e.default_name,
        tags: e.tags,
        animated,
        width: Some(image.width),
        height: Some(image.height),
        origin_listing: if f.private {
            "Private on 7TV"
        } else if f.public_listed {
            "Listed publicly on 7TV"
        } else {
            "Not listed on 7TV"
        }
        .to_owned(),
        origin_personal: if f.denied_personal {
            "Denied for personal use on 7TV"
        } else if f.approved_personal {
            "Approved for personal use on 7TV"
        } else {
            "Not approved for personal use on 7TV"
        }
        .to_owned(),
        listing,
        personal,
        personal_reason,
        private: f.private,
        zero_width: f.default_zero_width,
        notes,
        preview_url: preview,
        image_url: image.url.clone(),
        fallback_urls,
        checked: true,
    };
    c.apply_shape(image.width, image.height);
    Some(c)
}

// BTTV

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BttvUser {
    id: String,
    #[serde(default)]
    channel_emotes: Vec<BttvEmote>,
    #[serde(default)]
    shared_emotes: Vec<BttvEmote>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BttvEmote {
    id: String,
    code: String,
    #[serde(default)]
    image_type: String,
    #[serde(default)]
    animated: bool,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    user: Option<BttvUploader>,
    width: Option<u32>,
    height: Option<u32>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BttvUploader {
    #[serde(default)]
    provider_id: Option<String>,
}

async fn bttv(fetch: &dyn Fetch, twitch_id: &str) -> Result<Lookup, LookupError> {
    let url = format!("{BTTV_API}/cached/users/twitch/{twitch_id}");
    let resp = reached(fetch.get(&url, MAX_JSON_BYTES).await)?;
    if resp.status == 404 {
        return Err(LookupError::NoAccount);
    }
    if resp.status != 200 {
        return Err(LookupError::Unavailable);
    }
    let user: BttvUser = parse(&resp)?;
    let mut out: Vec<Candidate> = Vec::new();
    let own_channel = user
        .channel_emotes
        .into_iter()
        .filter(|e| e.user_id.as_deref() == Some(user.id.as_str()));
    let own_shared = user.shared_emotes.into_iter().filter(|e| {
        e.user
            .as_ref()
            .and_then(|u| u.provider_id.as_deref())
            .is_some_and(|p| p == twitch_id)
    });
    for e in own_channel.chain(own_shared) {
        if out.iter().any(|c| c.external_id == e.id) {
            continue;
        }
        if let Some(c) = bttv_candidate(e) {
            out.push(c);
        }
    }
    Ok(Lookup {
        candidates: out,
        note: Some(BTTV_NOTE.to_owned()),
    })
}

pub(crate) fn bttv_candidate(e: BttvEmote) -> Option<Candidate> {
    if !safe_id(&e.id) {
        return None;
    }
    // `3x` with no extension is the upload as BTTV keeps it, in its own type; `3x.gif` and the
    // like are BTTV's re-encodes. The re-encode of the emote's own type is the fallback.
    let image_url = format!("https://cdn.betterttv.net/emote/{}/3x", e.id);
    let fallback_urls = match e.image_type.as_str() {
        "gif" | "png" | "webp" => vec![format!("{image_url}.{}", e.image_type)],
        _ => Vec::new(),
    };
    let mut c = Candidate {
        external_id: e.id,
        name: e.code,
        tags: Vec::new(),
        animated: e.animated,
        width: e.width,
        height: e.height,
        origin_listing: "In your BTTV channel emotes".to_owned(),
        origin_personal: "BTTV has no personal-use approval".to_owned(),
        // Nobody reviews a channel emote there before it shows: no approval to carry over.
        listing: ApprovalState::Pending,
        personal: ApprovalState::Pending,
        personal_reason: None,
        private: false,
        zero_width: false,
        notes: Vec::new(),
        preview_url: image_url.clone(),
        image_url,
        fallback_urls,
        checked: true,
    };
    if let (Some(w), Some(h)) = (e.width, e.height) {
        c.apply_shape(w, h);
    }
    Some(c)
}

// FFZ

#[derive(Deserialize)]
struct FfzUserAnswer {
    user: FfzUser,
}
#[derive(Deserialize)]
struct FfzUser {
    id: u64,
    name: String,
}
#[derive(Deserialize)]
struct FfzPage {
    #[serde(rename = "_pages", default)]
    pages: u32,
    #[serde(default)]
    emoticons: Vec<FfzEmote>,
}
#[derive(Deserialize)]
pub(crate) struct FfzEmote {
    id: u64,
    name: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default = "yes")]
    public: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    modifier: bool,
    #[serde(default)]
    modifier_flags: u64,
    #[serde(default)]
    status: i64,
    owner: Option<FfzOwner>,
    #[serde(default)]
    urls: HashMap<String, Option<String>>,
    #[serde(default)]
    animated: Option<HashMap<String, Option<String>>>,
}
#[derive(Deserialize)]
struct FfzOwner {
    #[serde(rename = "_id")]
    id: u64,
}

fn yes() -> bool {
    true
}

async fn ffz(fetch: &dyn Fetch, twitch_id: &str) -> Result<Lookup, LookupError> {
    let resp = reached(
        fetch
            .get(&format!("{FFZ_API}/user/id/{twitch_id}"), MAX_JSON_BYTES)
            .await,
    )?;
    if resp.status == 404 {
        return Err(LookupError::NoAccount);
    }
    if resp.status != 200 {
        return Err(LookupError::Unavailable);
    }
    let user = parse::<FfzUserAnswer>(&resp)?.user;
    if user.name.is_empty()
        || !user
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(LookupError::Unavailable);
    }
    let mut out: Vec<Candidate> = Vec::new();
    let mut page = 1;
    loop {
        let url = format!(
            "{FFZ_API}/emotes?owner={}&private=on&per_page=200&page={page}&sort=created-desc",
            user.name
        );
        let resp = reached(fetch.get(&url, MAX_JSON_BYTES).await)?;
        if resp.status != 200 {
            return Err(LookupError::Unavailable);
        }
        let answer: FfzPage = parse(&resp)?;
        for e in answer.emoticons {
            if e.owner.as_ref().map(|o| o.id) != Some(user.id) {
                continue;
            }
            if let Some(c) = ffz_candidate(e)
                && !out.iter().any(|o| o.external_id == c.external_id)
            {
                out.push(c);
            }
        }
        if page >= answer.pages || page >= FFZ_MAX_PAGES {
            break;
        }
        page += 1;
    }
    Ok(Lookup {
        candidates: out,
        note: None,
    })
}

/// An FFZ picture URL, made absolute (`//cdn...` happens), on the FFZ CDN only.
fn ffz_url(raw: Option<&Option<String>>) -> Option<String> {
    let raw = raw?.as_deref()?;
    let url = if raw.starts_with("//") {
        format!("https:{raw}")
    } else {
        raw.to_owned()
    };
    allowed(&url, &["cdn.frankerfacez.com"]).then_some(url)
}

pub(crate) fn ffz_candidate(e: FfzEmote) -> Option<Candidate> {
    if e.hidden {
        return None;
    }
    // An animated emote's moving picture (an animated WebP) wins over its still one at any scale:
    // FFZ only makes the scales an upload was big enough for, so `animated["4"]` can be missing
    // while `urls["4"]` (the still first frame) is there.
    let animated_at = |scale: &str| e.animated.as_ref().and_then(|a| ffz_url(a.get(scale)));
    let animated_url = animated_at("4")
        .or_else(|| animated_at("2"))
        .or_else(|| animated_at("1"));
    let static_url = ffz_url(e.urls.get("4"))
        .or_else(|| ffz_url(e.urls.get("2")))
        .or_else(|| ffz_url(e.urls.get("1")));
    let image_url = animated_url.clone().or_else(|| static_url.clone())?;
    let animated = animated_url.is_some();
    // Should the moving picture not come or not read, the still one still makes an emote.
    let mut fallback_urls: Vec<String> = Vec::new();
    for u in [animated_at("2"), animated_at("1"), static_url.clone()]
        .into_iter()
        .flatten()
    {
        if u != image_url && !fallback_urls.contains(&u) {
            fallback_urls.push(u);
        }
    }
    // The preview moves too for an animated emote (scale 2 is enough for a tile).
    let preview_url = if animated {
        animated_at("2").or_else(|| animated_url.clone())
    } else {
        static_url.clone()
    }
    .unwrap_or_else(|| image_url.clone());
    let approved = e.public && e.status == 1;
    let mut notes = Vec::new();
    if !e.public {
        notes.push(
            "Private on FFZ. It comes in private, so only you can use it until you change that."
                .to_owned(),
        );
    } else if e.status != 1 {
        notes.push(
            "Still waiting for approval on FFZ, so a moderator reviews its public listing here."
                .to_owned(),
        );
    }
    // A modifier with no effect flags lays itself over the emote before it, as a zero-width emote
    // does. Effect modifiers (flip, rainbow and the like) have no match here: plain.
    let zero_width = e.modifier && e.modifier_flags == 0;
    if e.modifier && !zero_width {
        notes.push(
            "An FFZ effect modifier. cyex.tv has no such effects, so it comes in as a plain emote."
                .to_owned(),
        );
    }
    let mut c = Candidate {
        external_id: e.id.to_string(),
        name: e.name,
        tags: Vec::new(),
        animated,
        width: e.width,
        height: e.height,
        origin_listing: if !e.public {
            "Private on FFZ"
        } else if e.status == 1 {
            "Public on FFZ"
        } else {
            "Waiting for approval on FFZ"
        }
        .to_owned(),
        origin_personal: "FFZ has no personal-use approval".to_owned(),
        listing: if approved {
            ApprovalState::Approved
        } else {
            ApprovalState::Pending
        },
        personal: ApprovalState::Pending,
        personal_reason: None,
        private: !e.public,
        zero_width,
        notes,
        preview_url,
        image_url,
        fallback_urls,
        checked: true,
    };
    if let (Some(w), Some(h)) = (e.width, e.height) {
        c.apply_shape(w, h);
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stv(flags: Value, images: Value) -> StvEmote {
        serde_json::from_value(json!({
            "id": "01HSTV0000000000000000000A", "ownerId": "u1", "defaultName": "pepeW",
            "tags": ["pepe"], "imagesPending": false, "deleted": false, "flags": flags,
            "images": images,
        }))
        .unwrap()
    }

    fn square() -> Value {
        json!([
            { "url": "https://cdn.7tv.app/emote/x/4x.png", "mime": "image/png", "scale": 4, "width": 128, "height": 128, "frameCount": 1 },
            { "url": "https://cdn.7tv.app/emote/x/4x.avif", "mime": "image/avif", "scale": 4, "width": 128, "height": 128, "frameCount": 1 },
            { "url": "https://cdn.7tv.app/emote/x/2x.webp", "mime": "image/webp", "scale": 2, "width": 64, "height": 64, "frameCount": 1 },
        ])
    }

    #[test]
    fn seventv_statuses_map_as_decided() {
        let c = seventv_candidate(stv(
            json!({ "publicListed": true, "approvedPersonal": true }),
            square(),
        ))
        .unwrap();
        assert_eq!(
            (c.listing, c.personal, c.private, c.checked),
            (
                ApprovalState::Approved,
                ApprovalState::Approved,
                false,
                true
            )
        );
        assert_eq!(c.image_url, "https://cdn.7tv.app/emote/x/4x.png");
        assert_eq!(c.preview_url, "https://cdn.7tv.app/emote/x/2x.webp");

        let c = seventv_candidate(stv(json!({}), square())).unwrap();
        assert_eq!(
            (c.listing, c.personal),
            (ApprovalState::Pending, ApprovalState::Pending)
        );
        assert_eq!(c.origin_listing, "Not listed on 7TV");

        let c = seventv_candidate(stv(
            json!({ "publicListed": true, "deniedPersonal": true }),
            square(),
        ))
        .unwrap();
        assert_eq!(c.personal, ApprovalState::Denied);
        assert_eq!(
            c.personal_reason.as_deref(),
            Some("Denied for personal use on 7TV.")
        );

        let c = seventv_candidate(stv(
            json!({ "private": true, "publicListed": true }),
            square(),
        ))
        .unwrap();
        assert!(c.private && c.checked);

        let c = seventv_candidate(stv(
            json!({ "publicListed": true, "nsfw": true, "approvedPersonal": true }),
            square(),
        ))
        .unwrap();
        assert_eq!(c.listing, ApprovalState::Pending);

        let c = seventv_candidate(stv(json!({ "defaultZeroWidth": true }), square())).unwrap();
        assert!(c.zero_width);
    }

    #[test]
    fn seventv_leaves_out_what_cant_come() {
        let mut e = stv(json!({}), square());
        e.deleted = true;
        assert!(seventv_candidate(e).is_none());
        let mut e = stv(json!({}), square());
        e.images_pending = true;
        assert!(seventv_candidate(e).is_none());
        assert!(seventv_candidate(stv(json!({}), json!([]))).is_none());
        // Only avif at scale 4: nothing we decode.
        assert!(seventv_candidate(stv(json!({}), json!([{ "url": "https://cdn.7tv.app/emote/x/4x.avif", "mime": "image/avif", "scale": 4, "width": 128, "height": 128, "frameCount": 1 }]))).is_none());
        // A picture somewhere else.
        assert!(seventv_candidate(stv(json!({}), json!([{ "url": "https://evil.example/4x.png", "mime": "image/png", "scale": 4, "width": 128, "height": 128, "frameCount": 1 }]))).is_none());
    }

    #[test]
    fn seventv_picks_the_animated_original() {
        let c = seventv_candidate(stv(
            json!({ "animated": true }),
            json!([
                { "url": "https://cdn.7tv.app/emote/x/4x_static.png", "mime": "image/png", "scale": 4, "width": 128, "height": 128, "frameCount": 1 },
                { "url": "https://cdn.7tv.app/emote/x/4x.gif", "mime": "image/gif", "scale": 4, "width": 128, "height": 128, "frameCount": 12 },
                { "url": "https://cdn.7tv.app/emote/x/4x.webp", "mime": "image/webp", "scale": 4, "width": 128, "height": 128, "frameCount": 12 },
            ]),
        ))
        .unwrap();
        assert!(c.animated);
        assert_eq!(c.image_url, "https://cdn.7tv.app/emote/x/4x.webp");
        // The GIF (1-bit alpha) only when the WebP can't be read; never the still PNG or an AVIF.
        assert_eq!(c.fallback_urls, ["https://cdn.7tv.app/emote/x/4x.gif"]);

        // A still emote: the lossless PNG first, the WebP after it, never the AVIF.
        let c = seventv_candidate(stv(
            json!({}),
            json!([
                { "url": "https://cdn.7tv.app/emote/x/4x.avif", "mime": "image/avif", "scale": 4, "width": 128, "height": 128, "frameCount": 1 },
                { "url": "https://cdn.7tv.app/emote/x/4x.webp", "mime": "image/webp", "scale": 4, "width": 128, "height": 128, "frameCount": 1 },
                { "url": "https://cdn.7tv.app/emote/x/4x.png", "mime": "image/png", "scale": 4, "width": 128, "height": 128, "frameCount": 1 },
            ]),
        ))
        .unwrap();
        assert_eq!(c.image_url, "https://cdn.7tv.app/emote/x/4x.png");
        assert_eq!(c.fallback_urls, ["https://cdn.7tv.app/emote/x/4x.webp"]);
    }

    #[test]
    fn wide_emotes_are_never_personal() {
        let wide = json!([{ "url": "https://cdn.7tv.app/emote/x/4x.png", "mime": "image/png", "scale": 4, "width": 512, "height": 128, "frameCount": 1 }]);
        let c = seventv_candidate(stv(
            json!({ "publicListed": true, "approvedPersonal": true }),
            wide,
        ))
        .unwrap();
        assert_eq!(c.listing, ApprovalState::Approved);
        assert_eq!(c.personal, ApprovalState::Denied);
        assert_eq!(c.personal_reason.as_deref(), Some(TOO_WIDE_FOR_PERSONAL));
        assert!(c.notes.iter().any(|n| n.contains("3:1")));
        // Exactly 3:1 is fine.
        let three = json!([{ "url": "https://cdn.7tv.app/emote/x/4x.png", "mime": "image/png", "scale": 4, "width": 384, "height": 128, "frameCount": 1 }]);
        let c = seventv_candidate(stv(json!({ "approvedPersonal": true }), three)).unwrap();
        assert_eq!(c.personal, ApprovalState::Approved);
    }

    #[test]
    fn bttv_channel_emotes_wait_for_both_reviews() {
        let e: BttvEmote = serde_json::from_value(json!({ "id": "5f1b0186cf6d2144653d2970", "code": "catJAM", "imageType": "gif", "animated": true, "userId": "b1" })).unwrap();
        let c = bttv_candidate(e).unwrap();
        assert_eq!(
            (c.listing, c.personal),
            (ApprovalState::Pending, ApprovalState::Pending)
        );
        // The upload as BTTV keeps it (no extension), then BTTV's own GIF of it.
        assert_eq!(
            c.image_url,
            "https://cdn.betterttv.net/emote/5f1b0186cf6d2144653d2970/3x"
        );
        assert_eq!(
            c.fallback_urls,
            ["https://cdn.betterttv.net/emote/5f1b0186cf6d2144653d2970/3x.gif"]
        );
        assert!(c.animated && c.checked && !c.private);
    }

    #[test]
    fn ffz_statuses_map_as_decided() {
        let base = |extra: Value| -> FfzEmote {
            let mut v = json!({
                "id": 12345, "name": "OMEGALUL", "width": 32, "height": 32, "public": true,
                "hidden": false, "modifier": false, "modifier_flags": 0, "status": 1,
                "owner": { "_id": 9 }, "urls": { "1": "https://cdn.frankerfacez.com/emote/12345/1", "4": "https://cdn.frankerfacez.com/emote/12345/4" },
            });
            for (k, val) in extra.as_object().unwrap() {
                v[k] = val.clone();
            }
            serde_json::from_value(v).unwrap()
        };
        let c = ffz_candidate(base(json!({}))).unwrap();
        assert_eq!(
            (c.listing, c.personal, c.private),
            (ApprovalState::Approved, ApprovalState::Pending, false)
        );
        assert_eq!(c.image_url, "https://cdn.frankerfacez.com/emote/12345/4");
        let c = ffz_candidate(base(json!({ "public": false }))).unwrap();
        assert!(c.private && c.checked);
        assert_eq!(c.listing, ApprovalState::Pending);
        let c = ffz_candidate(base(json!({ "status": 0 }))).unwrap();
        assert_eq!(c.listing, ApprovalState::Pending);
        assert!(ffz_candidate(base(json!({ "hidden": true }))).is_none());
        let c = ffz_candidate(base(json!({ "modifier": true }))).unwrap();
        assert!(c.zero_width);
        let c = ffz_candidate(base(json!({ "modifier": true, "modifier_flags": 2 }))).unwrap();
        assert!(!c.zero_width && c.notes.iter().any(|n| n.contains("modifier")));
        let c = ffz_candidate(base(
            json!({ "animated": { "4": "https://cdn.frankerfacez.com/emote/12345/animated/4" } }),
        ))
        .unwrap();
        assert!(c.animated);
        assert_eq!(
            c.image_url,
            "https://cdn.frankerfacez.com/emote/12345/animated/4"
        );
        let c = ffz_candidate(base(json!({ "width": 100, "height": 32 }))).unwrap();
        assert_eq!(c.personal, ApprovalState::Denied);
    }

    /// An animated FFZ emote as `/v1/emotes` sends it (catJAM's shape): it comes in as its
    /// animated WebP, and the preview moves too.
    #[test]
    fn ffz_animated_emotes_come_in_animated() {
        let e: FfzEmote = serde_json::from_value(json!({
            "id": 720564, "name": "catJAM", "height": 28, "width": 28, "public": true, "hidden": false,
            "modifier": false, "modifier_flags": 0, "offset": null, "margins": null, "css": null,
            "owner": { "_id": 739296, "name": "zonianmidian", "display_name": "ZonianMidian" }, "artist": null,
            "urls": { "1": "https://cdn.frankerfacez.com/emote/720564/1", "2": "https://cdn.frankerfacez.com/emote/720564/2", "4": "https://cdn.frankerfacez.com/emote/720564/4" },
            "animated": { "1": "https://cdn.frankerfacez.com/emote/720564/animated/1", "2": "https://cdn.frankerfacez.com/emote/720564/animated/2", "4": "https://cdn.frankerfacez.com/emote/720564/animated/4" },
            "status": 1, "usage_count": 1512,
        }))
        .unwrap();
        let c = ffz_candidate(e).unwrap();
        assert!(c.animated);
        assert_eq!(
            c.image_url,
            "https://cdn.frankerfacez.com/emote/720564/animated/4"
        );
        assert_eq!(
            c.fallback_urls[0],
            "https://cdn.frankerfacez.com/emote/720564/animated/2"
        );
        assert_eq!(
            c.fallback_urls.last().unwrap(),
            "https://cdn.frankerfacez.com/emote/720564/4"
        );
        assert_eq!(
            c.preview_url,
            "https://cdn.frankerfacez.com/emote/720564/animated/2"
        );

        // Uploaded small: only scale 1 moves, and that beats the still scale 4.
        let e: FfzEmote = serde_json::from_value(json!({
            "id": 5, "name": "tiny", "public": true, "status": 1, "owner": { "_id": 9 },
            "urls": { "1": "//cdn.frankerfacez.com/emote/5/1", "4": "//cdn.frankerfacez.com/emote/5/4" },
            "animated": { "1": "//cdn.frankerfacez.com/emote/5/animated/1", "2": null, "4": null },
        }))
        .unwrap();
        let c = ffz_candidate(e).unwrap();
        assert!(c.animated);
        assert_eq!(
            c.image_url,
            "https://cdn.frankerfacez.com/emote/5/animated/1"
        );
        assert_eq!(
            c.preview_url,
            "https://cdn.frankerfacez.com/emote/5/animated/1"
        );

        // Still emotes send `animated: null`.
        let e: FfzEmote = serde_json::from_value(json!({
            "id": 6, "name": "still", "public": false, "status": 1, "owner": { "_id": 9 },
            "urls": { "1": "https://cdn.frankerfacez.com/emote/6/1" }, "animated": null,
        }))
        .unwrap();
        let c = ffz_candidate(e).unwrap();
        assert!(!c.animated && c.private && c.checked);
        assert_eq!(c.image_url, "https://cdn.frankerfacez.com/emote/6/1");
    }

    #[test]
    fn only_provider_hosts_are_allowed() {
        assert!(allowed("https://cdn.7tv.app/emote/a/4x.webp", IMAGE_HOSTS));
        assert!(!allowed("http://cdn.7tv.app/emote/a/4x.webp", IMAGE_HOSTS));
        assert!(!allowed("https://cdn.7tv.app.evil.example/a", IMAGE_HOSTS));
        assert!(!allowed("https://user@cdn.7tv.app/a", IMAGE_HOSTS));
        assert!(!allowed("https://cdn.7tv.app:8443/a", IMAGE_HOSTS));
        assert!(!allowed("https://169.254.169.254/latest", IMAGE_HOSTS));
        assert!(safe_id("01HSTV0000000000000000000A") && !safe_id("../x") && !safe_id(""));
    }
}
