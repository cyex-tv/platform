//! Channels, sets, set members and editors: the rules, shared by GraphQL and the REST reads.
//!
//! Who may change a set:
//! - a global set (any of them, ADR 0045): holders of `global_set.edit`;
//! - an event set (ADR 0044): holders of `events.manage`, audited; holders of the set can't;
//! - any other set: its owner, its editors, and the owner's account editors holding the flag the
//!   change needs whose grant covers the set (every set, or a list naming it; ADR 0014); anyone
//!   else needs `sets.edit_any`;
//! - deleting a set and managing its editors: its owner, account editors with `sets` (delete) or
//!   `editors` and `emotes` (set editors), or `sets.edit_any`.
//!
//! Every set is public (ADR 0017, amendment 2026/11/22): only staff with `sets.edit_any` can make
//! one `UNLISTED` or `PRIVATE` (moderation), so the rules below are for those.
//!
//! Who may open a set (`set`, `GET /v1/sets/{id}`): anyone, unless it is `PRIVATE`; then its
//! owner, its editors, the owner's account editors and `sets.edit_any`, or anyone while a channel
//! shows it (chat shows it to everyone then).
//!
//! Every write runs in one transaction with its outbox event (ADR 0005) and, when it grants
//! something or relies on a permission instead of ownership, its audit row.

use std::collections::{HashMap, HashSet};

use cyex_tv_auth::{Caller, rbac};
use cyex_tv_db::sets::{self, NewMember, Set};
use cyex_tv_db::{DbError, accounts, channels, emotes, ids, outbox, reads, roles};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, AddSetEmote, Channel, ChatterEmoteSets, ClonedSet, CreateSet, EditorPermission,
    EmotePage, EmoteSet, EmoteState, EventHolderEntry, EventType, PersonalSetEntry, Platform,
    SetChanges, SetEmote, SetEmotePage, SetKind, SetSummary, SetVisibility, UpdateChannelSettings,
    UpdateSet, UpdateSetEmote,
};
use cyex_tv_shared::permissions;
use cyex_tv_shared::text;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::editors::{has_flag, has_flag_on_all_sets, has_flag_on_set};
use crate::errors::{Audit, record_audit};
use crate::errors::{bad, conflict, rate_limited_in, sqlx_error};
use crate::limits::AccountLimit;
use crate::paging::Paged;

use crate::state::AppState;
use crate::views::{self, Viewer};

/// The most chatters one personal-set lookup takes.
pub const LOOKUP_LIMIT: usize = 100;

// Errors

pub(crate) use crate::errors::conn;
pub use crate::errors::{db_error, forbidden, not_found, parse_id};

// Permissions

/// The permissions the caller holds: every one for the owner (ADR 0010), otherwise the union of
/// their roles'. An app sign-in session (ADR 0021) holds only what every account holds (the
/// built-in User role): staff grants and the owner's never count for an app, so a deck token
/// can't edit any set through `sets.edit_any` or read what staff read.
pub async fn permissions_of(conn: &mut PgConnection, caller: &Caller) -> ApiResult<Vec<String>> {
    if caller.app_client.is_some() {
        return roles::everyones_permissions(conn).await.map_err(db_error);
    }
    if caller.owner {
        return Ok(rbac::all_permissions());
    }
    roles::permissions_of(conn, caller.account_id)
        .await
        .map_err(db_error)
}

pub async fn holds(conn: &mut PgConnection, caller: &Caller, permission: &str) -> ApiResult<bool> {
    Ok(has(&permissions_of(conn, caller).await?, permission))
}

/// Whether `held` (from [`permissions_of`]) has `permission`: for a handler that asks more than
/// once and loads the set a single time.
pub fn has(held: &[String], permission: &str) -> bool {
    held.iter().any(|p| p == permission)
}

/// Whether the caller holds at least one of `any`, with one load of their permissions.
pub async fn holds_any(conn: &mut PgConnection, caller: &Caller, any: &[&str]) -> ApiResult<bool> {
    let held = permissions_of(conn, caller).await?;
    Ok(any.iter().any(|p| has(&held, p)))
}

/// The 403 for a caller holding none of `any`: "Requires X.", "X or Y.", "X, Y or Z.".
fn needs(any: &[&str]) -> String {
    match any {
        [] => "Missing a required permission.".to_owned(),
        [one] => format!("Requires {one}."),
        [init @ .., last] => format!("Requires {} or {last}.", init.join(", ")),
    }
}

/// Passes when the caller holds one of `any` (the owner holds all; an app session only what
/// everyone does), otherwise `403 forbidden` saying which are needed.
pub async fn require_any(conn: &mut PgConnection, caller: &Caller, any: &[&str]) -> ApiResult<()> {
    if holds_any(conn, caller, any).await? {
        Ok(())
    } else {
        Err(forbidden(&needs(any)))
    }
}

/// Who sees hidden and private sets: `sets.edit_any`, `sets.view_hidden`, and the finer write
/// permissions, which pass the read check of their own area.
const HIDDEN_SETS: &[&str] = &[
    permissions::SETS_EDIT_ANY,
    permissions::SETS_VIEW_HIDDEN,
    permissions::SETS_EDIT_ENTRIES,
    permissions::SETS_VISIBILITY,
    permissions::SETS_CAPACITY,
];

/// Who may override a set's capacity: `sets.edit_any` and `sets.capacity`.
const CAPACITY_SETS: &[&str] = &[permissions::SETS_EDIT_ANY, permissions::SETS_CAPACITY];

/// Whose eyes an answer is built for.
pub async fn viewer(conn: &mut PgConnection, caller: Option<&Caller>) -> ApiResult<Viewer> {
    let Some(caller) = caller else {
        return Ok(Viewer::public());
    };
    Ok(Viewer {
        account_id: Some(caller.account_id),
        reviewer: holds(conn, caller, permissions::EMOTES_REVIEW).await?,
    })
}

/// How the caller came to be allowed a set change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grant {
    Owner,
    /// A per-set editor.
    Editor,
    /// An account editor of the set's owner holding this flag (ADR 0014): audited.
    AccountEditor(EditorPermission),
    /// Through a permission rather than the set: audited.
    Permission(&'static str),
}

/// May the caller change `set` in a way an account editor needs `need` for? Per-set editors may
/// rename the set and change its members, as before. Staff need `sets.edit_any`.
async fn edit_grant(
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
) -> ApiResult<Grant> {
    edit_grant_as(conn, caller, set, need, &[permissions::SETS_EDIT_ANY]).await
}

/// Like [`edit_grant`] for changing a set's emotes: `sets.edit_entries` passes too.
async fn edit_grant_entries(
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
) -> ApiResult<Grant> {
    edit_grant_as(
        conn,
        caller,
        set,
        need,
        &[permissions::SETS_EDIT_ANY, permissions::SETS_EDIT_ENTRIES],
    )
    .await
}

/// [`edit_grant`] with the permissions that let staff through named by the caller.
async fn edit_grant_as(
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
    staff: &[&str],
) -> ApiResult<Grant> {
    let account = caller.account_id;
    // A set the caller can't open answers like one that doesn't exist, whatever the change
    // (ADR 0017): forbidden here would say it exists.
    if !may_view(conn, Some(caller), set).await? {
        return Err(not_found());
    }
    if set.kind == SetKind::Global {
        return if holds(conn, caller, permissions::GLOBAL_SET_EDIT).await? {
            Ok(Grant::Permission(permissions::GLOBAL_SET_EDIT))
        } else {
            Err(forbidden(
                "Editing the global set requires global_set.edit.",
            ))
        };
    }
    // An event set has no owner and no editors: staff edit it, and every holder sees it.
    // A set people hold already shows in their chat: changing it needs `events.edit_held` too.
    if set.kind == SetKind::Event {
        let held = permissions_of(conn, caller).await?;
        if !has(&held, permissions::EVENTS_MANAGE) && !has(&held, permissions::EVENTS_EDIT) {
            return Err(forbidden("Editing an event set requires events.manage."));
        }
        let holders = cyex_tv_db::events::holder_counts(conn, &[set.id])
            .await
            .map_err(db_error)?;
        if holders.get(&set.id).copied().unwrap_or(0) > 0
            && !has(&held, permissions::EVENTS_EDIT_HELD)
        {
            return Err(forbidden(
                "People hold this event set. Changing it requires events.edit_held.",
            ));
        }
        return Ok(Grant::Permission(permissions::EVENTS_MANAGE));
    }
    if set.owner_account_id == Some(account) {
        return Ok(Grant::Owner);
    }
    if let Some(owner) = set.owner_account_id
        && has_flag_on_set(conn, owner, account, need, set.id).await?
    {
        return Ok(Grant::AccountEditor(need));
    }
    if sets::can_edit(conn, account, set.id)
        .await
        .map_err(db_error)?
    {
        return Ok(Grant::Editor);
    }
    if holds_any(conn, caller, staff).await? {
        return Ok(Grant::Permission(permissions::SETS_EDIT_ANY));
    }
    Err(forbidden("Only the set's owner and editors can edit it."))
}

/// May the caller delete `set` or manage its editors? Per-set editors may not.
async fn owner_grant(
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
) -> ApiResult<Grant> {
    match edit_grant(conn, caller, set, need).await? {
        Grant::Editor => Err(forbidden("Only the set's owner can do this.")),
        grant => Ok(grant),
    }
}

/// Audits a set change. The owner's own changes and those made through an account grant are
/// audited too, and tagged with the owner as their subject: they are what the owner's public
/// activity feed shows (`activity.rs`). Staff acting on a permission are audited as before and
/// never reach the feed. Per-set editors are not audited.
async fn audit_if_permission(
    conn: &mut PgConnection,
    caller: &Caller,
    grant: Grant,
    action: &str,
    set: &Set,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
) -> ApiResult<()> {
    let (after, subject) = match grant {
        Grant::Permission(_) => (after, None),
        Grant::AccountEditor(_) => (Some(via_account_editor(after)), set.owner_account_id),
        Grant::Owner => (after, set.owner_account_id),
        Grant::Editor => return Ok(()),
    };
    record_audit(
        conn,
        caller.account_id,
        Audit::new(action, "set", &ids::to_text(set.id))
            .change(before, after)
            .subject(subject),
    )
    .await
}

/// Marks an audited change as made through an account editor grant.
fn via_account_editor(after: Option<serde_json::Value>) -> serde_json::Value {
    match after {
        Some(serde_json::Value::Object(mut map)) => {
            map.insert("via".to_owned(), json!("account_editor"));
            serde_json::Value::Object(map)
        }
        None => json!({ "via": "account_editor" }),
        Some(other) => json!({ "via": "account_editor", "value": other }),
    }
}

// Events

/// The topics a change to `set` is published on: the set, the channels showing it, and for a
/// personal set its owner's identities. A private set gets no `set:` topic (ADR 0017: it answers
/// like a set that doesn't exist, and every topic is public); unlisted sets keep it, since their
/// ID is already enough to open them. A channel showing the set makes it public, so those stay.
pub(crate) async fn set_topics(conn: &mut PgConnection, set: &Set) -> ApiResult<Vec<String>> {
    let mut topics = Vec::new();
    if set.visibility != SetVisibility::Private {
        topics.push(outbox::set_topic(set.id));
    }
    for ch in channels::using_set(conn, set.id).await.map_err(db_error)? {
        topics.push(outbox::channel_topic(ch.platform, &ch.platform_channel_id));
    }
    if set.kind == SetKind::Personal
        && let Some(owner) = set.owner_account_id
    {
        for identity in accounts::identities(conn, owner).await.map_err(db_error)? {
            topics.push(outbox::user_topic(
                identity.platform,
                &identity.platform_user_id,
            ));
        }
    }
    Ok(topics)
}

