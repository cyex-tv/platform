//! Request rate limits, per IP for every route class and per account on
//! GraphQL. A request over a limit gets `429 rate_limited` with `Retry-After`.
//!
//! The upload's 20 an hour per account lives in `upload`, since it counts what was made, and so
//! does the cap on emotes waiting for review. Editor changes are checked per account in
//! `editors`, cosmetics writes in `cosmetics`, set clones and set edits in `catalog`.
//!
//! Every limit can be set when the api starts (`CYEX_TV_LIMIT_*`, `Rates::from_env`). The
//! per-account ones (`AccountLimit`) can also be raised or lowered per role (`setRoleLimits`): an
//! account counts under the most generous override among its roles, else the default. What an
//! account gets is kept in memory for `ACCOUNT_TTL` (`Limits::load`, run once per request by
//! `MaybeCaller`), so the checks themselves never wait on the database.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use cyex_tv_auth::Caller;
use cyex_tv_db::ids;
use cyex_tv_media::Limits as Media;
use cyex_tv_media::config::{MediaConfig, MediaKind, Overrides};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::LimitGroup;
use cyex_tv_shared::ratelimit::{Limiter, OpenCap, Quota, Rate, client_ip};
use sqlx::PgPool;
use uuid::Uuid;

use crate::errors::rate_limited_in;
use crate::state::AppState;
use crate::upload_memory::UploadMemory;

#[derive(Clone, Copy, Debug)]
pub struct Rates {
    /// `/v1/auth/*`, per IP, but for `app_token`.
    pub auth: Rate,
    /// `POST /v1/auth/app/token`, per IP: apps poll it during a device sign-in and refresh there.
    pub app_token: Rate,
    /// `POST /v1/gql`, per IP.
    pub gql: Rate,
    /// `POST /v1/gql`, per signed-in account.
    pub gql_account: Rate,
    /// `POST /v1/emotes`, per IP.
    pub upload: Rate,
    /// The public REST reads, per IP. Chat clients poll these; the CDN takes most of it.
    pub reads: Rate,
    /// Opening `/v1/gql/ws`, per IP.
    pub socket: Rate,
    /// Adding, changing and removing account editors, per account (ADR 0014).
    pub editors: Rate,
    /// Cosmetics writes (staff changes, grants, selections), per account (ADR 0015); staff shop
    /// and code writes count here too (ADR 0016).
    pub cosmetics: Rate,
    /// Starting a checkout, per account (ADR 0016).
    pub checkout: Rate,
    /// Redeem tries, right or wrong, per account (ADR 0016).
    pub redeem: Rate,
    /// `cloneSet`, per account: each copies up to a whole set.
    pub set_clones: Rate,
    /// Making, changing and deleting sets, and adding, renaming and removing emotes in them, per
    /// account; a restore counts as several.
    pub set_edits: Rate,
    /// `exportMyData`, per account: each reads everything about the account.
    pub data_export: Rate,
    /// `searchAccounts`, per account, or per IP when signed out.
    pub account_search: Rate,
    /// `quickSearch`, per account, or per IP when signed out. Typed live, so generous.
    pub quick_search: Rate,
    /// The public reads that fan out into many lookups (`accountActivity`, `emoteActivity`,
    /// `accountSets`, `cartGiftCheck`), per account, or per IP when signed out.
    pub heavy_reads: Rate,
    /// `deleteAccount`, per account, tries with a wrong confirmation included.
    pub delete_account: Rate,
    /// Console tokens minted (`POST /v1/auth/token/export`, `createConsoleToken`), per account
    /// (ADR 0028). Not per role.
    pub console_tokens: Rate,
    /// `transferEmote`, per account, refused tries included (ADR 0014).
    pub emote_transfers: Rate,
    /// Hiding and unhiding, per account.
    pub personal_lists: Rate,
    /// `changeFavoriteEmotes`, per account: one per call and one more for every 50 keys (ADR 0122).
    /// Not per role.
    pub favorites: Rate,
    /// Your own settings (notification preferences, the public collection).
    pub prefs: Rate,
    /// Public reads with a developer API key (ADR 0033), per key, instead of the per-IP `reads`
    /// and `gql` limits.
    pub api_key: Rate,
    /// All of one account's developer API keys together (ADR 0033), on top of each key's
    /// `api_key`, so more keys don't mean more reads.
    pub api_key_account: Rate,
    /// Emotes one account may upload, and get, per hour (`upload`).
    pub uploads_per_hour: u32,
    /// Emotes of one account that may wait for review at once (`upload`).
    pub pending_emotes: u32,
    /// The most slots an account may give one of its channel sets (`updateSet`). Not a rate: a
    /// cap, like `pending_emotes`. Staff with `sets.edit_any` go up to `catalog::STAFF_CAPACITY_MAX`.
    pub set_capacity_max: u32,
    /// `/v1/gql/ws` sockets one IP may hold open at once. Not a rate: a cap. Generous, since many
    /// people can share one IP behind carrier-grade NAT.
    pub sockets_per_ip: u32,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            auth: Rate::per_minute(30),
            app_token: Rate::per_minute(60),
            gql: Rate::per_minute(300),
            gql_account: Rate::per_minute(600),
            upload: Rate::per_hour(30),
            reads: Rate::per_minute(1200),
            socket: Rate::per_minute(60),
            editors: Rate::per_hour(60),
            cosmetics: Rate::per_hour(300),
            checkout: Rate::per_hour(30),
            redeem: Rate::per_hour(30),
            set_clones: Rate::per_hour(30),
            set_edits: Rate::per_minute(300),
            data_export: Rate::per_hour(5),
            account_search: Rate::per_minute(60),
            quick_search: Rate::per_minute(240),
            heavy_reads: Rate::per_minute(120),
            delete_account: Rate::per_hour(3),
            console_tokens: Rate::per_hour(5),
            emote_transfers: Rate::per_hour(60),
            personal_lists: Rate::per_minute(120),
            favorites: Rate::per_minute(120),
            prefs: Rate::per_hour(120),
            api_key: Rate::per_minute(3000),
            api_key_account: Rate::per_minute(3000),
            uploads_per_hour: 20,
            pending_emotes: 20,
            set_capacity_max: 1000,
            sockets_per_ip: cyex_tv_shared::ratelimit::SOCKETS_PER_IP,
        }
    }
}

/// The environment variable that sets a rate: `CYEX_TV_LIMIT_` and the field's name in capitals.
pub const ENV_PREFIX: &str = "CYEX_TV_LIMIT_";

