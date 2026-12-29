//! Importing your own emotes from 7TV, BTTV and FFZ (ADR 0043).
//!
//! An account imports only emotes it uploaded there: the provider's owner record must be linked
//! to a Twitch or Kick account the account signed in with here (its verified identities), checked
//! again when the import starts. Nothing about anyone else's emotes is kept.
//!
//! - [`sources`]: per provider, whether it can be used, how many emotes could come, how many came.
//! - [`preview`]: the emotes that could come, with what they are there and what they get here.
//! - [`start`]: a background job ([`run`]) that downloads each picture from the provider's CDN,
//!   runs it through the upload checks (`upload::check_file`, the block list, and the refusal of a
//!   picture that is someone else's emote already), and makes the emote with the statuses carried
//!   over. Each emote is remembered by (provider, external ID), so it never comes twice. One that
//!   was deleted here can come again, and waits for review then whatever the provider says, as does
//!   a picture staff refused from the account before. One running import per account, at most
//!   [`MAX_PER_IMPORT`] emotes; it stops when the account is restricted from uploading, blocked or
//!   deleted. No database connection is held while a picture is fetched, nor while one with new
//!   bytes is stored.
//! - Each imported emote gives its owner a flat +1 upload standing (never the streak step, and
//!   nothing while the rating is paused), once for each emote of the provider, and starts the decay
//!   clock again as an upload does (ADR 0041, amendment 3). A reviewer approving one later earns
//!   nothing more. They don't count against the pending-upload cap.

pub mod names;
pub mod providers;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_graphql::{Enum, InputObject, SimpleObject};
use bytes::Bytes;
use cyex_tv_auth::Caller;
use cyex_tv_db::emotes::{self, NewEmote};
use cyex_tv_db::files::{self, NewFile};
use cyex_tv_db::imports::Remembered;
use cyex_tv_db::{DbError, accounts, audit, blocklist, ids, imports, jobs, similar};
use cyex_tv_media::Limits;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::ApprovalState;
use cyex_tv_shared::permissions;
use cyex_tv_storage::{Put, original_key};
use serde_json::json;
use sqlx::Connection;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::errors::{
    bad, conflict, db_error, forbidden, not_found, parse_id, rate_limited_in, sqlx_error,
};
use crate::state::AppState;
use crate::upload::CheckedFile;
pub use providers::{Candidate, Fetch, HttpFetch, Linked, Lookup, LookupError, StaticFetch};

/// The most emotes one import takes.
pub const MAX_PER_IMPORT: usize = 1000;
/// How long a provider lookup is reused for previews and the sources list.
pub const CACHE_TTL: Duration = Duration::from_secs(300);
/// The longest one request waits for its turn and a provider's answer.
const LOOKUP_DEADLINE: Duration = Duration::from_secs(20);
/// Imports running at once on one api instance; the rest wait their turn.
pub const RUNNING_AT_ONCE: usize = 2;

/// A provider emotes can be imported from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Enum)]
#[graphql(name = "ImportProvider")]
pub enum Provider {
    /// 7TV, for Twitch and Kick accounts.
    SevenTv,
    /// BetterTTV, for Twitch accounts.
    Bttv,
    /// FrankerFaceZ, for Twitch accounts.
    Ffz,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::SevenTv, Provider::Bttv, Provider::Ffz];

    /// As stored (`imported_emotes.provider`, `emotes.imported_from`) and audited.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SevenTv => "7tv",
            Self::Bttv => "bttv",
            Self::Ffz => "ffz",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == raw)
    }

    /// How people write it.
    pub fn label(self) -> &'static str {
        match self {
            Self::SevenTv => "7TV",
            Self::Bttv => "BTTV",
            Self::Ffz => "FFZ",
        }
    }
}

/// Why a provider can't be used right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum)]
pub enum ImportUnavailableReason {
    /// None of your linked accounts has an account there.
    NoAccount,
    /// The provider needs a platform you haven't linked (BTTV and FFZ: Twitch).
    NotLinked,
    /// The provider couldn't be reached. Try again later.
    ProviderUnavailable,
}

/// One provider, as the import page lists it.
#[derive(Clone, Debug, SimpleObject)]
pub struct ImportSource {
    pub provider: Provider,
    /// How people write it: `7TV`, `BTTV`, `FFZ`.
    pub name: String,
    /// It can be used: an account was found there.
    pub available: bool,
    /// Why not, when it can't.
    pub reason: Option<ImportUnavailableReason>,
    /// The same in plain words, for the page.
    pub message: Option<String>,
    /// Emotes you could bring in now (yours there, not imported yet).
    pub importable: i32,
    /// Emotes you already brought in from it.
    pub already_imported: i32,
    /// Something to know about this provider (BTTV: emotes only shared into other channels can't
    /// be found).
    pub note: Option<String>,
    /// Your import from it that is still running, if any.
    pub running_job_id: Option<String>,
}