pub(crate) async fn publish_member_event(
    conn: &mut PgConnection,
    set: &Set,
    event_type: EventType,
    emote_id: Uuid,
    name: Option<&str>,
) -> ApiResult<()> {
    // Every topic is public, and public reads hide emotes that aren't approved: an event naming
    // one would leak a name nobody has reviewed. Clients learn it when it is approved.
    if name.is_some() {
        let approved = emotes::get(conn, emote_id)
            .await
            .map_err(db_error)?
            .is_some_and(|e| e.state == EmoteState::Approved);
        if !approved {
            return Ok(());
        }
    }
    let topics = set_topics(conn, set).await?;
    if topics.is_empty() {
        return Ok(());
    }
    // ADR 0005: clients watch personal sets through `personal.updated`.
    let event_type = if set.kind == SetKind::Personal {
        EventType::PersonalUpdated
    } else {
        event_type
    };
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type,
            topics,
            set_id: Some(set.id),
            payload: json!({
                "set_id": ids::to_text(set.id),
                "emote_id": ids::to_text(emote_id),
                "name": name,
            }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

/// `set.created` on the owner's `user:` topics, for listed sets only: an unlisted or private
/// set's ID is its secret, and every topic is public.
async fn publish_set_created(conn: &mut PgConnection, set: &Set) -> ApiResult<()> {
    let Some(owner) = set.owner_account_id else {
        return Ok(());
    };
    if set.visibility != SetVisibility::Listed {
        return Ok(());
    }
    let topics: Vec<String> = accounts::identities(conn, owner)
        .await
        .map_err(db_error)?
        .iter()
        .map(|i| outbox::user_topic(i.platform, &i.platform_user_id))
        .collect();
    if topics.is_empty() {
        return Ok(());
    }
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: EventType::SetCreated,
            topics,
            set_id: Some(set.id),
            payload: json!({ "set_id": ids::to_text(set.id), "name": set.name }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(())
}

// Checks on input

/// Set names: 1 to 100 characters after trimming, no control characters.
fn set_name(raw: &str) -> ApiResult<String> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > 100 || text::has_unsafe(name, false) {
        return Err(bad("bad_name", "Set names must be 1 to 100 characters."));
    }
    Ok(name.to_owned())
}

/// Names emotes are typed as in a set: 1 to 100 characters, no spaces.
pub(crate) fn member_name(raw: &str) -> ApiResult<&str> {
    let len = raw.chars().count();
    if len == 0 || len > 100 || raw.chars().any(char::is_whitespace) || text::has_unsafe(raw, false)
    {
        return Err(bad(
            "bad_name",
            "Emote names must be 1 to 100 characters with no spaces.",
        ));
    }
    Ok(raw)
}

fn default_capacity(kind: SetKind) -> i32 {
    match kind {
        SetKind::Channel => sets::CHANNEL_CAPACITY,
        SetKind::Personal => sets::PERSONAL_CAPACITY,
        SetKind::Global => sets::GLOBAL_CAPACITY,
        SetKind::Event => sets::EVENT_CAPACITY,
    }
}

/// The most slots staff with `sets.edit_any` may give any set (ADR 0017, amendment 2026/11/22).
pub const STAFF_CAPACITY_MAX: u32 = 1_000_000;

/// The most slots staff may give a personal set by hand: chat clients look personal sets up for
/// 100 chatters at once, so one answer stays small (ADR 0038).
pub const PERSONAL_OVERRIDE_MAX: u32 = 1000;

/// The most slots the owner's side (the owner, their account editors and per-set editors) may give
/// `set` without a staff permission: a channel set the owner's `set_capacity_max` role limit (1.000
/// unless a role raises it) or the slots their subscribed time unlocked (ADR 0057), whichever is
/// more, and never less than it has now (staff may have raised it: lowering it
/// again stays allowed). A personal set's owner may not change it at all. The global set is staff-only anyway.
/// `set_full` with the set's capacity and what it holds. A personal set whose owner lost a role
/// may hold more than its capacity: `current` then says so (ADR 0038).
pub(crate) fn set_full(capacity: i32, held: i64) -> ApiError {
    let capacity = u64::try_from(capacity).unwrap_or(0);
    let held = u64::try_from(held).unwrap_or(0).max(capacity);
    ApiError::limit("set_full", "The set is full.", capacity, held)
}

pub(crate) async fn user_capacity_max(state: &AppState, set: &Set) -> u32 {
    let current = u32::try_from(set.capacity).unwrap_or(0);
    let limit = match (set.kind, set.owner_account_id) {
        (SetKind::Channel, Some(owner)) => {
            let role = state
                .limits
                .load(&state.db, owner)
                .await
                .get(AccountLimit::SetCapacityMax);
            role.max(unlocked_slots(state, owner).await)
        }
        // A personal set's number is read from its owner's roles or a staff override; its owner
        // can't pick one (ADR 0038), so it is what the set has.
        (SetKind::Personal, _) => current,
        (kind, _) => u32::try_from(default_capacity(kind)).unwrap_or(1),
    };
    limit.max(current)
}

/// The slots `owner`'s subscribed time unlocked (ADR 0057; 1.000 when it can't be read).
async fn unlocked_slots(state: &AppState, owner: Uuid) -> u32 {
    let read = async {
        let mut conn = state.db.acquire().await.ok()?;
        cyex_tv_db::set_slots::standing(&mut conn, owner).await.ok()
    };
    let slots = read
        .await
        .map_or(cyex_tv_db::set_slots::SET_SLOTS_BASE, |s| s.unlocked());
    u32::try_from(slots).unwrap_or(0)
}

/// What the caller may set `id`'s capacity to; `None` when they can't change it (or can't see
/// the set: the same answer, so it says nothing about private sets).
pub async fn set_capacity_range(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<Option<cyex_tv_shared::model::SetCapacityRange>> {
    use axum::http::StatusCode;
    let id = parse_id(id)?;
    let mut conn = conn(state).await?;
    let Some(set) = sets::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    match edit_grant_as(
        &mut conn,
        caller,
        &set,
        EditorPermission::Sets,
        CAPACITY_SETS,
    )
    .await
    {
        Ok(_) => {}
        Err(e) if matches!(e.status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND) => {
            return Ok(None);
        }
        Err(e) => return Err(e),
    }
    let used = sets::count(&mut conn, id).await.map_err(db_error)?;
    let used = u32::try_from(used).unwrap_or(u32::MAX);
    let owner_max = user_capacity_max(state, &set).await;
    // An event set: staff with `events.manage` (edit_grant checked it) pick 1 to 100.
    if set.kind == SetKind::Event {
        return Ok(Some(cyex_tv_shared::model::SetCapacityRange {
            min: used.max(1),
            max: sets::EVENT_CAPACITY_MAX as u32,
            owner_max: sets::EVENT_CAPACITY_MAX as u32,
            used,
            staff: true,
            unlocked: None,
        }));
    }
    let staff = set.kind == SetKind::Global || holds_any(&mut conn, caller, CAPACITY_SETS).await?;
    // A personal set's owner can't change its slots; only staff set an override (ADR 0038).
    if set.kind == SetKind::Personal && !staff {
        return Ok(None);
    }
    let max = match (staff, set.kind) {
        (true, SetKind::Personal) => PERSONAL_OVERRIDE_MAX.max(owner_max),
        (true, _) => STAFF_CAPACITY_MAX,
        (false, _) => owner_max,
    };
    // Only the owner's own: an editor doesn't learn about the owner's subscription.
    let unlocked = match set.owner_account_id {
        Some(owner) if set.kind == SetKind::Channel && owner == caller.account_id => {
            Some(unlocked_slots(state, owner).await)
        }
        _ => None,
    };
    Ok(Some(cyex_tv_shared::model::SetCapacityRange {
        min: used.max(1),
        max,
        owner_max,
        used,
        staff,
        unlocked,
    }))
}

/// 1000000 as "1.000.000" (cyex number format).
fn dotted(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

// Reads

pub async fn channel(state: &AppState, platform: Platform, id: &str) -> ApiResult<Option<Channel>> {
    let mut conn = conn(state).await?;
    let Some(ch) = channels::find(&mut conn, platform, id.trim())
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    views::channel(&mut conn, &ch).await.map_err(db_error)
}

/// An account's public summary; `None` when unknown, deleted or blocked.
pub async fn account(state: &AppState, id: &str) -> ApiResult<Option<AccountSummary>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = conn(state).await?;
    let Some(acc) = accounts::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    if acc.deleted_at.is_some() || acc.blocked_at.is_some() {
        return Ok(None);
    }
    let summaries = reads::summaries(&mut conn, &[id]).await.map_err(db_error)?;
    Ok(summaries.get(&id).map(AccountSummary::from))
}

/// How far into the list `offset` may reach (a page past it is empty).
pub const EMOTE_CHANNELS_OFFSET_MAX: u32 = 10_000;

/// Whether anyone may see the emote and what happens to it: approved, not private, not deleted,
/// and not of an account whose deletion is pending (ADR 0019). Unlisted emotes count: their page
/// is open to anyone with the link.
pub(crate) async fn public_emote(conn: &mut PgConnection, id: Uuid) -> ApiResult<bool> {
    let row = reads::emotes(conn, &[id])
        .await
        .map_err(db_error)?
        .into_iter()
        .next()
        .filter(|e| e.state == EmoteState::Approved && !e.private);
    Ok(match row {
        Some(e) => !crate::moderation::owner_hidden(conn, e.owner).await?,
        None => false,
    })
}

/// Channels showing a public emote, `offset` rows in (for paging). Unknown, pending, private and
/// deleted emotes have none.
pub async fn emote_channels(
    state: &AppState,
    id: &str,
    limit: Option<u32>,
    offset: Option<u32>,
) -> ApiResult<Vec<Channel>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(Vec::new());
    };
    let limit = Paged::EmoteChannels.params().size(limit);
    let offset = offset.unwrap_or(0);
    if offset > EMOTE_CHANNELS_OFFSET_MAX {
        return Ok(Vec::new());
    }
    let mut conn = conn(state).await?;
    if !public_emote(&mut conn, id).await? {
        return Ok(Vec::new());
    }
    let chs = reads::emote_channels(&mut conn, id, i64::from(limit), i64::from(offset))
        .await
        .map_err(db_error)?;
    views::channels_of(&mut conn, &chs).await.map_err(db_error)
}

/// [`emote_channels`] with each channel's set, the emote's name there and when it was added
/// (`emoteChannelUses`). The same paging and the same rule: unknown, pending, private and deleted
/// emotes have none; only listed sets show.
pub async fn emote_channel_uses(
    state: &AppState,
    id: &str,
    limit: Option<u32>,
    offset: Option<u32>,
) -> ApiResult<Vec<cyex_tv_shared::model::EmoteChannelUse>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(Vec::new());
    };
    let limit = Paged::EmoteChannels.params().size(limit);
    let offset = offset.unwrap_or(0);
    if offset > EMOTE_CHANNELS_OFFSET_MAX {
        return Ok(Vec::new());
    }
    let mut conn = conn(state).await?;
    if !public_emote(&mut conn, id).await? {
        return Ok(Vec::new());
    }
    let uses = reads::emote_channel_uses(&mut conn, id, i64::from(limit), i64::from(offset))
        .await
        .map_err(db_error)?;
    let chs: Vec<_> = uses.iter().map(|u| u.channel.clone()).collect();
    let built = views::channels_of(&mut conn, &chs)
        .await
        .map_err(db_error)?;
    // `channels_of` leaves out channels whose account is gone: match the rest back by login.
    Ok(uses
        .into_iter()
        .filter_map(|u| {
            let channel = built
                .iter()
                .find(|c| c.platform == u.channel.platform && c.login == u.channel.login)?
                .clone();
            Some(cyex_tv_shared::model::EmoteChannelUse {
                channel,
                set_id: u
                    .channel
                    .active_set_id
                    .map(ids::to_text)
                    .unwrap_or_default(),
                set_name: u.set_name,
                alias: u.alias,
                added_at: views::time(u.added_at),
            })
        })
        .collect())
}