impl Rates {
    /// Every `Rate` with its field name, in the order `.env.example` lists them.
    fn rates_mut(&mut self) -> [(&'static str, &mut Rate); 25] {
        [
            ("auth", &mut self.auth),
            ("app_token", &mut self.app_token),
            ("gql", &mut self.gql),
            ("gql_account", &mut self.gql_account),
            ("upload", &mut self.upload),
            ("reads", &mut self.reads),
            ("socket", &mut self.socket),
            ("editors", &mut self.editors),
            ("cosmetics", &mut self.cosmetics),
            ("checkout", &mut self.checkout),
            ("redeem", &mut self.redeem),
            ("set_clones", &mut self.set_clones),
            ("set_edits", &mut self.set_edits),
            ("data_export", &mut self.data_export),
            ("account_search", &mut self.account_search),
            ("quick_search", &mut self.quick_search),
            ("heavy_reads", &mut self.heavy_reads),
            ("delete_account", &mut self.delete_account),
            ("console_tokens", &mut self.console_tokens),
            ("emote_transfers", &mut self.emote_transfers),
            ("personal_lists", &mut self.personal_lists),
            ("favorites", &mut self.favorites),
            ("prefs", &mut self.prefs),
            ("api_key", &mut self.api_key),
            ("api_key_account", &mut self.api_key_account),
        ]
    }

    /// Every rate with its name (the `CYEX_TV_LIMIT_<NAME>` variable), in `.env.example` order.
    pub fn entries(&self) -> Vec<(&'static str, Rate)> {
        let mut copy = *self;
        copy.rates_mut()
            .into_iter()
            .map(|(name, rate)| (name, *rate))
            .collect()
    }

    /// The defaults, with what the environment sets instead: `CYEX_TV_LIMIT_GQL_ACCOUNT=600/1m`
    /// for a rate (`Rate::parse`: a count per `s`, `m`, `h` or `d`), and a whole number for
    /// `CYEX_TV_LIMIT_UPLOADS_PER_HOUR`, `CYEX_TV_LIMIT_PENDING_EMOTES`,
    /// `CYEX_TV_LIMIT_SET_CAPACITY_MAX` and `CYEX_TV_LIMIT_SOCKETS_PER_IP`. An unset or empty
    /// variable keeps the default; one that doesn't read is an error naming it.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut rates = Self::default();
        let var = |field: &str| {
            let name = format!("{ENV_PREFIX}{}", field.to_ascii_uppercase());
            let value = get(&name).filter(|v| !v.trim().is_empty());
            (name, value)
        };
        for (field, rate) in rates.rates_mut() {
            if let (name, Some(raw)) = var(field) {
                *rate = Rate::parse(&raw).map_err(|e| format!("{name}: {e}"))?;
            }
        }
        for (field, count) in [
            ("uploads_per_hour", &mut rates.uploads_per_hour),
            ("pending_emotes", &mut rates.pending_emotes),
            ("set_capacity_max", &mut rates.set_capacity_max),
            ("sockets_per_ip", &mut rates.sockets_per_ip),
        ] {
            if let (name, Some(raw)) = var(field) {
                *count = raw
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=MAX_LIMIT).contains(n))
                    .ok_or_else(|| {
                        format!("{name}: {raw:?} isn't a whole number from 1 to {MAX_LIMIT}")
                    })?;
            }
        }
        Ok(rates)
    }

    /// The count of `limit` and the window it is per (`None` for `pending_emotes`).
    pub fn default_of(&self, limit: AccountLimit) -> (u32, Option<Duration>) {
        let rate = |r: Rate| (r.burst, Some(r.per));
        match limit {
            AccountLimit::GqlAccount => rate(self.gql_account),
            AccountLimit::UploadsPerHour => {
                (self.uploads_per_hour, Some(Duration::from_secs(3600)))
            }
            AccountLimit::PendingEmotes => (self.pending_emotes, None),
            AccountLimit::SetCapacityMax => (self.set_capacity_max, None),
            // Fixed, not an environment setting: the database reads the same default (ADR 0038).
            AccountLimit::PersonalSetSlots => (
                u32::try_from(cyex_tv_db::sets::PERSONAL_CAPACITY).unwrap_or(3),
                None,
            ),
            AccountLimit::Editors => rate(self.editors),
            AccountLimit::Cosmetics => rate(self.cosmetics),
            AccountLimit::SetClones => rate(self.set_clones),
            AccountLimit::SetEdits => rate(self.set_edits),
            AccountLimit::AccountSearch => rate(self.account_search),
            AccountLimit::QuickSearch => rate(self.quick_search),
            AccountLimit::HeavyReads => rate(self.heavy_reads),
            AccountLimit::PersonalLists => rate(self.personal_lists),
            AccountLimit::EmoteTransfers => rate(self.emote_transfers),
            AccountLimit::Prefs => rate(self.prefs),
            AccountLimit::Checkout => rate(self.checkout),
            AccountLimit::Redeem => rate(self.redeem),
            AccountLimit::DataExport => rate(self.data_export),
            media => (media.media_default(MediaConfig::current()), None),
        }
    }
}

/// The highest count a limit may be set to, from the environment or on a role.
pub const MAX_LIMIT: u32 = 1_000_000;

/// The per-account limits a role can raise or lower, by the key a role stores them under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccountLimit {
    GqlAccount,
    UploadsPerHour,
    PendingEmotes,
    Editors,
    Cosmetics,
    SetClones,
    SetEdits,
    AccountSearch,
    QuickSearch,
    HeavyReads,
    PersonalLists,
    EmoteTransfers,
    Prefs,
    Checkout,
    Redeem,
    DataExport,
    SetCapacityMax,
    PersonalSetSlots,
    BadgeMaxSide,
    BadgeMaxFrames,
    PaintMaxBytes,
    PaintMaxSide,
}

/// Which number of a kind's media limits an [`AccountLimit`] sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaField {
    Bytes,
    Side,
    Frames,
}

