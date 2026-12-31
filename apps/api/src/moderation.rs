//! Emotes after upload: reading one, the owner's edits, deleting, and the review gate (D10).
//!
//! Who sees an emote that isn't approved: its owner and `emotes.review` holders. Deleted emotes
//! are gone for everyone. Approving or rejecting needs `emotes.review` and works only on pending
//! emotes; both are audited, and so is any edit made through `emotes.edit_any`.
//!
//! Account editors (ADR 0014) with `emote_manage` on every set see, change and delete the owner's
//! emotes as the owner does. Giving an emote away is the owner's alone (`transfers`; the
//! `emote_transfer` flag is retired, amendment 2026/11/22). Each such change is audited with the editor as actor, `"via": "account_editor"`
//! and the owner as subject. A hold on uploads of the editor or the owner refuses them.

use std::collections::{BTreeSet, HashMap};

use async_graphql::InputObject;
use axum::http::StatusCode;
use cyex_tv_auth::Caller;
use cyex_tv_db::accounts::Hidden;
use cyex_tv_db::emotes::{self, EmotePatch};
use cyex_tv_db::{accounts, audit, ids, outbox, reads, sets, staff};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, ApprovalDecision, ApprovalState, ApprovalsInput, AuditEntry, BatchFailure,
    BatchOutcome, EditorPermission, Emote, EmoteFlagsInput, EmoteNote, EmotePage, EmoteState,
    EmoteVisibility, EventType, ReviewCounts, ReviewFacet, ReviewQueue, ReviewQueueFacets,
    ReviewQueueFilter, ReviewQueueOrder, ReviewSort, ReviewTab, ReviewVerdict, SetKind,
    SetVisibility, UpdateEmote,
};
use cyex_tv_shared::permissions;
use cyex_tv_shared::review_hints::{self, NameScript, UploadRegion};
use cyex_tv_shared::text;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{
    db_error, forbidden, holds, load_set, member_name, not_found, parse_id, permissions_of,
    publish_emote_left, publish_member_event,
};
use crate::catalog::{has, holds_any, require_any};
use crate::errors::{Audit, record_audit};
use crate::errors::{bad, limited, sqlx_error};
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// Tags per emote, and their length.
pub const MAX_TAGS: usize = 10;
pub const MAX_TAG_LEN: usize = 32;
pub const MAX_REASON_LEN: usize = 500;
/// Review queue page size: default and most.
/// The longest review queue search, and the longest emote note.
pub const MAX_QUEUE_SEARCH: usize = 100;
pub const MAX_NOTE_LEN: usize = 2000;
/// Notes and history entries one read returns at most.
const NOTES_LIMIT: i64 = 200;
const HISTORY_LIMIT: i64 = 100;

/// More tags than any form sends, repeats included: refused before they are looked at.
const MAX_RAW_TAGS: usize = 100;

/// Tags: trimmed, NFC, lowercase, 1 to 32 letters, digits, combining marks, `-` or `_`
/// ([`text::normalize_tag`], [`text::is_tag_char`], as the web checks them); at most 10;
/// duplicates dropped.
pub fn clean_tags(raw: &[String]) -> ApiResult<Vec<String>> {
    let too_many = |n: usize| {
        ApiError::limit(
            "too_many_tags",
            "An emote can have up to 10 tags.",
            MAX_TAGS as u64,
            cyex_tv_shared::limit_errors::n(n),
        )
    };
    if raw.len() > MAX_RAW_TAGS {
        return Err(too_many(raw.len()));
    }
    let mut out = BTreeSet::new();
    for tag in raw {
        let tag = text::normalize_tag(tag);
        let len = tag.chars().count();
        if len == 0 || len > MAX_TAG_LEN || !tag.chars().all(text::is_tag_char) {
            return Err(bad(
                "bad_tag",
                "Tags must be 1 to 32 characters using letters, digits, -, or _.",
            ));
        }
        out.insert(tag);
    }
    if out.len() > MAX_TAGS {
        return Err(too_many(out.len()));
    }
    Ok(out.into_iter().collect())
}

/// A reviewer's reason, trimmed. Empty or only whitespace is no reason: staff may reject or deny
/// without one, and the uploader then sees the verdict alone.
fn reason(raw: &str) -> ApiResult<Option<String>> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > MAX_REASON_LEN || text::has_unsafe(text, true) {
        return Err(bad(
            "bad_reason",
            "Reasons can be up to 500 characters. The uploader will see it.",
        ));
    }
    Ok(Some(text.to_owned()))
}

pub(crate) async fn row(conn: &mut PgConnection, id: Uuid) -> ApiResult<Option<reads::EmoteRow>> {
    Ok(reads::emotes(conn, &[id])
        .await
        .map_err(db_error)?
        .into_iter()
        .next())
}

pub(crate) async fn build(
    state: &AppState,
    conn: &mut PgConnection,
    row: &reads::EmoteRow,
) -> ApiResult<Emote> {
    let mut built = views::emotes(conn, std::slice::from_ref(row), &state.cdn_url)
        .await
        .map_err(db_error)?;
    Ok(built.remove(0))
}

/// Who tells the sets holding an emote about a change to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sets {
    /// The request, with [`announce`].
    Here,
    /// The worker: more slots hold the emote than a request goes through.
    Later,
}

/// Call it before changing an emote: when more than `most` slots hold it, its sets are left to the
/// worker (`emotes::ANNOUNCE_JOB`), their versions included.
pub(crate) async fn sets_of(conn: &mut PgConnection, id: Uuid, most: i64) -> ApiResult<Sets> {
    if !emotes::in_many_sets(conn, &[id], most)
        .await
        .map_err(db_error)?
    {
        return Ok(Sets::Here);
    }
    emotes::defer_set_versions(conn, true)
        .await
        .map_err(db_error)?;
    emotes::announce_later(conn, id).await.map_err(db_error)?;
    Ok(Sets::Later)
}

/// The change [`sets_of`] was asked for is made: later ones in the transaction bump their sets
/// again.
pub(crate) async fn changed(conn: &mut PgConnection, sets: Sets) -> ApiResult<()> {
    match sets {
        Sets::Here => Ok(()),
        Sets::Later => emotes::defer_set_versions(conn, false)
            .await
            .map_err(db_error),
    }
}

/// Tells every set holding the emote (and the channels and users showing those sets), unless the
/// worker does. True when an `emote.updated` went out, which drops the cached reads of the emote
/// itself too; else they are left to [`forget_reads`].
pub(crate) async fn announce(
    conn: &mut PgConnection,
    emote_id: Uuid,
    sets: Sets,
) -> ApiResult<bool> {
    if sets == Sets::Later {
        return Ok(false);
    }
    let mut told = false;
    for set_id in emotes::sets_containing(conn, emote_id)
        .await
        .map_err(db_error)?
    {
        let set = load_set(conn, set_id).await?;
        publish_member_event(conn, &set, EventType::EmoteUpdated, emote_id, None).await?;
        // A personal set's watchers get `personal.updated`, and a private set may have none.
        told |= set.kind != SetKind::Personal && set.visibility != SetVisibility::Private;
    }
    Ok(told)
}

/// Every api instance drops its cached reads of these emotes once the transaction commits: set
/// events don't reach the reads of one emote.
pub(crate) async fn forget_reads(conn: &mut PgConnection, wanted: &[Uuid]) -> ApiResult<()> {
    if wanted.is_empty() {
        return Ok(());
    }
    let keys: Vec<String> = wanted
        .iter()
        .map(|id| crate::read_cache::emote_key(*id))
        .collect();
    outbox::publish_cache_forget(conn, &keys)
        .await
        .map_err(db_error)?;
    Ok(())
}

/// `audit` for a change an account editor made on the owner's emote: marked
/// `"via": "account_editor"` and shown to the owner as theirs (the subject).
async fn write_editor_audit(
    conn: &mut PgConnection,
    caller: &Caller,
    action: &str,
    emote_id: Uuid,
    owner: Uuid,
    before: Option<Value>,
    after: Option<Value>,
) -> ApiResult<()> {
    let mut after = after.unwrap_or_else(|| json!({}));
    after["via"] = json!("account_editor");
    record_audit(
        conn,
        caller.account_id,
        Audit::new(action, "emote", &ids::to_text(emote_id))
            .change(before, Some(after))
            .subject(Some(owner)),
    )
    .await
}

/// True if the caller is an account editor of the emote's owner with `flag` on every set.
pub(crate) async fn editor_of_owner(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Option<Uuid>,
    flag: EditorPermission,
) -> ApiResult<bool> {
    match owner {
        Some(owner) if owner != caller.account_id => {
            crate::editors::has_emote_flag(conn, owner, caller.account_id, flag).await
        }
        _ => Ok(false),
    }
}

pub(crate) fn restricted(message: &str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, "restricted", message)
}

/// Refuses while uploads of `account` are held (#87): the account can't change emotes, and
/// nobody can change them for it.
pub(crate) async fn not_restricted(
    conn: &mut PgConnection,
    account: Uuid,
    message: &str,
) -> ApiResult<()> {
    let held = accounts::get(conn, account)
        .await
        .map_err(db_error)?
        .is_none_or(|a| a.restricted_at.is_some());
    if held {
        Err(restricted(message))
    } else {
        Ok(())
    }
}

pub(crate) const YOU_RESTRICTED: &str = "Your account can't change emotes right now.";
pub(crate) const OWNER_RESTRICTED: &str =
    "That account can't change emotes right now, so editors can't change them for it either.";

// Reads

/// Whether the emote's owner is an account whose deletion is pending (ADR 0019): its emotes are
/// hidden with it. Emotes of erased accounts have no owner, so this is only ever the pending ones.
pub(crate) async fn owner_hidden(conn: &mut PgConnection, owner: Option<Uuid>) -> ApiResult<bool> {
    let Some(owner) = owner else {
        return Ok(false);
    };
    Ok(accounts::get(conn, owner)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_some()))
}

/// Why the emote is hidden with its owner, if it is: the account is blocked, or as
/// [`owner_hidden`].
async fn why_hidden(conn: &mut PgConnection, owner: Option<Uuid>) -> ApiResult<Option<Hidden>> {
    let Some(owner) = owner else {
        return Ok(None);
    };
    let hidden = accounts::hidden_among(conn, &[owner])
        .await
        .map_err(db_error)?;
    Ok(hidden.get(&owner).copied())
}