pub async fn channel_by_login(
    state: &AppState,
    platform: Platform,
    login: &str,
) -> ApiResult<Option<Channel>> {
    let mut conn = conn(state).await?;
    let Some(ch) = channels::find_by_login(&mut conn, platform, login.trim())
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    views::channel(&mut conn, &ch).await.map_err(db_error)
}

pub async fn set(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
) -> ApiResult<Option<EmoteSet>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = conn(state).await?;
    let Some(set) = sets::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    if !may_view(&mut conn, caller, &set).await? {
        return Ok(None);
    }
    let viewer = viewer(&mut conn, caller).await?;
    views::set(&mut conn, &set, &viewer, &state.cdn_url)
        .await
        .map(Some)
        .map_err(db_error)
}

// Bulk reads (ADR 0035)

/// The most sets one bulk read takes: a set can hold 1.000 emotes (staff sets far more), so 25
/// sets is already up to 25.000 members in one answer.
pub const SETS_LOOKUP_LIMIT: usize = 25;
/// The most channels one bulk read takes.
pub const CHANNELS_LOOKUP_LIMIT: usize = 100;
/// The most emotes one bulk read takes.
pub const EMOTES_LOOKUP_LIMIT: usize = 100;

/// IDs as uuids, in the order given, each once; text that names nothing is dropped.
pub(crate) fn distinct_ids<S: AsRef<str>>(raw: &[S]) -> Vec<Uuid> {
    let mut seen = HashSet::new();
    raw.iter()
        .filter_map(|t| ids::from_text(t.as_ref().trim()))
        .filter(|id| seen.insert(*id))
        .collect()
}

/// `too_many` (400, `details { limit, current }`) for a bulk read of `asked` IDs over its cap.
pub(crate) fn too_many_ids(what: &str, max: usize, asked: usize) -> ApiError {
    ApiError::limit(
        "too_many",
        format!("You can request up to {max} {what} at once."),
        cyex_tv_shared::limit_errors::n(max),
        cyex_tv_shared::limit_errors::n(asked),
    )
}

/// The sets among `rows` that `caller` may open, by the rule of [`may_view`], in the order
/// given. The checks run once for all of them; only private sets no channel shows (staff-made,
/// rare) may cost one more query, once.
pub(crate) async fn visible_sets(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    rows: Vec<Set>,
) -> ApiResult<Vec<Set>> {
    let owners: Vec<Uuid> = rows
        .iter()
        .filter_map(|s| s.owner_account_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let deleted: HashSet<Uuid> = accounts::deleted_among(conn, &owners)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();
    let private: Vec<Uuid> = rows
        .iter()
        .filter(|s| s.visibility == SetVisibility::Private)
        .map(|s| s.id)
        .collect();
    let shown = sets::active(conn, &private).await.map_err(db_error)?;
    let access: HashMap<Uuid, cyex_tv_db::editors::SetAccess> = match caller {
        Some(c) if !private.is_empty() => {
            cyex_tv_db::editors::set_access(conn, c.account_id, &private)
                .await
                .map_err(db_error)?
                .into_iter()
                .map(|a| (a.set_id, a))
                .collect()
        }
        _ => HashMap::new(),
    };
    let mut staff: Option<bool> = None;
    let mut out = Vec::with_capacity(rows.len());
    for set in rows {
        let hidden_owner = set.owner_account_id.is_some_and(|o| deleted.contains(&o));
        let open = if hidden_owner || set.visibility == SetVisibility::Private {
            let plain = !hidden_owner
                && (shown.contains(&set.id)
                    || caller.is_some_and(|c| {
                        set.owner_account_id == Some(c.account_id)
                            || access.get(&set.id).is_some_and(|a| a.direct || a.covered)
                    }));
            if plain {
                true
            } else if let Some(c) = caller {
                if staff.is_none() {
                    staff = Some(holds_any(conn, c, HIDDEN_SETS).await?);
                }
                staff == Some(true)
            } else {
                false
            }
        } else {
            true
        };
        if open {
            out.push(set);
        }
    }
    Ok(out)
}

/// Several sets at once, in the order asked, each once: the ones `caller` may open, as `set`
/// shows them. Unknown and hidden ones are left out. At most [`SETS_LOOKUP_LIMIT`] IDs
/// (`too_many`). A fixed handful of queries however many sets.
pub async fn sets_by_ids<S: AsRef<str>>(
    state: &AppState,
    caller: Option<&Caller>,
    raw: &[S],
) -> ApiResult<Vec<EmoteSet>> {
    if raw.len() > SETS_LOOKUP_LIMIT {
        return Err(too_many_ids("sets", SETS_LOOKUP_LIMIT, raw.len()));
    }
    let wanted = distinct_ids(raw);
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = conn(state).await?;
    let mut found = sets::get_many(&mut conn, &wanted).await.map_err(db_error)?;
    let order: HashMap<Uuid, usize> = wanted.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    found.sort_by_key(|s| order.get(&s.id).copied().unwrap_or(usize::MAX));
    let open = visible_sets(&mut conn, caller, found).await?;
    let viewer = viewer(&mut conn, caller).await?;
    views::sets(&mut conn, &open, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)
}

/// Several channels of one platform at once, in the order asked, each once. Channels not on
/// cyex.tv (or whose account is gone) are left out. At most [`CHANNELS_LOOKUP_LIMIT`] IDs
/// (`too_many`). Two queries however many channels.
pub async fn channels_by_ids<S: AsRef<str>>(
    state: &AppState,
    platform: Platform,
    raw: &[S],
) -> ApiResult<Vec<Channel>> {
    if raw.len() > CHANNELS_LOOKUP_LIMIT {
        return Err(too_many_ids("channels", CHANNELS_LOOKUP_LIMIT, raw.len()));
    }
    let mut seen = HashSet::new();
    let wanted: Vec<String> = raw
        .iter()
        .map(|id| id.as_ref().trim().to_owned())
        .filter(|id| !id.is_empty() && id.len() <= 64)
        .filter(|id| seen.insert(id.clone()))
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = conn(state).await?;
    let mut found = channels::find_many(&mut conn, platform, &wanted)
        .await
        .map_err(db_error)?;
    let order: HashMap<&str, usize> = wanted
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    found.sort_by_key(|c| {
        order
            .get(c.platform_channel_id.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });
    views::channels_of(&mut conn, &found)
        .await
        .map_err(db_error)
}

// Delta sync (ADR 0035)

/// The most change rows one delta answer reads; past it the answer is a full resync, which is
/// then no bigger than the set.
pub const SET_CHANGES_MAX: i64 = 2_000;

/// What changed in a set after version `since`, as `caller` sees it. `None` when `set` would be
/// `None`. All reads run in one repeatable-read snapshot, so the version and the members agree.
pub async fn set_changes(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
    since: i64,
) -> ApiResult<Option<SetChanges>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(sqlx_error)?;
    let Some(set) = sets::get(&mut tx, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    if !may_view(&mut tx, caller, &set).await? {
        return Ok(None);
    }
    let viewer = viewer(&mut tx, caller).await?;
    let reachable = since >= set.change_floor && since <= set.version;
    let changes = if reachable {
        sets::changes_since(&mut tx, id, since, set.version, SET_CHANGES_MAX + 1)
            .await
            .map_err(db_error)?
    } else {
        Vec::new()
    };
    let mut answer = SetChanges {
        id: ids::to_text(set.id),
        version: set.version,
        since,
        full: false,
        set: None,
        name: set.name.clone(),
        added: Vec::new(),
        renamed: Vec::new(),
        updated: Vec::new(),
        removed_ids: Vec::new(),
    };
    if !reachable || changes.len() as i64 > SET_CHANGES_MAX {
        let built = views::set(&mut tx, &set, &viewer, &state.cdn_url)
            .await
            .map_err(db_error)?;
        tx.commit().await.map_err(sqlx_error)?;
        answer.full = true;
        answer.set = Some(built);
        return Ok(Some(answer));
    }
    // Each touched emote once, with every kind of change it had, in the order first touched.
    let mut touched: Vec<Uuid> = Vec::new();
    let mut kinds: HashMap<Uuid, HashSet<String>> = HashMap::new();
    for change in changes {
        if let Some(emote) = change.emote_id {
            if !kinds.contains_key(&emote) {
                touched.push(emote);
            }
            kinds.entry(emote).or_default().insert(change.kind);
        }
    }
    let present = views::set_members_among(&mut tx, &set, &viewer, &state.cdn_url, &touched)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    let mut still: HashSet<Uuid> = HashSet::new();
    for member in present {
        let Some(emote) = ids::from_text(&member.emote.id) else {
            continue;
        };
        still.insert(emote);
        let had = kinds.get(&emote);
        let has = |k: &str| had.is_some_and(|h| h.contains(k));
        if has("added") || has("removed") {
            answer.added.push(member);
        } else if has("renamed") {
            answer.renamed.push(member);
        } else {
            answer.updated.push(member);
        }
    }
    answer.removed_ids = touched
        .iter()
        .filter(|e| !still.contains(e))
        .map(|e| ids::to_text(*e))
        .collect();
    Ok(Some(answer))
}

/// A page of a set's emotes, oldest first, with the same visibility rule as `set`: `query` keeps
/// the members whose name in the set or own name contains it; `perPage` is 1 to 200 (default 120).
pub async fn set_emotes(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
    query: Option<&str>,
    page: Option<u32>,
    per_page: Option<u32>,
    after: Option<&str>,
) -> ApiResult<SetEmotePage> {
    let empty = SetEmotePage {
        items: Vec::new(),
        total: 0,
        next: None,
    };
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(empty);
    };
    let paged = Paged::SetEmotes.paging(page, per_page);
    // The cursor belongs to this set and filter.
    let scope = format!(
        "setEmotes|{}|{}",
        ids::to_text(id),
        query.map(str::trim).unwrap_or_default()
    );
    let after = crate::cursor::decode(after, &scope, &reads::member_keys())?;
    let (limit, offset) = match after {
        Some(_) => (i64::from(paged.per_page), 0),
        None => (paged.limit, paged.offset),
    };
    let mut conn = conn(state).await?;
    let Some(set) = sets::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(empty);
    };
    if !may_view(&mut conn, caller, &set).await? {
        return Ok(empty);
    }
    let viewer = viewer(&mut conn, caller).await?;
    let (items, total, next) = views::set_emotes(
        &mut conn,
        &set,
        &viewer,
        &state.cdn_url,
        query,
        limit,
        offset,
        after.as_deref(),
    )
    .await
    .map_err(db_error)?;
    Ok(SetEmotePage {
        items,
        total: u64::try_from(total).unwrap_or(0),
        next: crate::cursor::next(&scope, next.as_ref()),
    })
}

