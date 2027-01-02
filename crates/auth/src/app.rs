//! App sign-in (ADR 0021): how a desktop app such as cyex deck gets an `app` session.
//!
//! OAuth 2.0 authorization code flow with PKCE (RFC 7636, S256 only) for public clients, with a
//! loopback redirect as RFC 8252 describes it:
//!
//! 1. The app opens `GET /v1/auth/app/authorize` in the browser. The client and the loopback
//!    `redirect_uri` are checked here; nothing is redirected to an address that fails.
//! 2. The browser lands on the site's consent page, signing in with Twitch or Kick first if needed.
//! 3. Allow (or Deny) posts to `/v1/auth/app/consent` with the site cookie. The answer is where to
//!    send the browser: the loopback address with a one-time `code` (or `error=access_denied`).
//! 4. The app trades the code and its verifier at `POST /v1/auth/app/token` for an access token
//!    (1 hour) and a refresh token (60 days, rotated on every use).
//!
//! A refresh token presented twice is taken as stolen: the whole session is signed out (reuse
//! detection, RFC 9700 4.14.2). A code presented twice signs out the session it gave.
//!
//! Clients are built in (cyex deck, in [`CLIENTS`]) or registered by developers (ADR 0083, the
//! `developer_apps` table); [`find_client`] looks in that order. A registered app may also sign
//! in with the device authorization grant (RFC 8628): the app gets a device code and a short user
//! code, the person enters the user code on cyex.tv/activate and allows it there, and the app
//! polls the token endpoint until the answer is in. Both flows end in the same `app` session.

use chrono::Duration;
use cyex_tv_db::app_auth::{self, DeviceStatus, NewAuthCode, NewDeviceGrant};
use cyex_tv_db::{developer_apps, sessions};
use sqlx::{Connection, PgConnection, PgPool};
use url::Url;

use crate::error::AuthError;
use crate::flow::Auth;
use crate::session::{Caller, Via};
use crate::tokens;

/// What an app may do once signed in. Shown on the consent page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub id: &'static str,
    /// For the consent page: "cyex deck wants to: …".
    pub description: &'static str,
    /// The GraphQL mutations the scope allows.
    pub mutations: &'static [&'static str],
    /// The GraphQL queries it allows on top of those every app may run ([`APP_QUERIES`]): among
    /// them the ones that list sets of accounts the person edits, private sets included.
    pub queries: &'static [&'static str],
    /// Whether developer apps (ADR 0083) may have it. The others are for built-in apps only.
    pub offered: bool,
}

pub const SCOPE_SET_EMOTES: Scope = Scope {
    id: "sets.emotes",
    description: "Manage emotes in sets you can edit",
    mutations: &["addSetEmote", "updateSetEmote", "removeSetEmote"],
    queries: &["editorSets", "channelEditableSets"],
    offered: true,
};

/// Picking a channel's active set and nothing else of its settings: a mutation of its own, since
/// scopes go by mutation name and `updateChannelSettings` changes the rest too.
pub const SCOPE_ACTIVE_SET: Scope = Scope {
    id: "channels.active_set",
    description: "Choose which set is active in channels you manage",
    mutations: &["setActiveSet"],
    queries: &[
        "editorSets",
        "channelEditableSets",
        "channelActivatableSets",
    ],
    offered: true,
};

/// Asking whether someone else may edit emotes in a channel, so a chat bot can let a channel's
/// editors use its commands (ADR 0090). Reads only.
pub const SCOPE_EDITORS_READ: Scope = Scope {
    id: "editors.read",
    description: "See what editors may do in channels you manage",
    mutations: &[],
    queries: &["channelEditAccess"],
    offered: true,
};

pub const SCOPE_COSMETICS: Scope = Scope {
    id: "cosmetics.select",
    description: "Choose your cosmetics",
    mutations: &["selectCosmetics"],
    queries: &[],
    offered: true,
};

/// The account's favorite emotes and nothing else (ADR 0122).
pub const SCOPE_FAVORITES: Scope = Scope {
    id: "emotes.favorites",
    description: "See and change your favorite emotes",
    mutations: &["changeFavoriteEmotes"],
    queries: &["myFavoriteEmotes"],
    offered: false,
};

/// Every scope there is. Developer apps (ADR 0083) choose theirs from [`offered_scopes`].
pub const SCOPES: &[Scope] = &[
    SCOPE_SET_EMOTES,
    SCOPE_ACTIVE_SET,
    SCOPE_EDITORS_READ,
    SCOPE_COSMETICS,
    SCOPE_FAVORITES,
];

/// The scope with this id.
pub fn scope(id: &str) -> Option<&'static Scope> {
    SCOPES.iter().find(|s| s.id == id)
}

/// The scopes a developer app may have, in the consent page's order.
pub fn offered_scopes() -> impl Iterator<Item = &'static Scope> {
    SCOPES.iter().filter(|s| s.offered)
}

/// The scope with this id, if a developer app may have it.
pub fn offered_scope(id: &str) -> Option<&'static Scope> {
    scope(id).filter(|s| s.offered)
}

/// A built-in app, registered in code. Public clients only: there is no secret, PKCE stands in
/// for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppClient {
    pub id: &'static str,
    pub name: &'static str,
    /// Paths allowed on the loopback redirect. Any port is allowed (RFC 8252 7.3).
    pub redirect_paths: &'static [&'static str],
    pub scopes: &'static [Scope],
    /// Whether it may sign in with a device code (RFC 8628, ADR 0083).
    pub device: bool,
    /// Its sessions run what its scopes name and nothing else: none of what every other app may
    /// do ([`APP_QUERIES`], `User` fields, the REST routes; ADR 0122).
    pub only_scopes: bool,
}

/// The cyex deck desktop app. It runs a loopback listener already, so it has no use for the
/// device flow, and it stays off until it needs one.
pub const DECK: AppClient = AppClient {
    id: "cyex-deck",
    name: "cyex deck",
    redirect_paths: &["/callback"],
    scopes: &[SCOPE_SET_EMOTES, SCOPE_COSMETICS],
    device: false,
    only_scopes: false,
};

/// The cyex.tv browser extension (ADR 0122): favorites on the account, by device code only.
pub const EXTENSION: AppClient = AppClient {
    id: "cyextv-extension",
    name: "cyex.tv extension",
    redirect_paths: &[],
    scopes: &[SCOPE_FAVORITES],
    device: true,
    only_scopes: true,
};

/// Every built-in app. New ones are added here, in code, with an ADR note; everyone else
/// registers theirs on the website (ADR 0083).
pub const CLIENTS: &[AppClient] = &[DECK, EXTENSION];

/// The built-in app with this id.
pub fn client(id: &str) -> Option<&'static AppClient> {
    CLIENTS.iter().find(|c| c.id == id)
}

/// A registered app's `client_id` starts with this, then 20 base32 characters.
pub const CLIENT_ID_PREFIX: &str = "cyex_app_";

/// The base32 alphabet of client IDs (RFC 4648, lower case).
const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// A new `client_id` for a registered app: the prefix and 20 random base32 characters (100 bits).
pub fn new_client_id() -> String {
    let mut bytes = [0u8; 20];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    let tail: String = bytes
        .iter()
        .map(|b| char::from(BASE32[usize::from(b & 31)]))
        .collect();
    format!("{CLIENT_ID_PREFIX}{tail}")
}

/// Whether `raw` has the shape of a registered app's `client_id`, so junk skips the lookup.
pub fn is_registered_id(raw: &str) -> bool {
    raw.strip_prefix(CLIENT_ID_PREFIX)
        .is_some_and(|tail| tail.len() == 20 && tail.bytes().all(|b| BASE32.contains(&b)))
}

/// An app as the flows see it, built in or registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub name: String,
    /// Built into cyex.tv (cyex deck); `false` for an app a developer registered.
    pub built_in: bool,
    /// The registered app's owner, as they go by on cyex.tv. `None` for a built-in.
    pub owner_name: Option<String>,
    pub description: Option<String>,
    pub homepage: Option<String>,
    /// Paths allowed on the loopback redirect; empty when that flow is off.
    pub redirect_paths: Vec<String>,
    /// Registered https redirects (a website's sign-in), as [`https_redirect`] wrote them;
    /// matched exactly. Built-ins have none.
    pub redirect_uris: Vec<String>,
    pub scopes: Vec<&'static Scope>,
    /// Whether it may sign in with a device code.
    pub device: bool,
    /// Its sessions run what its scopes name and nothing else ([`AppClient::only_scopes`]).
    pub only_scopes: bool,
}

impl Client {
    /// How long an access token of this app lives. One that reaches so little is refreshed once a
    /// day: a browser that sleeps and wakes would otherwise refresh at every start.
    pub fn access_ttl(&self) -> Duration {
        if self.only_scopes {
            Duration::hours(24)
        } else {
            access_ttl()
        }
    }
}