/// An emote as `caller` may see it: open to anyone by its link unless it is rejected, taken down,
/// or private and not yet reviewed (ADR 0092). An emote of an account whose deletion is pending is hidden
/// from everyone but moderators, and one of a blocked account from everyone but staff. The ID of a
/// merged emote (ADR 0040) answers the emote it was merged into, by that emote's rule, with `id` the one asked for and `merged_into` set.
pub async fn emote(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
) -> ApiResult<Option<Emote>> {
    emote_as(state, caller, id, false).await
}

/// [`emote`], blocked accounts' emotes included: other people's channels still show those, so
/// anyone can report or hide them.
pub(crate) async fn emote_in_chat(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<Option<Emote>> {
    emote_as(state, Some(caller), id, true).await
}

async fn emote_as(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
    blocked_too: bool,
) -> ApiResult<Option<Emote>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if let Some(found) = open_or_merged(state, &mut conn, caller, id, blocked_too).await? {
        return Ok(Some(found));
    }
    deleted_for_staff(state, &mut conn, caller, id).await
}

/// [`emote`] for anyone, signed out too, on a connection the caller has.
pub(crate) async fn emote_for_anyone(
    state: &AppState,
    conn: &mut PgConnection,
    id: Uuid,
) -> ApiResult<Option<Emote>> {
    open_or_merged(state, conn, None, id, false).await
}

/// The emote as `caller` may see it, or the one it was merged into.
async fn open_or_merged(
    state: &AppState,
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    id: Uuid,
    blocked_too: bool,
) -> ApiResult<Option<Emote>> {
    if let Some(found) = visible(state, conn, caller, id, blocked_too).await? {
        return Ok(Some(found));
    }
    merged_alias(state, conn, caller, id, blocked_too).await
}

/// A deleted emote (not a merged one), for a caller with `emotes.view_deleted`: built as any
/// emote, with `deleted` saying when, and by whom for callers with `audit.view` or
/// `emotes.review`. `None` for everyone else, and when the emote isn't deleted.
pub(crate) async fn deleted_for_staff(
    state: &AppState,
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    id: Uuid,
) -> ApiResult<Option<Emote>> {
    let Some(caller) = caller else {
        return Ok(None);
    };
    let held = permissions_of(conn, caller).await?;
    if !has(&held, permissions::EMOTES_VIEW_DELETED) {
        return Ok(None);
    }
    let Some(row) = reads::emotes_with_deleted(conn, &[id])
        .await
        .map_err(db_error)?
        .into_iter()
        .find(|r| r.deleted_at.is_some())
    else {
        return Ok(None);
    };
    let mut built = build(state, conn, &row).await?;
    if has(&held, permissions::AUDIT_VIEW) || has(&held, permissions::EMOTES_REVIEW) {
        let key = ids::to_text(id);
        let by = reads::deleted_by(conn, std::slice::from_ref(&key))
            .await
            .map_err(db_error)?
            .remove(&key)
            // Only staff and editor deletes are audited: none means the owner did it.
            .or(row.owner);
        if let (Some(by), Some(d)) = (by, built.deleted.as_mut()) {
            let summaries = reads::summaries(conn, &[by]).await.map_err(db_error)?;
            d.by = summaries.get(&by).map(AccountSummary::from);
        }
    }
    Ok(Some(built))
}

/// [`emote`] without following merges: a merged ID is `None` (REST answers it with a `301`).
pub async fn emote_live(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
) -> ApiResult<Option<Emote>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    visible(state, &mut conn, caller, id, false).await
}

/// The answer for a merged emote's ID: the final target as `caller` may see it, with the asked
/// ID kept and `merged_into` set; `None` when `id` wasn't merged or the target is hidden.
async fn merged_alias(
    state: &AppState,
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    id: Uuid,
    blocked_too: bool,
) -> ApiResult<Option<Emote>> {
    let Some(target) = emotes::final_target(conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let found = visible(state, conn, caller, target, blocked_too).await?;
    Ok(found.map(|mut e| {
        e.merged_into = Some(e.id.clone());
        e.id = ids::to_text(id);
        e
    }))
}

/// The emote's final target, when it was merged and anyone may see the target (what a signed-out
/// REST read is redirected to).
pub async fn merged_target(state: &AppState, id: &str) -> ApiResult<Option<Uuid>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let Some(target) = emotes::final_target(&mut conn, id)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    Ok(visible(state, &mut conn, None, target, false)
        .await?
        .map(|_| target))
}

/// `blocked_too`: whether a blocked owner's emote counts as anyone's.
async fn visible(
    state: &AppState,
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    id: Uuid,
    blocked_too: bool,
) -> ApiResult<Option<Emote>> {
    let Some(found) = row(conn, id).await? else {
        return Ok(None);
    };
    if !found.state.open(found.private) {
        let allowed = match caller {
            None => false,
            Some(c) if found.owner == Some(c.account_id) => true,
            Some(c) => {
                holds(conn, c, permissions::EMOTES_REVIEW).await?
                    || editor_of_owner(conn, c, found.owner, EditorPermission::EmoteManage).await?
            }
        };
        if !allowed {
            return Ok(None);
        }
    }
    let shown = match why_hidden(conn, found.owner).await? {
        None => true,
        Some(Hidden::Deleted) => match caller {
            Some(c) => holds(conn, c, permissions::EMOTES_REVIEW).await?,
            None => false,
        },
        Some(Hidden::Blocked) => blocked_too || crate::catalog::sees_blocked(conn, caller).await?,
    };
    if !shown {
        return Ok(None);
    }
    build(state, conn, &found).await.map(Some)
}

/// Several emotes at once (ADR 0035), in the order asked, each once, by the rule of [`emote`]:
/// unknown, deleted and hidden ones are left out. At most
/// [`crate::catalog::EMOTES_LOOKUP_LIMIT`] IDs (`too_many`). A fixed handful of queries however
/// many emotes; only closed emotes (see [`EmoteState::open`]) of other accounts cost one query per such owner.
pub async fn emotes_by_ids<S: AsRef<str>>(
    state: &AppState,
    caller: Option<&Caller>,
    raw: &[S],
) -> ApiResult<Vec<Emote>> {
    use std::collections::{HashMap, HashSet};
    let max = crate::catalog::EMOTES_LOOKUP_LIMIT;
    if raw.len() > max {
        return Err(crate::catalog::too_many_ids("emotes", max, raw.len()));
    }
    let wanted = crate::catalog::distinct_ids(raw);
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut rows = reads::emotes(&mut conn, &wanted).await.map_err(db_error)?;
    let order: HashMap<Uuid, usize> = wanted.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    rows.sort_by_key(|r| order.get(&r.id).copied().unwrap_or(usize::MAX));
    let owners: Vec<Uuid> = rows
        .iter()
        .filter_map(|r| r.owner)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let hidden_owners = accounts::hidden_among(&mut conn, &owners)
        .await
        .map_err(db_error)?;
    let why = |r: &reads::EmoteRow| r.owner.and_then(|o| hidden_owners.get(&o)).copied();
    if rows.iter().any(|r| why(r) == Some(Hidden::Blocked))
        && !crate::catalog::sees_blocked(&mut conn, caller).await?
    {
        rows.retain(|r| why(r) != Some(Hidden::Blocked));
    }
    let mut reviewer: Option<bool> = None;
    let mut managed: HashMap<Option<Uuid>, bool> = HashMap::new();
    let mut open = Vec::with_capacity(rows.len());
    for row in rows {
        let closed = !row.state.open(row.private);
        let hidden = why(&row) == Some(Hidden::Deleted);
        if !closed && !hidden {
            open.push(row);
            continue;
        }
        let Some(c) = caller else {
            continue;
        };
        if reviewer.is_none() {
            reviewer = Some(holds(&mut conn, c, permissions::EMOTES_REVIEW).await?);
        }
        let staff = reviewer == Some(true);
        if hidden && !staff {
            continue;
        }
        let allowed = !closed
            || staff
            || row.owner == Some(c.account_id)
            || match managed.get(&row.owner) {
                Some(known) => *known,
                None => {
                    let may =
                        editor_of_owner(&mut conn, c, row.owner, EditorPermission::EmoteManage)
                            .await?;
                    managed.insert(row.owner, may);
                    may
                }
            };
        if allowed {
            open.push(row);
        }
    }
    let mut built = views::emotes(&mut conn, &open, &state.cdn_url)
        .await
        .map_err(db_error)?;
    // Merged IDs (ADR 0040) answer their target, one lookup each (rare: old links and caches).
    let found: HashSet<Uuid> = open.iter().map(|r| r.id).collect();
    let missing: Vec<Uuid> = wanted
        .iter()
        .copied()
        .filter(|id| !found.contains(id))
        .collect();
    if !missing.is_empty() {
        let merged = emotes::final_targets(&mut conn, &missing)
            .await
            .map_err(db_error)?;
        if !merged.is_empty() {
            for id in &missing {
                if merged.contains_key(id)
                    && let Some(alias) = merged_alias(state, &mut conn, caller, *id, false).await?
                {
                    built.push(alias);
                }
            }
            let at = |e: &Emote| {
                ids::from_text(&e.id)
                    .and_then(|id| order.get(&id).copied())
                    .unwrap_or(usize::MAX)
            };
            built.sort_by_key(|e| at(e));
        }
    }
    Ok(built)
}