/// Whether the caller may open `set` (the module's rule). A private set the caller may not see
/// answers like one that doesn't exist.
pub(crate) async fn may_view(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    set: &Set,
) -> ApiResult<bool> {
    // The sets of an account whose deletion is pending are hidden with it (ADR 0019), from
    // everyone but staff.
    if let Some(owner) = set.owner_account_id
        && accounts::get(conn, owner)
            .await
            .map_err(db_error)?
            .is_some_and(|a| a.deleted_at.is_some())
    {
        return match caller {
            Some(c) => holds_any(conn, c, HIDDEN_SETS).await,
            None => Ok(false),
        };
    }
    if set.visibility != SetVisibility::Private {
        return Ok(true);
    }
    if !sets::active(conn, &[set.id])
        .await
        .map_err(db_error)?
        .is_empty()
    {
        return Ok(true);
    }
    let Some(caller) = caller else {
        return Ok(false);
    };
    let account = caller.account_id;
    if set.owner_account_id == Some(account) {
        return Ok(true);
    }
    if let Some(owner) = set.owner_account_id
        && cyex_tv_db::editors::covers_set(conn, owner, account, set.id)
            .await
            .map_err(db_error)?
    {
        return Ok(true);
    }
    if sets::can_edit(conn, account, set.id)
        .await
        .map_err(db_error)?
    {
        return Ok(true);
    }
    holds_any(conn, caller, HIDDEN_SETS).await
}

/// A live account's public profile: linked logins, public roles, each channel's active set.
/// `None` when the account is unknown, deleted or blocked.
pub async fn account_profile(
    state: &AppState,
    account_id: &str,
) -> ApiResult<Option<cyex_tv_shared::model::AccountProfile>> {
    use cyex_tv_shared::model::{AccountProfile, ActiveChannelSet, PublicIdentity, PublicRole};
    let Some(id) = ids::from_text(account_id.trim()) else {
        return Ok(None);
    };
    let mut conn = conn(state).await?;
    let Some(row) = accounts::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    if row.deleted_at.is_some() || row.blocked_at.is_some() {
        return Ok(None);
    }
    let Some(summary) = reads::summaries(&mut conn, &[id])
        .await
        .map_err(db_error)?
        .get(&id)
        .map(AccountSummary::from)
    else {
        return Ok(None);
    };
    let identities = accounts::identities(&mut conn, id)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|i| PublicIdentity {
            platform: i.platform,
            login: i.login,
            display_name: i.display_name,
        })
        .collect();
    let public_roles = roles::public_roles_of(&mut conn, id)
        .await
        .map_err(db_error)?;
    let role_color = roles::ring_color(&public_roles).map(str::to_owned);
    let roles = public_roles
        .into_iter()
        .map(|r| PublicRole {
            id: ids::to_text(r.id),
            name: r.name,
            color: r.color,
        })
        .collect();
    let channel_rows: Vec<_> = channels::list_for_account(&mut conn, id)
        .await
        .map_err(db_error)?
        .into_iter()
        .filter(|ch| ch.active_set_id.is_some())
        .collect();
    let set_ids: Vec<Uuid> = channel_rows
        .iter()
        .filter_map(|c| c.active_set_id)
        .collect();
    // A channel may show another account's set (ADR 0048): one anyone may open, so not one of
    // an account whose deletion is pending.
    // The account's own sets show; the others go through the module's rule once, for all.
    let (own, others): (Vec<Set>, Vec<Set>) = sets::get_many(&mut conn, &set_ids)
        .await
        .map_err(db_error)?
        .into_iter()
        .partition(|set| set.owner_account_id == Some(id));
    let mut by_id: std::collections::HashMap<Uuid, Set> = HashMap::new();
    for set in own
        .into_iter()
        .chain(visible_sets(&mut conn, None, others).await?)
    {
        by_id.insert(set.id, set);
    }
    let active_sets = channel_rows
        .into_iter()
        .filter_map(|ch| {
            let set = by_id.get(&ch.active_set_id?)?;
            Some(ActiveChannelSet {
                platform: ch.platform,
                login: ch.login,
                set_id: ids::to_text(set.id),
                set_name: set.name.clone(),
            })
        })
        .collect();
    let editors = crate::editors::public_editors(&mut conn, id).await?;
    Ok(Some(AccountProfile {
        account: summary,
        identities,
        roles,
        role_color,
        active_sets,
        created_at: views::time(row.created_at),
        editors,
        collection_public: cyex_tv_db::prefs::get(&mut conn, id)
            .await
            .map_err(db_error)?
            .show_collection,
    }))
}

/// Cards per `accountSets` answer, and emotes per card.
pub const ACCOUNT_SETS_MAX: i64 = 50;

/// An account's listed sets, oldest first, as profile cards. Empty when the account is unknown,
/// deleted or blocked.
pub async fn account_sets(
    state: &AppState,
    caller: Option<&Caller>,
    account_id: &str,
    preview: Option<u32>,
) -> ApiResult<Vec<SetSummary>> {
    let Some(id) = ids::from_text(account_id.trim()) else {
        return Ok(Vec::new());
    };
    let preview = {
        let size = Paged::SetPreview.params();
        preview.unwrap_or(size.default).min(size.max) as usize
    };
    let mut conn = conn(state).await?;
    let live = accounts::get(&mut conn, id)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if !live {
        return Ok(Vec::new());
    }
    let rows = sets::list_listed(&mut conn, id, ACCOUNT_SETS_MAX)
        .await
        .map_err(db_error)?;
    let viewer = viewer(&mut conn, caller).await?;
    views::set_summaries(&mut conn, &rows, &viewer, &state.cdn_url, preview)
        .await
        .map_err(db_error)
}

pub async fn global_set(state: &AppState, caller: Option<&Caller>) -> ApiResult<EmoteSet> {
    let mut conn = conn(state).await?;
    let set = sets::ensure_global(&mut conn).await.map_err(db_error)?;
    let viewer = viewer(&mut conn, caller).await?;
    views::set(&mut conn, &set, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)
}

/// Personal sets of chatters, by platform user ID. Unknown users, users without a personal set
/// and empty sets are left out. As chat clients see them: approved emotes only.
pub async fn personal_sets(
    state: &AppState,
    platform: Platform,
    user_ids: &[String],
) -> ApiResult<Vec<PersonalSetEntry>> {
    let wanted = lookup_ids(user_ids)?;
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = conn(state).await?;
    let found = sets::personal_for_users(&mut conn, platform, &wanted)
        .await
        .map_err(db_error)?;
    let set_rows: Vec<Set> = found.iter().map(|p| p.set.clone()).collect();
    let built = views::sets(&mut conn, &set_rows, &Viewer::public(), &state.cdn_url)
        .await
        .map_err(db_error)?;
    Ok(found
        .into_iter()
        .zip(built)
        .filter(|(_, set)| !set.emotes.is_empty())
        .map(|(p, set)| PersonalSetEntry {
            platform_user_id: p.platform_user_id,
            set,
        })
        .collect())
}

/// The chatter IDs a lookup takes: trimmed, digits only, each once. At most [`LOOKUP_LIMIT`].
fn lookup_ids(user_ids: &[String]) -> ApiResult<Vec<String>> {
    if user_ids.len() > LOOKUP_LIMIT {
        return Err(ApiError::limit(
            "too_many",
            "You can request up to 100 users at once.",
            LOOKUP_LIMIT as u64,
            cyex_tv_shared::limit_errors::n(user_ids.len()),
        ));
    }
    let mut seen = HashSet::new();
    Ok(user_ids
        .iter()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()))
        .filter(|id| seen.insert(id.clone()))
        .collect())
}

/// The personal and event sets of chatters (ADR 0044): `personal_sets` as it was, plus each
/// chatter's event sets (newest earned first) and every event set named, once. Event sets
/// whose event is a draft, and empty ones, are left out. As chat clients see them.
pub async fn chatter_emote_sets(
    state: &AppState,
    platform: Platform,
    user_ids: &[String],
) -> ApiResult<ChatterEmoteSets> {
    let sets = personal_sets(state, platform, user_ids).await?;
    let wanted = lookup_ids(user_ids)?;
    if wanted.is_empty() {
        return Ok(ChatterEmoteSets {
            sets,
            event_holders: Vec::new(),
            event_sets: Vec::new(),
        });
    }
    let mut conn = conn(state).await?;
    let rows = cyex_tv_db::events::held_by_users(&mut conn, platform, &wanted)
        .await
        .map_err(db_error)?;
    let mut set_ids: Vec<Uuid> = Vec::new();
    for (_, set) in &rows {
        if !set_ids.contains(set) {
            set_ids.push(*set);
        }
    }
    let found = sets::get_many(&mut conn, &set_ids)
        .await
        .map_err(db_error)?;
    let built = views::sets(&mut conn, &found, &Viewer::public(), &state.cdn_url)
        .await
        .map_err(db_error)?;
    // Sets whose emotes are all hidden from the public (pending, taken down) show nothing.
    let shown: HashMap<Uuid, EmoteSet> = found
        .iter()
        .zip(built)
        .filter(|(_, set)| !set.emotes.is_empty())
        .map(|(row, set)| (row.id, set))
        .collect();
    let mut holders: Vec<EventHolderEntry> = Vec::new();
    for (user, set) in rows {
        if !shown.contains_key(&set) {
            continue;
        }
        let id = ids::to_text(set);
        match holders.last_mut() {
            Some(h) if h.platform_user_id == user => h.set_ids.push(id),
            _ => holders.push(EventHolderEntry {
                platform_user_id: user,
                set_ids: vec![id],
            }),
        }
    }
    let event_sets = set_ids
        .iter()
        .filter_map(|id| shown.get(id).cloned())
        .collect();
    Ok(ChatterEmoteSets {
        sets,
        event_holders: holders,
        event_sets,
    })
}

/// One user's personal set, as chat clients see it.
pub async fn personal_set(
    state: &AppState,
    platform: Platform,
    user_id: &str,
) -> ApiResult<Option<EmoteSet>> {
    Ok(personal_sets(state, platform, &[user_id.to_owned()])
        .await?
        .into_iter()
        .next()
        .map(|entry| entry.set))
}