/// One emote you could bring in.
#[derive(Clone, Debug, SimpleObject)]
#[graphql(name = "ImportPreviewEmote")]
pub struct PreviewEmote {
    /// Its ID at the provider; pass it to `startImport`.
    pub external_id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub animated: bool,
    /// The size of the provider's picture, when it says (BTTV often doesn't).
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// Where its listing stands there, in plain words ("Listed publicly on 7TV").
    pub origin_listing: String,
    /// Where its personal use stands there, in plain words.
    pub origin_personal: String,
    /// The public listing it gets here.
    pub public_listing: ApprovalState,
    /// The personal use it gets here.
    pub personal_use: ApprovalState,
    /// Why personal use is decided already (denied there, or wider than 3:1).
    pub personal_reason: Option<String>,
    /// It comes in private.
    pub private: bool,
    pub zero_width: bool,
    /// Plain notes to show with it.
    pub notes: Vec<String>,
    /// A picture of it on the provider's CDN.
    pub preview_url: String,
    /// It came in before; a new import skips it.
    pub already_imported: bool,
    /// The emote it became here, when already imported.
    pub emote_id: Option<String>,
    /// Ticked by default: everything not imported yet (private ones too, which come in private).
    pub checked: bool,
}

/// What `importPreview` found.
#[derive(Clone, Debug, SimpleObject)]
pub struct ImportPreview {
    pub provider: Provider,
    pub emotes: Vec<PreviewEmote>,
    pub note: Option<String>,
    /// The most emotes one import takes (1000).
    pub max_per_import: i32,
}

/// Where an import job stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum)]
pub enum ImportJobState {
    Running,
    Done,
    /// It stopped: `error` says why. What was imported stays.
    Failed,
}

/// What happened to one emote of an import.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum)]
pub enum ImportOutcome {
    Imported,
    /// Left out on purpose: `reason` says why (already imported, not yours any more, ...).
    Skipped,
    /// It couldn't be brought in: `reason` says why (the picture, the name, ...).
    Failed,
}

#[derive(Clone, Debug, SimpleObject)]
pub struct ImportJobItem {
    pub external_id: String,
    pub name: String,
    pub outcome: ImportOutcome,
    pub reason: Option<String>,
    /// The emote made, for imported ones.
    pub emote_id: Option<String>,
}

/// An import and its progress.
#[derive(Clone, Debug, SimpleObject)]
pub struct ImportJob {
    pub id: String,
    pub provider: Provider,
    pub state: ImportJobState,
    /// Emotes in this import.
    pub total: i32,
    /// Emotes handled so far: `imported + skipped + failed`.
    pub done: i32,
    pub imported: i32,
    pub skipped: i32,
    pub failed: i32,
    /// Why it stopped, when `FAILED`.
    pub error: Option<String>,
    /// Every emote handled so far, in order.
    pub items: Vec<ImportJobItem>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

#[derive(Clone, Debug, InputObject)]
pub struct StartImportInput {
    pub provider: Provider,
    /// The emotes to bring in, by `externalId` (at most 1000). Left out: every emote the preview
    /// ticks by default.
    pub external_ids: Option<Vec<String>>,
}

/// A lookup and when it was made.
type Cached = (Instant, Result<Lookup, LookupError>);

/// The import's shared parts: how providers are reached, the lookup cache, and the turns.
pub struct Imports {
    fetch: Arc<dyn Fetch>,
    cache: Mutex<HashMap<(Uuid, Provider), Cached>>,
    /// Provider lookups go one account at a time.
    lookups: tokio::sync::Mutex<()>,
    running: Arc<Semaphore>,
    /// What the name clash check read from the providers (see [`names`]).
    pub names: names::NameCache,
    /// Run imports inside `startImport` instead of in the background (tests).
    inline: bool,
}

impl Imports {
    pub fn new(fetch: Arc<dyn Fetch>) -> Self {
        Self {
            fetch,
            cache: Mutex::new(HashMap::new()),
            lookups: tokio::sync::Mutex::new(()),
            running: Arc::new(Semaphore::new(RUNNING_AT_ONCE)),
            names: names::NameCache::default(),
            inline: false,
        }
    }

    /// No provider can be reached: every source reads as unavailable. The default until `main`
    /// sets the real one, so tests never touch the network.
    pub fn offline() -> Self {
        Self::new(Arc::new(StaticFetch::offline()))
    }

    /// The real providers.
    pub fn http() -> Result<Self, reqwest::Error> {
        Ok(Self::new(Arc::new(HttpFetch::new()?)))
    }

    /// Imports finish before `startImport` answers.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// The provider reader, for the name clash check.
    pub fn fetcher(&self) -> &dyn Fetch {
        self.fetch.as_ref()
    }