/// The review queue: pending emotes (private ones with the rest, ADR 0042) or the resolved ones,
/// searched by name or uploader and sorted, subscribers' uploads first. Needs `emotes.review`.
pub async fn review_queue(
    state: &AppState,
    caller: &Caller,
    page: Option<u32>,
    per_page: Option<u32>,
    filter: Option<&ReviewQueueFilter>,
    order: ReviewQueueOrder,
    after: Option<&str>,
) -> ApiResult<ReviewQueue> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let paged = Paged::ModerationQueue.paging(page, per_page);
    let query = QueueRead::from_filter(filter.cloned().unwrap_or_default(), order)?;
    require_any(&mut conn, caller, queue_permissions(query.tab)).await?;
    let read = query.read();
    // The cursor is bound to the tab, search, uploader, personal-use state, the review hints
    // (ADR 0046) and the order.
    let scope = format!(
        "reviewQueue|{:?}|{}|{:?}|{:?}|{:?}|{}|{:?}|{}|{:?}",
        read.tab,
        read.search.unwrap_or_default(),
        read.uploader,
        read.personal_use,
        read.sort,
        read.descending,
        read.countries,
        read.countries_excluded,
        read.script,
    );
    let after = crate::cursor::decode(after, &scope, &reads::queue_keys(&read))?;
    let (limit, offset) = match after {
        Some(_) => (i64::from(paged.per_page), 0),
        None => (paged.limit, paged.offset),
    };
    let (page, total) = reads::review_queue_page(&mut conn, &read, limit, offset, after.as_deref())
        .await
        .map_err(db_error)?;
    let counts = reads::queue_counts(&mut conn).await.map_err(db_error)?;
    let mut items = views::emotes(&mut conn, &page.rows, &state.cdn_url)
        .await
        .map_err(db_error)?;
    // The staff-only hints (ADR 0046): the caller holds `emotes.review` (or the personal
    // queue's permissions) to get this far.
    with_review_hints(&mut items, &page.rows);
    // The page's uploaders, each once in page order; the subscribers among them (the answer shows
    // their Snowflakes, ADR 0027).
    let mut owners: Vec<Uuid> = Vec::new();
    for o in page.rows.iter().filter_map(|r| r.owner) {
        if !owners.contains(&o) {
            owners.push(o);
        }
    }
    let subscribers: BTreeSet<Uuid> = reads::subscribers(&mut conn, &owners)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let subscriber_ids = owners
        .into_iter()
        .filter(|o| subscribers.contains(o))
        .map(ids::to_text)
        .collect();
    Ok(ReviewQueue {
        items,
        total: u64::try_from(total).unwrap_or(0),
        counts: ReviewCounts {
            pending: u64::try_from(counts.pending).unwrap_or(0),
            public: u64::try_from(counts.public).unwrap_or(0),
            limited: u64::try_from(counts.limited).unwrap_or(0),
            personal: u64::try_from(counts.personal).unwrap_or(0),
        },
        next: crate::cursor::next(&scope, page.next.as_ref()),
        subscriber_ids,
    })
}

/// Fills in the staff-only review hints (ADR 0046) of `items` from the queue rows they were built
/// from. Only for answers to readers with `emotes.review` or `emotes.review_personal`.
pub(crate) fn with_review_hints(items: &mut [Emote], rows: &[reads::EmoteRow]) {
    let by_id: std::collections::HashMap<String, &reads::EmoteRow> =
        rows.iter().map(|r| (ids::to_text(r.id), r)).collect();
    for item in items {
        let Some(row) = by_id.get(&item.id) else {
            continue;
        };
        item.upload_country.clone_from(&row.upload_country);
        item.upload_region = Some(UploadRegion::of(row.upload_country.as_deref()));
        item.name_script = Some(row.name_script.unwrap_or_default());
        item.frame_count = row.frame_count.and_then(|n| u32::try_from(n).ok());
    }
}

/// How the emotes of one review queue read split by upload region, country and name script
/// (ADR 0046), most first (ties by key). Each list ignores its own filter. The same permissions
/// as `reviewQueue`.
pub async fn review_queue_facets(
    state: &AppState,
    caller: &Caller,
    filter: Option<&ReviewQueueFilter>,
) -> ApiResult<ReviewQueueFacets> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let query = QueueRead::from_filter(
        filter.cloned().unwrap_or_default(),
        ReviewQueueOrder::default(),
    )?;
    require_any(&mut conn, caller, queue_permissions(query.tab)).await?;
    let (countries, scripts) = reads::queue_facets(&mut conn, &query.read())
        .await
        .map_err(db_error)?;
    let mut regions: std::collections::BTreeMap<UploadRegion, i64> =
        std::collections::BTreeMap::new();
    for (country, n) in &countries {
        *regions
            .entry(UploadRegion::of(country.as_deref()))
            .or_default() += n;
    }
    Ok(ReviewQueueFacets {
        regions: facets(regions.iter().map(|(r, n)| (r.key(), *n))),
        countries: facets(
            countries
                .iter()
                .map(|(c, n)| (c.as_deref().unwrap_or("UNKNOWN"), *n)),
        ),
        scripts: facets(scripts.iter().map(|(s, n)| (s.key(), *n))),
    })
}

/// Facet chips from (key, count) pairs: none empty, most first, then by key.
fn facets<'a>(pairs: impl Iterator<Item = (&'a str, i64)>) -> Vec<ReviewFacet> {
    let mut list: Vec<ReviewFacet> = pairs
        .filter(|(_, n)| *n > 0)
        .map(|(key, n)| ReviewFacet {
            key: key.to_owned(),
            count: u64::try_from(n).unwrap_or(0),
        })
        .collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    list
}

/// Who may read a part of the queue: `emotes.review`, and for the personal queue
/// `emotes.review_personal` too (ADR 0039).
pub(crate) fn queue_permissions(tab: reads::QueueTab) -> &'static [&'static str] {
    if tab == reads::QueueTab::Personal {
        &[
            permissions::EMOTES_REVIEW,
            permissions::EMOTES_REVIEW_PERSONAL,
        ]
    } else {
        &[permissions::EMOTES_REVIEW]
    }
}

/// A review queue read with the defaults filled in.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct QueueRead {
    pub(crate) tab: reads::QueueTab,
    pub(crate) search: Option<String>,
    uploader: Option<Uuid>,
    personal_use: Option<ApprovalState>,
    sort: reads::QueueSort,
    descending: bool,
    /// Upload countries to keep (`""`: none recorded), or to leave out when `countries_excluded`
    /// (ADR 0046).
    countries: Option<Vec<String>>,
    countries_excluded: bool,
    script: Option<NameScript>,
}

impl QueueRead {
    /// The database read this stands for.
    pub(crate) fn read(&self) -> reads::QueueQuery<'_> {
        reads::QueueQuery {
            tab: self.tab,
            search: self.search.as_deref(),
            uploader: self.uploader,
            personal_use: self.personal_use,
            countries: self.countries.as_deref(),
            countries_excluded: self.countries_excluded,
            script: self.script,
            sort: self.sort,
            descending: self.descending,
        }
    }

    /// The countries a `country` and `region` filter keep (ADR 0046): `None` for no filter; with
    /// both, the country only if it is in the region (else nothing matches). The `OTHER` region
    /// is every country the table doesn't name, so its list is the one left out instead.
    fn countries(
        country: Option<&str>,
        region: Option<UploadRegion>,
    ) -> ApiResult<(Option<Vec<String>>, bool)> {
        let country =
            match country.map(str::trim).filter(|c| !c.is_empty()) {
                Some(raw) => Some(review_hints::parse_country(raw).ok_or_else(|| {
                    bad("bad_country", "A country is a two-letter code such as DE.")
                })?),
                None => None,
            };
        Ok(match (country, region) {
            (Some(c), Some(r)) if UploadRegion::of(Some(&c)) != r => (Some(Vec::new()), false),
            (Some(c), _) => (Some(vec![c]), false),
            (None, Some(UploadRegion::Unknown)) => (Some(vec![String::new()]), false),
            (None, Some(UploadRegion::Other)) => {
                let mut known: Vec<String> = UploadRegion::ALL
                    .iter()
                    .flat_map(|r| r.countries())
                    .map(|c| (*c).to_owned())
                    .collect();
                known.push(String::new());
                (Some(known), true)
            }
            (None, Some(r)) => (
                Some(r.countries().iter().map(|c| (*c).to_owned()).collect()),
                false,
            ),
            (None, None) => (None, false),
        })
    }

    /// `order` sets the direction of the time orders unless `filter.descending` does (ADR 0042);
    /// names go A to Z unless `descending` says otherwise.
    pub(crate) fn from_filter(f: ReviewQueueFilter, order: ReviewQueueOrder) -> ApiResult<Self> {
        let tab = f.tab.unwrap_or_default();
        let uploader = f
            .uploader_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(parse_id)
            .transpose()?;
        let search = f
            .search
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        if search
            .as_deref()
            .is_some_and(|s| s.chars().count() > MAX_QUEUE_SEARCH || text::has_unsafe(s, false))
        {
            return Err(bad(
                "bad_search",
                "Search queries can be up to 100 characters.",
            ));
        }
        let (countries, countries_excluded) = Self::countries(f.country.as_deref(), f.region)?;
        let resolved = tab == ReviewTab::Resolved;
        let sort = f.sort.unwrap_or(if resolved {
            ReviewSort::Reviewed
        } else {
            ReviewSort::Uploaded
        });
        Ok(Self {
            tab: match tab {
                ReviewTab::Pending => reads::QueueTab::Pending,
                ReviewTab::Public => reads::QueueTab::Public,
                ReviewTab::Limited => reads::QueueTab::Limited,
                ReviewTab::Resolved => reads::QueueTab::Resolved,
                ReviewTab::Personal => reads::QueueTab::Personal,
            },
            search,
            uploader,
            personal_use: f.personal_use,
            sort: match sort {
                ReviewSort::Uploaded => reads::QueueSort::Uploaded,
                ReviewSort::Reviewed => reads::QueueSort::Reviewed,
                ReviewSort::Uploader => reads::QueueSort::Uploader,
                ReviewSort::Name => reads::QueueSort::Name,
            },
            countries,
            countries_excluded,
            script: f.script,
            descending: f.descending.unwrap_or(
                matches!(sort, ReviewSort::Uploaded | ReviewSort::Reviewed)
                    && order == ReviewQueueOrder::Newest,
            ),
        })
    }
}

/// An account's emotes in every state, newest first. For `users.view`, moderators, the account
/// itself, and its editors with `emote_manage` on every set.
pub async fn account_emotes(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    page: Option<u32>,
    per_page: Option<u32>,
    after: Option<&str>,
) -> ApiResult<EmotePage> {
    let owner = parse_id(account_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let held = permissions_of(&mut conn, caller).await?;
    let may = [
        permissions::USERS_VIEW,
        permissions::EMOTES_REVIEW,
        permissions::EMOTES_TAKEDOWN,
        permissions::EMOTES_EDIT_ANY,
        permissions::EMOTES_DELETE_ANY,
        permissions::EMOTES_FLAGS,
    ];
    if !held.iter().any(|p| may.contains(&p.as_str()))
        && owner != caller.account_id
        && !crate::editors::has_emote_flag(
            &mut conn,
            owner,
            caller.account_id,
            EditorPermission::EmoteManage,
        )
        .await?
    {
        return Err(forbidden(
            "Requires users.view, emotes.review, or the account's emote management permission.",
        ));
    }
    let paged = Paged::ModerationQueue.paging(page, per_page);
    crate::catalog::owner_emotes(state, &mut conn, owner, paged, after).await
}

// Writes

async fn review(
    state: &AppState,
    caller: &Caller,
    id: &str,
    given: &Given<'_>,
) -> ApiResult<Emote> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    review_in(state, &mut tx, caller, id, given).await?;
    tx.commit().await.map_err(sqlx_error)?;

    let after = row(&mut conn, id).await?.ok_or_else(not_found)?;
    build(state, &mut conn, &after).await
}