/// The sets the caller owns, then the ones they edit.
pub async fn my_sets(state: &AppState, caller: &Caller) -> ApiResult<Vec<EmoteSet>> {
    let mut conn = conn(state).await?;
    let mut all = sets::list_for_owner(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    all.extend(
        sets::list_editable(&mut conn, caller.account_id)
            .await
            .map_err(db_error)?,
    );
    let viewer = viewer(&mut conn, Some(caller)).await?;
    views::sets(&mut conn, &all, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)
}

/// The caller's own emotes in every state (pending, rejected and taken down too), newest first.
pub async fn my_emotes(
    state: &AppState,
    caller: &Caller,
    page: Option<u32>,
    per_page: Option<u32>,
    after: Option<&str>,
) -> ApiResult<EmotePage> {
    let paged = Paged::ReviewQueue.paging(page, per_page);
    let mut conn = conn(state).await?;
    owner_emotes(state, &mut conn, caller.account_id, paged, after).await
}

/// One page of an account's own emotes in every state, newest first (`myEmotes`,
/// `accountEmotes`), by number or after a cursor. The cursor is bound to the account.
pub(crate) async fn owner_emotes(
    state: &AppState,
    conn: &mut PgConnection,
    owner: Uuid,
    paged: crate::paging::Paging,
    after: Option<&str>,
) -> ApiResult<EmotePage> {
    let scope = format!("ownerEmotes|{}", ids::to_text(owner));
    let after = crate::cursor::decode(after, &scope, &reads::owner_keys())?;
    let (limit, offset) = match after {
        Some(_) => (i64::from(paged.per_page), 0),
        None => (paged.limit, paged.offset),
    };
    let (page, total) = reads::emotes_by_owner_page(conn, owner, limit, offset, after.as_deref())
        .await
        .map_err(db_error)?;
    Ok(EmotePage {
        items: views::emotes(conn, &page.rows, &state.cdn_url)
            .await
            .map_err(db_error)?,
        total: u64::try_from(total).unwrap_or(0),
        next: crate::cursor::next(&scope, page.next.as_ref()),
    })
}

/// A set's editors, oldest grant first. For whoever may change the set.
pub async fn set_editors(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
) -> ApiResult<Vec<AccountSummary>> {
    let set_id = parse_id(set_id)?;
    let mut conn = conn(state).await?;
    let set = load_set(&mut conn, set_id).await?;
    if edit_grant(&mut conn, caller, &set, EditorPermission::Emotes)
        .await
        .is_err()
    {
        edit_grant(&mut conn, caller, &set, EditorPermission::Editors).await?;
    }
    let editors = sets::editors(&mut conn, set_id).await.map_err(db_error)?;
    let account_ids: Vec<Uuid> = editors.iter().map(|e| e.account_id).collect();
    let summaries = reads::summaries(&mut conn, &account_ids)
        .await
        .map_err(db_error)?;
    Ok(editors
        .iter()
        .filter_map(|e| summaries.get(&e.account_id))
        .map(AccountSummary::from)
        .collect())
}

pub async fn my_channels(state: &AppState, caller: &Caller) -> ApiResult<Vec<Channel>> {
    let mut conn = conn(state).await?;
    let mut out = Vec::new();
    for ch in channels::list_for_account(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
    {
        if let Some(view) = views::channel(&mut conn, &ch).await.map_err(db_error)? {
            out.push(view);
        }
    }
    Ok(out)
}

// Writes

pub(crate) async fn load_set(conn: &mut PgConnection, id: Uuid) -> ApiResult<Set> {
    sets::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

async fn built(state: &AppState, caller: &Caller, set_id: Uuid) -> ApiResult<EmoteSet> {
    let mut conn = conn(state).await?;
    let set = load_set(&mut conn, set_id).await?;
    let viewer = viewer(&mut conn, Some(caller)).await?;
    views::set(&mut conn, &set, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)
}

pub async fn create_set(
    state: &AppState,
    caller: &Caller,
    input: &CreateSet,
) -> ApiResult<EmoteSet> {
    let name = set_name(&input.name)?;
    if matches!(input.kind, SetKind::Global | SetKind::Event) {
        return Err(db_error(DbError::InvalidSetKind));
    }
    let owner = match input.owner_id.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => parse_id(raw)?,
        _ => caller.account_id,
    };
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let by_editor = owner != caller.account_id;
    if by_editor {
        may_make_sets(&mut tx, owner, caller.account_id).await?;
    }
    staff_only_visibility(&mut tx, caller, input.visibility).await?;
    let set = sets::create_with(&mut tx, owner, &name, input.kind, input.visibility)
        .await
        .map_err(db_error)?;
    let grant = if by_editor {
        Grant::AccountEditor(EditorPermission::Sets)
    } else {
        Grant::Owner
    };
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.created",
        &set,
        None,
        Some(json!({
            "name": set.name,
            "kind": set.kind,
            "owner_id": ids::to_text(owner),
            "visibility": set.visibility,
        })),
    )
    .await?;
    publish_set_created(&mut tx, &set).await?;
    tx.commit().await.map_err(sqlx_error)?;
    drop(conn);
    built(state, caller, set.id).await
}

/// Every set is public: asking for `UNLISTED` or `PRIVATE` needs `sets.edit_any` (staff hiding a
/// set, moderation). `LISTED`, or nothing, is fine for anyone.
async fn staff_only_visibility(
    conn: &mut PgConnection,
    caller: &Caller,
    visibility: Option<SetVisibility>,
) -> ApiResult<()> {
    match visibility {
        Some(v) if v != SetVisibility::Listed => {
            if holds_any(
                conn,
                caller,
                &[permissions::SETS_EDIT_ANY, permissions::SETS_VISIBILITY],
            )
            .await?
            {
                Ok(())
            } else {
                Err(public_only())
            }
        }
        _ => Ok(()),
    }
}

fn public_only() -> ApiError {
    bad(
        "bad_visibility",
        "Sets are public by default. Only staff can unlist a set.",
    )
}

/// An account editor making a set for the owner needs `sets` on every set: one limited to some
/// sets couldn't work on the new one.
async fn may_make_sets(conn: &mut PgConnection, owner: Uuid, editor: Uuid) -> ApiResult<()> {
    if has_flag_on_all_sets(conn, owner, editor, EditorPermission::Sets).await? {
        return Ok(());
    }
    if has_flag(conn, owner, editor, EditorPermission::Sets).await? {
        return Err(forbidden(
            "You only have access to specific sets on this account, so you can't create new sets for it.",
        ));
    }
    Err(forbidden(
        "Only the account owner and editors with the sets permission can create sets for it.",
    ))
}

/// Copies a set the caller may open into a new channel set owned by the caller, or by an account
/// they edit with `sets`. Emotes go in as `addSetEmote` would put them (capacity, approved only,
/// others' private emotes left out), in the source's order, keeping the source's names.
pub async fn clone_set(
    state: &AppState,
    caller: &Caller,
    id: &str,
    name: Option<&str>,
    owner_id: Option<&str>,
    visibility: Option<SetVisibility>,
) -> ApiResult<ClonedSet> {
    let source_id = parse_id(id)?;
    let owner = match owner_id.map(str::trim) {
        Some(raw) if !raw.is_empty() => parse_id(raw)?,
        _ => caller.account_id,
    };
    let name = name.map(set_name).transpose()?;
    state
        .limits
        .take(
            crate::limits::AccountLimit::SetClones,
            &ids::to_text(caller.account_id),
            Some(caller.account_id),
        )
        .map_err(|wait| rate_limited_in("Too many copied sets. Try again in a while.", wait))?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let source = load_set(&mut tx, source_id).await?;
    if !may_view(&mut tx, Some(caller), &source).await? {
        return Err(not_found());
    }
    let by_editor = owner != caller.account_id;
    if by_editor {
        may_make_sets(&mut tx, owner, caller.account_id).await?;
    }
    staff_only_visibility(&mut tx, caller, visibility).await?;
    let name = match name {
        Some(name) => name,
        None => set_name(&source.name)?,
    };
    let set = sets::create_with(&mut tx, owner, &name, SetKind::Channel, visibility)
        .await
        .map_err(db_error)?;

    // As the caller sees the source: pending emotes only when they may see them.
    let viewer = viewer(&mut tx, Some(caller)).await?;
    let shown = views::set(&mut tx, &source, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)?;
    let total = sets::count(&mut tx, source.id).await.map_err(db_error)?;
    let (mut copied, mut skipped) = (0u32, 0u32);
    for member in &shown.emotes {
        let Some(emote_id) = ids::from_text(&member.emote.id) else {
            skipped += 1;
            continue;
        };
        // Private emotes: the caller's own, or, for an account editor, the new owner's own.
        let emote_owner = member
            .emote
            .owner
            .as_ref()
            .and_then(|o| ids::from_text(&o.id));
        let own =
            emote_owner == Some(caller.account_id) || (by_editor && emote_owner == Some(owner));
        if member.emote.flags.private && !own {
            skipped += 1;
            continue;
        }
        let added = sets::add_member(
            &mut tx,
            set.id,
            NewMember {
                emote_id,
                name: Some(&member.name),
                zero_width: Some(member.zero_width),
                added_by: Some(caller.account_id),
            },
        )
        .await;
        match added {
            Ok(_) => copied += 1,
            Err(
                DbError::SetFull
                | DbError::NotApproved
                | DbError::PersonalUseNotApproved(_)
                | DbError::EmoteUnavailable
                | DbError::NameTaken
                | DbError::AlreadyInSet,
            ) => skipped += 1,
            Err(err) => return Err(db_error(err)),
        }
    }
    // Members the caller couldn't see weren't copied either.
    skipped += u32::try_from(total)
        .unwrap_or(0)
        .saturating_sub(copied + skipped);
    // A copy is a new set: the same audit row as `createSet`, so it shows in the activity feed.
    let grant = if by_editor {
        Grant::AccountEditor(EditorPermission::Sets)
    } else {
        Grant::Owner
    };
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.created",
        &set,
        None,
        Some(json!({
            "name": set.name,
            "kind": set.kind,
            "owner_id": ids::to_text(owner),
            "visibility": set.visibility,
            "source_id": ids::to_text(source.id),
            "copied": copied,
            "skipped": skipped,
        })),
    )
    .await?;
    publish_set_created(&mut tx, &set).await?;
    tx.commit().await.map_err(sqlx_error)?;
    drop(conn);
    Ok(ClonedSet {
        set: built(state, caller, set.id).await?,
        copied,
        skipped,
    })
}