impl AccountLimit {
    pub const ALL: [Self; 22] = [
        Self::GqlAccount,
        Self::AccountSearch,
        Self::QuickSearch,
        Self::HeavyReads,
        Self::UploadsPerHour,
        Self::PendingEmotes,
        Self::Editors,
        Self::Cosmetics,
        Self::SetClones,
        Self::SetEdits,
        Self::PersonalLists,
        Self::EmoteTransfers,
        Self::Prefs,
        Self::Checkout,
        Self::Redeem,
        Self::DataExport,
        Self::SetCapacityMax,
        Self::PersonalSetSlots,
        Self::BadgeMaxSide,
        Self::BadgeMaxFrames,
        Self::PaintMaxBytes,
        Self::PaintMaxSide,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::GqlAccount => "gql_account",
            Self::UploadsPerHour => "uploads_per_hour",
            Self::PendingEmotes => "pending_emotes",
            Self::Editors => "editors",
            Self::Cosmetics => "cosmetics",
            Self::SetClones => "set_clones",
            Self::SetEdits => "set_edits",
            Self::AccountSearch => "account_search",
            Self::QuickSearch => "quick_search",
            Self::HeavyReads => "heavy_reads",
            Self::PersonalLists => "personal_lists",
            Self::EmoteTransfers => "emote_transfers",
            Self::Prefs => "prefs",
            Self::Checkout => "checkout",
            Self::Redeem => "redeem",
            Self::DataExport => "data_export",
            Self::SetCapacityMax => "set_capacity_max",
            Self::PersonalSetSlots => "personal_set_slots",
            Self::BadgeMaxSide => "badge_max_side",
            Self::BadgeMaxFrames => "badge_max_frames",
            Self::PaintMaxBytes => "paint_max_bytes",
            Self::PaintMaxSide => "paint_max_side",
        }
    }

    /// The media number this limit sets, if it is one: the kind of picture and which number.
    pub const fn media(self) -> Option<(MediaKind, MediaField)> {
        Some(match self {
            Self::BadgeMaxSide => (MediaKind::Badge, MediaField::Side),
            Self::BadgeMaxFrames => (MediaKind::Badge, MediaField::Frames),
            Self::PaintMaxBytes => (MediaKind::Paint, MediaField::Bytes),
            Self::PaintMaxSide => (MediaKind::Paint, MediaField::Side),
            _ => return None,
        })
    }

    fn media_default(self, config: &MediaConfig) -> u32 {
        let Some((kind, field)) = self.media() else {
            return 0;
        };
        let l = config.limits(kind);
        match field {
            MediaField::Bytes => u32::try_from(l.max_bytes).unwrap_or(u32::MAX),
            MediaField::Side => l.max_side,
            MediaField::Frames => l.max_frames,
        }
    }

    /// The most a role may set this limit to: [`MAX_LIMIT`], and for a media number the ceiling
    /// in the media config.
    pub fn max_value(self) -> u32 {
        let Some((kind, field)) = self.media() else {
            return MAX_LIMIT;
        };
        let c = MediaConfig::current().ceiling(kind);
        match field {
            MediaField::Bytes => u32::try_from(c.max_bytes).unwrap_or(u32::MAX),
            MediaField::Side => c.max_side,
            MediaField::Frames => c.max_frames,
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.key() == key)
    }

    pub const fn group(self) -> LimitGroup {
        match self {
            Self::GqlAccount | Self::AccountSearch | Self::QuickSearch | Self::HeavyReads => {
                LimitGroup::Requests
            }
            Self::UploadsPerHour | Self::PendingEmotes => LimitGroup::Uploads,
            _ if self.media().is_some() => LimitGroup::Media,
            _ => LimitGroup::Account,
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// One role's overrides.
pub type RoleOverrides = BTreeMap<AccountLimit, u32>;

/// A role's stored overrides (`roles.limits`). Unknown keys and values out of range are skipped:
/// `setRoleLimits` never writes them, and a key a later version dropped shouldn't break a read.
pub fn overrides_from_json(value: &serde_json::Value) -> RoleOverrides {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let limit = AccountLimit::from_key(k)?;
            let n = u32::try_from(v.as_u64()?).ok()?;
            (1..=limit.max_value()).contains(&n).then_some((limit, n))
        })
        .collect()
}

pub fn overrides_to_json(overrides: &RoleOverrides) -> serde_json::Value {
    serde_json::Value::Object(
        overrides
            .iter()
            .map(|(l, n)| (l.key().to_owned(), serde_json::Value::from(*n)))
            .collect(),
    )
}

/// What one account may do: each `AccountLimit`'s count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountLimits([u32; AccountLimit::ALL.len()]);

impl AccountLimits {
    pub fn defaults(rates: &Rates) -> Self {
        let mut out = [0; AccountLimit::ALL.len()];
        for l in AccountLimit::ALL {
            out[l.index()] = rates.default_of(l).0;
        }
        Self(out)
    }

    /// Per limit, the most generous override among `roles`, else the default. A role that
    /// lowers a limit lowers it only when no other role the account holds sets it higher.
    pub fn resolve(rates: &Rates, roles: &[RoleOverrides]) -> Self {
        let mut out = Self::defaults(rates);
        for l in AccountLimit::ALL {
            if let Some(n) = roles.iter().filter_map(|r| r.get(&l).copied()).max() {
                out.0[l.index()] = n;
            }
        }
        out
    }

    pub fn get(&self, limit: AccountLimit) -> u32 {
        self.0[limit.index()]
    }

    /// The media limits this account uploads `kind` under: the configured ones with its roles'
    /// overrides applied, cut at the ceiling. A badge's file size is never a role's (ADR 0115).
    /// (Emotes have fixed rules: `EmoteRules`.)
    pub fn media(&self, kind: MediaKind) -> Media {
        let n = |f: MediaField| {
            AccountLimit::ALL
                .into_iter()
                .find(|l| l.media() == Some((kind, f)))
                .map(|l| self.get(l))
        };
        MediaConfig::current().effective(
            kind,
            Overrides {
                max_bytes: n(MediaField::Bytes).and_then(|v| usize::try_from(v).ok()),
                max_side: n(MediaField::Side),
                max_frames: n(MediaField::Frames),
            },
        )
    }
}

/// How long what an account may do is kept before it is read again.
pub const ACCOUNT_TTL: Duration = Duration::from_secs(30);
/// Accounts kept before stale entries are swept out.
const ACCOUNTS_SWEEP_AT: usize = 50_000;

/// What each account recently seen may do, per instance.
struct AccountCache {
    ttl: Duration,
    entries: Mutex<HashMap<Uuid, (Instant, Arc<AccountLimits>)>>,
}

impl AccountCache {
    fn get(&self, account: Uuid) -> Option<(Instant, Arc<AccountLimits>)> {
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries.get(&account).cloned()
    }

    fn put(&self, account: Uuid, limits: Arc<AccountLimits>) {
        let now = Instant::now();
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.len() >= ACCOUNTS_SWEEP_AT {
            let ttl = self.ttl;
            entries.retain(|_, (at, _)| now.duration_since(*at) < ttl);
            // Still full of fresh entries: start over rather than grow past the cap.
            if entries.len() >= ACCOUNTS_SWEEP_AT {
                entries.clear();
            }
        }
        entries.insert(account, (now, limits));
    }
}