/// Rejects one pending emote in the caller's transaction, only while it is as `seen`: its public
/// listing is denied, nothing more (ADR 0113). The caller checked `emotes.review`.
pub(crate) async fn reject_in(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
    why: Option<&str>,
    seen: Seen<'_>,
) -> ApiResult<()> {
    let verdict = Verdict::deny_listing(why, emotes::INLINE_SLOTS);
    approvals_in(state, conn, caller, id, &verdict, seen).await
}

/// An emote as a reviewer saw it when they decided (`seen`): the verdict is refused
/// (`not_pending`) when its name or its tags changed since.
#[derive(Clone, Debug, InputObject)]
pub struct SeenEmote {
    /// The emote, by the ID the verdict names it with.
    pub id: String,
    pub name: String,
    /// All its tags, in any order. Left out, only the name counts.
    pub tags: Option<Vec<String>>,
}

/// What a reviewer saw of one emote, as far as their client says.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen<'a> {
    pub name: Option<&'a str>,
    pub tags: Option<&'a [String]>,
}

/// What was seen of each emote.
fn seen_by_id(seen: Option<&[SeenEmote]>) -> ApiResult<HashMap<Uuid, Seen<'_>>> {
    let seen = seen.unwrap_or_default();
    if seen.len() > BATCH_MAX {
        return Err(bad("bad_batch", "Select 1 to 100 items at a time."));
    }
    Ok(seen
        .iter()
        .filter_map(|s| {
            let what = Seen {
                name: Some(&s.name),
                tags: s.tags.as_deref(),
            };
            Some((ids::from_text(s.id.trim())?, what))
        })
        .collect())
}

fn not_pending(message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, "not_pending", message)
}

/// Refuses a verdict on an emote whose name or tags aren't the ones the reviewer saw. The caller
/// holds the emote's lock, so neither changes before the verdict is in.
async fn still_as_seen(
    conn: &mut PgConnection,
    emote: &reads::EmoteRow,
    seen: Seen<'_>,
) -> ApiResult<()> {
    if seen.name.is_some_and(|name| name != emote.name) {
        return Err(not_pending(
            "This emote was renamed since you opened it. Reload it to see its new name.",
        ));
    }
    if let Some(seen) = seen.tags {
        let tags = emotes::tags(conn, emote.id).await.map_err(db_error)?;
        if seen.iter().collect::<BTreeSet<_>>() != tags.iter().collect::<BTreeSet<_>>() {
            return Err(not_pending(
                "This emote's tags changed since you opened it. Reload it to see them.",
            ));
        }
    }
    Ok(())
}

/// The most emotes one batch review takes.
pub const BATCH_MAX: usize = 100;