pub async fn update_set(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &UpdateSet,
) -> ApiResult<EmoteSet> {
    let id = parse_id(id)?;
    let name = input.name.as_deref().map(set_name).transpose()?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, id).await?;
    // Staff with only finer permissions pass when each change asked for has its own: renaming
    // `sets.edit_entries`, capacity `sets.capacity`, visibility `sets.visibility`.
    let wants_capacity = input.capacity.is_some() || input.reset_capacity == Some(true);
    let wants_visibility = input.visibility.is_some_and(|v| v != set.visibility);
    let mut staff = vec![permissions::SETS_EDIT_ANY];
    if name.is_some() || wants_capacity || wants_visibility {
        let held = permissions_of(&mut tx, caller).await?;
        let covered = (name.is_none() || has(&held, permissions::SETS_EDIT_ENTRIES))
            && (!wants_capacity || has(&held, permissions::SETS_CAPACITY))
            && (!wants_visibility || has(&held, permissions::SETS_VISIBILITY));
        if covered {
            staff.extend(
                [
                    (name.is_some(), permissions::SETS_EDIT_ENTRIES),
                    (wants_capacity, permissions::SETS_CAPACITY),
                    (wants_visibility, permissions::SETS_VISIBILITY),
                ]
                .into_iter()
                .filter_map(|(wanted, p)| wanted.then_some(p)),
            );
        }
    }
    let grant = edit_grant_as(&mut tx, caller, &set, EditorPermission::Sets, &staff).await?;

    let mut after = set.clone();
    if let Some(name) = &name {
        after = sets::rename(&mut tx, id, name).await.map_err(db_error)?;
    }
    let personal = set.kind == SetKind::Personal;
    if input.reset_capacity == Some(true) && (!personal || input.capacity.is_some()) {
        return Err(bad(
            "bad_capacity",
            "Capacity overrides can only be reset on personal sets, and can't be combined with setting a new capacity.",
        ));
    }
    if input.capacity.is_some() || input.reset_capacity == Some(true) {
        // A personal set's slots come from its owner's roles; only staff override them, audited
        // (ADR 0038). Its owner and editors can't.
        if personal && !holds_any(&mut tx, caller, CAPACITY_SETS).await? {
            return Err(forbidden(
                "A personal set's slots come from your plan. Only staff can change them.",
            ));
        }
    }
    if let Some(capacity) = input.capacity {
        if capacity == 0 || capacity > STAFF_CAPACITY_MAX {
            return Err(bad(
                "bad_capacity",
                "Capacity must be a whole number from 1 to 1.000.000.",
            ));
        }
        if personal && capacity > PERSONAL_OVERRIDE_MAX {
            return Err(bad(
                "bad_capacity",
                "A personal set takes up to 1.000 slots.",
            ));
        }
        let staff = holds_any(&mut tx, caller, CAPACITY_SETS).await?;
        let mine = user_capacity_max(state, &set).await;
        let mut grant_used = grant;
        if set.kind == SetKind::Event {
            // Shown for every holder in chat, so it stays small (ADR 0044).
            if capacity > sets::EVENT_CAPACITY_MAX as u32 {
                return Err(bad("bad_capacity", "An event set takes 1 to 100 slots."));
            }
        } else if personal || (capacity > mine && set.kind != SetKind::Global) {
            if !staff {
                return Err(ApiError::limit(
                    "capacity_over_limit",
                    format!("This set can have up to {} slots.", dotted(mine)),
                    mine,
                    capacity,
                ));
            }
            grant_used = Grant::Permission(permissions::SETS_EDIT_ANY);
        }
        let capacity = i32::try_from(capacity).map_err(|_| {
            bad(
                "bad_capacity",
                "Capacity must be a whole number from 1 to 1.000.000.",
            )
        })?;
        after = sets::set_capacity(&mut tx, id, capacity)
            .await
            .map_err(db_error)?;
        audit_if_permission(
            &mut tx,
            caller,
            grant_used,
            "set.capacity_changed",
            &set,
            Some(json!({ "capacity": set.capacity, "capacity_override": set.capacity_override })),
            Some(
                json!({ "capacity": after.capacity, "capacity_override": after.capacity_override }),
            ),
        )
        .await?;
    } else if input.reset_capacity == Some(true) {
        after = sets::set_capacity_or_reset(&mut tx, id, None)
            .await
            .map_err(db_error)?;
        audit_if_permission(
            &mut tx,
            caller,
            Grant::Permission(permissions::SETS_EDIT_ANY),
            "set.capacity_changed",
            &set,
            Some(json!({ "capacity": set.capacity, "capacity_override": set.capacity_override })),
            Some(
                json!({ "capacity": after.capacity, "capacity_override": after.capacity_override }),
            ),
        )
        .await?;
    }
    if let Some(visibility) = input.visibility
        && visibility != set.visibility
    {
        if matches!(set.kind, SetKind::Global | SetKind::Event) {
            return Err(db_error(DbError::InvalidVisibility));
        }
        // Every set is public: only staff with `sets.edit_any` change it (hiding a set, or
        // listing one they hid), audited as staff.
        if !holds_any(
            &mut tx,
            caller,
            &[permissions::SETS_EDIT_ANY, permissions::SETS_VISIBILITY],
        )
        .await?
        {
            return Err(public_only());
        }
        let grant = Grant::Permission(permissions::SETS_EDIT_ANY);
        after = sets::set_visibility(&mut tx, id, visibility)
            .await
            .map_err(db_error)?;
        audit_if_permission(
            &mut tx,
            caller,
            grant,
            "set.visibility_changed",
            &set,
            Some(json!({ "visibility": set.visibility })),
            Some(json!({ "visibility": after.visibility })),
        )
        .await?;
    }
    // Renames and visibility changes make no client event; every instance's cached reads of the
    // set (and of channels showing it) still have to go.
    let forget = if name.is_some() || after.visibility != set.visibility {
        Some(forget_set_reads(&mut tx, &set).await?)
    } else {
        None
    };
    if name.is_some() {
        audit_if_permission(
            &mut tx,
            caller,
            grant,
            "set.renamed",
            &set,
            Some(json!({ "name": set.name })),
            Some(json!({ "name": after.name })),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    if let Some(keys) = forget {
        state.forget_cached(&keys);
    }
    drop(conn);
    built(state, caller, id).await
}

/// Publishes `cache.forget` for the cached reads showing `set` (itself, the global set read for
/// the global set, and the channels showing it) and returns their keys, for the caller to drop
/// on its own instance after the commit.
async fn forget_set_reads(conn: &mut PgConnection, set: &Set) -> ApiResult<Vec<String>> {
    let mut keys = vec![crate::read_cache::set_key(set.id)];
    if set.kind == SetKind::Global {
        keys.push(crate::read_cache::GLOBAL_SET_KEY.to_owned());
    }
    for ch in channels::using_set(conn, set.id).await.map_err(db_error)? {
        keys.push(outbox::channel_topic(ch.platform, &ch.platform_channel_id));
    }
    outbox::publish_cache_forget(conn, &keys)
        .await
        .map_err(db_error)?;
    Ok(keys)
}

pub async fn delete_set(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, id).await?;
    if set.kind == SetKind::Global {
        // Another global set than the active or a scheduled one (ADR 0045).
        let grant = edit_grant(&mut tx, caller, &set, EditorPermission::Sets).await?;
        let deleted = cyex_tv_db::global_sets::delete(&mut tx, id)
            .await
            .map_err(db_error)?;
        let forget = forget_set_reads(&mut tx, &set).await?;
        audit_if_permission(
            &mut tx,
            caller,
            grant,
            "set.deleted",
            &set,
            Some(json!({ "name": set.name, "kind": set.kind })),
            None,
        )
        .await?;
        tx.commit().await.map_err(sqlx_error)?;
        state.forget_cached(&forget);
        return Ok(deleted);
    }
    if set.kind == SetKind::Event {
        edit_grant(&mut tx, caller, &set, EditorPermission::Sets).await?;
        return Err(conflict(
            "set_protected",
            "An event set can't be deleted on its own. Delete its event instead.",
        ));
    }
    let grant = owner_grant(&mut tx, caller, &set, EditorPermission::Sets).await?;
    if set.kind == SetKind::Personal {
        return Err(conflict(
            "set_protected",
            "A personal set can't be deleted. Remove its emotes instead.",
        ));
    }
    if set.is_default {
        return Err(conflict(
            "set_protected",
            "The default set can't be deleted. Remove its emotes or rename it instead.",
        ));
    }
    if !channels::using_set(&mut tx, id)
        .await
        .map_err(db_error)?
        .is_empty()
    {
        return Err(conflict(
            "set_in_use",
            "A channel shows this set. Pick another active set first.",
        ));
    }
    let deleted = sets::delete(&mut tx, id).await.map_err(db_error)?;
    let forget = forget_set_reads(&mut tx, &set).await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.deleted",
        &set,
        Some(json!({ "name": set.name, "kind": set.kind })),
        None,
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&forget);
    Ok(deleted)
}