impl From<&AppClient> for Client {
    fn from(c: &AppClient) -> Self {
        Self {
            id: c.id.to_owned(),
            name: c.name.to_owned(),
            built_in: true,
            owner_name: None,
            description: None,
            homepage: None,
            redirect_paths: c.redirect_paths.iter().map(|&p| p.to_owned()).collect(),
            redirect_uris: Vec::new(),
            scopes: c.scopes.iter().collect(),
            device: c.device,
            only_scopes: c.only_scopes,
        }
    }
}

impl From<developer_apps::LiveApp> for Client {
    fn from(live: developer_apps::LiveApp) -> Self {
        let app = live.app;
        Self {
            id: app.client_id,
            name: app.name,
            built_in: false,
            owner_name: live.owner_name,
            description: app.description,
            homepage: app.homepage,
            redirect_paths: app.redirect_path.into_iter().collect(),
            redirect_uris: app.redirect_uris,
            // A scope that no longer exists or isn't for developer apps is dropped.
            scopes: app
                .scopes
                .iter()
                .filter_map(|id| offered_scope(id))
                .collect(),
            device: app.device_sign_in,
            only_scopes: false,
        }
    }
}

/// The client for an id: the built-ins first, then the registered apps whose owner is neither
/// deleted nor blocked. `None` for anything else, so a blocked developer's app stops at once.
pub async fn find_client(
    conn: &mut PgConnection,
    id: &str,
) -> Result<Option<Client>, cyex_tv_db::DbError> {
    if let Some(c) = client(id) {
        return Ok(Some(c.into()));
    }
    if !is_registered_id(id) {
        return Ok(None);
    }
    Ok(developer_apps::find_live(conn, id).await?.map(Into::into))
}

/// Whether an app session holding `scopes` may run the mutation `field`.
pub fn allows_mutation(scopes: &[String], field: &str) -> bool {
    scopes
        .iter()
        .filter_map(|id| scope(id))
        .any(|s| s.mutations.contains(&field))
}

/// What an app session may do: the scopes the person allowed (`stored`; `None` is all of them),
/// cut down to the client's scopes of now, so taking a scope off an app takes it off its sessions.
pub fn granted(client: &Client, stored: Option<&[String]>) -> Vec<String> {
    client
        .scopes
        .iter()
        .filter(|s| stored.is_none_or(|ids| ids.iter().any(|id| id == s.id)))
        .map(|s| s.id.to_owned())
        .collect()
}

/// What a person allows: the scopes their page showed (`shown`), cut down to what the app and this
/// request (`asked`) have now. A registered app's scopes can change while the page is open, so for
/// one the page must say what it showed, and for an app held to its scopes too.
fn allowed(
    client: &Client,
    shown: Option<&[String]>,
    asked: Option<&[String]>,
) -> Result<Vec<String>, AppAuthError> {
    let needed = !client.built_in || client.only_scopes;
    if shown.map_or(needed, |ids| ids.len() > SCOPES.len()) {
        return Err(AppAuthError::InvalidRequest(
            "Reload the page and try again.",
        ));
    }
    Ok(granted(client, asked)
        .into_iter()
        .filter(|id| shown.is_none_or(|ids| ids.contains(id)))
        .collect())
}

/// The GraphQL queries any app session may run (ADR 0021): public reads and the caller's own sets,
/// emotes, channels and cosmetics. A scope can add its own ([`Scope::queries`]). Everything else,
/// every staff read among it, answers `insufficient_scope`. Checked per resolved top-level field,
/// so aliases and fragments change nothing.
pub const APP_QUERIES: &[&str] = &[
    // Public reads.
    "channel",
    "channelByLogin",
    "set",
    "setEmotes",
    "accountSets",
    "globalSet",
    "emote",
    "searchEmotes",
    "emoteTrending",
    "searchAccounts",
    "quickSearch",
    "accountProfile",
    "accountCosmetics",
    "account",
    "emoteChannels",
    "personalSet",
    "personalSets",
    "chatterEmoteSets",
    "event",
    "accountEventSets",
    "cosmetics",
    "userCosmetics",
    "activeAnnouncement",
    // The user graph (ADR 0087): each `User` field is checked against the query it stands for.
    "user",
    "userByConnection",
    // The caller's own.
    "me",
    "mySets",
    "myEmotes",
    "myChannels",
    "myEditableChannels",
    "editorOf",
    "editorChannels",
    "myCosmetics",
    "hiddenEmotes",
    "hiddenCreators",
];

/// Whether an app session holding `scopes` may run the query `field`. `__typename` and the other
/// introspection fields are always fine.
pub fn allows_query(scopes: &[String], field: &str) -> bool {
    APP_QUERIES.contains(&field) || names_query(scopes, field)
}

/// Whether `scopes` themselves name the query `field` (or it is introspection).
fn names_query(scopes: &[String], field: &str) -> bool {
    field.starts_with("__")
        || scopes
            .iter()
            .filter_map(|id| scope(id))
            .any(|s| s.queries.contains(&field))
}

/// Whether this app session may run the query `field`: [`allows_query`], or for an app held to its
/// scopes ([`AppClient::only_scopes`]) only what they name.
pub fn may_query(caller: &Caller, field: &str) -> bool {
    if caller.only_scopes {
        names_query(&caller.app_scopes, field)
    } else {
        allows_query(&caller.app_scopes, field)
    }
}

/// Whether the caller may read which private sets the person edits for others: anyone but an app
/// without a scope for sets (ADR 0021).
pub fn reads_edited_sets(caller: &Caller) -> bool {
    caller.app_client.is_none() || may_query(caller, "editorSets")
}

/// Scopes, space-separated, as the token answer's `scope`.
pub fn scope_string(scopes: &[String]) -> String {
    scopes.join(" ")
}

/// How long an access token lives, unless the app says otherwise ([`Client::access_ttl`]).
pub fn access_ttl() -> Duration {
    Duration::hours(1)
}

/// How long a refresh token lives; every refresh starts the window again.
pub fn refresh_ttl() -> Duration {
    Duration::days(60)
}

/// How long a code may wait for its exchange.
pub fn code_ttl() -> Duration {
    Duration::minutes(2)
}

/// How long a device code (RFC 8628) waits for someone to allow it.
pub fn device_ttl() -> Duration {
    Duration::minutes(10)
}

/// The seconds a device waits between polls at first; each `slow_down` adds [`SLOW_DOWN_SECS`].
pub const DEVICE_INTERVAL_SECS: i32 = 5;
/// What a `slow_down` adds to the device's interval (RFC 8628 3.5).
pub const SLOW_DOWN_SECS: i32 = 5;
/// The longest interval a device is told to keep.
pub const DEVICE_INTERVAL_MAX: i32 = 60;

/// Wrong user codes one account may enter in [`code_miss_window`] before /activate stops
/// looking codes up for it: 10 tries leave a guess at a live code next to no chance.
pub const CODE_MISSES_MAX: i64 = 10;

pub fn code_miss_window() -> Duration {
    Duration::minutes(10)
}

/// The letters of a user code: consonants only, so no word is spelled and nothing reads as a
/// digit (RFC 8628 6.1).
pub const USER_CODE_ALPHABET: &[u8; 20] = b"BCDFGHJKLMNPQRSTVWXZ";
/// Letters in a user code: 20^8 is about 2^34.6 codes, against at most a few thousand live ones.
pub const USER_CODE_LEN: usize = 8;

/// A new user code, normalised (upper case, no dash). Uniform: bytes of 240 and up are thrown
/// away rather than folded in, which would favour the first letters.
pub fn new_user_code() -> String {
    let mut out = String::with_capacity(USER_CODE_LEN);
    while out.len() < USER_CODE_LEN {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).expect("the OS random source is available");
        for b in bytes {
            if b < 240 && out.len() < USER_CODE_LEN {
                out.push(char::from(USER_CODE_ALPHABET[usize::from(b % 20)]));
            }
        }
    }
    out
}

/// A user code as people type it (any case, with or without the dash or spaces) in its stored
/// form, or `None` when it can't be one.
pub fn normalize_user_code(raw: &str) -> Option<String> {
    if raw.len() > 32 {
        return None;
    }
    let code: String = raw
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (code.len() == USER_CODE_LEN && code.bytes().all(|b| USER_CODE_ALPHABET.contains(&b)))
        .then_some(code)
}

/// `BCDFGHJK` as shown: `BCDF-GHJK`.
pub fn format_user_code(code: &str) -> String {
    match (code.get(..4), code.get(4..)) {
        (Some(a), Some(b)) => format!("{a}-{b}"),
        _ => code.to_owned(),
    }
}