    async fn lookup(
        &self,
        account: Uuid,
        provider: Provider,
        linked: &[Linked],
        fresh: bool,
    ) -> Result<Lookup, LookupError> {
        let asked = Instant::now();
        if !fresh && let Some(hit) = self.cached(account, provider, None) {
            return hit;
        }
        let turn = async {
            let _turn = self.lookups.lock().await;
            // Another request of the same account may have looked while this one waited.
            if let Some(hit) = self.cached(account, provider, fresh.then_some(asked)) {
                return hit;
            }
            let found = providers::lookup(self.fetch.as_ref(), provider, linked).await;
            if let Ok(mut cache) = self.cache.lock() {
                cache.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
                cache.insert((account, provider), (Instant::now(), found.clone()));
            }
            found
        };
        tokio::time::timeout(LOOKUP_DEADLINE, turn)
            .await
            .unwrap_or(Err(LookupError::Unavailable))
    }

    /// What was found for the account within [`CACHE_TTL`], and not before `since`.
    fn cached(
        &self,
        account: Uuid,
        provider: Provider,
        since: Option<Instant>,
    ) -> Option<Result<Lookup, LookupError>> {
        let cache = self.cache.lock().ok()?;
        let (at, found) = cache.get(&(account, provider))?;
        (at.elapsed() < CACHE_TTL && since.is_none_or(|s| *at >= s)).then(|| found.clone())
    }
}

fn unavailable_reason(err: LookupError) -> ImportUnavailableReason {
    match err {
        LookupError::NoAccount => ImportUnavailableReason::NoAccount,
        LookupError::NotLinked => ImportUnavailableReason::NotLinked,
        LookupError::Unavailable => ImportUnavailableReason::ProviderUnavailable,
    }
}

fn unavailable_message(provider: Provider, err: LookupError) -> String {
    let name = provider.label();
    match err {
        LookupError::NoAccount => {
            format!("None of the accounts you signed in with has a {name} account.")
        }
        LookupError::NotLinked => format!(
            "{name} works with Twitch accounts only. Link your Twitch account to import from {name}."
        ),
        LookupError::Unavailable => {
            format!("We couldn't reach {name} right now. Try again in a few minutes.")
        }
    }
}

/// A lookup failure as an API error.
fn lookup_error(provider: Provider, err: LookupError) -> ApiError {
    let message = unavailable_message(provider, err);
    match err {
        LookupError::NoAccount => ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "import_no_account",
            message,
        ),
        LookupError::NotLinked => ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "import_not_linked",
            message,
        ),
        LookupError::Unavailable => ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "import_unavailable",
            message,
        )
        .retry_after(60),
    }
}

/// The verified Twitch and Kick accounts the account signed in with.
async fn linked(conn: &mut sqlx::PgConnection, account: Uuid) -> ApiResult<Vec<Linked>> {
    Ok(accounts::identities(conn, account)
        .await
        .map_err(db_error)?
        .into_iter()
        .filter(|i| i.platform.has_channel())
        .map(|i| Linked {
            platform: i.platform,
            platform_user_id: i.platform_user_id,
        })
        .collect())
}

async fn imported_map(
    conn: &mut sqlx::PgConnection,
    provider: Provider,
    lookup: &Lookup,
) -> ApiResult<HashMap<String, Uuid>> {
    let ids: Vec<String> = lookup
        .candidates
        .iter()
        .map(|c| c.external_id.clone())
        .collect();
    Ok(imports::already_imported(conn, provider.as_str(), &ids)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect())
}

/// Every provider and where you stand with it.
pub async fn sources(state: &AppState, caller: &Caller) -> ApiResult<Vec<ImportSource>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let linked = linked(&mut conn, caller.account_id).await?;
    let running = imports::running(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    // No connection is held while a provider answers.
    drop(conn);
    let mut out = Vec::new();
    for provider in Provider::ALL {
        let found = state
            .imports
            .lookup(caller.account_id, provider, &linked, false)
            .await;
        let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
        let already = imports::count_imported(&mut conn, caller.account_id, provider.as_str())
            .await
            .map_err(db_error)?;
        let running_job_id = running
            .as_ref()
            .filter(|r| r.provider == provider.as_str())
            .map(|r| ids::to_text(r.id));
        let source = match found {
            Ok(lookup) => {
                let imported = imported_map(&mut conn, provider, &lookup).await?;
                let importable = lookup
                    .candidates
                    .iter()
                    .filter(|c| !imported.contains_key(&c.external_id))
                    .count();
                ImportSource {
                    provider,
                    name: provider.label().to_owned(),
                    available: true,
                    reason: None,
                    message: None,
                    importable: i32::try_from(importable).unwrap_or(i32::MAX),
                    already_imported: i32::try_from(already).unwrap_or(i32::MAX),
                    note: lookup.note,
                    running_job_id,
                }
            }
            Err(err) => ImportSource {
                provider,
                name: provider.label().to_owned(),
                available: false,
                reason: Some(unavailable_reason(err)),
                message: Some(unavailable_message(provider, err)),
                importable: 0,
                already_imported: i32::try_from(already).unwrap_or(i32::MAX),
                note: (provider == Provider::Bttv).then(|| providers::BTTV_NOTE.to_owned()),
                running_job_id,
            },
        };
        out.push(source);
    }
    Ok(out)
}