pub struct Limits {
    pub auth: Limiter,
    pub app_token: Limiter,
    pub gql: Limiter,
    pub gql_account: Limiter,
    pub upload: Limiter,
    /// Files an account sends, taken or refused (`upload_try`).
    upload_tries: Limiter,
    /// Uploads on their way per account (`upload::take_in`).
    pub uploads: OpenCap,
    /// What the uploads on their way keep in memory together.
    pub upload_memory: UploadMemory,
    /// Large GraphQL answers on their way to one address ([`ANSWERS_AT_ONCE`]).
    pub answers: OpenCap,
    pub reads: Limiter,
    pub socket: Limiter,
    /// `/v1/gql/ws` sockets open at once per IP (`Rates::sockets_per_ip`).
    pub sockets: OpenCap,
    pub editors: Limiter,
    pub cosmetics: Limiter,
    pub checkout: Limiter,
    pub redeem: Limiter,
    /// Bug reports filed, per account and per IP: 5 an hour each.
    pub bug_reports_account: Limiter,
    pub bug_reports_ip: Limiter,
    /// Seasonal versions suggested (ADR 0063): 10 an hour per account, 30 per IP.
    pub seasonal_links_account: Limiter,
    /// cyex deck cosmetics calls (reads and picks, ADR 0064), per account: `deck::PER_MINUTE`.
    pub deck: Limiter,
    pub seasonal_links_ip: Limiter,
    pub set_clones: Limiter,
    pub set_edits: Limiter,
    /// GraphQL answers with whole sets in the making, per account or per IP signed out
    /// (`catalog::WHOLE_SET_ANSWERS`).
    pub whole_set_answers: OpenCap,
    /// Name clash checks (they read other providers): 20 an hour per account.
    pub name_clashes: Limiter,
    /// Set theme changes (each can rewrite a whole set), per account.
    pub set_themes: Limiter,
    /// Imports started (each asks the other provider again, one at a time for everybody), per
    /// account.
    pub import_starts: Limiter,
    /// `updateEmote` (each change is told to every set holding the emote), per account.
    pub emote_edits: Limiter,
    pub data_export: Limiter,
    pub account_search: Limiter,
    pub quick_search: Limiter,
    pub heavy_reads: Limiter,
    pub delete_account: Limiter,
    pub console_tokens: Limiter,
    pub emote_transfers: Limiter,
    pub personal_lists: Limiter,
    /// Changes to favorite emotes, by what they cost (`favorites`).
    pub favorites: Limiter,
    pub prefs: Limiter,
    /// Requests with a developer API key, per key (ADR 0033).
    pub api_key: Limiter,
    /// Requests with any of one account's developer API keys, per account.
    pub api_key_account: Limiter,
    /// Take the client IP from `CF-Connecting-IP` (`CYEX_TV_TRUST_CLOUDFLARE=true`).
    pub trust_cloudflare: bool,
    /// What the limits were started with.
    pub rates: Rates,
    defaults: Arc<AccountLimits>,
    accounts: AccountCache,
}

/// Files an account may send for each upload an hour it may make: a refused one costs work too.
const UPLOAD_TRIES: u32 = 3;
/// Uploads one account may have on their way at once.
pub const UPLOADS_AT_ONCE: u32 = 4;

/// Large GraphQL answers that may be on their way to one address at once: people share addresses,
/// and a page may ask for two or three.
pub const ANSWERS_AT_ONCE: u32 = 6;

/// Name clash checks one account may run in an hour.
pub const NAME_CLASH_CHECKS_PER_HOUR: u32 = 20;

/// Imports one account may start in an hour.
pub const IMPORT_STARTS_PER_HOUR: u32 = 30;

/// Emote edits (`updateEmote`) one account may make in an hour.
pub const EMOTE_EDITS_PER_HOUR: u32 = 300;

/// Set theme changes one account may make in a minute.
pub const SET_THEME_CHANGES_PER_MINUTE: u32 = 60;

/// Bug reports one account, and one IP, may file in an hour.
const BUG_REPORTS_PER_HOUR: u32 = 5;

impl Limits {
    pub fn new(rates: Rates, trust_cloudflare: bool) -> Self {
        Self {
            auth: Limiter::new(rates.auth),
            app_token: Limiter::new(rates.app_token),
            gql: Limiter::new(rates.gql),
            gql_account: Limiter::new(rates.gql_account),
            upload: Limiter::new(rates.upload),
            upload_tries: Limiter::new(Rate::per_hour(
                rates.uploads_per_hour.saturating_mul(UPLOAD_TRIES),
            )),
            uploads: OpenCap::new(UPLOADS_AT_ONCE),
            upload_memory: UploadMemory::default(),
            answers: OpenCap::new(ANSWERS_AT_ONCE),
            reads: Limiter::new(rates.reads),
            socket: Limiter::new(rates.socket),
            sockets: OpenCap::new(rates.sockets_per_ip),
            editors: Limiter::new(rates.editors),
            cosmetics: Limiter::new(rates.cosmetics),
            checkout: Limiter::new(rates.checkout),
            redeem: Limiter::new(rates.redeem),
            bug_reports_account: Limiter::new(Rate::per_hour(BUG_REPORTS_PER_HOUR)),
            bug_reports_ip: Limiter::new(Rate::per_hour(BUG_REPORTS_PER_HOUR)),
            deck: Limiter::new(Rate::per_minute(crate::deck::PER_MINUTE)),
            seasonal_links_account: Limiter::new(Rate::per_hour(
                cyex_tv_shared::seasonal::LINKS_PER_HOUR_ACCOUNT,
            )),
            seasonal_links_ip: Limiter::new(Rate::per_hour(
                cyex_tv_shared::seasonal::LINKS_PER_HOUR_IP,
            )),
            set_clones: Limiter::new(rates.set_clones),
            set_edits: Limiter::new(rates.set_edits),
            whole_set_answers: OpenCap::new(crate::catalog::WHOLE_SET_ANSWERS),
            name_clashes: Limiter::new(Rate::per_hour(NAME_CLASH_CHECKS_PER_HOUR)),
            set_themes: Limiter::new(Rate::per_minute(SET_THEME_CHANGES_PER_MINUTE)),
            import_starts: Limiter::new(Rate::per_hour(IMPORT_STARTS_PER_HOUR)),
            emote_edits: Limiter::new(Rate::per_hour(EMOTE_EDITS_PER_HOUR)),
            data_export: Limiter::new(rates.data_export),
            account_search: Limiter::new(rates.account_search),
            quick_search: Limiter::new(rates.quick_search),
            heavy_reads: Limiter::new(rates.heavy_reads),
            delete_account: Limiter::new(rates.delete_account),
            console_tokens: Limiter::new(rates.console_tokens),
            emote_transfers: Limiter::new(rates.emote_transfers),
            personal_lists: Limiter::new(rates.personal_lists),
            favorites: Limiter::new(rates.favorites),
            prefs: Limiter::new(rates.prefs),
            api_key: Limiter::new(rates.api_key),
            api_key_account: Limiter::new(rates.api_key_account),
            trust_cloudflare,
            rates,
            defaults: Arc::new(AccountLimits::defaults(&rates)),
            accounts: AccountCache {
                ttl: ACCOUNT_TTL,
                entries: Mutex::default(),
            },
        }
    }

    /// Keeps what an account may do for `ttl` instead of `ACCOUNT_TTL` (zero: read every time).
    pub fn with_account_ttl(mut self, ttl: Duration) -> Self {
        self.accounts.ttl = ttl;
        self
    }