/// The grant type of the device flow (RFC 8628 3.4).
pub const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// The scopes a device asks for: a space-separated subset of the client's (RFC 6749 3.3), or all
/// of them when it names none. `None` when it names one the client doesn't have.
pub fn requested_scopes(client: &Client, raw: Option<&str>) -> Option<Vec<String>> {
    let asked: Vec<&str> = raw.unwrap_or_default().split_whitespace().collect();
    if asked.is_empty() {
        return Some(client.scopes.iter().map(|s| s.id.to_owned()).collect());
    }
    if asked.len() > SCOPES.len()
        || !asked
            .iter()
            .all(|id| client.scopes.iter().any(|s| s.id == *id))
    {
        return None;
    }
    // In the client's order, each once.
    Some(
        client
            .scopes
            .iter()
            .filter(|s| asked.contains(&s.id))
            .map(|s| s.id.to_owned())
            .collect(),
    )
}

/// Used refresh tokens are remembered this long, to notice a replay: as long as one lives, so an
/// app that stayed closed for weeks still finds out that a copy was used meanwhile.
pub fn keep_used_refresh() -> Duration {
    refresh_ttl()
}

/// The longest `state` taken.
pub const STATE_MAX: usize = 512;

/// Why an app sign-in step failed. The token, device and revoke endpoints answer with the OAuth
/// error code (`error`); the authorize, consent and activate steps with the API's usual body.
#[derive(Debug, thiserror::Error)]
pub enum AppAuthError {
    #[error("unknown client")]
    UnknownClient,
    #[error("bad redirect_uri")]
    BadRedirectUri,
    #[error("{0}")]
    InvalidRequest(&'static str),
    #[error("invalid grant")]
    InvalidGrant,
    #[error("unsupported grant type")]
    UnsupportedGrantType,
    #[error("only the site session may consent")]
    NeedsSiteSession,
    /// The client may not use this flow (device sign-in is off for it).
    #[error("unauthorized client")]
    UnauthorizedClient,
    /// A `scope` the client doesn't have.
    #[error("invalid scope")]
    InvalidScope,
    /// Device flow: nobody has answered yet (RFC 8628 3.5).
    #[error("authorization pending")]
    AuthorizationPending,
    /// Device flow: polled sooner than the interval; the interval grew by 5 seconds.
    #[error("slow down")]
    SlowDown,
    /// Device flow: the person denied it.
    #[error("access denied")]
    AccessDenied,
    /// Device flow: the device code ran out before anyone answered.
    #[error("expired token")]
    ExpiredToken,
    /// /activate: no pending code like that (unknown, expired, answered or used read the same).
    #[error("device code invalid")]
    DeviceCodeInvalid,
    /// /activate: too many wrong codes from this account lately.
    #[error("too many code attempts")]
    TooManyCodeAttempts,
    #[error(transparent)]
    Auth(#[from] AuthError),
}

impl From<cyex_tv_db::DbError> for AppAuthError {
    fn from(err: cyex_tv_db::DbError) -> Self {
        Self::Auth(err.into())
    }
}

impl From<sqlx::Error> for AppAuthError {
    fn from(err: sqlx::Error) -> Self {
        Self::Auth(err.into())
    }
}

impl AppAuthError {
    /// The OAuth error code (RFC 6749 5.2, RFC 8628 3.5).
    pub fn oauth_code(&self) -> &'static str {
        match self {
            Self::UnknownClient => "invalid_client",
            Self::BadRedirectUri
            | Self::InvalidRequest(_)
            | Self::NeedsSiteSession
            | Self::DeviceCodeInvalid
            | Self::TooManyCodeAttempts => "invalid_request",
            Self::InvalidGrant => "invalid_grant",
            Self::UnsupportedGrantType => "unsupported_grant_type",
            Self::UnauthorizedClient => "unauthorized_client",
            Self::InvalidScope => "invalid_scope",
            Self::AuthorizationPending => "authorization_pending",
            Self::SlowDown => "slow_down",
            Self::AccessDenied => "access_denied",
            Self::ExpiredToken => "expired_token",
            Self::Auth(AuthError::Db(_)) => "server_error",
            Self::Auth(_) => "invalid_grant",
        }
    }

    /// The API's own code, for the authorize, consent and activate steps.
    pub fn api_code(&self) -> &'static str {
        match self {
            Self::UnknownClient => "unknown_client",
            Self::BadRedirectUri => "bad_redirect_uri",
            Self::InvalidRequest(_) => "bad_request",
            Self::InvalidGrant => "invalid_grant",
            Self::UnsupportedGrantType => "unsupported_grant_type",
            Self::NeedsSiteSession => "signed_out",
            Self::UnauthorizedClient => "unauthorized_client",
            Self::InvalidScope => "invalid_scope",
            Self::AuthorizationPending => "authorization_pending",
            Self::SlowDown => "slow_down",
            Self::AccessDenied => "access_denied",
            Self::ExpiredToken => "expired_token",
            Self::DeviceCodeInvalid => "device_code_invalid",
            Self::TooManyCodeAttempts => "too_many_code_attempts",
            Self::Auth(err) => err.code(),
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::UnknownClient => "Unknown client_id.".to_owned(),
            Self::BadRedirectUri => "redirect_uri must be http://127.0.0.1:<port><path> or \
                                     http://[::1]:<port><path> with the app's registered path, \
                                     or exactly one of the app's registered https redirects."
                .to_owned(),
            Self::InvalidRequest(why) => (*why).to_owned(),
            Self::InvalidGrant => "Authorization code, device code or refresh token is invalid, \
                                   expired, or already used."
                .to_owned(),
            Self::UnsupportedGrantType => "grant_type must be authorization_code, refresh_token \
                                           or urn:ietf:params:oauth:grant-type:device_code."
                .to_owned(),
            Self::NeedsSiteSession => "Sign in on cyex.tv to allow an app.".to_owned(),
            Self::UnauthorizedClient => "This app can't sign in with a device code.".to_owned(),
            Self::InvalidScope => "scope must be some of the app's scopes.".to_owned(),
            Self::AuthorizationPending => {
                "Waiting for the code to be entered on cyex.tv.".to_owned()
            }
            Self::SlowDown => "Polling too fast. Wait 5 more seconds between requests.".to_owned(),
            Self::AccessDenied => "The sign-in was denied.".to_owned(),
            Self::ExpiredToken => "The device code expired. Start again.".to_owned(),
            Self::DeviceCodeInvalid => {
                "That code is expired or already used. Get a new code from the app.".to_owned()
            }
            Self::TooManyCodeAttempts => {
                "Too many wrong codes. Wait 10 minutes and try again.".to_owned()
            }
            Self::Auth(err) => err.message().to_owned(),
        }
    }
}

/// The longest https redirect a developer app may register.
pub const REDIRECT_URI_MAX: usize = 300;