fn preview_emote(c: Candidate, imported: Option<Uuid>) -> PreviewEmote {
    let side = |v: Option<u32>| v.map(|n| i32::try_from(n).unwrap_or(i32::MAX));
    PreviewEmote {
        width: side(c.width),
        height: side(c.height),
        already_imported: imported.is_some(),
        emote_id: imported.map(ids::to_text),
        checked: c.checked && imported.is_none(),
        external_id: c.external_id,
        name: c.name,
        tags: c.tags,
        animated: c.animated,
        origin_listing: c.origin_listing,
        origin_personal: c.origin_personal,
        public_listing: c.listing,
        personal_use: c.personal,
        personal_reason: c.personal_reason,
        private: c.private,
        zero_width: c.zero_width,
        notes: c.notes,
        preview_url: c.preview_url,
    }
}

/// The emotes you could bring in from `provider`.
pub async fn preview(
    state: &AppState,
    caller: &Caller,
    provider: Provider,
) -> ApiResult<ImportPreview> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let linked = linked(&mut conn, caller.account_id).await?;
    // No connection is held while the provider answers.
    drop(conn);
    let lookup = state
        .imports
        .lookup(caller.account_id, provider, &linked, false)
        .await
        .map_err(|err| lookup_error(provider, err))?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let imported = imported_map(&mut conn, provider, &lookup).await?;
    let external: Vec<String> = lookup
        .candidates
        .iter()
        .map(|c| c.external_id.clone())
        .collect();
    let before: HashSet<String> = imports::came_before(&mut conn, provider.as_str(), &external)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    Ok(ImportPreview {
        provider,
        note: lookup.note.clone(),
        emotes: lookup
            .candidates
            .into_iter()
            .map(|mut c| {
                if before.contains(&c.external_id) {
                    c.starts_over();
                    c.notes.push(CAME_BEFORE_NOTE.to_owned());
                }
                let done = imported.get(&c.external_id).copied();
                preview_emote(c, done)
            })
            .collect(),
        max_per_import: i32::try_from(MAX_PER_IMPORT).unwrap_or(i32::MAX),
    })
}

fn view(job: &imports::Import, items: Vec<imports::Item>) -> ImportJob {
    let count = |o: &str| {
        i32::try_from(items.iter().filter(|i| i.outcome == o).count()).unwrap_or(i32::MAX)
    };
    let (imported, skipped, failed) = (count("imported"), count("skipped"), count("failed"));
    let time =
        |t: chrono::DateTime<chrono::Utc>| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    ImportJob {
        id: ids::to_text(job.id),
        provider: Provider::parse(&job.provider).unwrap_or(Provider::SevenTv),
        state: match job.state.as_str() {
            "running" => ImportJobState::Running,
            "done" => ImportJobState::Done,
            _ => ImportJobState::Failed,
        },
        total: job.total,
        done: imported + skipped + failed,
        imported,
        skipped,
        failed,
        error: job.error.clone(),
        items: items
            .into_iter()
            .map(|i| ImportJobItem {
                outcome: match i.outcome.as_str() {
                    "imported" => ImportOutcome::Imported,
                    "skipped" => ImportOutcome::Skipped,
                    _ => ImportOutcome::Failed,
                },
                external_id: i.external_id,
                name: i.name,
                reason: i.reason,
                emote_id: i.emote_id.map(ids::to_text),
            })
            .collect(),
        created_at: time(job.created_at),
        finished_at: job.finished_at.map(time),
    }
}

/// One of your imports. Someone else's reads as not found.
pub async fn job(state: &AppState, caller: &Caller, id: &str) -> ApiResult<ImportJob> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let job = imports::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .filter(|j| j.account_id == caller.account_id)
        .ok_or_else(not_found)?;
    let items = imports::items(&mut conn, id).await.map_err(db_error)?;
    Ok(view(&job, items))
}