    /// The limiter a per-account limit counts in; `None` for the upload counts, which count
    /// what was made (`upload`).
    fn limiter(&self, limit: AccountLimit) -> Option<&Limiter> {
        Some(match limit {
            AccountLimit::GqlAccount => &self.gql_account,
            AccountLimit::Editors => &self.editors,
            AccountLimit::Cosmetics => &self.cosmetics,
            AccountLimit::SetClones => &self.set_clones,
            AccountLimit::SetEdits => &self.set_edits,
            AccountLimit::AccountSearch => &self.account_search,
            AccountLimit::QuickSearch => &self.quick_search,
            AccountLimit::HeavyReads => &self.heavy_reads,
            AccountLimit::PersonalLists => &self.personal_lists,
            AccountLimit::EmoteTransfers => &self.emote_transfers,
            AccountLimit::Prefs => &self.prefs,
            AccountLimit::Checkout => &self.checkout,
            AccountLimit::Redeem => &self.redeem,
            AccountLimit::DataExport => &self.data_export,
            AccountLimit::UploadsPerHour
            | AccountLimit::PendingEmotes
            | AccountLimit::SetCapacityMax
            | AccountLimit::PersonalSetSlots => return None,
            AccountLimit::BadgeMaxSide
            | AccountLimit::BadgeMaxFrames
            | AccountLimit::PaintMaxBytes
            | AccountLimit::PaintMaxSide => return None,
        })
    }

    /// What `account` may do as last read, however old; the defaults for one not read yet and
    /// for nobody signed in. Never waits: `load` keeps it current.
    pub fn of(&self, account: Option<Uuid>) -> Arc<AccountLimits> {
        account
            .and_then(|a| self.accounts.get(a))
            .map_or_else(|| self.defaults.clone(), |(_, l)| l)
    }

    /// What `account` may do, read from its roles when not read in the last `ACCOUNT_TTL`. When
    /// the database can't be reached it goes on with what it had (or the defaults).
    pub async fn load(&self, db: &PgPool, account: Uuid) -> Arc<AccountLimits> {
        if let Some(limits) = self.kept(account) {
            return limits;
        }
        match db.acquire().await {
            Ok(mut conn) => self.load_on(&mut conn, account).await,
            Err(err) => {
                tracing::warn!(error = %err, "reading an account's role limits failed");
                self.of(Some(account))
            }
        }
    }

    fn kept(&self, account: Uuid) -> Option<Arc<AccountLimits>> {
        self.accounts
            .get(account)
            .filter(|(at, _)| at.elapsed() < self.accounts.ttl)
            .map(|(_, limits)| limits)
    }

    /// [`Self::load`] for a caller that holds a connection already. Waiting for a second one from
    /// the pool while holding the first can leave every request waiting for the others.
    pub async fn load_on(
        &self,
        conn: &mut sqlx::PgConnection,
        account: Uuid,
    ) -> Arc<AccountLimits> {
        if let Some(limits) = self.kept(account) {
            return limits;
        }
        match cyex_tv_db::roles::limit_overrides_of(conn, account).await {
            Ok(rows) => {
                let roles: Vec<RoleOverrides> = rows.iter().map(overrides_from_json).collect();
                let limits = Arc::new(AccountLimits::resolve(&self.rates, &roles));
                self.accounts.put(account, limits.clone());
                limits
            }
            Err(err) => {
                tracing::warn!(error = %err, "reading an account's role limits failed");
                self.of(Some(account))
            }
        }
    }

    /// Reads `account` again on its next request (its roles changed).
    pub fn forget(&self, account: Uuid) {
        self.accounts
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&account);
    }

    /// Reads every account again on its next request (a role's limits changed, or a role went).
    pub fn forget_all(&self) {
        self.accounts
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The rate `account` counts under for `limit`: its count, over the default's window.
    pub fn rate(&self, limit: AccountLimit, account: Option<Uuid>) -> Rate {
        let (_, window) = self.rates.default_of(limit);
        Rate {
            burst: self.of(account).get(limit),
            per: window.unwrap_or(Duration::from_secs(3600)),
        }
    }

    /// Counts a file `account` sends, at three times the uploads an hour its roles allow.
    pub fn upload_try(&self, account: Uuid) -> Result<(), Duration> {
        let rate = self.rate(AccountLimit::UploadsPerHour, Some(account));
        self.upload_tries.check_with(
            &ids::to_text(account),
            Rate {
                burst: rate.burst.saturating_mul(UPLOAD_TRIES),
                ..rate
            },
        )
    }

    /// Takes one token of `limit` for `key` (an account, or an IP when `account` is `None`), at
    /// that account's rate. The upload counts aren't token buckets and always pass here.
    pub fn take(
        &self,
        limit: AccountLimit,
        key: &str,
        account: Option<Uuid>,
    ) -> Result<(), Duration> {
        match self.limiter(limit) {
            Some(limiter) => limiter.check_with(key, self.rate(limit, account)),
            None => Ok(()),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::new(Rates::default(), false)
    }
}

/// The client's IP as the limits saw it, for limits applied inside GraphQL resolvers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientIp(pub String);

/// The key a per-person limit counts under: the account when signed in, else the client's IP.
pub(crate) fn person_key(caller: Option<&Caller>, ip: &str) -> String {
    match caller {
        Some(c) => format!("a:{}", c.quota_key()),
        None => format!("ip:{ip}"),
    }
}

/// Takes one token of the `heavy_reads` limit for a public read that fans out into many lookups.
pub fn heavy_read(state: &AppState, caller: Option<&Caller>, ip: &str) -> ApiResult<()> {
    state
        .limits
        .take(
            AccountLimit::HeavyReads,
            &person_key(caller, ip),
            caller.map(|c| c.account_id),
        )
        .map_err(|wait| rate_limited_in("Too many read requests. Try again in a minute.", wait))
}

/// Takes one token of the `account_search` limit.
pub fn account_search(state: &AppState, caller: Option<&Caller>, ip: &str) -> ApiResult<()> {
    state
        .limits
        .take(
            AccountLimit::AccountSearch,
            &person_key(caller, ip),
            caller.map(|c| c.account_id),
        )
        .map_err(|wait| rate_limited_in("Too many searches. Try again in a minute.", wait))
}

/// Takes one token of the `quick_search` limit.
pub fn quick_search(state: &AppState, caller: Option<&Caller>, ip: &str) -> ApiResult<()> {
    state
        .limits
        .take(
            AccountLimit::QuickSearch,
            &person_key(caller, ip),
            caller.map(|c| c.account_id),
        )
        .map_err(|wait| rate_limited_in("Too many searches. Try again in a minute.", wait))
}

/// Charges a bulk read of `n` IDs `n` public reads in all, as that many single reads would cost
/// (ADR 0035): `already` of them were taken for the request itself (by the middleware), the rest
/// here, from the same bucket: the IP's `reads`, or with a developer API key its account's
/// bucket (`api_key_account`, which every key of the account shares). Returns the quota left,
/// for the `RateLimit-*` headers; `Err` holds the wait and the empty quota.
pub fn take_reads(
    state: &AppState,
    ip: &str,
    key: Option<&crate::developers::KeyUse>,
    n: usize,
    already: usize,
) -> Result<Option<Quota>, (Duration, Quota)> {
    let (limiter, bucket) = match key {
        Some(key) => (&state.limits.api_key_account, ids::to_text(key.account_id)),
        None => (&state.limits.reads, ip.to_owned()),
    };
    let mut left = None;
    for _ in already..n {
        left = Some(limiter.check_quota(&bucket)?);
    }
    Ok(left)
}

/// The 429 answer.
pub fn too_many(wait: std::time::Duration) -> Response {
    let secs = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        "Too many requests. Slow down and try again shortly.",
    )
    .retry_after(secs)
    .into_response()
}