/// An https redirect a developer app may register (a website's sign-in, ADR 0083), in the form it
/// is stored and compared in: `https://`, a domain name (no IP literal, no `localhost`: loopback
/// has its own rule), no user info, no fragment. A query is allowed and becomes part of the exact
/// match. `None` when `raw` can't be one.
pub fn https_redirect(raw: &str) -> Option<Url> {
    if raw.len() > REDIRECT_URI_MAX {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    let host = match url.host()? {
        url::Host::Domain(host) => host.to_ascii_lowercase(),
        url::Host::Ipv4(_) | url::Host::Ipv6(_) => return None,
    };
    let local = host == "localhost" || host.ends_with(".localhost") || !host.contains('.');
    (url.scheme() == "https"
        && !local
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

/// Checks a redirect against the client:
/// - loopback (RFC 8252): `http`, the host `127.0.0.1` or `[::1]` (RFC 8252 8.3 advises against
///   `localhost`), any port, a registered path, and no user info, query or fragment;
/// - or one of a developer app's registered https redirects, the same string once both are
///   parsed: no wildcards, no prefix match, a trailing slash or a subdomain is another redirect.
pub fn check_redirect(client: &Client, raw: &str) -> Result<Url, AppAuthError> {
    if raw.len() > 512 {
        return Err(AppAuthError::BadRedirectUri);
    }
    let url = Url::parse(raw).map_err(|_| AppAuthError::BadRedirectUri)?;
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip == std::net::Ipv4Addr::LOCALHOST,
        Some(url::Host::Ipv6(ip)) => ip == std::net::Ipv6Addr::LOCALHOST,
        _ => false,
    };
    let loopback_ok = url.scheme() == "http"
        && loopback
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && client.redirect_paths.iter().any(|p| p == url.path());
    let https_ok = !client.redirect_uris.is_empty()
        && https_redirect(raw)
            .is_some_and(|u| client.redirect_uris.iter().any(|r| r == u.as_str()));
    if loopback_ok || https_ok {
        Ok(url)
    } else {
        Err(AppAuthError::BadRedirectUri)
    }
}

/// The redirect as the code was bound to it: parsed, so the exchange compares the same form the
/// consent step stored.
fn same_redirect(presented: Option<&str>, stored: &str) -> bool {
    presented
        .and_then(|r| Url::parse(r).ok())
        .is_some_and(|u| u.as_str() == stored)
}

/// An S256 challenge: 43 base64url characters (a sha256).
fn is_challenge(raw: &str) -> bool {
    raw.len() == 43
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A PKCE verifier (RFC 7636 4.1): 43 to 128 of `[A-Za-z0-9-._~]`.
fn is_verifier(raw: &str) -> bool {
    (43..=128).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// What `/v1/auth/app/authorize` and the consent step read.
#[derive(Clone, Debug, Default)]
pub struct AuthorizeRequest<'a> {
    pub response_type: Option<&'a str>,
    pub client_id: Option<&'a str>,
    pub redirect_uri: Option<&'a str>,
    pub code_challenge: Option<&'a str>,
    pub code_challenge_method: Option<&'a str>,
    pub state: Option<&'a str>,
}

/// A request that passed the checks.
#[derive(Clone, Debug)]
pub struct Checked {
    pub client: Client,
    pub redirect: Url,
    pub code_challenge: String,
    pub state: String,
}

/// What `authorize` answers.
#[derive(Debug)]
pub enum Authorize {
    /// On to the site's consent page.
    Consent(String),
    /// Back to the app with an OAuth error (the redirect itself was fine).
    Back(String),
}

/// `redirect` with the given query pairs.
fn back_to(redirect: &Url, pairs: &[(&str, &str)]) -> String {
    let mut url = redirect.clone();
    {
        let mut q = url.query_pairs_mut();
        for (k, v) in pairs {
            q.append_pair(k, v);
        }
    }
    url.to_string()
}

/// The rest, once the redirect is known to be safe.
fn the_rest(req: &AuthorizeRequest<'_>) -> Result<(String, String), &'static str> {
    if req.response_type.is_some_and(|t| t != "code") {
        return Err("response_type must be code.");
    }
    if req.code_challenge_method != Some("S256") {
        return Err("code_challenge_method must be S256.");
    }
    let challenge = req
        .code_challenge
        .filter(|c| is_challenge(c))
        .ok_or("code_challenge must be the S256 challenge (43 base64url characters).")?;
    let state = req
        .state
        .filter(|s| !s.is_empty() && s.len() <= STATE_MAX)
        .ok_or("state is required (1 to 512 characters).")?;
    Ok((challenge.to_owned(), state.to_owned()))
}

/// Checks the whole request for `client` (the one `req.client_id` names, looked up by the
/// caller; `None` when there is none). The client and redirect come first: when they fail,
/// nothing may be sent to the redirect. `Err(Ok(location))` is an OAuth error to send back.
pub fn check(
    client: Option<Client>,
    req: &AuthorizeRequest<'_>,
) -> Result<Checked, Result<String, AppAuthError>> {
    let client = client
        .filter(|c| req.client_id == Some(c.id.as_str()))
        .ok_or(Err(AppAuthError::UnknownClient))?;
    let redirect = check_redirect(&client, req.redirect_uri.unwrap_or_default()).map_err(Err)?;
    match the_rest(req) {
        Ok((code_challenge, state)) => Ok(Checked {
            client,
            redirect,
            code_challenge,
            state,
        }),
        Err(why) => {
            let mut pairs = vec![("error", "invalid_request"), ("error_description", why)];
            if let Some(state) = req.state.filter(|s| s.len() <= STATE_MAX) {
                pairs.push(("state", state));
            }
            Err(Ok(back_to(&redirect, &pairs)))
        }
    }
}

/// The token endpoint's form (RFC 6749 4.1.3 and 6, RFC 8628 3.4).
#[derive(Clone, Debug, Default)]
pub struct TokenRequest<'a> {
    pub grant_type: Option<&'a str>,
    pub client_id: Option<&'a str>,
    pub code: Option<&'a str>,
    pub code_verifier: Option<&'a str>,
    pub redirect_uri: Option<&'a str>,
    pub refresh_token: Option<&'a str>,
    pub device_code: Option<&'a str>,
    /// The app's `User-Agent`, kept with the session.
    pub user_agent: Option<&'a str>,
}

/// A successful token answer (RFC 6749 5.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub access_token: String,
    /// Seconds.
    pub expires_in: i64,
    pub refresh_token: String,
    pub scope: String,
    /// The session's public ID, as `mySessions` lists it.
    pub session_id: uuid::Uuid,
}

/// The device authorization answer (RFC 8628 3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceAuthorization {
    pub device_code: String,
    /// As shown: `BCDF-GHJK`.
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: String,
    /// Seconds.
    pub expires_in: i64,
    /// Seconds between polls.
    pub interval: i32,
}

/// What /activate shows before Allow or Deny.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevicePrompt {
    /// As shown: `BCDF-GHJK`.
    pub user_code: String,
    pub client: Client,
    /// What the device asked for (some or all of the client's scopes).
    pub scopes: Vec<&'static Scope>,
}

/// Only the website's own cookie session may allow an app, never an app or console token.
fn site_caller(caller: Option<&Caller>) -> Result<&Caller, AppAuthError> {
    match caller {
        Some(c) if c.via == Via::Cookie && c.app_client.is_none() => Ok(c),
        _ => Err(AppAuthError::NeedsSiteSession),
    }
}

/// The caller's session looked up again in the transaction that answers for it: the request may
/// have begun before the person signed out. Its public ID, kept with what it allows.
async fn still_signed_in(
    tx: &mut PgConnection,
    caller: &Caller,
) -> Result<uuid::Uuid, AppAuthError> {
    sessions::lock_live(tx, caller.account_id, &caller.token_hash)
        .await?
        .ok_or(AppAuthError::NeedsSiteSession)
}

impl Auth {
    /// Step 1: where to send the browser.
    pub async fn app_authorize(
        &self,
        db: &PgPool,
        req: &AuthorizeRequest<'_>,
    ) -> Result<Authorize, AppAuthError> {
        let found = match req.client_id {
            Some(id) => find_client(&mut *db.acquire().await?, id).await?,
            None => None,
        };
        match check(found, req) {
            Ok(checked) => {
                let mut url = self.config().site_url.clone();
                url.set_path("/authorize");
                url.query_pairs_mut()
                    .append_pair("client_id", &checked.client.id)
                    .append_pair("redirect_uri", checked.redirect.as_str())
                    .append_pair("code_challenge", &checked.code_challenge)
                    .append_pair("code_challenge_method", "S256")
                    .append_pair("state", &checked.state);
                Ok(Authorize::Consent(url.to_string()))
            }
            // Nobody has seen or allowed anything yet, so a registered website is not a place to
            // send them: anyone can register one, and the link starts on our address.
            Err(Ok(location)) if location.starts_with("https:") => {
                Err(AppAuthError::InvalidRequest(
                    "This sign-in link is incomplete. Go back to the app and try again.",
                ))
            }
            Err(Ok(location)) => Ok(Authorize::Back(location)),
            Err(Err(err)) => Err(err),
        }
    }