/// Provider IDs as sent: letters and digits, at most 64.
fn clean_external_ids(raw: &[String]) -> ApiResult<Vec<String>> {
    if raw.len() > MAX_PER_IMPORT {
        return Err(ApiError::limit(
            "too_many",
            format!("One import takes up to {MAX_PER_IMPORT} emotes. Import the rest after it."),
            cyex_tv_shared::limit_errors::n(MAX_PER_IMPORT),
            cyex_tv_shared::limit_errors::n(raw.len()),
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in raw {
        let id = id.trim();
        if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(bad(
                "bad_request",
                "Each emote is named by the ID the preview gives it.",
            ));
        }
        if seen.insert(id.to_owned()) {
            out.push(id.to_owned());
        }
    }
    Ok(out)
}

/// What an import will do: the emotes to bring in, and the asked-for ones that can't come.
struct Plan {
    emotes: Vec<Candidate>,
    gone: Vec<String>,
}

/// Starts an import of your emotes from `input.provider`. Ownership is looked up again now (no
/// cached answer). With `externalIds`, those emotes (each must still be yours there; one that
/// isn't, or was imported already, is listed as skipped); without, every emote the preview ticks.
pub async fn start(
    state: &AppState,
    caller: &Caller,
    input: StartImportInput,
) -> ApiResult<ImportJob> {
    let provider = input.provider;
    let asked = input
        .external_ids
        .as_deref()
        .map(clean_external_ids)
        .transpose()?;
    let Some(store) = state.store.clone() else {
        return Err(ApiError::unavailable("Imports aren't available right now."));
    };
    crate::linked_accounts::may_upload(caller)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let account = accounts::get(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if account.restricted_at.is_some() {
        return Err(ApiError::new(
            axum::http::StatusCode::FORBIDDEN,
            "restricted",
            "Your account can't upload right now, so it can't import either.",
        ));
    }
    if !crate::catalog::holds(&mut conn, caller, permissions::EMOTES_UPLOAD).await? {
        return Err(forbidden(
            "Your roles don't allow uploading emotes, so you can't import them either.",
        ));
    }
    imports::close_stale(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    if imports::running(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .is_some()
    {
        return Err(already_running());
    }
    let linked = linked(&mut conn, caller.account_id).await?;
    state
        .limits
        .import_starts
        .check(&ids::to_text(caller.account_id))
        .map_err(|wait| rate_limited_in("Too many imports. Try again in a while.", wait))?;
    // No connection is held while the provider answers.
    drop(conn);
    let lookup = state
        .imports
        .lookup(caller.account_id, provider, &linked, true)
        .await
        .map_err(|err| lookup_error(provider, err))?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let imported = imported_map(&mut conn, provider, &lookup).await?;
    let plan = match asked {
        Some(asked) => {
            let mut by_id: HashMap<String, Candidate> = lookup
                .candidates
                .into_iter()
                .map(|c| (c.external_id.clone(), c))
                .collect();
            let mut plan = Plan {
                emotes: Vec::new(),
                gone: Vec::new(),
            };
            for id in asked {
                match by_id.remove(&id) {
                    Some(c) => plan.emotes.push(c),
                    None => plan.gone.push(id),
                }
            }
            plan
        }
        None => Plan {
            emotes: lookup
                .candidates
                .into_iter()
                .filter(|c| c.checked && !imported.contains_key(&c.external_id))
                .take(MAX_PER_IMPORT)
                .collect(),
            gone: Vec::new(),
        },
    };
    let total = plan.emotes.len() + plan.gone.len();
    let job = imports::create(
        &mut conn,
        caller.account_id,
        provider.as_str(),
        i32::try_from(total).unwrap_or(i32::MAX),
    )
    .await
    .map_err(db_error)?
    .ok_or_else(already_running)?;
    drop(conn);
    let task = run(
        state.clone(),
        store,
        caller.account_id,
        job.id,
        provider,
        plan,
    );
    if state.imports.inline {
        task.await;
    } else {
        tokio::spawn(task);
    }
    self::job(state, caller, &ids::to_text(job.id)).await
}

fn already_running() -> ApiError {
    conflict(
        "import_running",
        "An import of yours is still running. Wait until it finishes to start another.",
    )
}

/// Runs an import to its end, one emote at a time, and tells the account when it is done.
async fn run(
    state: AppState,
    store: cyex_tv_storage::Store,
    account: Uuid,
    job_id: Uuid,
    provider: Provider,
    plan: Plan,
) {
    // Wait for a turn, keeping the job alive meanwhile so it doesn't read as cut off.
    let permit = loop {
        match tokio::time::timeout(
            Duration::from_secs(60),
            state.imports.running.clone().acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => break Some(permit),
            Ok(Err(_)) => break None,
            Err(_) => {
                if let Ok(mut conn) = state.db.acquire().await {
                    let _ =
                        sqlx::query("UPDATE emote_imports SET updated_at = now() WHERE id = $1")
                            .bind(job_id)
                            .execute(&mut *conn)
                            .await;
                }
            }
        }
    };
    let error = match permit {
        Some(_permit) => run_items(&state, &store, account, job_id, provider, plan)
            .await
            .err(),
        None => Some("Imports aren't available right now.".to_owned()),
    };
    let Ok(mut conn) = state.db.acquire().await else {
        tracing::error!(job = %ids::to_text(job_id), "an import couldn't be closed");
        return;
    };
    if let Err(err) = imports::finish(&mut conn, job_id, error.as_deref()).await {
        tracing::error!(error = %err, "closing an import failed");
        return;
    }
    let items = imports::items(&mut conn, job_id).await.unwrap_or_default();
    let count = |o: &str| items.iter().filter(|i| i.outcome == o).count();
    if let Err(err) = crate::account::notify(
        &mut conn,
        account,
        "emote.import_finished",
        &json!({
            "import_id": ids::to_text(job_id),
            "provider": provider.as_str(),
            "imported": count("imported"),
            "skipped": count("skipped"),
            "failed": count("failed"),
            "error": error,
        }),
    )
    .await
    {
        tracing::warn!(
            code = err.code,
            "telling an account its import finished failed"
        );
    }
    tracing::info!(
        job = %ids::to_text(job_id),
        provider = provider.as_str(),
        imported = count("imported"),
        skipped = count("skipped"),
        failed = count("failed"),
        "emote import finished"
    );
}

/// Why one emote didn't come.
enum Miss {
    Skipped(String),
    Failed(String),
    /// The account can't import any more: nothing else comes either.
    Stopped,
}

/// Why an import stopped for its account.
const STOPPED: &str = "Your account can't upload right now, so the import stopped.";
/// In the preview, for an emote that was imported before and deleted here since.
const CAME_BEFORE_NOTE: &str = "You imported this one before, so it waits for review.";

async fn run_items(
    state: &AppState,
    store: &cyex_tv_storage::Store,
    account: Uuid,
    job_id: Uuid,
    provider: Provider,
    plan: Plan,
) -> Result<(), String> {
    let stopped = |err: &dyn std::fmt::Display| {
        tracing::error!(error = %err, "an import stopped");
        "Something went wrong on our end, so the import stopped. Start it again to bring in the rest."
            .to_owned()
    };
    let mut conn = state.db.acquire().await.map_err(|e| stopped(&e))?;
    for id in plan.gone {
        record(
            &mut conn,
            job_id,
            &id,
            &id,
            Miss::Skipped(format!(
                "This emote isn't one of yours on {} any more.",
                provider.label()
            )),
        )
        .await
        .map_err(|e| stopped(&e))?;
    }
    drop(conn);
    for mut c in plan.emotes {
        match import_one(state, store, account, job_id, provider, &mut c).await {
            Ok(()) => {}
            Err(Miss::Stopped) => return Err(STOPPED.to_owned()),
            Err(miss) => {
                let mut conn = state.db.acquire().await.map_err(|e| stopped(&e))?;
                record(&mut conn, job_id, &c.external_id, &c.name, miss)
                    .await
                    .map_err(|e| stopped(&e))?;
            }
        }
    }
    Ok(())
}

async fn record(
    conn: &mut sqlx::PgConnection,
    job_id: Uuid,
    external_id: &str,
    name: &str,
    miss: Miss,
) -> Result<(), cyex_tv_db::DbError> {
    let (outcome, reason) = match miss {
        Miss::Skipped(r) => ("skipped", r),
        Miss::Failed(r) => ("failed", r),
        Miss::Stopped => ("failed", STOPPED.to_owned()),
    };
    imports::record(
        conn,
        job_id,
        &imports::Item {
            external_id: external_id.to_owned(),
            name: if name.is_empty() {
                external_id.to_owned()
            } else {
                name.to_owned()
            },
            outcome: outcome.to_owned(),
            reason: Some(reason),
            emote_id: None,
        },
    )
    .await
}

/// Refuses a picture as an upload is: staff blocked it, or someone else's emote is the same
/// picture (`similar`; one that only looks alike comes, since nobody is there to ask).
async fn picture_check(
    conn: &mut sqlx::PgConnection,
    account: Uuid,
    checked: &CheckedFile,
) -> Result<Result<(), Miss>, DbError> {
    let mut hashes: Vec<i64> = checked
        .probe
        .frame_hashes
        .iter()
        .map(|h| i64::from_ne_bytes(h.to_ne_bytes()))
        .collect();
    hashes.push(checked.dhash);
    let pixels = Some(&checked.probe.pixel_hash);
    if blocklist::check_picture(conn, &checked.sha256, pixels, &hashes)
        .await?
        .is_some()
    {
        return Ok(Err(Miss::Failed(
            "This image can't be uploaded to cyex.tv.".to_owned(),
        )));
    }
    let same = similar::find(
        conn,
        &similar::Lookup {
            sha256: &checked.sha256,
            pixel_hash: Some(&checked.probe.pixel_hash),
            dhash: None,
            own: &[account],
            related_to: None,
            reveal_all: false,
            limit: 1,
        },
    )
    .await?;
    if same.iter().any(|m| m.identical) {
        return Ok(Err(Miss::Skipped(
            "This image is already an emote on cyex.tv, so it can't be imported again.".to_owned(),
        )));
    }
    Ok(Ok(()))
}

/// Tags as an upload takes them: the ones that pass, at most 10.
fn usable_tags(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in raw.iter().take(100) {
        if let Ok(clean) = crate::moderation::clean_tags(std::slice::from_ref(tag)) {
            for t in clean {
                if !out.contains(&t) && out.len() < crate::moderation::MAX_TAGS {
                    out.push(t);
                }
            }
        }
    }
    out
}

const ALREADY: &str = "Already imported.";

async fn import_one(
    state: &AppState,
    store: &cyex_tv_storage::Store,
    account: Uuid,
    job_id: Uuid,
    provider: Provider,
    c: &mut Candidate,
) -> Result<(), Miss> {
    let internal = |err: &dyn std::fmt::Display| {
        tracing::error!(error = %err, "importing an emote failed");
        Miss::Failed("Something went wrong on our end. Try this one again later.".to_owned())
    };
    let mut conn = state.db.acquire().await.map_err(|e| internal(&e))?;
    if !imports::may_go_on(&mut conn, account)
        .await
        .map_err(|e| internal(&e))?
    {
        return Err(Miss::Stopped);
    }
    if !imports::already_imported(
        &mut conn,
        provider.as_str(),
        std::slice::from_ref(&c.external_id),
    )
    .await
    .map_err(|e| internal(&e))?
    .is_empty()
    {
        return Err(Miss::Skipped(ALREADY.to_owned()));
    }
    let blocked = crate::name_settings::blocked(state, &mut conn)
        .await
        .map_err(|e| internal(&e.message))?;
    let name = crate::catalog::member_name(c.name.trim(), &blocked)
        .map_err(|e| Miss::Failed(e.message))?
        .to_owned();
    let tags = usable_tags(&c.tags);
    drop(conn);

    // The best source first; one that can't be downloaded or read gives way to the next best
    // (a format we don't read, a broken file), and the first problem is the one reported.
    let limits = Limits::emote();
    let sources: Vec<String> = std::iter::once(c.image_url.clone())
        .chain(c.fallback_urls.iter().cloned())
        .collect();
    let mut first_miss: Option<Miss> = None;
    let mut got: Option<(Bytes, crate::upload::CheckedFile)> = None;
    for url in &sources {
        let miss = match state.imports.fetch.get(url, limits.max_bytes).await {
            Ok(r) if r.status == 200 => match crate::upload::check_file(&r.body).await {
                Ok(checked) => {
                    got = Some((r.body, checked));
                    break;
                }
                Err(e) => Miss::Failed(e.message),
            },
            Ok(_) | Err(providers::FetchError::Refused(_)) => Miss::Failed(format!(
                "The picture couldn't be downloaded from {}.",
                provider.label()
            )),
            Err(providers::FetchError::Unavailable(why)) if why.contains("too big") => {
                Miss::Failed(crate::upload::too_large().message)
            }
            Err(providers::FetchError::Unavailable(_)) => Miss::Failed(format!(
                "{} didn't send the picture in time. Try this one again later.",
                provider.label()
            )),
        };
        first_miss.get_or_insert(miss);
    }
    let Some((bytes, checked)) = got else {
        return Err(first_miss.unwrap_or_else(|| {
            Miss::Failed(format!(
                "The picture couldn't be downloaded from {}.",
                provider.label()
            ))
        }));
    };
    let probe = &checked.probe;
    c.apply_shape(probe.width, probe.height);

    let mut conn = state.db.acquire().await.map_err(|e| internal(&e))?;
    picture_check(&mut conn, account, &checked)
        .await
        .map_err(|e| internal(&e))??;
    let known = files::find_by_sha256(&mut conn, &checked.sha256)
        .await
        .map_err(|e| internal(&e))?
        .is_some();
    drop(conn);
    let key = original_key(&checked.sha_hex);
    let put = Put {
        content_type: probe.format.mime(),
        cache_control: None,
    };

    let mut conn = state.db.acquire().await.map_err(|e| internal(&e))?;
    let mut tx = conn.begin().await.map_err(|e| internal(&e))?;
    if !imports::may_go_on(&mut tx, account)
        .await
        .map_err(|e| internal(&e))?
    {
        return Err(Miss::Stopped);
    }
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    let (file, make) = files::take(
        &mut tx,
        &NewFile {
            sha256: &checked.sha256,
            dhash: Some(checked.dhash),
            mime: probe.format.mime(),
            width: side(probe.width),
            height: side(probe.height),
            frame_count: side(probe.frames),
            storage_key: &key,
        },
        &probe.pixel_hash,
    )
    .await
    .map_err(|e| internal(&e))?;
    // Once more, now that a takedown of the file waits for this one or has ended: it may have been
    // blocked, or uploaded by someone else, meanwhile.
    picture_check(&mut tx, account, &checked)
        .await
        .map_err(|e| internal(&e))??;
    // Known bytes can have lost their original, with what was made from it. Looked for only now
    // that no deletion of the file can run.
    let lost = known && !store.exists(&key).await.map_err(|e| internal(&e))?;
    if lost {
        files::set_variants(&mut tx, file.id, &json!([]))
            .await
            .map_err(|e| internal(&e))?;
    }
    if make || lost {
        jobs::enqueue_turn(
            &mut tx,
            crate::upload::TRANSCODE_JOB,
            &json!({ "file_id": ids::to_text(file.id) }),
            5,
            account,
        )
        .await
        .map_err(|e| internal(&e))?;
    }
    let refused = imports::refused_before(&mut tx, account, file.id)
        .await
        .map_err(|e| internal(&e))?;
    let emote = emotes::create(
        &mut tx,
        &NewEmote {
            owner_account_id: account,
            file_id: Some(file.id),
            name: &name,
            animated: probe.animated,
            zero_width: c.zero_width,
            private: c.private,
            unlisted: false,
            nsfw: false,
        },
    )
    .await
    .map_err(|e| internal(&e))?;
    if !tags.is_empty() {
        emotes::set_tags(&mut tx, emote.id, &tags)
            .await
            .map_err(|e| internal(&e))?;
    }
    let remembered = imports::remember(
        &mut tx,
        provider.as_str(),
        &c.external_id,
        emote.id,
        account,
    )
    .await
    .map_err(|e| internal(&e))?;
    if remembered == Remembered::Taken {
        // Another import got it in first: this one keeps nothing.
        return Err(Miss::Skipped(ALREADY.to_owned()));
    }
    if remembered == Remembered::Again || refused {
        c.starts_over();
    }
    imports::set_carried_status(
        &mut tx,
        emote.id,
        provider.as_str(),
        c.listing,
        c.personal,
        c.personal_reason.as_deref(),
    )
    .await
    .map_err(|e| internal(&e))?;
    audit::write_for(
        &mut tx,
        &audit::NewEntry {
            actor: Some(account),
            action: "emote.imported",
            target_kind: "emote",
            target_id: &ids::to_text(emote.id),
            before: None,
            after: Some(json!({
                "provider": provider.as_str(),
                "external_id": c.external_id,
                "name": name,
                "public_listing": c.listing,
                "personal_use": c.personal,
                "private": c.private,
                "zero_width": c.zero_width,
            })),
        },
        Some(account),
    )
    .await
    .map_err(|e| internal(&e))?;
    imports::record(
        &mut tx,
        job_id,
        &imports::Item {
            external_id: c.external_id.clone(),
            name: name.clone(),
            outcome: "imported".to_owned(),
            reason: None,
            emote_id: Some(emote.id),
        },
    )
    .await
    .map_err(|e| internal(&e))?;
    // An import earns a flat +1 and restarts the decay clock (ADR 0041, amendment 3). One that
    // comes again only restarts the clock, as an upload does.
    let standing = if remembered == Remembered::New {
        crate::karma::import_made(state, &mut tx, account, emote.id).await
    } else {
        crate::karma::upload_made(state, &mut tx, account).await
    };
    standing.map_err(|e| internal(&format!("{e:?}")))?;
    // New bytes, or known ones whose original is gone: stored once nothing can refuse the emote any
    // more, so one that doesn't come in leaves no object behind, and before the campaign rules lock
    // rows other people wait for, as an upload does.
    if !known || lost {
        store
            .put(&key, bytes, put)
            .await
            .map_err(|e| internal(&e))?;
    }
    // Campaign trigger rules on `emotes.imported` (ADR 0060), in a savepoint of this emote's
    // transaction: a failing rule is logged and rolled back, and the import carries on.
    crate::campaign_rules::emotes_imported(
        &mut tx,
        account,
        job_id,
        provider.as_str(),
        probe.animated,
    )
    .await;
    // A running campaign this import opened gives its days now, with the emote (ADR 0081).
    crate::campaigns::give_open_quietly(&mut tx, account).await;
    tx.commit().await.map_err(|e| internal(&e))?;
    Ok(())
}

/// Whether you dismissed the website's import prompt.
pub async fn prompt_seen(state: &AppState, caller: &Caller) -> ApiResult<bool> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    imports::prompt_seen(&mut conn, caller.account_id)
        .await
        .map_err(db_error)
}

/// The website showed the import prompt: it doesn't come back.
pub async fn dismiss_prompt(state: &AppState, caller: &Caller) -> ApiResult<bool> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    imports::set_prompt_seen(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_round_trip() {
        for p in Provider::ALL {
            assert_eq!(Provider::parse(p.as_str()), Some(p));
        }
        assert_eq!(Provider::parse("twitch"), None);
    }

    #[test]
    fn external_ids_are_checked() {
        assert_eq!(
            clean_external_ids(&["a1".into(), "a1".into(), " b2 ".into()]).unwrap(),
            ["a1", "b2"]
        );
        assert!(clean_external_ids(&["../x".into()]).is_err());
        let many: Vec<String> = (0..=MAX_PER_IMPORT).map(|i| format!("e{i}")).collect();
        assert_eq!(clean_external_ids(&many).unwrap_err().code, "too_many");
    }

    #[test]
    fn tags_keep_what_passes() {
        let tags = usable_tags(&["pepe".into(), "bad tag!".into(), "Pepe".into(), "x".into()]);
        assert_eq!(tags, ["pepe", "x"]);
    }
}