/// The 429 for a limit with a published quota: `too_many`, plus `RateLimit-*` (nothing left).
pub fn too_many_quota(wait: std::time::Duration, quota: Quota) -> Response {
    let mut response = too_many(wait);
    set_quota(response.headers_mut(), quota);
    response
}

/// The 429 for an IP that holds as many sockets open as it may.
pub fn too_many_open() -> Response {
    ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
        "Too many open connections from this address. Close some and try again.",
    )
    .retry_after(30)
    .into_response()
}

/// Sets the `RateLimit-Limit`, `RateLimit-Remaining` and `RateLimit-Reset` headers (IETF
/// draft-ietf-httpapi-ratelimit-headers): the bucket's size, the requests left, and the seconds
/// until it is full again.
pub fn set_quota(headers: &mut axum::http::HeaderMap, quota: Quota) {
    headers.insert("ratelimit-limit", HeaderValue::from(quota.limit));
    headers.insert("ratelimit-remaining", HeaderValue::from(quota.remaining));
    headers.insert("ratelimit-reset", HeaderValue::from(quota.reset));
}

/// `set_quota` unless a handler already set its own (the per-account GraphQL limit). Never on an
/// answer a shared cache may keep (`is_shared`): one requester's quota would be served to
/// everyone the cache answers; any `RateLimit-*` there is taken off instead.
fn set_quota_if_absent(headers: &mut axum::http::HeaderMap, quota: Quota) {
    if is_shared(headers) {
        clear_quota(headers);
    } else if !headers.contains_key("ratelimit-limit") {
        set_quota(headers, quota);
    }
}

/// Whether the answer is `Cache-Control: public`, the same for everyone and kept by shared
/// caches (the CDN). Private, `no-store` and unmarked answers are not.
pub fn is_shared(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get_all(axum::http::header::CACHE_CONTROL)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|t| t.trim().eq_ignore_ascii_case("public"))
}

/// Takes the `RateLimit-*` headers off.
pub fn clear_quota(headers: &mut axum::http::HeaderMap) {
    for name in ["ratelimit-limit", "ratelimit-remaining", "ratelimit-reset"] {
        headers.remove(name);
    }
}

/// Takes one token of the per-account `limit` and returns what is left, for the endpoints that
/// publish the `RateLimit-*` headers.
pub fn take_quota(
    limits: &Limits,
    limit: AccountLimit,
    key: &str,
    account: Uuid,
) -> Result<Quota, (std::time::Duration, Quota)> {
    match limits.limiter(limit) {
        Some(limiter) => limiter.check_quota_with(key, limits.rate(limit, Some(account))),
        None => Err((
            std::time::Duration::ZERO,
            Quota {
                limit: 0,
                remaining: 0,
                reset: 0,
            },
        )),
    }
}

/// Which per-IP limit a request falls under, if any (health checks have none).
fn class<'a>(limits: &'a Limits, method: &Method, path: &str) -> Option<&'a Limiter> {
    if path == "/v1/auth/app/token" {
        return Some(&limits.app_token);
    }
    if path.starts_with("/v1/auth/") {
        return Some(&limits.auth);
    }
    match (method, path) {
        (&Method::POST | &Method::GET | &Method::HEAD, "/v1/gql") => Some(&limits.gql),
        (_, "/v1/gql/ws") => Some(&limits.socket),
        (&Method::POST, "/v1/emotes" | "/v1/me/avatar" | "/v1/me/offline-screen/uploads") => {
            Some(&limits.upload)
        }
        // Finalizing one (ADR 0093) isn't another upload.
        (&Method::POST, p) if p.starts_with("/v1/me/offline-screen/uploads/") => {
            Some(&limits.reads)
        }
        // Badge and paint pictures (the form, and a direct upload's presign and finalize) are
        // staff only: each checks `cosmetics.manage` before it reads or decodes anything and counts
        // under the per-account `cosmetics` limit. The per-IP upload limit (30 an hour, which a
        // direct upload spent twice) stopped staff making a badge series.
        (&Method::POST, p) if p.starts_with("/v1/cosmetics/images") => None,
        (
            &Method::POST,
            "/v1/personal-sets/lookup"
            | "/v1/sets/lookup"
            | "/v1/channels/lookup"
            | "/v1/users/lookup",
        ) => Some(&limits.reads),
        // The website's visit beacon (ADR 0072), one per page load.
        (&Method::POST, "/v1/visit" | "/v1/usage/report" | "/v1/usage/dashboard") => {
            Some(&limits.reads)
        }
        // The payment providers' own calls: each is refused by its signature before any work.
        (&Method::POST, "/v1/shop/polar/webhook" | "/v1/shop/stripe/webhook") => None,
        // Reads, and whatever else is sent there (a method no route takes is answered 405).
        (_, p) if p.starts_with("/v1/") => Some(&limits.reads),
        _ => None,
    }
}

pub async fn middleware(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    let ip = client_ip(request.headers(), peer, state.limits.trust_cloudflare);
    let mut request = request;
    request.extensions_mut().insert(ClientIp(ip.clone()));
    let class = class(&state.limits, request.method(), request.uri().path());
    // A developer API key counts under its own bucket and may only read (ADR 0033).
    if let Some(raw) = crate::developers::presented(request.headers()) {
        let raw = raw.to_owned();
        let reads = publishes_quota(request.method(), request.uri().path());
        return crate::developers::handle(&state, request, next, &raw, &ip, class, reads).await;
    }
    let mut quota = None;
    if let Some(limiter) = class {
        match limiter.check_quota(&ip) {
            Ok(q) => quota = Some(q),
            Err((wait, q)) => {
                tracing::info!(%ip, path = request.uri().path(), "rate limited");
                // Reads and GraphQL publish their limit; the other classes only say when to retry.
                return if publishes_quota(request.method(), request.uri().path()) {
                    too_many_quota(wait, q)
                } else {
                    too_many(wait)
                };
            }
        }
    }
    let publish = publishes_quota(request.method(), request.uri().path());
    let mut response = next.run(request).await;
    if publish && let Some(q) = quota {
        set_quota_if_absent(response.headers_mut(), q);
    }
    response
}