    /// Step 3: the signed-in user allows or denies. Only the site cookie may answer, never an app
    /// token. `shown` is the scopes the page listed: only those are given, whatever the developer
    /// changed since ([`allowed`]). Returns where to send the browser.
    pub async fn app_consent(
        &self,
        db: &PgPool,
        caller: Option<&Caller>,
        req: &AuthorizeRequest<'_>,
        shown: Option<&[String]>,
        allow: bool,
    ) -> Result<String, AppAuthError> {
        let caller = site_caller(caller)?;
        let mut conn = db.acquire().await?;
        let found = match req.client_id {
            Some(id) => find_client(&mut conn, id).await?,
            None => None,
        };
        let checked = match check(found, req) {
            Ok(checked) => checked,
            Err(Ok(location)) => return Ok(location),
            Err(Err(err)) => return Err(err),
        };
        if !allow {
            return Ok(back_to(
                &checked.redirect,
                &[("error", "access_denied"), ("state", &checked.state)],
            ));
        }
        let scopes = allowed(&checked.client, shown, None)?;
        let code = tokens::random_token();
        let mut tx = conn.begin().await?;
        let approved_by = still_signed_in(&mut tx, caller).await?;
        app_auth::create_code(
            &mut tx,
            &tokens::hash(&code),
            &NewAuthCode {
                client_id: &checked.client.id,
                account_id: caller.account_id,
                approved_by,
                redirect_uri: checked.redirect.as_str(),
                code_challenge: &checked.code_challenge,
                scopes: &scopes,
                ttl: code_ttl(),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(back_to(
            &checked.redirect,
            &[("code", &code), ("state", &checked.state)],
        ))
    }

    /// Step 4, every refresh after it, and the device flow's polls.
    pub async fn app_token(
        &self,
        db: &PgPool,
        req: &TokenRequest<'_>,
    ) -> Result<Tokens, AppAuthError> {
        let client = match req.client_id {
            Some(id) => find_client(&mut *db.acquire().await?, id).await?,
            None => None,
        }
        .ok_or(AppAuthError::UnknownClient)?;
        match req.grant_type {
            Some("authorization_code") => self.exchange_code(db, &client, req).await,
            Some("refresh_token") => self.refresh(db, &client, req).await,
            Some(DEVICE_GRANT) => self.device_token(db, &client, req).await,
            Some(_) => Err(AppAuthError::UnsupportedGrantType),
            None => Err(AppAuthError::InvalidRequest("grant_type is required.")),
        }
    }

    /// A new app session with its first refresh token, inside the caller's transaction.
    async fn new_session(
        &self,
        tx: &mut PgConnection,
        client: &Client,
        account_id: uuid::Uuid,
        scopes: Vec<String>,
        user_agent: Option<&str>,
    ) -> Result<Tokens, AppAuthError> {
        // Always kept for a registered app, so a scope its developer adds later has to be asked
        // for, and so for one held to its scopes. Another built-in app's session follows the app
        // unless less was allowed.
        let stored = (!client.built_in || client.only_scopes || scopes != granted(client, None))
            .then_some(scopes.as_slice());
        let access = tokens::random_token();
        let refresh = tokens::random_token();
        let session = app_auth::create_session_scoped(
            tx,
            &tokens::hash(&access),
            account_id,
            &client.id,
            client.access_ttl(),
            refresh_ttl(),
            user_agent,
            stored,
        )
        .await?;
        app_auth::create_refresh(tx, &tokens::hash(&refresh), session.id).await?;
        Ok(Tokens {
            access_token: access,
            expires_in: client.access_ttl().num_seconds(),
            refresh_token: refresh,
            scope: scope_string(&scopes),
            session_id: session.id,
        })
    }

    async fn exchange_code(
        &self,
        db: &PgPool,
        client: &Client,
        req: &TokenRequest<'_>,
    ) -> Result<Tokens, AppAuthError> {
        let code = req
            .code
            .filter(|c| tokens::is_well_formed(c))
            .ok_or(AppAuthError::InvalidGrant)?;
        let verifier = req
            .code_verifier
            .ok_or(AppAuthError::InvalidRequest("code_verifier is required."))?;
        if !is_verifier(verifier) {
            return Err(AppAuthError::InvalidGrant);
        }
        let hash = tokens::hash(code);
        let mut conn = db.acquire().await?;
        let mut tx = conn.begin().await?;
        let Some(account) = app_auth::account_of_code(&mut tx, &hash).await? else {
            return Err(AppAuthError::InvalidGrant);
        };
        let live = sessions::lock_account(&mut tx, account).await?;
        let Some(stored) = app_auth::lock_code(&mut tx, &hash).await? else {
            return Err(AppAuthError::InvalidGrant);
        };
        if stored.used_at.is_some() {
            // A replayed code: whatever it gave is signed out (RFC 6749 4.1.2).
            if let Some(session) = stored.session_id {
                app_auth::delete_session(&mut tx, session).await?;
            }
            tx.commit().await?;
            return Err(AppAuthError::InvalidGrant);
        }
        // Signing out the session that allowed it takes the code back.
        let fits = live
            && stored.approver_live
            && stored.client_id == client.id
            && stored.expires_at > chrono::Utc::now()
            && same_redirect(req.redirect_uri, &stored.redirect_uri)
            && tokens::pkce_challenge(verifier) == stored.code_challenge;
        if !fits {
            // One try per code: a wrong verifier burns it.
            app_auth::use_code(&mut tx, &hash, None).await?;
            tx.commit().await?;
            return Err(AppAuthError::InvalidGrant);
        }
        let tokens = self
            .new_session(
                &mut tx,
                client,
                stored.account_id,
                granted(client, stored.scopes.as_deref()),
                req.user_agent,
            )
            .await?;
        app_auth::use_code(&mut tx, &hash, Some(tokens.session_id)).await?;
        tx.commit().await?;
        Ok(tokens)
    }

    async fn refresh(
        &self,
        db: &PgPool,
        client: &Client,
        req: &TokenRequest<'_>,
    ) -> Result<Tokens, AppAuthError> {
        let presented = req
            .refresh_token
            .filter(|t| tokens::is_well_formed(t))
            .ok_or(AppAuthError::InvalidGrant)?;
        let hash = tokens::hash(presented);
        let mut conn = db.acquire().await?;
        let mut tx = conn.begin().await?;
        let Some(stored) = app_auth::lock_refresh(&mut tx, &hash).await? else {
            return Err(AppAuthError::InvalidGrant);
        };
        if stored.used_at.is_some() {
            // Reuse: someone holds an old token. Sign the whole session out.
            let ended = app_auth::delete_session(&mut tx, stored.session_id).await?;
            tx.commit().await?;
            if ended {
                tracing::warn!(
                    client = client.id,
                    "refresh token reused; session signed out"
                );
            }
            return Err(AppAuthError::InvalidGrant);
        }
        if stored.client_id.as_deref() != Some(client.id.as_str()) {
            return Err(AppAuthError::InvalidGrant);
        }
        let scopes = developer_apps::session_scopes(&mut tx, stored.session_id)
            .await?
            .flatten();
        let access = tokens::random_token();
        let refresh = tokens::random_token();
        let Some(session) = app_auth::rotate_session(
            &mut tx,
            stored.session_id,
            &tokens::hash(&access),
            client.access_ttl(),
            refresh_ttl(),
        )
        .await?
        else {
            return Err(AppAuthError::InvalidGrant);
        };
        app_auth::use_refresh(&mut tx, &hash, session.id, keep_used_refresh()).await?;
        app_auth::create_refresh(&mut tx, &tokens::hash(&refresh), session.id).await?;
        tx.commit().await?;
        Ok(Tokens {
            access_token: access,
            expires_in: client.access_ttl().num_seconds(),
            refresh_token: refresh,
            scope: scope_string(&granted(client, scopes.as_deref())),
            session_id: session.id,
        })
    }

    /// RFC 8628 3.1: a device asks to sign in. Answers the codes; the device code is kept as its
    /// sha256 and the user code as the sha256 of its normalised form, never as text.
    pub async fn app_device(
        &self,
        db: &PgPool,
        client_id: Option<&str>,
        scope: Option<&str>,
    ) -> Result<DeviceAuthorization, AppAuthError> {
        let mut conn = db.acquire().await?;
        let client = match client_id {
            Some(id) => find_client(&mut conn, id).await?,
            None => None,
        }
        .ok_or(AppAuthError::UnknownClient)?;
        if !client.device {
            return Err(AppAuthError::UnauthorizedClient);
        }
        let scopes = requested_scopes(&client, scope).ok_or(AppAuthError::InvalidScope)?;
        let device_code = tokens::random_token();
        // A user code already in use (even an expired one not yet cleared) is drawn again; with
        // 20^8 codes a second draw is already next to never needed.
        for _ in 0..5 {
            let user_code = new_user_code();
            let made = app_auth::create_device_grant(
                &mut conn,
                &tokens::hash(&device_code),
                &tokens::hash(&user_code),
                &NewDeviceGrant {
                    client_id: &client.id,
                    scopes: &scopes,
                    interval_secs: DEVICE_INTERVAL_SECS,
                    ttl: device_ttl(),
                },
            )
            .await?;
            if made {
                let shown = format_user_code(&user_code);
                let mut uri = self.config().site_url.clone();
                uri.set_path("/activate");
                let verification_uri = uri.to_string();
                uri.query_pairs_mut().append_pair("code", &shown);
                return Ok(DeviceAuthorization {
                    device_code,
                    user_code: shown,
                    verification_uri,
                    verification_uri_complete: uri.to_string(),
                    expires_in: device_ttl().num_seconds(),
                    interval: DEVICE_INTERVAL_SECS,
                });
            }
        }
        Err(sqlx::Error::Protocol("no free user code".into()).into())
    }

    /// RFC 8628 3.4 and 3.5: a device polls. Pending answers `authorization_pending`, or
    /// `slow_down` (and 5 more seconds on its interval) when it came sooner than its interval.
    /// An allowed grant turns into a session once; a used one presented again signs that session
    /// out, as a replayed code does.
    async fn device_token(
        &self,
        db: &PgPool,
        client: &Client,
        req: &TokenRequest<'_>,
    ) -> Result<Tokens, AppAuthError> {
        if !client.device {
            return Err(AppAuthError::UnauthorizedClient);
        }
        let code = req
            .device_code
            .filter(|c| tokens::is_well_formed(c))
            .ok_or(AppAuthError::InvalidGrant)?;
        let hash = tokens::hash(code);
        let mut conn = db.acquire().await?;
        let mut tx = conn.begin().await?;
        let answered = app_auth::account_of_grant(&mut tx, &hash).await?;
        let live = match answered {
            Some(account) => sessions::lock_account(&mut tx, account).await?,
            None => false,
        };
        let Some(grant) = app_auth::lock_device_grant(&mut tx, &hash).await? else {
            return Err(AppAuthError::InvalidGrant);
        };
        if grant.client_id != client.id {
            return Err(AppAuthError::InvalidGrant);
        }
        let now = chrono::Utc::now();
        match grant.status {
            DeviceStatus::Used => {
                if let Some(session) = grant.session_id {
                    app_auth::delete_session(&mut tx, session).await?;
                }
                tx.commit().await?;
                Err(AppAuthError::InvalidGrant)
            }
            _ if grant.expires_at <= now => Err(AppAuthError::ExpiredToken),
            DeviceStatus::Denied => {
                app_auth::use_device_grant(&mut tx, &hash, None).await?;
                tx.commit().await?;
                Err(AppAuthError::AccessDenied)
            }
            DeviceStatus::Pending => {
                let soon = grant
                    .polled_at
                    .is_some_and(|at| now - at < Duration::seconds(i64::from(grant.interval_secs)));
                let interval = if soon {
                    (grant.interval_secs + SLOW_DOWN_SECS).min(DEVICE_INTERVAL_MAX)
                } else {
                    grant.interval_secs
                };
                app_auth::poll_device_grant(&mut tx, &hash, interval).await?;
                tx.commit().await?;
                Err(if soon {
                    AppAuthError::SlowDown
                } else {
                    AppAuthError::AuthorizationPending
                })
            }
            DeviceStatus::Approved => {
                let account = grant.account_id.ok_or(AppAuthError::InvalidGrant)?;
                if answered != Some(account) {
                    // Answered a moment ago, so its account isn't locked: the next poll takes it.
                    return Err(AppAuthError::AuthorizationPending);
                }
                // Signing out the session that allowed it takes the grant back.
                if !live || !grant.approver_live {
                    app_auth::use_device_grant(&mut tx, &hash, None).await?;
                    tx.commit().await?;
                    return Err(AppAuthError::InvalidGrant);
                }
                // What was asked for, cut down to what the app may still ask for.
                let scopes = granted(client, Some(&grant.scopes));
                let tokens = self
                    .new_session(&mut tx, client, account, scopes, req.user_agent)
                    .await?;
                app_auth::use_device_grant(&mut tx, &hash, Some(tokens.session_id)).await?;
                tx.commit().await?;
                Ok(tokens)
            }
        }
    }

    /// Refuses an account that entered too many wrong codes lately, before any lookup.
    async fn code_attempts_left(
        &self,
        conn: &mut PgConnection,
        account_id: uuid::Uuid,
    ) -> Result<(), AppAuthError> {
        if app_auth::code_misses(conn, account_id, code_miss_window()).await? >= CODE_MISSES_MAX {
            return Err(AppAuthError::TooManyCodeAttempts);
        }
        Ok(())
    }

    /// A pending grant and its live, device-enabled client for a user code; a miss is counted.
    async fn pending_grant(
        &self,
        conn: &mut PgConnection,
        account_id: uuid::Uuid,
        user_code: &str,
        lock: bool,
    ) -> Result<(app_auth::DeviceGrant, Client), AppAuthError> {
        let hash = tokens::hash(user_code);
        let found = match app_auth::pending_by_user_code(conn, &hash, lock).await? {
            Some(grant) => find_client(conn, &grant.client_id)
                .await?
                .filter(|c| c.device)
                .map(|c| (grant, c)),
            None => None,
        };
        match found {
            Some(found) => Ok(found),
            None => {
                app_auth::add_code_miss(conn, account_id, code_miss_window()).await?;
                Err(AppAuthError::DeviceCodeInvalid)
            }
        }
    }

    /// /activate: the app and scopes behind a user code, for the person to look at. Site cookie
    /// only. Unknown, expired, answered and used codes all answer `device_code_invalid`, and each
    /// counts against the account's [`CODE_MISSES_MAX`].
    pub async fn app_device_lookup(
        &self,
        db: &PgPool,
        caller: Option<&Caller>,
        raw_code: &str,
    ) -> Result<DevicePrompt, AppAuthError> {
        let caller = site_caller(caller)?;
        let code = normalize_user_code(raw_code).ok_or(AppAuthError::InvalidRequest(
            "Enter the 8-letter code the app shows, such as BCDF-GHJK.",
        ))?;
        let mut conn = db.acquire().await?;
        self.code_attempts_left(&mut conn, caller.account_id)
            .await?;
        let (grant, client) = self
            .pending_grant(&mut conn, caller.account_id, &code, false)
            .await?;
        let scopes = granted(&client, Some(&grant.scopes))
            .iter()
            .filter_map(|id| scope(id))
            .collect();
        Ok(DevicePrompt {
            user_code: format_user_code(&code),
            client,
            scopes,
        })
    }

    /// /activate: Allow or Deny. Site cookie only (never an app token), checked again from the
    /// code up. `shown` as for [`Self::app_consent`]. Answers the app, for the done state.
    pub async fn app_device_answer(
        &self,
        db: &PgPool,
        caller: Option<&Caller>,
        raw_code: &str,
        shown: Option<&[String]>,
        allow: bool,
    ) -> Result<Client, AppAuthError> {
        let caller = site_caller(caller)?;
        let code = normalize_user_code(raw_code).ok_or(AppAuthError::InvalidRequest(
            "Enter the 8-letter code the app shows, such as BCDF-GHJK.",
        ))?;
        let mut conn = db.acquire().await?;
        self.code_attempts_left(&mut conn, caller.account_id)
            .await?;
        let mut tx = conn.begin().await?;
        let session = still_signed_in(&mut tx, caller).await?;
        let found = self
            .pending_grant(&mut tx, caller.account_id, &code, true)
            .await;
        let (grant, client) = match found {
            Ok(found) => found,
            Err(err) => {
                // Keep the counted miss.
                tx.commit().await?;
                return Err(err);
            }
        };
        let scopes = if allow {
            allowed(&client, shown, Some(&grant.scopes))?
        } else {
            grant.scopes
        };
        if !app_auth::answer_device_grant(
            &mut tx,
            &tokens::hash(&code),
            caller.account_id,
            session,
            &scopes,
            allow,
        )
        .await?
        {
            return Err(AppAuthError::DeviceCodeInvalid);
        }
        tx.commit().await?;
        Ok(client)
    }

    /// RFC 7009: signs out the app session an access or refresh token belongs to. Unknown tokens
    /// are fine (the answer is the same), so this tells nobody whether a token existed.
    pub async fn app_revoke(&self, db: &PgPool, token: &str) -> Result<(), AppAuthError> {
        if !tokens::is_well_formed(token) {
            return Ok(());
        }
        let hash = tokens::hash(token);
        let mut conn = db.acquire().await?;
        let session = match app_auth::session_of_refresh(&mut conn, &hash).await? {
            Some(id) => Some(id),
            None => app_auth::session_of_access(&mut conn, &hash).await?,
        };
        if let Some(id) = session {
            // Signing a session out rotates the account's console token too (ADR 0029), but for an
            // app held to its scopes. One that is signed out already ends nothing more.
            let mut tx = sqlx::Connection::begin(&mut *conn).await?;
            let held = app_auth::client_of_session(&mut tx, id)
                .await?
                .is_some_and(|c| client(&c).is_some_and(|c| c.only_scopes));
            if app_auth::delete_session(&mut tx, id).await? && !held {
                sessions::end_console_of_session(&mut tx, id).await?;
            }
            tx.commit().await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> Client {
        (&DECK).into()
    }

    fn registered(paths: &[&str], scopes: &[&'static Scope], device: bool) -> Client {
        Client {
            id: "cyex_app_abcdefghijklmnopqrst".to_owned(),
            name: "Other app".to_owned(),
            built_in: false,
            owner_name: Some("someone".to_owned()),
            description: None,
            homepage: None,
            redirect_paths: paths.iter().map(|&p| p.to_owned()).collect(),
            redirect_uris: vec!["https://susgee.dev/cyex/callback?from=cyex".to_owned()],
            scopes: scopes.to_vec(),
            device,
            only_scopes: false,
        }
    }

    fn all(c: &Client) -> Vec<String> {
        granted(c, None)
    }

    #[test]
    fn the_deck_is_registered() {
        let deck = client("cyex-deck").unwrap();
        assert_eq!(deck.name, "cyex deck");
        assert_eq!(
            scope_string(&all(&deck.into())),
            "sets.emotes cosmetics.select"
        );
        assert!(client("other").is_none());
    }

    #[test]
    fn the_deck_uses_its_loopback_listener() {
        assert!(!client("cyex-deck").unwrap().device);
    }

    #[test]
    fn client_ids_have_their_shape() {
        let a = new_client_id();
        let b = new_client_id();
        assert_ne!(a, b);
        assert!(a.starts_with(CLIENT_ID_PREFIX) && a.len() == CLIENT_ID_PREFIX.len() + 20);
        assert!(is_registered_id(&a));
        assert!(!is_registered_id("cyex-deck"));
        assert!(!is_registered_id("cyex_app_ABCDEFGHIJKLMNOPQRST"));
        assert!(!is_registered_id("cyex_app_abcdefghijklmnopqrs1"));
        assert!(!is_registered_id("cyex_app_short"));
    }

    #[test]
    fn only_loopback_redirects_pass() {
        let deck = deck();
        for ok in [
            "http://127.0.0.1:53682/callback",
            "http://127.0.0.1/callback",
            "http://[::1]:8080/callback",
        ] {
            assert!(check_redirect(&deck, ok).is_ok(), "{ok}");
        }
        for bad in [
            "https://127.0.0.1:5000/callback",
            "http://localhost:5000/callback",
            "http://127.0.0.2:5000/callback",
            "http://evil.example/callback",
            "http://127.0.0.1.evil.example/callback",
            "http://127.0.0.1:5000/other",
            "http://127.0.0.1:5000/callback?x=1",
            "http://127.0.0.1:5000/callback#x",
            "http://user@127.0.0.1:5000/callback",
            "cyexdeck://callback",
            "",
        ] {
            assert!(check_redirect(&deck, bad).is_err(), "{bad}");
        }
        // A registered app's own path, under the same loopback rules; none at all without one.
        let app = registered(&["/oauth/done"], &[&SCOPE_COSMETICS], true);
        assert!(check_redirect(&app, "http://127.0.0.1:7000/oauth/done").is_ok());
        assert!(check_redirect(&app, "http://127.0.0.1:7000/callback").is_err());
        assert!(check_redirect(&app, "http://localhost:7000/oauth/done").is_err());
        let device_only = registered(&[], &[&SCOPE_COSMETICS], true);
        assert!(check_redirect(&device_only, "http://127.0.0.1:7000/callback").is_err());
    }

    #[test]
    fn https_redirects_match_exactly() {
        let app = registered(&[], &[&SCOPE_COSMETICS], true);
        assert!(check_redirect(&app, "https://susgee.dev/cyex/callback?from=cyex").is_ok());
        // The same once parsed: the host's case and the default port change nothing.
        assert!(check_redirect(&app, "https://SUSGEE.dev:443/cyex/callback?from=cyex").is_ok());
        for near in [
            "https://susgee.dev/cyex/callback/?from=cyex",
            "https://susgee.dev/cyex/callback",
            "https://susgee.dev/cyex/callback?from=cyex&x=1",
            "https://susgee.dev/cyex/other?from=cyex",
            "https://evil.dev/cyex/callback?from=cyex",
            "https://www.susgee.dev/cyex/callback?from=cyex",
            "https://susgee.dev.evil.dev/cyex/callback?from=cyex",
            "http://susgee.dev/cyex/callback?from=cyex",
            "https://susgee.dev:8443/cyex/callback?from=cyex",
            "https://susgee.dev/cyex/callback?from=cyex#x",
            "https://user@susgee.dev/cyex/callback?from=cyex",
        ] {
            assert!(check_redirect(&app, near).is_err(), "{near}");
        }
        // The deck has none.
        assert!(check_redirect(&deck(), "https://susgee.dev/cyex/callback?from=cyex").is_err());
        // The code is bound to the redirect it was made for.
        let stored = "https://susgee.dev/cyex/callback?from=cyex";
        assert!(same_redirect(Some(stored), stored));
        assert!(!same_redirect(
            Some("https://susgee.dev/cyex/callback/?from=cyex"),
            stored
        ));
        assert!(!same_redirect(None, stored));
    }

    #[test]
    fn https_redirects_that_may_be_registered() {
        for ok in [
            "https://susgee.dev/cyex/callback",
            "https://bot.example.com/cb?state_in=query",
            "https://example.com",
        ] {
            assert!(https_redirect(ok).is_some(), "{ok}");
        }
        for bad in [
            "http://example.com/cb",
            "https://127.0.0.1/cb",
            "https://[::1]/cb",
            "https://localhost/cb",
            "https://app.localhost/cb",
            "https://intranet/cb",
            "https://user:pw@example.com/cb",
            "https://example.com/cb#frag",
            "myapp://callback",
            "",
        ] {
            assert!(https_redirect(bad).is_none(), "{bad}");
        }
        assert!(https_redirect(&format!("https://example.com/{}", "a".repeat(300))).is_none());
    }

    #[test]
    fn scopes_allow_their_mutations_only() {
        let both = all(&deck());
        for m in [
            "addSetEmote",
            "updateSetEmote",
            "removeSetEmote",
            "selectCosmetics",
        ] {
            assert!(allows_mutation(&both, m), "{m}");
        }
        for m in ["deleteSet", "revokeSession", "deleteAccount", "createSet"] {
            assert!(!allows_mutation(&both, m), "{m}");
        }
        // cyex deck doesn't have the active set; the scope brings that and no other setting.
        assert!(!allows_mutation(&both, "setActiveSet"));
        let active = vec!["channels.active_set".to_owned()];
        assert!(allows_mutation(&active, "setActiveSet"));
        for m in ["updateChannelSettings", "addSetEmote", "addSetSchedule"] {
            assert!(!allows_mutation(&active, m), "{m}");
        }
        let cosmetics = vec!["cosmetics.select".to_owned()];
        assert!(allows_mutation(&cosmetics, "selectCosmetics"));
        assert!(!allows_mutation(&cosmetics, "addSetEmote"));
        assert!(!allows_mutation(&[], "selectCosmetics"));
        assert!(!allows_mutation(&["made.up".to_owned()], "addSetEmote"));
    }

    #[test]
    fn granted_scopes_follow_the_app() {
        let app = registered(&[], &[&SCOPE_COSMETICS], true);
        // All of the app's scopes, never one it lost since.
        assert_eq!(all(&app), vec!["cosmetics.select"]);
        let stored = vec!["sets.emotes".to_owned(), "cosmetics.select".to_owned()];
        assert_eq!(granted(&app, Some(&stored)), vec!["cosmetics.select"]);
        // Fewer than all stay fewer.
        let deck = deck();
        let one = vec!["cosmetics.select".to_owned()];
        assert_eq!(granted(&deck, Some(&one)), vec!["cosmetics.select"]);
    }

    #[test]
    fn only_what_the_page_showed_is_allowed() {
        let app = registered(&[], &[&SCOPE_SET_EMOTES, &SCOPE_COSMETICS], true);
        let shown = vec!["cosmetics.select".to_owned()];
        // The developer added sets.emotes while the page was open.
        assert_eq!(allowed(&app, Some(&shown), None).unwrap(), shown);
        assert_eq!(
            allowed(&app, Some(&shown), Some(&all(&app))).unwrap(),
            shown
        );
        // Never more than the request asked for or the app has.
        let wide = vec!["cosmetics.select".to_owned(), "sets.emotes".to_owned()];
        assert_eq!(allowed(&app, Some(&wide), Some(&shown)).unwrap(), shown);
        assert!(allowed(&app, Some(&[]), None).unwrap().is_empty());
        // A registered app's page must say; cyex deck's scopes are fixed.
        assert!(allowed(&app, None, None).is_err());
        assert_eq!(allowed(&deck(), None, None).unwrap(), all(&deck()));
    }

    #[test]
    fn requested_scopes_are_a_subset() {
        let deck = deck();
        let too_many = vec!["cosmetics.select"; SCOPES.len() + 1].join(" ");
        assert_eq!(
            requested_scopes(&deck, None).unwrap(),
            vec!["sets.emotes", "cosmetics.select"]
        );
        assert_eq!(
            requested_scopes(&deck, Some("  ")).unwrap(),
            vec!["sets.emotes", "cosmetics.select"]
        );
        assert_eq!(
            requested_scopes(&deck, Some(&too_many)),
            None,
            "a list longer than the scopes there are is refused"
        );
        assert_eq!(
            requested_scopes(&deck, Some("cosmetics.select")).unwrap(),
            vec!["cosmetics.select"]
        );
        let app = registered(&[], &[&SCOPE_COSMETICS], true);
        assert_eq!(requested_scopes(&app, Some("sets.emotes")), None);
        assert_eq!(requested_scopes(&app, Some("made.up")), None);
    }

    #[test]
    fn app_sessions_run_listed_queries_only() {
        let every: Vec<String> = SCOPES.iter().map(|s| s.id.to_owned()).collect();
        for q in [
            "me",
            "myEmotes",
            "set",
            "emote",
            "myCosmetics",
            "__typename",
        ] {
            assert!(allows_query(&[], q), "{q}");
        }
        for q in [
            "auditLog",
            "reviewQueue",
            "staffNotes",
            "accountSessions",
            "roles",
            "mySessions",
            "announcements",
            "myApps",
            "myApiKeys",
            "accountEditors",
        ] {
            assert!(!allows_query(&every, q), "{q}");
        }
        // Some come with a scope only: asking about editors, and the sets of accounts the person
        // edits.
        assert!(!allows_query(&all(&deck()), "channelEditAccess"));
        let with = |id: &str, q: &str| allows_query(&[id.to_owned()], q);
        assert!(with("editors.read", "channelEditAccess"));
        for q in ["editorSets", "channelEditableSets"] {
            assert!(with("sets.emotes", q) && with("channels.active_set", q));
            assert!(!with("cosmetics.select", q) && !allows_query(&[], q));
        }
        assert!(with("channels.active_set", "channelActivatableSets"));
        assert!(!with("sets.emotes", "channelActivatableSets"));
        assert!(!allows_query(&[], "channelActivatableSets"));
    }

    fn extension_session() -> Caller {
        let extension = (&EXTENSION).into();
        Caller {
            account_id: uuid::Uuid::nil(),
            owner: false,
            token_hash: [0; 32],
            kind: sessions::SessionKind::App,
            via: Via::Bearer,
            app_client: Some(EXTENSION.id.to_owned()),
            app_scopes: all(&extension),
            only_scopes: extension.only_scopes,
            issued_token: None,
            uploads_stopped: false,
        }
    }

    #[test]
    fn an_app_held_to_its_scopes_runs_what_they_name_only() {
        let held = extension_session();
        assert!(may_query(&held, "myFavoriteEmotes") && may_query(&held, "__typename"));
        for q in APP_QUERIES {
            assert!(!may_query(&held, q), "{q}");
        }
        assert!(!reads_edited_sets(&held));
        let plain = Caller {
            only_scopes: false,
            ..held
        };
        assert!(may_query(&plain, "me"));
    }

    #[test]
    fn the_extension_signs_in_by_device_code_for_favorites_only() {
        let c: Client = client("cyextv-extension").unwrap().into();
        assert_eq!(scope_string(&all(&c)), "emotes.favorites");
        assert!(c.built_in && c.device && c.only_scopes);
        for redirect in ["http://127.0.0.1:4000/", "http://127.0.0.1:4000/callback"] {
            assert!(check_redirect(&c, redirect).is_err(), "{redirect}");
        }
        assert_eq!(requested_scopes(&c, Some("sets.emotes")), None);
        assert_eq!(c.access_ttl(), Duration::hours(24));
        assert_eq!(deck().access_ttl(), Duration::hours(1));
        // The page must say what it showed.
        assert!(allowed(&c, None, None).is_err());
        assert!(allowed(&deck(), None, None).is_ok());
        let shown = ["emotes.favorites".to_owned()];
        assert_eq!(allowed(&c, Some(&shown), None).unwrap(), shown);
    }

    #[test]
    fn favorites_are_not_for_developer_apps() {
        assert!(offered_scope("emotes.favorites").is_none());
        assert!(offered_scope("sets.emotes").is_some());
        assert!(offered_scopes().all(|s| s.id != SCOPE_FAVORITES.id));
        assert!(!allows_query(&[], "myFavoriteEmotes"));
    }

    fn req<'a>(challenge: &'a str, state: &'a str) -> AuthorizeRequest<'a> {
        AuthorizeRequest {
            response_type: Some("code"),
            client_id: Some("cyex-deck"),
            redirect_uri: Some("http://127.0.0.1:4000/callback"),
            code_challenge: Some(challenge),
            code_challenge_method: Some("S256"),
            state: Some(state),
        }
    }

    #[test]
    fn requests_are_checked_in_order() {
        let challenge = tokens::pkce_challenge(&tokens::random_token());
        assert!(check(Some(deck()), &req(&challenge, "s")).is_ok());
        // An unknown client, or one that isn't the one asked for, is never redirected to.
        assert!(matches!(
            check(None, &req(&challenge, "s")),
            Err(Err(AppAuthError::UnknownClient))
        ));
        let other = registered(&["/callback"], &[&SCOPE_COSMETICS], true);
        assert!(matches!(
            check(Some(other), &req(&challenge, "s")),
            Err(Err(AppAuthError::UnknownClient))
        ));
        // A bad challenge goes back to the (safe) redirect with an error and the state.
        let Err(Ok(back)) = check(Some(deck()), &req("short", "s")) else {
            panic!("expected a redirect back");
        };
        assert!(back.starts_with("http://127.0.0.1:4000/callback?error=invalid_request"));
        assert!(back.ends_with("&state=s"));
        // No state: back without one.
        assert!(matches!(
            check(Some(deck()), &req(&challenge, "")),
            Err(Ok(_))
        ));
        // A bad redirect is never redirected to.
        let mut bad = req(&challenge, "s");
        bad.redirect_uri = Some("https://evil.example/callback");
        assert!(matches!(
            check(Some(deck()), &bad),
            Err(Err(AppAuthError::BadRedirectUri))
        ));
        let mut plain = req(&challenge, "s");
        plain.code_challenge_method = Some("plain");
        assert!(matches!(check(Some(deck()), &plain), Err(Ok(_))));
    }

    #[test]
    fn user_codes() {
        for _ in 0..200 {
            let code = new_user_code();
            assert_eq!(code.len(), USER_CODE_LEN);
            assert!(
                code.bytes().all(|b| USER_CODE_ALPHABET.contains(&b)),
                "{code}"
            );
            assert_eq!(normalize_user_code(&code).as_deref(), Some(code.as_str()));
        }
        assert_eq!(format_user_code("BCDFGHJK"), "BCDF-GHJK");
        for typed in ["BCDF-GHJK", "bcdf-ghjk", " bcdfghjk ", "Bcdf Ghjk"] {
            assert_eq!(
                normalize_user_code(typed).as_deref(),
                Some("BCDFGHJK"),
                "{typed}"
            );
        }
        for bad in [
            "",
            "BCDF-GHJ",
            "BCDF-GHJKL",
            "ABCD-EFGH",
            "BCDF-GHJ1",
            "BCDF_GHJK",
        ] {
            assert_eq!(normalize_user_code(bad), None, "{bad}");
        }
        assert_eq!(normalize_user_code(&"-".repeat(100)), None);
    }

    #[test]
    fn device_errors_use_rfc_8628_codes() {
        assert_eq!(
            AppAuthError::AuthorizationPending.oauth_code(),
            "authorization_pending"
        );
        assert_eq!(AppAuthError::SlowDown.oauth_code(), "slow_down");
        assert_eq!(AppAuthError::AccessDenied.oauth_code(), "access_denied");
        assert_eq!(AppAuthError::ExpiredToken.oauth_code(), "expired_token");
        assert_eq!(
            AppAuthError::UnauthorizedClient.oauth_code(),
            "unauthorized_client"
        );
        assert_eq!(
            AppAuthError::DeviceCodeInvalid.api_code(),
            "device_code_invalid"
        );
        assert_eq!(
            AppAuthError::TooManyCodeAttempts.api_code(),
            "too_many_code_attempts"
        );
    }

    #[test]
    fn verifiers_follow_rfc_7636() {
        assert!(is_verifier(&tokens::random_token()));
        assert!(is_verifier(&"a~.-_".repeat(20)));
        assert!(!is_verifier("short"));
        assert!(!is_verifier(&"a".repeat(129)));
        assert!(!is_verifier(&format!("{}+", "a".repeat(50))));
    }

    #[test]
    fn lifetimes() {
        assert_eq!(access_ttl(), Duration::hours(1));
        assert_eq!(refresh_ttl(), Duration::days(60));
        assert!(code_ttl() <= Duration::minutes(10));
        assert_eq!(device_ttl(), Duration::seconds(600));
        assert_eq!(DEVICE_INTERVAL_SECS, 5);
    }
}