/// Approves (optionally as `visibility`), rejects (denies the listing, with `why`) or deletes
/// (with `why`) up to [`BATCH_MAX`] emotes in one transaction, each with its own audit row and
/// notice as a single verdict has. Emotes that aren't pending (or don't exist) are left alone and
/// listed in `failed`; anything else stops the whole batch. Needs `emotes.review`, for the
/// personal-use queue's emotes `emotes.review_personal`, and to delete `emotes.delete_any` too.
pub async fn review_batch(
    state: &AppState,
    caller: &Caller,
    raw_ids: &[String],
    verdict: ReviewVerdict,
    visibility: Option<EmoteVisibility>,
    why: Option<&str>,
    seen: Option<&[SeenEmote]>,
) -> ApiResult<BatchOutcome> {
    let wanted = batch_ids(raw_ids)?;
    let seen = seen_by_id(seen)?;
    let why = match verdict {
        ReviewVerdict::Approve => None,
        ReviewVerdict::Reject | ReviewVerdict::Delete => reason(why.unwrap_or_default())?,
    };
    if verdict != ReviewVerdict::Approve && visibility.is_some() {
        return Err(bad(
            "bad_visibility",
            "Only an approval takes a visibility.",
        ));
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if verdict == ReviewVerdict::Delete {
        require_any(
            &mut tx,
            caller,
            &[
                permissions::EMOTES_REVIEW,
                permissions::EMOTES_REVIEW_PERSONAL,
            ],
        )
        .await?;
        require_any(&mut tx, caller, &[permissions::EMOTES_DELETE_ANY]).await?;
    } else {
        require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    }
    let mut out = BatchOutcome::default();
    let most_slots = slots_each(wanted.len());
    for (raw, id) in wanted {
        let Some(id) = id else {
            out.failed.push(batch_failure(&raw, &not_found()));
            continue;
        };
        let seen = seen.get(&id).copied().unwrap_or_default();
        let why = why.as_deref();
        let done = match verdict {
            ReviewVerdict::Approve => {
                let given = Given {
                    visibility,
                    seen,
                    most_slots,
                };
                review_in(state, &mut tx, caller, id, &given).await
            }
            ReviewVerdict::Reject => {
                let deny = Verdict::deny_listing(why, most_slots);
                approvals_in(state, &mut tx, caller, id, &deny, seen).await
            }
            ReviewVerdict::Delete => {
                delete_queued(state, &mut tx, caller, id, why, seen, most_slots).await
            }
        };
        match done {
            Ok(()) => out.done.push(ids::to_text(id)),
            // `forbidden`: staff made the caller's own emote private. `not_below_you` and
            // `owner_protected`: a delete of an emote whose owner the caller's role doesn't reach.
            // Each is refused before anything is written for that emote.
            Err(err)
                if [
                    "not_pending",
                    "not_found",
                    "forbidden",
                    "not_below_you",
                    "owner_protected",
                ]
                .contains(&err.code) =>
            {
                out.failed.push(batch_failure(&raw, &err));
            }
            Err(err) => return Err(err),
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// Sends up to 100 pending emotes to the end of the review queue, for every reviewer: the website
/// calls it when a reviewer takes an approval back within its undo time (ADR 0024), so the
/// upload comes back last instead of where it was. One audit row per emote moved
/// (`emote.requeued`); emotes that aren't pending are listed in `failed`. Needs `emotes.review`.
pub async fn requeue_batch(
    state: &AppState,
    caller: &Caller,
    raw_ids: &[String],
) -> ApiResult<BatchOutcome> {
    let wanted = batch_ids(raw_ids)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    let parsed: Vec<Uuid> = wanted.iter().filter_map(|(_, id)| *id).collect();
    let moved: BTreeSet<Uuid> = emotes::requeue(&mut tx, &parsed)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let mut out = BatchOutcome::default();
    for (raw, id) in wanted {
        match id {
            Some(id) if moved.contains(&id) => {
                record_audit(
                    &mut tx,
                    caller.account_id,
                    Audit::new("emote.requeued", "emote", &ids::to_text(id)).change(None, None),
                )
                .await?;
                out.done.push(ids::to_text(id));
            }
            Some(id) if row(&mut tx, id).await?.is_some() => {
                out.failed.push(batch_failure(
                    &raw,
                    &not_pending("Only pending emotes can be returned to the queue."),
                ));
            }
            _ => out.failed.push(batch_failure(&raw, &not_found())),
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// The IDs of a batch, trimmed and without repeats, each parsed (`None` when it isn't an ID).
/// Refuses an empty batch and one over [`BATCH_MAX`], repeats counted.
pub(crate) fn batch_ids(raw: &[String]) -> ApiResult<Vec<(String, Option<Uuid>)>> {
    if raw.is_empty() {
        return Err(bad("bad_batch", "Select 1 to 100 items at a time."));
    }
    if raw.len() > BATCH_MAX {
        return Err(ApiError::limit(
            "bad_batch",
            "Select 1 to 100 items at a time.",
            BATCH_MAX as u64,
            cyex_tv_shared::limit_errors::n(raw.len()),
        ));
    }
    let mut seen = BTreeSet::new();
    Ok(raw
        .iter()
        .map(|r| r.trim().to_owned())
        .filter(|r| seen.insert(r.clone()))
        .map(|r| {
            let id = ids::from_text(&r);
            (r, id)
        })
        .collect())
}

/// Each emote's share of the set slots one request goes through itself.
fn slots_each(items: usize) -> i64 {
    emotes::INLINE_SLOTS / i64::try_from(items.max(1)).unwrap_or(i64::MAX)
}

pub(crate) fn batch_failure(id: &str, err: &ApiError) -> BatchFailure {
    BatchFailure {
        id: id.to_owned(),
        code: err.code.to_string(),
        message: err.message.clone(),
    }
}

/// Deletes one emote from a review queue in the caller's transaction, for one that breaks the
/// rules (ADR 0113): only while it still waits there (its listing or its personal use is pending)
/// and is as `seen`. The caller checked `emotes.delete_any`; the rest is [`delete_in`]'s.
async fn delete_queued(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
    why: Option<&str>,
    seen: Seen<'_>,
    most_slots: i64,
) -> ApiResult<()> {
    emotes::lock(&mut *conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before = row(&mut *conn, id).await?.ok_or_else(not_found)?;
    let waits = match before.state {
        EmoteState::Pending => true,
        EmoteState::Approved => before.personal_review == ApprovalState::Pending,
        EmoteState::Rejected | EmoteState::TakenDown => false,
    };
    if !waits {
        return Err(not_pending(
            "This emote has already been reviewed and has nothing left pending.",
        ));
    }
    still_as_seen(&mut *conn, &before, seen).await?;
    if delete_in(state, conn, caller, id, why, most_slots).await? {
        Ok(())
    } else {
        Err(not_found())
    }
}

/// An approval of a pending emote, optionally as `visibility`.
struct Given<'a> {
    visibility: Option<EmoteVisibility>,
    seen: Seen<'a>,
    /// Sets of an emote in more slots are the worker's ([`sets_of`]).
    most_slots: i64,
}

/// One approval inside the caller's transaction: the state, the visibility, its audit row, the
/// owner's notice and the set events. `not_found` / `not_pending` before anything is written.
async fn review_in(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
    given: &Given<'_>,
) -> ApiResult<()> {
    let visibility = given.visibility;
    emotes::lock(&mut *conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before = row(&mut *conn, id).await?.ok_or_else(not_found)?;
    if before.state != EmoteState::Pending {
        return Err(not_pending(
            "Only pending emotes can be approved or rejected.",
        ));
    }
    still_as_seen(&mut *conn, &before, given.seen).await?;
    // Approving their own emote doesn't undo what other staff set on it.
    if let Some(v) = visibility
        && before.owner == Some(caller.account_id)
        && !caller.owner
    {
        let private = v == EmoteVisibility::Private;
        keeps_staff_flags(&mut *conn, &before, private, before.zero_width).await?;
    }
    let sets = sets_of(&mut *conn, id, given.most_slots).await?;
    emotes::review(
        &mut *conn,
        id,
        EmoteState::Approved,
        caller.account_id,
        None,
    )
    .await
    .map_err(db_error)?
    .ok_or_else(not_found)?;
    // Approving decides the public listing (ADR 0039): approved, unless `UNLISTED` was asked for
    // (the old "approve as unlisted"), which denies it; `PRIVATE` / `PUBLIC` set the private flag
    // in the same step.
    let was = EmoteVisibility::of(before.private, before.unlisted);
    if let Some(v) = visibility {
        emotes::update(
            &mut *conn,
            id,
            &EmotePatch {
                private: Some(v == EmoteVisibility::Private),
                listing_review: (v == EmoteVisibility::Unlisted).then_some(ApprovalState::Denied),
                ..EmotePatch::default()
            },
        )
        .await
        .map_err(db_error)?;
        let private = v == EmoteVisibility::Private;
        if private != before.private && before.owner != Some(caller.account_id) {
            emotes::note_staff_flags(&mut *conn, id, Some(private), false)
                .await
                .map_err(db_error)?;
        }
    }
    changed(&mut *conn, sets).await?;
    let after = row(&mut *conn, id).await?.ok_or_else(not_found)?;
    crate::karma::listing_moved(
        state,
        &mut *conn,
        before.owner,
        id,
        caller.account_id,
        before.listing_review,
        after.listing_review,
    )
    .await?;
    let now = EmoteVisibility::of(after.private, after.unlisted);
    // An approval is on the owner's public activity feed (as "uploaded"); the reviewer is not.
    audit::write_for(
        &mut *conn,
        &audit::NewEntry {
            actor: Some(caller.account_id),
            action: "emote.approved",
            target_kind: "emote",
            target_id: &ids::to_text(id),
            before: Some(json!({
                "state": before.state,
                "visibility": was,
                "public_listing": before.listing_review,
                "personal_use": before.personal_review,
            })),
            after: Some(json!({
                "state": after.state,
                "visibility": now,
                "public_listing": after.listing_review,
                "personal_use": after.personal_review,
            })),
        },
        before.owner,
    )
    .await
    .map_err(db_error)?;
    if let Some(owner) = before.owner {
        let payload = json!({
            "emote_id": ids::to_text(id),
            "name": before.name,
            "visibility": now,
            "public_listing": after.listing_review,
            "personal_use": after.personal_review,
        });
        crate::account::notify(&mut *conn, owner, "emote.approved", &payload).await?;
    }
    announce(conn, id, sets).await?;
    Ok(())
}

/// An approval of personal use for an emote wider than 3:1 (ADR 0043).
fn personal_too_wide() -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "personal_too_wide",
        emotes::TOO_WIDE_FOR_PERSONAL,
    )
}

fn approval_of(d: ApprovalDecision) -> ApprovalState {
    match d {
        ApprovalDecision::Approve => ApprovalState::Approved,
        ApprovalDecision::Deny => ApprovalState::Denied,
    }
}

/// `reviewApprovals` (ADR 0039): decides the public listing, personal use or both of up to
/// [`BATCH_MAX`] emotes in one transaction. The listing needs `emotes.review`, personal use
/// `emotes.review_personal`; a reason is optional. With `onlyPending` (the default) parts that
/// are no longer pending are skipped and an emote with nothing pending left is listed in
/// `failed` (`not_pending`), as are rejected, taken-down and missing ones. One audit row and one
/// notice per emote changed.
pub async fn review_approvals(
    state: &AppState,
    caller: &Caller,
    raw_ids: &[String],
    input: &ApprovalsInput,
    seen: Option<&[SeenEmote]>,
) -> ApiResult<BatchOutcome> {
    let wanted = batch_ids(raw_ids)?;
    let seen = seen_by_id(seen)?;
    if input.public_listing.is_none() && input.personal_use.is_none() {
        return Err(bad(
            "bad_approvals",
            "Decide the public listing, personal use, or both.",
        ));
    }
    // A denial may come without a reason; the uploader then sees the verdict alone.
    let why = match input.reason.as_deref() {
        Some(r) => reason(r)?,
        None => None,
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if input.public_listing.is_some() {
        require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    }
    if input.personal_use.is_some() {
        require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW_PERSONAL]).await?;
    }
    let verdict = Verdict {
        listing: input.public_listing.map(approval_of),
        personal: input.personal_use.map(approval_of),
        why: why.as_deref(),
        only_pending: input.only_pending.unwrap_or(true),
        most_slots: slots_each(wanted.len()),
    };
    let mut out = BatchOutcome::default();
    for (raw, id) in wanted {
        let Some(id) = id else {
            out.failed.push(batch_failure(&raw, &not_found()));
            continue;
        };
        let seen = seen.get(&id).copied().unwrap_or_default();
        match approvals_in(state, &mut tx, caller, id, &verdict, seen).await {
            Ok(()) => out.done.push(ids::to_text(id)),
            Err(err)
                if err.code == "not_pending"
                    || err.code == "not_found"
                    || err.code == "personal_too_wide" =>
            {
                out.failed.push(batch_failure(&raw, &err));
            }
            Err(err) => return Err(err),
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// What one `reviewApprovals` call decides.
struct Verdict<'a> {
    listing: Option<ApprovalState>,
    personal: Option<ApprovalState>,
    why: Option<&'a str>,
    only_pending: bool,
    /// Sets of an emote in more slots are the worker's ([`sets_of`]).
    most_slots: i64,
}

impl<'a> Verdict<'a> {
    /// What rejecting a pending emote does (ADR 0113): its public listing is denied, and it stays
    /// usable as any unlisted emote. Personal use stays as it is.
    fn deny_listing(why: Option<&'a str>, most_slots: i64) -> Self {
        Self {
            listing: Some(ApprovalState::Denied),
            personal: None,
            why,
            only_pending: true,
            most_slots,
        }
    }
}

/// One emote of [`review_approvals`], inside the caller's transaction. Nothing is written before
/// every check has passed, so a `not_pending` leaves the batch's other writes alone.
async fn approvals_in(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
    v: &Verdict<'_>,
    seen: Seen<'_>,
) -> ApiResult<()> {
    emotes::lock(&mut *conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before = row(&mut *conn, id).await?.ok_or_else(not_found)?;
    if !matches!(before.state, EmoteState::Pending | EmoteState::Approved) {
        return Err(not_pending(
            "This emote was rejected or taken down, so its approvals can't be changed.",
        ));
    }
    still_as_seen(&mut *conn, &before, seen).await?;
    let listing_pending = before.state == EmoteState::Pending;
    let listing = v.listing.filter(|to| {
        if v.only_pending {
            listing_pending
        } else {
            listing_pending || *to != before.listing_review
        }
    });
    let personal = v.personal.filter(|to| {
        if v.only_pending {
            before.personal_review == ApprovalState::Pending
        } else {
            *to != before.personal_review
        }
    });
    // Personal emotes can't be wider than 3:1 (ADR 0043), whoever asks. With the listing decided
    // in the same call ("Approve both") the listing goes through and personal use is denied with
    // the shape's reason; asking for personal use alone is `personal_too_wide`.
    let mut personal = personal;
    let mut personal_why = v.why;
    let mut shape_denied = false;
    if personal == Some(ApprovalState::Approved) {
        let wide = emotes::picture_size(&mut *conn, id)
            .await
            .map_err(db_error)?
            .is_some_and(|(w, h)| emotes::too_wide_for_personal(w, h));
        if wide {
            if listing.is_none() {
                return Err(personal_too_wide());
            }
            personal =
                (before.personal_review != ApprovalState::Denied).then_some(ApprovalState::Denied);
            personal_why = Some(emotes::TOO_WIDE_FOR_PERSONAL);
            shape_denied = true;
        }
    }
    if listing.is_none() && personal.is_none() {
        if v.only_pending {
            return Err(not_pending(
                "This emote has already been reviewed and has nothing left pending.",
            ));
        }
        // Asked for what it already is: nothing to write.
        return Ok(());
    }
    let sets = sets_of(&mut *conn, id, v.most_slots).await?;
    if let Some(to) = listing {
        emotes::decide_listing(&mut *conn, id, to, caller.account_id, v.why, false)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?;
    }
    if let Some(to) = personal {
        emotes::decide_personal(&mut *conn, id, to, caller.account_id, personal_why, false)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found)?;
    }
    changed(&mut *conn, sets).await?;
    let after = row(&mut *conn, id).await?.ok_or_else(not_found)?;
    crate::karma::listing_moved(
        state,
        &mut *conn,
        before.owner,
        id,
        caller.account_id,
        before.listing_review,
        after.listing_review,
    )
    .await?;
    // The first listing verdict is the emote's approval (on the owner's public activity feed as
    // "uploaded", as before); everything after is a change of its approvals.
    let first = listing.is_some() && listing_pending;
    let action = if first {
        "emote.approved"
    } else {
        "emote.approvals_changed"
    };
    let snap = |r: &reads::EmoteRow| {
        json!({
            "state": r.state,
            "visibility": EmoteVisibility::of(r.private, r.unlisted),
            "public_listing": r.listing_review,
            "personal_use": r.personal_review,
        })
    };
    let mut after_json = snap(&after);
    after_json["reason"] = json!(v.why);
    if shape_denied {
        after_json["personal_reason"] = json!(emotes::TOO_WIDE_FOR_PERSONAL);
    }
    audit::write_for(
        &mut *conn,
        &audit::NewEntry {
            actor: Some(caller.account_id),
            action,
            target_kind: "emote",
            target_id: &ids::to_text(id),
            before: Some(snap(&before)),
            after: Some(after_json),
        },
        before.owner.filter(|_| first),
    )
    .await
    .map_err(db_error)?;
    if let Some(owner) = before.owner {
        let payload = json!({
            "emote_id": ids::to_text(id),
            "name": before.name,
            "visibility": EmoteVisibility::of(after.private, after.unlisted),
            "public_listing": after.listing_review,
            "personal_use": after.personal_review,
            "reason": v.why,
            "personal_reason": shape_denied.then_some(emotes::TOO_WIDE_FOR_PERSONAL),
        });
        crate::account::notify(&mut *conn, owner, action, &payload).await?;
    }
    if after.state == EmoteState::Approved {
        announce(&mut *conn, id, sets).await?;
    }
    Ok(())
}

/// Approves a pending emote; with `visibility`, also makes it public, unlisted or private. Only
/// while it is as `seen`.
pub async fn approve(
    state: &AppState,
    caller: &Caller,
    id: &str,
    visibility: Option<EmoteVisibility>,
    seen: Seen<'_>,
) -> ApiResult<Emote> {
    let given = Given {
        visibility,
        seen,
        most_slots: emotes::INLINE_SLOTS,
    };
    review(state, caller, id, &given).await
}

/// Rejects a pending emote, with a reason or without one (`None` or blank): its public listing is
/// denied and it stays unlisted (ADR 0113). Only while it is as `seen`. Needs `emotes.review`.
pub async fn reject(
    state: &AppState,
    caller: &Caller,
    id: &str,
    why: Option<&str>,
    seen: Seen<'_>,
) -> ApiResult<Emote> {
    let why = why.map(reason).transpose()?.flatten();
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    reject_in(state, &mut tx, caller, id, why.as_deref(), seen).await?;
    tx.commit().await.map_err(sqlx_error)?;

    let after = row(&mut conn, id).await?.ok_or_else(not_found)?;
    build(state, &mut conn, &after).await
}

// Review notes and history

pub(crate) fn note_body(raw: &str) -> ApiResult<String> {
    let body = raw.trim();
    let len = body.chars().count();
    if len == 0 || len > MAX_NOTE_LEN || text::has_unsafe(body, true) {
        return Err(bad("bad_note", "Notes must be 1 to 2.000 characters."));
    }
    Ok(body.to_owned())
}

fn note_view(n: &staff::EmoteNote) -> EmoteNote {
    EmoteNote {
        id: ids::to_text(n.id),
        emote_id: ids::to_text(n.emote_id),
        author_id: n.author_id.map(ids::to_text),
        body: n.body.clone(),
        created_at: views::time(n.created_at),
    }
}

/// Reviewers' notes on an emote, newest first (the latest 200). Needs `emotes.review`.
pub async fn notes(state: &AppState, caller: &Caller, emote_id: &str) -> ApiResult<Vec<EmoteNote>> {
    let emote_id = parse_id(emote_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::EMOTES_REVIEW]).await?;
    Ok(staff::emote_notes(&mut conn, emote_id, NOTES_LIMIT)
        .await
        .map_err(db_error)?
        .iter()
        .map(note_view)
        .collect())
}

/// Adds a note to an emote. Needs `emotes.review`. Audited.
pub async fn add_note(
    state: &AppState,
    caller: &Caller,
    emote_id: &str,
    body: &str,
) -> ApiResult<EmoteNote> {
    let emote_id = parse_id(emote_id)?;
    let body = note_body(body)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    row(&mut tx, emote_id).await?.ok_or_else(not_found)?;
    let note = staff::add_emote_note(&mut tx, emote_id, caller.account_id, &body)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote.note_added", "emote", &ids::to_text(emote_id)).change(
            None,
            Some(json!({ "note_id": ids::to_text(note.id), "body": body })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(note_view(&note))
}

/// Deletes an emote note: its author may, and the owner. False if it was gone. Audited.
pub async fn delete_note(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, &[permissions::EMOTES_REVIEW]).await?;
    let Some(note) = staff::emote_note(&mut tx, id).await.map_err(db_error)? else {
        return Ok(false);
    };
    if note.author_id != Some(caller.account_id) && !caller.owner {
        return Err(forbidden("Only the note's author can delete it."));
    }
    let done = staff::delete_emote_note(&mut tx, id, caller.account_id)
        .await
        .map_err(db_error)?;
    if done {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("emote.note_deleted", "emote", &ids::to_text(note.emote_id)).change(
                Some(json!({ "note_id": ids::to_text(note.id), "body": note.body })),
                None,
            ),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(done)
}

/// What happened to one emote, newest first (the latest 100 audit entries: upload, edits,
/// reviews, notes, takedowns). Needs `emotes.review`.
pub async fn history(
    state: &AppState,
    caller: &Caller,
    emote_id: &str,
) -> ApiResult<Vec<AuditEntry>> {
    let emote_id = parse_id(emote_id)?;
    let key = ids::to_text(emote_id);
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::EMOTES_REVIEW]).await?;
    let entries = audit::list(
        &mut conn,
        &audit::Filter {
            actor: None,
            target_kind: Some("emote"),
            target_id: Some(&key),
            action: None,
            actions: &[],
            since: None,
            until: None,
            before_id: None,
            hide: &[],
        },
        HISTORY_LIMIT,
    )
    .await
    .map_err(db_error)?;
    Ok(entries.into_iter().map(crate::admin::audit_view).collect())
}

/// `owner_protected` for an emote of the site's owner.
const OWNER_EMOTES: &str = "Only the owner can change their own emotes.";

/// Whether staff may act on an emote of `owner`: nobody's, their own, or one of an account below
/// their highest role that isn't an owner's ([`crate::editors::staff_target`]).
pub(crate) async fn staff_reach(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Option<Uuid>,
) -> ApiResult<()> {
    match owner.filter(|o| *o != caller.account_id) {
        Some(owner) => crate::editors::staff_target(state, conn, caller, owner, OWNER_EMOTES).await,
        None => Ok(()),
    }
}

/// What staff set on an emote only staff take back (ADR 0024): refuses its owner or an editor
/// making it `private` or not, or `zero_width` or not, against that.
async fn keeps_staff_flags(
    conn: &mut PgConnection,
    before: &reads::EmoteRow,
    private: bool,
    zero_width: bool,
) -> ApiResult<()> {
    let set = emotes::staff_flags(conn, before.id)
        .await
        .map_err(db_error)?;
    if set.staff_private && before.private && !private {
        return Err(forbidden(
            "Staff made this emote private, so only they can change that.",
        ));
    }
    if set.staff_zero_width && zero_width != before.zero_width {
        return Err(forbidden(
            "Staff decided whether this emote is zero-width, so only they can change that.",
        ));
    }
    Ok(())
}

/// The owner, an account editor with `emote_manage` (audited, `"via": "account_editor"`), or
/// `emotes.edit_any` (audited; for emotes of accounts below them, [`staff_reach`]). What staff set
/// stays until staff change it ([`keeps_staff_flags`]). A restricted owner can't edit, nor can a
/// restricted editor, nor anyone for a restricted owner. When an owner or editor without
/// `emotes.review` or `emotes.edit_any` changes the name or tags of an approved emote, it goes back
/// to review (audited as `emote.resubmitted`); flags alone don't. Owners and editors choose public
/// or private only: unlisted is a moderator's call (`emotes.flags` or `emotes.edit_any`), both ways
/// (ADR 0020). NSFW emotes aren't allowed: `nsfw: true` is `nsfw_not_allowed`. Staff changing the
/// visibility tell the owner as [`set_flags`] does. Nothing changed, nothing written. At most
/// `limits::EMOTE_EDITS_PER_HOUR` an hour per account.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &UpdateEmote,
) -> ApiResult<Emote> {
    let id = parse_id(id)?;
    limited(
        &state.limits.emote_edits,
        &caller.account_id.to_string(),
        "Too many emote changes. Try again later.",
    )?;
    let blocked = match input.name {
        Some(_) => crate::name_settings::blocked_now(state).await?,
        None => Vec::new(),
    };
    let tags = input.tags.as_deref().map(clean_tags).transpose()?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // Locked before it is read, so a review or another edit at the same time isn't written over.
    emotes::lock(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before = row(&mut tx, id).await?.ok_or_else(not_found)?;
    let owner = before.owner == Some(caller.account_id);
    let held = permissions_of(&mut tx, caller).await?;
    let may_edit_any = has(&held, permissions::EMOTES_EDIT_ANY);
    let may_flag = may_edit_any || has(&held, permissions::EMOTES_FLAGS);
    let reach = if may_flag {
        staff_reach(state, &mut tx, caller, before.owner).await
    } else {
        Ok(())
    };
    let edit_any = may_edit_any && reach.is_ok();
    // Staff with `emotes.edit_any` act as staff even when they also edit the account, if they
    // reach it.
    let editor = !owner
        && !edit_any
        && editor_of_owner(&mut tx, caller, before.owner, EditorPermission::EmoteManage).await?;
    if !owner && !edit_any && !editor {
        if may_edit_any {
            reach?;
        }
        return Err(forbidden("Only the emote's owner can edit it."));
    }
    if owner || editor {
        not_restricted(&mut tx, caller.account_id, YOU_RESTRICTED).await?;
    }
    if editor && let Some(o) = before.owner {
        not_restricted(&mut tx, o, OWNER_RESTRICTED).await?;
    }
    if input.nsfw == Some(true) {
        return Err(crate::upload::nsfw_not_allowed());
    }
    // The name it has stays good, whatever the rule says about new ones.
    let name = input
        .name
        .as_deref()
        .filter(|n| *n != before.name)
        .map(|n| member_name(n, &blocked))
        .transpose()?
        .filter(|n| *n != before.name);
    let current = EmoteVisibility::of(before.private, before.unlisted);
    let visibility =
        EmoteVisibility::after(current, input.visibility, input.private).ok_or_else(|| {
            bad(
                "bad_visibility",
                "`visibility` and `private` say different things.",
            )
        })?;
    // Owners and editors choose private or not (ADR 0039): the listing is decided in review, so
    // `PUBLIC` means "not private" and asking for `UNLISTED` is refused. Staff with
    // `emotes.flags` or `emotes.edit_any` set the listing with it, as `setEmoteFlags` does.
    let staff_listing = may_flag && reach.is_ok();
    if input.visibility == Some(EmoteVisibility::Unlisted) && !staff_listing {
        return Err(crate::upload::unlisted_staff_only());
    }
    let private = visibility == EmoteVisibility::Private;
    let listing_review = (staff_listing && visibility != current)
        .then(|| listing_for(visibility, &before))
        .flatten();
    let old_tags = emotes::tags(&mut tx, id).await.map_err(db_error)?;
    let renamed = name.is_some();
    let retagged = tags.as_ref().is_some_and(|t| {
        t.iter().collect::<BTreeSet<_>>() != old_tags.iter().collect::<BTreeSet<_>>()
    });
    if !renamed
        && !retagged
        && private == before.private
        && listing_review.is_none_or(|l| l == before.listing_review)
        && input.zero_width.is_none_or(|zw| zw == before.zero_width)
    {
        return build(state, &mut tx, &before).await;
    }
    let by_staff = staff_listing && !owner;
    if !by_staff && !caller.owner {
        let zero_width = input.zero_width.unwrap_or(before.zero_width);
        keeps_staff_flags(&mut tx, &before, private, zero_width).await?;
    }
    // An emote its owner kept unlisted has no listing to review again (ADR 0041, amendment 2),
    // until staff list it.
    let resubmit = before.state == EmoteState::Approved
        && (before.listing_requested || before.listing_review == ApprovalState::Approved)
        && (renamed || retagged)
        && !edit_any
        && !has(&held, permissions::EMOTES_REVIEW);
    let sets = sets_of(&mut tx, id, emotes::INLINE_SLOTS).await?;
    emotes::update(
        &mut tx,
        id,
        &EmotePatch {
            name,
            zero_width: input.zero_width,
            private: Some(private),
            unlisted: None,
            nsfw: None,
            listing_review,
        },
    )
    .await
    .map_err(db_error)?;
    if by_staff {
        emotes::note_staff_flags(
            &mut tx,
            id,
            (private != before.private).then_some(private),
            input.zero_width.is_some_and(|zw| zw != before.zero_width),
        )
        .await
        .map_err(db_error)?;
    }
    if let Some(tags) = &tags {
        emotes::set_tags(&mut tx, id, tags)
            .await
            .map_err(db_error)?;
    }
    if resubmit {
        emotes::resubmit(&mut tx, id).await.map_err(db_error)?;
    }
    changed(&mut tx, sets).await?;
    let after = row(&mut tx, id).await?.ok_or_else(not_found)?;
    // Staff setting the listing here counts as in review (ADR 0041); a resubmission only makes it
    // pending, which changes nothing.
    crate::karma::listing_moved(
        state,
        &mut tx,
        before.owner,
        id,
        caller.account_id,
        before.listing_review,
        after.listing_review,
    )
    .await?;
    let new_tags = tags.clone().unwrap_or_else(|| old_tags.clone());
    if resubmit {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("emote.resubmitted", "emote", &ids::to_text(id)).change(
                Some(json!({ "state": before.state, "name": before.name, "tags": old_tags })),
                Some(json!({ "state": after.state, "name": after.name, "tags": new_tags })),
            ),
        )
        .await?;
    }
    // The state and the listing say whether anyone reviewed the name and tags (`lifecycle`).
    let snap = |r: &reads::EmoteRow, tags: &[String]| json!({ "name": r.name, "zero_width": r.zero_width, "private": r.private, "unlisted": r.unlisted, "nsfw": r.nsfw, "state": r.state, "public_listing": r.listing_review, "tags": tags });
    if editor && let Some(o) = before.owner {
        write_editor_audit(
            &mut tx,
            caller,
            "emote.updated",
            id,
            o,
            Some(snap(&before, &old_tags)),
            Some(snap(&after, &new_tags)),
        )
        .await?;
    } else if !owner
        // The owner's own renames and retags are audited too (owner, 2026/11/30), so the emote's
        // Activity shows them; a resubmission has its own row.
        || (!resubmit && snap(&before, &old_tags) != snap(&after, &new_tags))
    {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("emote.updated", "emote", &ids::to_text(id)).change(
                Some(snap(&before, &old_tags)),
                Some(snap(&after, &new_tags)),
            ),
        )
        .await?;
    }
    if !owner && !editor {
        tell_visibility(&mut tx, caller, &before, &after).await?;
    }
    // Only emotes the public could see (before or after) are announced.
    if (before.state.open(before.private) || after.state.open(after.private))
        && !announce(&mut tx, id, sets).await?
    {
        forget_reads(&mut tx, &[id]).await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    build(state, &mut conn, &after).await
}

/// Tells the owner that staff changed who sees their emote (`emote.visibility_changed`, ADR 0024),
/// if they did.
async fn tell_visibility(
    conn: &mut PgConnection,
    caller: &Caller,
    before: &reads::EmoteRow,
    after: &reads::EmoteRow,
) -> ApiResult<()> {
    let was = EmoteVisibility::of(before.private, before.unlisted);
    let visibility = EmoteVisibility::of(after.private, after.unlisted);
    let Some(owner) = before.owner.filter(|o| *o != caller.account_id) else {
        return Ok(());
    };
    if visibility == was {
        return Ok(());
    }
    crate::account::notify(
        conn,
        owner,
        "emote.visibility_changed",
        &json!({
            "emote_id": ids::to_text(after.id),
            "name": after.name,
            "visibility": visibility,
            "was": was,
        }),
    )
    .await
}

/// `409 listing_not_requestable`: the emote wasn't kept unlisted, or staff decided its listing.
fn listing_not_requestable() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "listing_not_requestable",
        "Only an emote kept unlisted can be sent to review for a public listing.",
    )
}

/// The owner (or an account editor with `emote_manage`, audited as such) asks for the public
/// listing of an emote they kept unlisted on upload (ADR 0041, amendment 2): it goes to the
/// review queue like a new upload, with normal karma, and counts against the pending cap. It
/// isn't approved instantly. Audited as `emote.listing_requested`.
pub async fn request_listing(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Emote> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    emotes::lock(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before = row(&mut tx, id).await?.ok_or_else(not_found)?;
    let owner = before.owner == Some(caller.account_id);
    let editor = !owner
        && editor_of_owner(&mut tx, caller, before.owner, EditorPermission::EmoteManage).await?;
    if !owner && !editor {
        return Err(forbidden("Only the emote's owner can ask for its listing."));
    }
    not_restricted(&mut tx, caller.account_id, YOU_RESTRICTED).await?;
    let Some(account) = before.owner else {
        return Err(not_found());
    };
    if editor {
        not_restricted(&mut tx, account, OWNER_RESTRICTED).await?;
    }
    if before.listing_requested || before.state != EmoteState::Approved {
        return Err(listing_not_requestable());
    }
    if !caller.owner {
        emotes::lock_upload_quota(&mut tx, &[account])
            .await
            .map_err(db_error)?;
        let max = state
            .limits
            .load_on(&mut tx, account)
            .await
            .get(crate::limits::AccountLimit::PendingEmotes);
        let pending = emotes::count_pending(&mut tx, account)
            .await
            .map_err(db_error)?;
        if pending >= i64::from(max) {
            return Err(crate::upload::too_many_pending(max, editor));
        }
    }
    let sets = sets_of(&mut tx, id, emotes::INLINE_SLOTS).await?;
    emotes::request_listing(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(listing_not_requestable)?;
    changed(&mut tx, sets).await?;
    let after = row(&mut tx, id).await?.ok_or_else(not_found)?;
    let change = (
        Some(json!({ "state": before.state, "listing_requested": false })),
        Some(json!({ "state": after.state, "listing_requested": true })),
    );
    if editor {
        write_editor_audit(
            &mut tx,
            caller,
            "emote.listing_requested",
            id,
            account,
            change.0,
            change.1,
        )
        .await?;
    } else {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("emote.listing_requested", "emote", &ids::to_text(id))
                .change(change.0, change.1),
        )
        .await?;
    }
    announce(&mut tx, id, sets).await?;
    tx.commit().await.map_err(sqlx_error)?;
    build(state, &mut conn, &after).await
}

/// The listing approval a staff visibility change means (ADR 0039): `PUBLIC` approves the listing,
/// `UNLISTED` denies it, `PRIVATE` leaves it. A pending emote's listing waits for its review.
fn listing_for(visibility: EmoteVisibility, before: &reads::EmoteRow) -> Option<ApprovalState> {
    if before.state != EmoteState::Approved {
        return None;
    }
    match visibility {
        EmoteVisibility::Public => Some(ApprovalState::Approved),
        EmoteVisibility::Unlisted => Some(ApprovalState::Denied),
        EmoteVisibility::Private => None,
    }
}

/// Staff with `emotes.flags` (or `emotes.edit_any`) change an emote's flags after review, without
/// being its owner (ADR 0024): its visibility (taking a public emote off the listings makes it
/// unlisted; private) and zero-width. NSFW emotes aren't allowed: `nsfw: true` is
/// `nsfw_not_allowed`, and saving clears an old NSFW flag (the review that lets the emote back
/// on the listings). Audited as `emote.flags_changed`; when the visibility changes the owner is
/// told (`emote.visibility_changed`). Nothing changed, nothing written. For emotes of accounts
/// below them ([`staff_reach`]); what they set, the owner can't take back.
pub async fn set_flags(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &EmoteFlagsInput,
) -> ApiResult<Emote> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !holds_any(
        &mut tx,
        caller,
        &[permissions::EMOTES_FLAGS, permissions::EMOTES_EDIT_ANY],
    )
    .await?
    {
        return Err(forbidden("Requires emotes.flags."));
    }
    if input.nsfw == Some(true) {
        return Err(crate::upload::nsfw_not_allowed());
    }
    emotes::lock(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before = row(&mut tx, id).await?.ok_or_else(not_found)?;
    staff_reach(state, &mut tx, caller, before.owner).await?;
    let own = before.owner == Some(caller.account_id);
    let was = EmoteVisibility::of(before.private, before.unlisted);
    let visibility = input.visibility.unwrap_or(was);
    let private = visibility == EmoteVisibility::Private;
    // Staff looking at the flags is the review an old NSFW flag waits for.
    let nsfw = false;
    let zero_width = input.zero_width.unwrap_or(before.zero_width);
    if visibility == was && nsfw == before.nsfw && zero_width == before.zero_width {
        tx.commit().await.map_err(sqlx_error)?;
        return build(state, &mut conn, &before).await;
    }
    if own && !caller.owner {
        keeps_staff_flags(&mut tx, &before, private, zero_width).await?;
    }
    let sets = sets_of(&mut tx, id, emotes::INLINE_SLOTS).await?;
    emotes::update(
        &mut tx,
        id,
        &EmotePatch {
            private: Some(private),
            listing_review: listing_for(visibility, &before).filter(|_| visibility != was),
            nsfw: Some(nsfw),
            zero_width: Some(zero_width),
            ..EmotePatch::default()
        },
    )
    .await
    .map_err(db_error)?;
    if !own {
        emotes::note_staff_flags(
            &mut tx,
            id,
            (private != before.private).then_some(private),
            zero_width != before.zero_width,
        )
        .await
        .map_err(db_error)?;
    }
    changed(&mut tx, sets).await?;
    let after = row(&mut tx, id).await?.ok_or_else(not_found)?;
    crate::karma::listing_moved(
        state,
        &mut tx,
        before.owner,
        id,
        caller.account_id,
        before.listing_review,
        after.listing_review,
    )
    .await?;
    let visibility = EmoteVisibility::of(after.private, after.unlisted);
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new("emote.flags_changed", "emote", &ids::to_text(id)).change(
            Some(
                json!({ "visibility": was, "nsfw": before.nsfw, "zero_width": before.zero_width }),
            ),
            Some(json!({
                "visibility": visibility,
                "nsfw": after.nsfw,
                "zero_width": after.zero_width,
                "via": permissions::EMOTES_FLAGS,
            })),
        ),
    )
    .await?;
    tell_visibility(&mut tx, caller, &before, &after).await?;
    if (before.state.open(before.private) || after.state.open(after.private))
        && !announce(&mut tx, id, sets).await?
    {
        forget_reads(&mut tx, &[id]).await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    build(state, &mut conn, &after).await
}

/// The owner, an account editor with `emote_manage` (audited as `emote.deleted`, `"via":
/// "account_editor"`), or `emotes.delete_any` (audited as `emote.deleted`; the owner is told; for
/// emotes of accounts below them, [`staff_reach`]) deletes an emote: reads hide it at once and it
/// leaves every set, in more than `emotes::INLINE_SLOTS` slots by the worker. A restricted editor
/// can't, nor anyone for a restricted owner. False if there was none.
pub async fn delete(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let deleted = delete_in(state, &mut tx, caller, id, None, emotes::INLINE_SLOTS).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(deleted)
}

/// [`delete`] in the caller's transaction. `why` is what staff write to the owner; an emote in more
/// than `most_slots` slots leaves its sets by the worker.
pub(crate) async fn delete_in(
    state: &AppState,
    tx: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
    why: Option<&str>,
    most_slots: i64,
) -> ApiResult<bool> {
    if emotes::lock(&mut *tx, id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Ok(false);
    }
    let Some(found) = row(&mut *tx, id).await? else {
        return Ok(false);
    };
    let owner = found.owner == Some(caller.account_id);
    let may_delete_any = !owner && holds(&mut *tx, caller, permissions::EMOTES_DELETE_ANY).await?;
    let reach = if may_delete_any {
        staff_reach(state, &mut *tx, caller, found.owner).await
    } else {
        Ok(())
    };
    let delete_any = may_delete_any && reach.is_ok();
    let editor = !owner
        && !delete_any
        && editor_of_owner(&mut *tx, caller, found.owner, EditorPermission::EmoteManage).await?;
    if !owner && !delete_any && !editor {
        reach?;
        return Err(forbidden("Only the emote's owner can delete it."));
    }
    // Staff removing a live upload costs its owner karma (ADR 0041); the owner or one of their
    // editors deleting it doesn't, nor does clearing away one already rejected or taken down.
    if delete_any
        && matches!(found.state, EmoteState::Pending | EmoteState::Approved)
        && !editor_of_owner(&mut *tx, caller, found.owner, EditorPermission::EmoteManage).await?
    {
        crate::karma::penalize(
            state,
            &mut *tx,
            found.owner,
            Some(id),
            caller.account_id,
            crate::karma::Penalty::Removed,
        )
        .await?;
        if let Some(account) = found.owner {
            crate::account::notify(
                &mut *tx,
                account,
                "emote.taken_down",
                &json!({ "emote_id": ids::to_text(id), "name": found.name, "reason": why }),
            )
            .await?;
        }
    }
    {
        let tags = emotes::tags(&mut *tx, id).await.map_err(db_error)?;
        let snapshot = json!({
            "name": found.name,
            "owner_id": found.owner.map(ids::to_text),
            "state": found.state,
            "private": found.private,
            "unlisted": found.unlisted,
            "tags": tags,
        });
        if editor && let Some(o) = found.owner {
            not_restricted(&mut *tx, caller.account_id, YOU_RESTRICTED).await?;
            not_restricted(&mut *tx, o, OWNER_RESTRICTED).await?;
            write_editor_audit(
                &mut *tx,
                caller,
                "emote.deleted",
                id,
                o,
                Some(snapshot),
                None,
            )
            .await?;
        } else {
            // The owner's own deletion is audited too, so its page and Activity say who and when.
            let mut via = if owner {
                json!({ "via": "owner" })
            } else {
                json!({ "via": permissions::EMOTES_DELETE_ANY })
            };
            if why.is_some() {
                via["reason"] = json!(why);
            }
            record_audit(
                &mut *tx,
                caller.account_id,
                Audit::new("emote.deleted", "emote", &ids::to_text(id))
                    .change(Some(snapshot), Some(via)),
            )
            .await?;
        }
    }
    // Its memberships are kept, by the job too: a restore puts them back.
    let later = emotes::in_many_sets(&mut *tx, &[id], most_slots)
        .await
        .map_err(db_error)?;
    if later {
        emotes::defer_set_versions(&mut *tx, true)
            .await
            .map_err(db_error)?;
        emotes::clear_later(&mut *tx, &[id])
            .await
            .map_err(db_error)?;
    } else {
        emotes::keep_memberships(&mut *tx, id)
            .await
            .map_err(db_error)?;
        for (set_id, name) in emotes::remove_from_all_sets(&mut *tx, id)
            .await
            .map_err(db_error)?
        {
            let set = sets::get(&mut *tx, set_id)
                .await
                .map_err(db_error)?
                .ok_or_else(not_found)?;
            publish_emote_left(&mut *tx, &set, id, &name).await?;
        }
    }
    let deleted = emotes::delete(&mut *tx, id).await.map_err(db_error)?;
    forget_reads(tx, &[id]).await?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_cleaned() {
        assert_eq!(
            clean_tags(&[" Pog ".into(), "pog".into(), "café".into(), "a-b_c".into()]).unwrap(),
            ["a-b_c", "café", "pog"]
        );
        assert_eq!(clean_tags(&[]).unwrap(), Vec::<String>::new());
        for bad in ["", "two words", "emoji😀", &"a".repeat(33)] {
            assert!(clean_tags(&[bad.to_owned()]).is_err(), "{bad:?}");
        }
        let many: Vec<String> = (0..11).map(|i| format!("t{i}")).collect();
        assert_eq!(clean_tags(&many).unwrap_err().code, "too_many_tags");
        // NFC: a composed and a decomposed "café" are one tag; marks without a composed form
        // (as the web's \p{M}) are taken.
        assert_eq!(
            clean_tags(&["caf\u{e9}".into(), "CAFE\u{301}".into()]).unwrap(),
            ["caf\u{e9}"]
        );
        assert_eq!(clean_tags(&["q\u{301}".into()]).unwrap(), ["q\u{301}"]);
        assert_eq!(clean_tags(&["नमस्ते".into()]).unwrap(), ["नमस्ते"]);
    }

    #[test]
    fn queue_reads_fill_in_their_defaults() {
        use cyex_tv_shared::model::{ReviewQueueFilter, ReviewSort, ReviewTab};
        let newest = ReviewQueueOrder::Newest;
        let plain = QueueRead::from_filter(ReviewQueueFilter::default(), newest).unwrap();
        assert_eq!(plain.tab, reads::QueueTab::Pending);
        assert_eq!(plain.sort, reads::QueueSort::Uploaded);
        assert!(plain.descending && plain.search.is_none());
        let oldest =
            QueueRead::from_filter(ReviewQueueFilter::default(), ReviewQueueOrder::Oldest).unwrap();
        assert!(!oldest.descending);
        // An explicit `descending` wins over the order; names go A to Z by default.
        let asked = QueueRead::from_filter(
            ReviewQueueFilter {
                descending: Some(false),
                ..ReviewQueueFilter::default()
            },
            newest,
        )
        .unwrap();
        assert!(!asked.descending);
        let by_name = QueueRead::from_filter(
            ReviewQueueFilter {
                sort: Some(ReviewSort::Name),
                ..ReviewQueueFilter::default()
            },
            newest,
        )
        .unwrap();
        assert!(!by_name.descending);
        let resolved = QueueRead::from_filter(
            ReviewQueueFilter {
                tab: Some(ReviewTab::Resolved),
                search: Some("  ab  ".into()),
                ..ReviewQueueFilter::default()
            },
            newest,
        )
        .unwrap();
        assert_eq!(resolved.sort, reads::QueueSort::Reviewed);
        assert!(resolved.descending);
        assert_eq!(resolved.search.as_deref(), Some("ab"));
        let named = QueueRead::from_filter(
            ReviewQueueFilter {
                tab: Some(ReviewTab::Resolved),
                sort: Some(ReviewSort::Name),
                descending: Some(false),
                search: Some("   ".into()),
                ..ReviewQueueFilter::default()
            },
            newest,
        )
        .unwrap();
        assert_eq!(named.sort, reads::QueueSort::Name);
        assert!(!named.descending && named.search.is_none());
        let long = ReviewQueueFilter {
            search: Some("x".repeat(101)),
            ..ReviewQueueFilter::default()
        };
        assert_eq!(
            QueueRead::from_filter(long, newest).unwrap_err().code,
            "bad_search"
        );
    }

    #[test]
    fn country_and_region_filters_become_country_lists() {
        let of = |c: Option<&str>, r: Option<UploadRegion>| QueueRead::countries(c, r).unwrap();
        assert_eq!(of(None, None), (None, false));
        assert_eq!(of(Some(" de "), None), (Some(vec!["DE".to_owned()]), false));
        assert_eq!(
            of(Some("de"), Some(UploadRegion::Europe)),
            (Some(vec!["DE".to_owned()]), false)
        );
        assert_eq!(
            of(Some("de"), Some(UploadRegion::Cis)),
            (Some(vec![]), false)
        );
        assert_eq!(
            of(None, Some(UploadRegion::Unknown)),
            (Some(vec![String::new()]), false)
        );
        let (cis, excluded) = of(None, Some(UploadRegion::Cis));
        assert!(!excluded && cis.unwrap().contains(&"RU".to_owned()));
        let (other, excluded) = of(None, Some(UploadRegion::Other));
        let other = other.unwrap();
        assert!(excluded && other.contains(&"DE".to_owned()) && other.contains(&String::new()));
        assert_eq!(
            QueueRead::countries(Some("DEU"), None).unwrap_err().code,
            "bad_country"
        );
        assert_eq!(
            QueueRead::countries(Some("XX"), None).unwrap_err().code,
            "bad_country"
        );
    }

    #[test]
    fn reasons_are_optional_and_bounded() {
        assert_eq!(reason("  blurry  ").unwrap().as_deref(), Some("blurry"));
        assert_eq!(reason(" ").unwrap(), None);
        assert_eq!(reason("").unwrap(), None);
        assert!(reason(&"a".repeat(501)).is_err());
    }
}