/// The routes whose answers carry `RateLimit-*`: the public REST reads and `POST /v1/gql`.
fn publishes_quota(method: &Method, path: &str) -> bool {
    match (method, path) {
        (
            &Method::POST,
            "/v1/gql"
            | "/v1/personal-sets/lookup"
            | "/v1/sets/lookup"
            | "/v1/channels/lookup"
            | "/v1/users/lookup",
        ) => true,
        (&Method::GET | &Method::HEAD, p) => {
            p.starts_with("/v1/") && !p.starts_with("/v1/auth/") && p != "/v1/gql/ws"
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_cache_stays_under_its_cap_when_full_of_fresh_entries() {
        let cache = AccountCache {
            ttl: ACCOUNT_TTL,
            entries: Mutex::default(),
        };
        let limits = Arc::new(AccountLimits::defaults(&Rates::default()));
        for i in 0..=ACCOUNTS_SWEEP_AT {
            cache.put(Uuid::from_u128(i as u128), limits.clone());
        }
        let len = cache
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        assert!(len <= ACCOUNTS_SWEEP_AT);
    }

    #[test]
    fn routes_fall_into_their_classes() {
        let l = Limits::default();
        let same = |a: Option<&Limiter>, b: &Limiter| a.is_some_and(|a| std::ptr::eq(a, b));
        assert!(same(
            class(&l, &Method::GET, "/v1/auth/twitch/login"),
            &l.auth
        ));
        assert!(same(class(&l, &Method::POST, "/v1/auth/logout"), &l.auth));
        assert!(same(
            class(&l, &Method::POST, "/v1/auth/app/token"),
            &l.app_token
        ));
        assert!(same(
            class(&l, &Method::POST, "/v1/auth/app/device"),
            &l.auth
        ));
        assert!(same(class(&l, &Method::POST, "/v1/gql"), &l.gql));
        assert!(same(class(&l, &Method::GET, "/v1/gql/ws"), &l.socket));
        assert!(same(class(&l, &Method::POST, "/v1/emotes"), &l.upload));
        for path in [
            "/v1/cosmetics/images",
            "/v1/cosmetics/images/uploads",
            "/v1/cosmetics/images/uploads/01JD8XIMG00000000000000101/finalize",
        ] {
            assert!(class(&l, &Method::POST, path).is_none(), "{path}");
        }
        assert!(same(
            class(&l, &Method::GET, "/v1/cosmetics/users"),
            &l.reads
        ));
        assert!(same(class(&l, &Method::GET, "/v1/sets/global"), &l.reads));
        assert!(same(
            class(&l, &Method::POST, "/v1/personal-sets/lookup"),
            &l.reads
        ));
        assert!(same(
            class(&l, &Method::POST, "/v1/me/offline-screen/uploads"),
            &l.upload
        ));
        for (method, path) in [
            (
                Method::POST,
                "/v1/me/offline-screen/uploads/01JD8XIMG00000000000000101/finalize",
            ),
            (Method::GET, "/v1/offline-screens/twitch/1"),
            (Method::POST, "/v1/usage/report"),
        ] {
            assert!(same(class(&l, &method, path), &l.reads), "{path}");
        }
        for path in ["/v1/shop/polar/webhook", "/v1/shop/stripe/webhook"] {
            assert!(class(&l, &Method::POST, path).is_none(), "{path}");
        }
        // No method, known or made up, gets around the limit.
        for method in [
            Method::PUT,
            Method::DELETE,
            Method::from_bytes(b"MADEUP").unwrap(),
        ] {
            assert!(same(class(&l, &method, "/v1/meta"), &l.reads), "{method}");
        }
        assert!(class(&l, &Method::GET, "/health").is_none());
    }

    #[test]
    fn rates_come_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        // Nothing set: today's values.
        let none = Rates::from_env(|_| None).unwrap();
        let d = Rates::default();
        assert_eq!(none.gql_account, d.gql_account);
        assert_eq!(none.uploads_per_hour, 20);
        assert_eq!(none.pending_emotes, 20);
        assert_eq!(none.set_capacity_max, 1000);

        let r = Rates::from_env(env(&[
            ("CYEX_TV_LIMIT_GQL_ACCOUNT", "900/1m"),
            ("CYEX_TV_LIMIT_DATA_EXPORT", "2/1h"),
            ("CYEX_TV_LIMIT_AUTH", " 10/30s "),
            ("CYEX_TV_LIMIT_UPLOADS_PER_HOUR", "40"),
            ("CYEX_TV_LIMIT_PENDING_EMOTES", "5"),
            ("CYEX_TV_LIMIT_SET_CAPACITY_MAX", "2500"),
            ("CYEX_TV_LIMIT_READS", ""),
        ]))
        .unwrap();
        assert_eq!(r.gql_account, Rate::per_minute(900));
        assert_eq!(r.data_export, Rate::per_hour(2));
        assert_eq!(r.auth.burst, 10);
        assert_eq!(r.auth.per, Duration::from_secs(30));
        assert_eq!(r.uploads_per_hour, 40);
        assert_eq!(r.pending_emotes, 5);
        assert_eq!(r.set_capacity_max, 2500);
        // Empty keeps the default; the others are untouched.
        assert_eq!(r.reads, d.reads);
        assert_eq!(r.prefs, d.prefs);

        // Every rate has its variable.
        let mut names = Vec::new();
        for (field, _) in Rates::default().rates_mut() {
            names.push(field);
        }
        assert_eq!(names.len(), 25);
        assert!(names.contains(&"delete_account"));
        assert!(names.contains(&"console_tokens"));
        assert!(names.contains(&"api_key"));

        for (name, value) in [
            ("CYEX_TV_LIMIT_GQL", "fast"),
            ("CYEX_TV_LIMIT_PREFS", "0/1h"),
            ("CYEX_TV_LIMIT_PENDING_EMOTES", "0"),
            ("CYEX_TV_LIMIT_UPLOADS_PER_HOUR", "20/1h"),
            ("CYEX_TV_LIMIT_PENDING_EMOTES", "-3"),
        ] {
            let err = Rates::from_env(|n| (n == name).then(|| value.to_owned())).unwrap_err();
            assert!(err.starts_with(name), "{err}");
        }
    }

    fn overrides(pairs: &[(AccountLimit, u32)]) -> RoleOverrides {
        pairs.iter().copied().collect()
    }

    #[test]
    fn an_account_gets_its_most_generous_role() {
        let rates = Rates::default();
        // No roles with overrides: the defaults.
        let plain = AccountLimits::resolve(&rates, &[]);
        assert_eq!(plain, AccountLimits::defaults(&rates));
        assert_eq!(plain.get(AccountLimit::PendingEmotes), 20);
        assert_eq!(plain.get(AccountLimit::GqlAccount), 600);

        let partner = overrides(&[
            (AccountLimit::PendingEmotes, 100),
            (AccountLimit::GqlAccount, 1200),
        ]);
        let trial = overrides(&[(AccountLimit::PendingEmotes, 5)]);
        let both = AccountLimits::resolve(&rates, &[trial.clone(), partner.clone()]);
        assert_eq!(both.get(AccountLimit::PendingEmotes), 100);
        assert_eq!(both.get(AccountLimit::GqlAccount), 1200);
        // What no role sets stays the default.
        assert_eq!(both.get(AccountLimit::Prefs), rates.prefs.burst);
        // A role alone can lower a limit.
        let lowered = AccountLimits::resolve(&rates, &[trial]);
        assert_eq!(lowered.get(AccountLimit::PendingEmotes), 5);
        // Defaults follow the environment.
        let custom = Rates {
            pending_emotes: 7,
            ..Rates::default()
        };
        assert_eq!(
            AccountLimits::resolve(&custom, &[]).get(AccountLimit::PendingEmotes),
            7
        );
    }

    #[test]
    fn stored_overrides_read_back_and_skip_what_isnt_a_limit() {
        let o = overrides(&[(AccountLimit::Redeem, 3), (AccountLimit::Editors, 500)]);
        let json = overrides_to_json(&o);
        assert_eq!(json, serde_json::json!({ "redeem": 3, "editors": 500 }));
        assert_eq!(overrides_from_json(&json), o);
        let messy = serde_json::json!({
            "redeem": 3, "nope": 5, "prefs": 0, "checkout": -1, "editors": "9", "gql_account": 2_000_000
        });
        assert_eq!(
            overrides_from_json(&messy),
            overrides(&[(AccountLimit::Redeem, 3)])
        );
        assert!(overrides_from_json(&serde_json::json!([])).is_empty());
        for l in AccountLimit::ALL {
            assert_eq!(AccountLimit::from_key(l.key()), Some(l));
        }
        assert_eq!(AccountLimit::ALL.len(), 22);
        // A subscriber role gives a personal set 10 slots, else 3 (ADR 0038).
        let sub = overrides(&[(AccountLimit::PersonalSetSlots, 10)]);
        assert_eq!(
            AccountLimits::resolve(&Rates::default(), &[]).get(AccountLimit::PersonalSetSlots),
            3
        );
        assert_eq!(
            AccountLimits::resolve(&Rates::default(), &[sub]).get(AccountLimit::PersonalSetSlots),
            10
        );
        // A role can raise the most slots a set may have (a subscriber role: 2.500).
        let rates = Rates::default();
        assert_eq!(
            AccountLimits::resolve(&rates, &[]).get(AccountLimit::SetCapacityMax),
            1000
        );
        let sub = overrides(&[(AccountLimit::SetCapacityMax, 2500)]);
        assert_eq!(
            AccountLimits::resolve(&rates, &[sub]).get(AccountLimit::SetCapacityMax),
            2500
        );
        assert_eq!(AccountLimit::SetCapacityMax.key(), "set_capacity_max");
        assert!(
            Limits::new(rates, false)
                .take(AccountLimit::SetCapacityMax, "a", None)
                .is_ok()
        );
    }

    #[test]
    fn media_limits_resolve_per_kind_from_the_most_generous_role() {
        let rates = Rates::default();
        let plain = AccountLimits::resolve(&rates, &[]);
        assert_eq!(plain.media(MediaKind::Badge), MediaConfig::current().badge);
        let supporter = overrides(&[
            (AccountLimit::BadgeMaxSide, 4096),
            (AccountLimit::PaintMaxBytes, 12 * 1024 * 1024),
        ]);
        let small = overrides(&[(AccountLimit::BadgeMaxSide, 512)]);
        let both = AccountLimits::resolve(&rates, &[small.clone(), supporter.clone()]);
        let badge = both.media(MediaKind::Badge);
        // A badge's file size is the same for everyone, whatever a role says.
        assert_eq!((badge.max_side, badge.max_bytes), (4096, 24 * 1024 * 1024));
        // The other kinds and numbers keep their defaults, or the role's.
        assert_eq!(badge.max_frames, MediaConfig::current().badge.max_frames);
        let paint = both.media(MediaKind::Paint);
        assert_eq!(paint.max_bytes, 12 * 1024 * 1024);
        assert_eq!(paint.max_side, MediaConfig::current().paint.max_side);
        // Lowered when it is the only role that says.
        let lowered = AccountLimits::resolve(&rates, &[small]);
        assert_eq!(lowered.media(MediaKind::Badge).max_side, 512);
    }

    #[test]
    fn emotes_are_not_a_role_limit_and_stored_emote_keys_read_as_nothing() {
        for key in ["emote_max_bytes", "emote_max_side", "emote_max_frames"] {
            assert!(AccountLimit::from_key(key).is_none(), "{key}");
        }
        let stored = serde_json::json!({
            "emote_max_side": 1500,
            "emote_max_bytes": 4_194_304,
            "badge_max_side": 512
        });
        assert_eq!(
            overrides_from_json(&stored),
            overrides(&[(AccountLimit::BadgeMaxSide, 512)])
        );
        // A badge file size a role kept from before is skipped the same way (ADR 0115).
        assert!(AccountLimit::from_key("badge_max_bytes").is_none());
        for bytes in [1_u64, 1_000, 16 << 20, 1 << 40] {
            let old = overrides_from_json(&serde_json::json!({ "badge_max_bytes": bytes }));
            assert!(old.is_empty());
            let badge = AccountLimits::resolve(&Rates::default(), &[old]).media(MediaKind::Badge);
            assert_eq!(badge, MediaConfig::current().badge);
        }
        assert_eq!(AccountLimit::BadgeMaxSide.max_value(), 4096);
        assert_eq!(AccountLimit::BadgeMaxSide.group(), LimitGroup::Media);
    }

    #[test]
    fn an_account_counts_under_its_own_rate() {
        let l = Limits::default();
        let raised = Uuid::from_u128(1);
        l.accounts.put(
            raised,
            Arc::new(AccountLimits::resolve(
                &l.rates,
                &[overrides(&[(AccountLimit::DataExport, 7)])],
            )),
        );
        assert_eq!(
            l.rate(AccountLimit::DataExport, Some(raised)),
            Rate::per_hour(7)
        );
        assert_eq!(
            l.rate(AccountLimit::DataExport, Some(Uuid::from_u128(2))),
            Rate::per_hour(5)
        );
        assert_eq!(l.rate(AccountLimit::DataExport, None), Rate::per_hour(5));
        for _ in 0..7 {
            assert!(l.take(AccountLimit::DataExport, "a", Some(raised)).is_ok());
        }
        assert!(l.take(AccountLimit::DataExport, "a", Some(raised)).is_err());
        for _ in 0..5 {
            assert!(l.take(AccountLimit::DataExport, "b", None).is_ok());
        }
        assert!(l.take(AccountLimit::DataExport, "b", None).is_err());
        // The upload counts aren't buckets.
        assert!(l.take(AccountLimit::PendingEmotes, "a", None).is_ok());
        // Forgotten: back to the defaults until read again.
        l.forget(raised);
        assert_eq!(
            l.rate(AccountLimit::DataExport, Some(raised)),
            Rate::per_hour(5)
        );
        l.accounts.put(raised, l.defaults.clone());
        l.forget_all();
        assert!(l.accounts.get(raised).is_none());
    }

    #[test]
    fn the_answer_says_when_to_retry() {
        use axum::http::header::RETRY_AFTER;
        let r = too_many(std::time::Duration::from_millis(1500));
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(r.headers()[RETRY_AFTER], "2");
    }
}