pub async fn add_set_emote(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    emote_id: &str,
    input: &AddSetEmote,
) -> ApiResult<SetEmote> {
    let set_id = parse_id(set_id)?;
    let emote_id = parse_id(emote_id)?;
    let alias = input.name.as_deref().map(member_name).transpose()?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    let grant = edit_grant_entries(&mut tx, caller, &set, EditorPermission::Emotes).await?;

    let emote = emotes::get(&mut tx, emote_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| db_error(DbError::EmoteUnavailable))?;
    // An emote of an account whose deletion is pending is hidden with it (ADR 0019).
    if emote.owner_account_id != Some(caller.account_id)
        && crate::moderation::owner_hidden(&mut tx, emote.owner_account_id).await?
    {
        return Err(db_error(DbError::EmoteUnavailable));
    }
    // An account editor with `emotes` may use the owner's own private emotes in the owner's sets.
    let owners_own = matches!(grant, Grant::AccountEditor(_))
        && emote.owner_account_id.is_some()
        && emote.owner_account_id == set.owner_account_id;
    // An event set shows in every holder's chat: never a private emote (ADR 0044).
    if emote.private && set.kind == SetKind::Event {
        return Err(conflict(
            "emote_private",
            "Private emotes can't be added to event sets.",
        ));
    }
    if emote.private && emote.owner_account_id != Some(caller.account_id) && !owners_own {
        return Err(conflict(
            "emote_private",
            "Only the owner of a private emote can add it to sets.",
        ));
    }
    let added = sets::add_member(
        &mut tx,
        set_id,
        NewMember {
            emote_id,
            name: alias,
            zero_width: input.zero_width,
            added_by: Some(caller.account_id),
        },
    )
    .await;
    let member = match added {
        Ok(member) => member,
        Err(DbError::SetFull) => {
            // What it holds, which for a personal set that lost a role may be over its capacity.
            let held = sets::count(&mut tx, set_id).await.map_err(db_error)?;
            return Err(set_full(set.capacity, held));
        }
        Err(err) => return Err(db_error(err)),
    };
    publish_member_event(
        &mut tx,
        &set,
        EventType::SetEmoteAdded,
        emote_id,
        Some(&member.name),
    )
    .await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.emote_added",
        &set,
        None,
        Some(json!({ "emote_id": ids::to_text(emote_id), "name": member.name })),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    views::member(&mut conn, set_id, emote_id, &state.cdn_url)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

pub async fn update_set_emote(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    emote_id: &str,
    input: &UpdateSetEmote,
) -> ApiResult<SetEmote> {
    let set_id = parse_id(set_id)?;
    let emote_id = parse_id(emote_id)?;
    let name = input.name.as_deref().map(member_name).transpose()?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    let grant = edit_grant_entries(&mut tx, caller, &set, EditorPermission::Emotes).await?;
    let previous = reads::member(&mut tx, set_id, emote_id)
        .await
        .map_err(db_error)?;
    let member = sets::update_member(&mut tx, set_id, emote_id, name, input.zero_width)
        .await
        .map_err(db_error)?;
    publish_member_event(
        &mut tx,
        &set,
        EventType::SetEmoteRenamed,
        emote_id,
        Some(&member.name),
    )
    .await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.emote_updated",
        &set,
        previous.map(|p| {
            json!({ "emote_id": ids::to_text(emote_id), "name": p.name, "zero_width": p.zero_width })
        }),
        Some(json!({ "emote_id": ids::to_text(emote_id), "name": member.name, "zero_width": member.zero_width })),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    views::member(&mut conn, set_id, emote_id, &state.cdn_url)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// False when the emote wasn't in the set.
pub async fn remove_set_emote(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    emote_id: &str,
) -> ApiResult<bool> {
    let set_id = parse_id(set_id)?;
    let emote_id = parse_id(emote_id)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    let grant = edit_grant_entries(&mut tx, caller, &set, EditorPermission::Emotes).await?;
    let member = match sets::remove_member(&mut tx, set_id, emote_id).await {
        Ok(member) => member,
        Err(DbError::NotFound) => return Ok(false),
        Err(err) => return Err(db_error(err)),
    };
    publish_member_event(
        &mut tx,
        &set,
        EventType::SetEmoteRemoved,
        emote_id,
        Some(&member.name),
    )
    .await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.emote_removed",
        &set,
        Some(json!({ "emote_id": ids::to_text(emote_id), "name": member.name })),
        None,
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

/// False when they were an editor already. Always audited: it grants access.
pub async fn add_set_editor(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    account_id: &str,
) -> ApiResult<bool> {
    let set_id = parse_id(set_id)?;
    let account_id = parse_id(account_id)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    if matches!(set.kind, SetKind::Global | SetKind::Event) {
        return Err(db_error(DbError::InvalidSetKind));
    }
    let grant = owner_grant(&mut tx, caller, &set, EditorPermission::Editors).await?;
    // A set editor can change emotes, so granting one needs `emotes` as well.
    if let (Grant::AccountEditor(_), Some(owner)) = (grant, set.owner_account_id)
        && !has_flag(&mut tx, owner, caller.account_id, EditorPermission::Emotes).await?
    {
        return Err(forbidden("You can only grant permissions you hold."));
    }
    if set.owner_account_id == Some(account_id) {
        return Err(bad(
            "already_owner",
            "The set's owner already has edit access.",
        ));
    }
    let target = accounts::get(&mut tx, account_id)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none())
        .ok_or_else(not_found)?;
    let added = sets::add_editor(&mut tx, set_id, target.id, Some(caller.account_id))
        .await
        .map_err(db_error)?;
    if added {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("set.editor_added", "set", &ids::to_text(set_id))
                .change(None, Some(json!({ "account_id": ids::to_text(target.id) }))),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(added)
}

/// The owner removes an editor, or an editor leaves. False when they weren't one.
pub async fn remove_set_editor(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    account_id: &str,
) -> ApiResult<bool> {
    let set_id = parse_id(set_id)?;
    let account_id = parse_id(account_id)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    if account_id != caller.account_id {
        owner_grant(&mut tx, caller, &set, EditorPermission::Editors).await?;
    }
    let removed = sets::remove_editor(&mut tx, set_id, account_id)
        .await
        .map_err(db_error)?;
    if removed {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("set.editor_removed", "set", &ids::to_text(set_id)).change(
                Some(json!({ "account_id": ids::to_text(account_id) })),
                None,
            ),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(removed)
}

/// How the caller may pick a channel's active set (ADR 0048).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChannelPicker {
    /// The channel is theirs.
    Owner,
    /// An account editor of the channel's owner with `sets` or `channels` (ADR 0014).
    Editor,
    /// Staff through `channels.manage_any`: only the owner's own channel sets, audited.
    Staff,
}

/// How the caller may pick the active set of a channel of `owner`, or `None`. `editor` is whether
/// they are an account editor of `owner` with `sets` or `channels`. Staff reach the accounts
/// `editors.manage_any` does: not the owners' (`owner_protected`) and only below their highest
/// role (`not_below_you`), which come back as errors.
async fn channel_picker(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    editor: bool,
) -> ApiResult<Option<ChannelPicker>> {
    if owner == caller.account_id {
        return Ok(Some(ChannelPicker::Owner));
    }
    if editor {
        return Ok(Some(ChannelPicker::Editor));
    }
    if holds(conn, caller, permissions::CHANNELS_MANAGE_ANY).await? {
        crate::editors::staff_target(
            state,
            conn,
            caller,
            owner,
            "Only the owner can choose their own channels' active set.",
        )
        .await?;
        return Ok(Some(ChannelPicker::Staff));
    }
    Ok(None)
}

/// The sentence of `invalid_active_set`.
const INVALID_ACTIVE_SET: &str = "The active set must be a channel set of the channel's owner, or of an account whose sets you manage.";

/// May the caller, picking as `picker`, make `set` the active set of a channel of `owner`
/// (ADR 0048)? Only channel sets. One of the owner's: the owner, an editor whose grant covers it,
/// or staff (when they may open it). Another account's: that account itself, or its account
/// editor with `sets` whose grant covers it; staff never reach a third account.
async fn may_activate(
    conn: &mut PgConnection,
    caller: &Caller,
    picker: ChannelPicker,
    owner: Uuid,
    set: &Set,
) -> ApiResult<()> {
    let access = || {
        forbidden(
            "You can only activate sets you have access to. Ask the owner to grant you access to this set.",
        )
    };
    let Some(set_owner) = set
        .owner_account_id
        .filter(|_| set.kind == SetKind::Channel)
    else {
        return Err(bad("invalid_active_set", INVALID_ACTIVE_SET));
    };
    if set_owner == owner {
        return match picker {
            ChannelPicker::Owner => Ok(()),
            ChannelPicker::Editor => {
                if cyex_tv_db::editors::covers_set(conn, owner, caller.account_id, set.id)
                    .await
                    .map_err(db_error)?
                {
                    Ok(())
                } else {
                    Err(access())
                }
            }
            ChannelPicker::Staff => {
                if may_view(conn, Some(caller), set).await? {
                    Ok(())
                } else {
                    Err(not_found())
                }
            }
        };
    }
    if set_owner == caller.account_id
        || has_flag_on_set(
            conn,
            set_owner,
            caller.account_id,
            EditorPermission::Sets,
            set.id,
        )
        .await?
    {
        return Ok(());
    }
    if has_flag(conn, set_owner, caller.account_id, EditorPermission::Sets).await? {
        return Err(access());
    }
    Err(bad("invalid_active_set", INVALID_ACTIVE_SET))
}

/// The channel's owner, or the owner's account editors (audited): picking the active set needs
/// `sets` or `channels`, the other settings need `channels` (ADR 0014, amendment 2026/11/22).
/// Staff with `channels.manage_any` may pick the active set too, audited (ADR 0048). The active
/// set is a channel set of the owner (one an editor's grant covers), or of an account whose sets
/// the caller manages: their own, or one they edit with `sets` covering it (ADR 0048). An empty
/// `activeSetId` clears it.
pub async fn update_channel_settings(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: &str,
    input: &UpdateChannelSettings,
) -> ApiResult<Channel> {
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let ch = channels::find(&mut tx, platform, id.trim())
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let by_other = ch.account_id != caller.account_id;
    let (sets, channels) = if by_other {
        (
            has_flag(
                &mut tx,
                ch.account_id,
                caller.account_id,
                EditorPermission::Sets,
            )
            .await?,
            has_flag(
                &mut tx,
                ch.account_id,
                caller.account_id,
                EditorPermission::Channels,
            )
            .await?,
        )
    } else {
        (false, false)
    };
    let picker = if input.active_set_id.is_some() {
        channel_picker(state, &mut tx, caller, ch.account_id, sets || channels).await?
    } else {
        None
    };
    if by_other {
        // Picking the active set is managing sets; `channels` keeps it too, as it always had it.
        if input.active_set_id.is_some() && picker.is_none() {
            return Err(forbidden(
                "Only the channel owner, account editors with the sets permission and staff with channels.manage_any can choose its active set.",
            ));
        }
        if input.allow_personal_emotes.is_some() && !channels {
            return Err(forbidden(
                "Only the channel owner and account editors with the channel settings permission can change its settings.",
            ));
        }
        if !(sets || channels) && picker.is_none() {
            return Err(forbidden(
                "Only the channel owner and account editors can edit it.",
            ));
        }
    }
    let by_staff = picker == Some(ChannelPicker::Staff);
    let by_editor = by_other && !by_staff;
    let mut updated = ch.clone();
    if let Some(raw) = input.active_set_id.as_deref() {
        let set_id = if raw.trim().is_empty() {
            None
        } else {
            let set = load_set(&mut tx, parse_id(raw)?).await?;
            let picker = picker.unwrap_or(ChannelPicker::Owner);
            may_activate(&mut tx, caller, picker, ch.account_id, &set).await?;
            Some(set.id)
        };
        if set_id != ch.active_set_id {
            updated = channels::set_active_set(&mut tx, ch.id, set_id)
                .await
                .map_err(db_error)?;
            outbox::publish(
                &mut tx,
                &outbox::NewEvent {
                    event_type: EventType::ChannelActiveSetChanged,
                    topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
                    set_id,
                    payload: json!({ "set_id": set_id.map(ids::to_text) }),
                },
            )
            .await
            .map_err(db_error)?;
        }
    }
    if let Some(allow) = input.allow_personal_emotes {
        updated = channels::set_allow_personal_emotes(&mut tx, ch.id, allow)
            .await
            .map_err(db_error)?;
    }
    // Editors and staff are always audited; the owner's own changes are too, for their activity
    // feed. Staff rows are marked with their permission, which the feed leaves out.
    let changed = updated.active_set_id != ch.active_set_id
        || updated.allow_personal_emotes != ch.allow_personal_emotes;
    if by_other || changed {
        let mut after = json!({
            "active_set_id": updated.active_set_id.map(ids::to_text),
            "allow_personal_emotes": updated.allow_personal_emotes,
        });
        if by_staff {
            after["via"] = json!(permissions::CHANNELS_MANAGE_ANY);
        }
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("channel.settings_changed", "channel", &ids::to_text(ch.id))
                .change(
                    Some(json!({
                        "active_set_id": ch.active_set_id.map(ids::to_text),
                        "allow_personal_emotes": ch.allow_personal_emotes,
                    })),
                    Some(if by_editor {
                        via_account_editor(Some(after))
                    } else {
                        after
                    }),
                )
                .subject(Some(ch.account_id)),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    views::channel(&mut conn, &updated)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

// The sets you can change for a channel (for apps such as cyex deck, ADR 0021)

/// Sets one `channelEditableSets` answer looks at, at most.
pub const CHANNEL_EDITABLE_SETS_MAX: usize = 200;

/// The channel, found by its platform ID or its login (exactly one), with the sets of its account
/// the caller may add, rename and remove emotes in: the same check `addSetEmote` makes, so an
/// app can tell before it sends. `None` when the channel is unknown or its account is hidden.
pub async fn channel_editable_sets(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: Option<&str>,
    login: Option<&str>,
) -> ApiResult<Option<cyex_tv_shared::model::ChannelEditableSets>> {
    use cyex_tv_shared::model::{ChannelEditableSets, ChannelRole, EditableSet, SetAccess};

    let id = id.map(str::trim).filter(|s| !s.is_empty());
    let login = login
        .map(|l| l.trim().trim_start_matches('@'))
        .filter(|s| !s.is_empty());
    let mut conn = conn(state).await?;
    let found = match (id, login) {
        (Some(id), None) if id.len() <= 64 => channels::find(&mut conn, platform, id).await,
        (None, Some(login)) if login.len() <= 64 => {
            channels::find_by_login(&mut conn, platform, login).await
        }
        _ => {
            return Err(bad(
                "bad_channel",
                "Provide either the channel ID or login (up to 64 characters).",
            ));
        }
    }
    .map_err(db_error)?;
    let Some(ch) = found else {
        return Ok(None);
    };
    let Some(channel) = views::channel(&mut conn, &ch).await.map_err(db_error)? else {
        return Ok(None);
    };

    let mut rows = sets::list_for_owner(&mut conn, ch.account_id)
        .await
        .map_err(db_error)?;
    rows.retain(|s| !matches!(s.kind, SetKind::Global | SetKind::Event));
    rows.truncate(CHANNEL_EDITABLE_SETS_MAX);
    // The channel may show another account's set (ADR 0048): it is checked like the rest, so
    // `canEditActiveSet` answers for it too.
    if let Some(active) = ch.active_set_id
        && !rows.iter().any(|s| s.id == active)
        && let Some(set) = sets::get(&mut conn, active).await.map_err(db_error)?
        && set.owner_account_id != Some(ch.account_id)
    {
        rows.push(set);
    }
    let mut editable = Vec::new();
    let mut access = Vec::new();
    for set in rows {
        match edit_grant_entries(&mut conn, caller, &set, EditorPermission::Emotes).await {
            Ok(grant) => {
                access.push(match grant {
                    Grant::Owner => SetAccess::Owner,
                    Grant::AccountEditor(_) => SetAccess::AccountEditor,
                    Grant::Editor => SetAccess::SetEditor,
                    Grant::Permission(_) => SetAccess::Staff,
                });
                editable.push(set);
            }
            Err(err)
                if matches!(
                    err.status,
                    axum::http::StatusCode::FORBIDDEN | axum::http::StatusCode::NOT_FOUND
                ) => {}
            Err(err) => return Err(err),
        }
    }

    let role = if ch.account_id == caller.account_id {
        Some(ChannelRole::Owner)
    } else if cyex_tv_db::editors::get(&mut conn, ch.account_id, caller.account_id)
        .await
        .map_err(db_error)?
        .is_some()
    {
        Some(ChannelRole::AccountEditor)
    } else if access
        .iter()
        .zip(&editable)
        .any(|(a, s)| *a == SetAccess::SetEditor && s.owner_account_id == Some(ch.account_id))
    {
        Some(ChannelRole::SetEditor)
    } else {
        None
    };

    let viewer = viewer(&mut conn, Some(caller)).await?;
    let summaries = views::set_summaries(&mut conn, &editable, &viewer, &state.cdn_url, 0)
        .await
        .map_err(db_error)?;
    let active = channel.active_set_id.clone();
    let sets: Vec<EditableSet> = summaries
        .into_iter()
        .zip(access)
        .map(|(set, access)| EditableSet {
            active_here: active.as_deref() == Some(set.id.as_str()),
            set,
            access,
        })
        .collect();
    Ok(Some(ChannelEditableSets {
        can_edit_active_set: sets.iter().any(|s| s.active_here),
        role,
        sets,
        channel,
    }))
}

/// Accounts one `channelActivatableSets` answer lists besides the channel owner and the caller,
/// at most; each group holds at most [`CHANNEL_EDITABLE_SETS_MAX`] sets.
pub const ACTIVATABLE_EDITED_ACCOUNTS_MAX: usize = 50;

/// The sets the caller may make the active set of a channel (ADR 0048), grouped by owner: the
/// channel owner's, the caller's own (when they are not the owner), then the accounts they edit
/// with `sets`, by display name. The same rules as `updateChannelSettings`: channel sets only,
/// editors' grants limit the sets, staff with `channels.manage_any` see the owner's sets and no
/// third account's. Empty when the caller may not pick the channel's active set, the channel is
/// unknown or its account is hidden.
pub async fn channel_activatable_sets(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: &str,
) -> ApiResult<Vec<cyex_tv_shared::model::ActivatableSetGroup>> {
    use cyex_tv_shared::model::ActivatableSetGroup;

    let id = id.trim();
    if id.is_empty() || id.len() > 64 {
        return Ok(Vec::new());
    }
    let mut conn = conn(state).await?;
    let Some(ch) = channels::find(&mut conn, platform, id)
        .await
        .map_err(db_error)?
    else {
        return Ok(Vec::new());
    };
    if views::channel(&mut conn, &ch)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Ok(Vec::new());
    }
    let owner = ch.account_id;
    let me = caller.account_id;
    let editor = owner != me
        && (has_flag(&mut conn, owner, me, EditorPermission::Sets).await?
            || has_flag(&mut conn, owner, me, EditorPermission::Channels).await?);
    let picker = match channel_picker(state, &mut conn, caller, owner, editor).await {
        Ok(Some(picker)) => picker,
        Ok(None) => return Ok(Vec::new()),
        Err(err)
            if matches!(
                err.status,
                axum::http::StatusCode::FORBIDDEN | axum::http::StatusCode::NOT_FOUND
            ) =>
        {
            return Ok(Vec::new());
        }
        Err(err) => return Err(err),
    };

    // The caller's grants: which accounts they edit with `sets`, and the sets each grant covers.
    let grants = cyex_tv_db::editors::list_for_editor(&mut conn, me)
        .await
        .map_err(db_error)?;
    let scoped = cyex_tv_db::editors::scoped_sets_of_editor(&mut conn, me)
        .await
        .map_err(db_error)?;
    let covers = |account: Uuid, set: Uuid| {
        grants.iter().any(|g| {
            g.account_id == account
                && (g.all_sets || scoped.get(&account).is_some_and(|ids| ids.contains(&set)))
        })
    };
    let edited: Vec<Uuid> = grants
        .iter()
        .filter(|g| {
            g.account_id != owner
                && g.account_id != me
                && g.permissions
                    .iter()
                    .any(|p| EditorPermission::parse(p) == Some(EditorPermission::Sets))
        })
        .map(|g| g.account_id)
        .collect();

    // Every channel set of the accounts that may have a group, by owner, oldest first.
    let mut accounts = vec![owner];
    if me != owner {
        accounts.push(me);
    }
    accounts.extend(edited.iter().copied());
    let mut by_owner: HashMap<Uuid, Vec<Set>> = HashMap::new();
    for set in sets::list_for_owners(&mut conn, &accounts)
        .await
        .map_err(db_error)?
    {
        if set.kind == SetKind::Channel
            && let Some(o) = set.owner_account_id
        {
            by_owner.entry(o).or_default().push(set);
        }
    }
    let summaries = reads::summaries(&mut conn, &accounts)
        .await
        .map_err(db_error)?;

    // The owner's sets as the caller may pick them; the caller's own; each edited account's.
    let mut groups: Vec<(Uuid, Vec<Set>)> = Vec::new();
    let mut owned = by_owner.remove(&owner).unwrap_or_default();
    match picker {
        ChannelPicker::Owner => {}
        ChannelPicker::Editor => owned.retain(|s| covers(owner, s.id)),
        ChannelPicker::Staff => {
            let mut shown = Vec::with_capacity(owned.len());
            for set in owned {
                if set.visibility != SetVisibility::Private
                    || may_view(&mut conn, Some(caller), &set).await?
                {
                    shown.push(set);
                }
            }
            owned = shown;
        }
    }
    groups.push((owner, owned));
    if me != owner {
        groups.push((me, by_owner.remove(&me).unwrap_or_default()));
    }
    let name = |account: &Uuid| {
        summaries
            .get(account)
            .map(|s| AccountSummary::from(s).display_name.to_lowercase())
            .unwrap_or_default()
    };
    let mut others: Vec<(Uuid, Vec<Set>)> = edited
        .iter()
        .map(|account| {
            let mut rows = by_owner.remove(account).unwrap_or_default();
            rows.retain(|s| covers(*account, s.id));
            (*account, rows)
        })
        .filter(|(_, rows)| !rows.is_empty())
        .collect();
    others.sort_by_cached_key(|(account, _)| (name(account), *account));
    others.truncate(ACTIVATABLE_EDITED_ACCOUNTS_MAX);
    groups.extend(others);

    // Groups of accounts gone or hidden, and groups without sets, are left out.
    groups.retain(|(account, rows)| !rows.is_empty() && summaries.contains_key(account));
    for (_, rows) in &mut groups {
        rows.truncate(CHANNEL_EDITABLE_SETS_MAX);
    }
    let flat: Vec<Set> = groups
        .iter()
        .flat_map(|(_, rows)| rows.iter().cloned())
        .collect();
    let viewer = viewer(&mut conn, Some(caller)).await?;
    let mut built = views::set_summaries(&mut conn, &flat, &viewer, &state.cdn_url, 0)
        .await
        .map_err(db_error)?
        .into_iter();
    Ok(groups
        .into_iter()
        .filter_map(|(account, rows)| {
            let sets: Vec<SetSummary> = built.by_ref().take(rows.len()).collect();
            Some(ActivatableSetGroup {
                account: AccountSummary::from(summaries.get(&account)?),
                sets,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::*;

    #[test]
    fn names_are_checked() {
        assert_eq!(set_name("  My set ").unwrap(), "My set");
        assert!(set_name("   ").is_err());
        assert!(set_name(&"a".repeat(101)).is_err());
        assert!(set_name("a\u{0}b").is_err());
        assert_eq!(member_name("KEKW").unwrap(), "KEKW");
        assert!(member_name("two words").is_err());
        assert!(member_name("").is_err());
        assert!(member_name(&"é".repeat(100)).is_ok());
        assert!(member_name(&"é".repeat(101)).is_err());
    }

    #[test]
    fn default_capacities_match_the_plan() {
        assert_eq!(default_capacity(SetKind::Channel), 1000);
        assert_eq!(default_capacity(SetKind::Personal), 3);
    }

    #[test]
    fn a_missing_permission_is_a_403_naming_what_is_needed() {
        let one = forbidden(&needs(&[permissions::EMOTES_REVIEW]));
        assert_eq!(one.status, StatusCode::FORBIDDEN);
        assert_eq!(one.code, "forbidden");
        assert_eq!(one.message, "Requires emotes.review.");
        let two = forbidden(&needs(&[
            permissions::EMOTES_REVIEW,
            permissions::REVIEW_SETTINGS,
        ]));
        assert_eq!(two.message, "Requires emotes.review or review.settings.");
        let three = needs(&[
            permissions::EMOTES_REVIEW,
            permissions::EMOTES_TAKEDOWN,
            permissions::REPORTS_MANAGE,
        ]);
        assert_eq!(
            three,
            "Requires emotes.review, emotes.takedown or reports.manage."
        );
        let held = vec!["emotes.review".to_owned()];
        assert!(has(&held, "emotes.review"));
        assert!(!has(&held, "emotes.takedown"));
    }

    #[test]
    fn rule_errors_keep_their_codes() {
        for (err, code, status) in [
            (DbError::SetFull, "set_full", StatusCode::CONFLICT),
            (DbError::NotApproved, "not_approved", StatusCode::CONFLICT),
            (
                DbError::PersonalUseNotApproved(cyex_tv_shared::model::ApprovalState::Pending),
                "personal_use_not_approved",
                StatusCode::CONFLICT,
            ),
            (DbError::NotFound, "not_found", StatusCode::NOT_FOUND),
            (DbError::LastIdentity, "last_identity", StatusCode::CONFLICT),
            (
                DbError::InvalidSetKind,
                "invalid_set_kind",
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let api = db_error(err);
            assert_eq!(api.code, code);
            assert_eq!(api.status, status);
        }
    }
}
