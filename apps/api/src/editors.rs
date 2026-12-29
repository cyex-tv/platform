//! Account editors (ADR 0014): who may act on an account's sets and channels, and the rules for
//! changing who that is.
//!
//! - The owner of an account holds every flag and is never an editor of it.
//! - An editor with `editors` manages the account's editors, but only grants flags they hold and
//!   only changes or removes editors whose flags are all ones they hold.
//! - An editor can always remove themselves.
//! - A grant covers every set of the owner, new ones included, or only a list of them. A manager
//!   limited to some sets only grants within their list and only changes editors inside it.
//! - `sets` and `channels` are separate (amendment 2026/11/22): `sets` makes, renames, deletes and
//!   resizes sets and picks a channel's active set; `channels` changes channel settings (and may
//!   still pick the active set, as it always could). Grants are listed as stored.
//! - `schedules` (amendment 2026/12/22) creates, changes and removes channels' set schedules,
//!   split from `channels`; picking a scheduled or seasonal set by hand stays with `sets` (and
//!   `channels`, as before).
//! - Grants of blocked or deleted accounts, and grants on them, count for nothing.
//! - Adding an editor, or giving one more, takes the website's own session: what an app or a token
//!   does ends with it, a grant doesn't. The owner hears of every change but their own on the
//!   website.
//! - What rested on an editor's place ends with it ([`end_with_place`]): the per-set grants they
//!   gave or had, their sets on the owner's channels and the webhooks they made there.
//! - The emote flags (`emote_upload`, `emote_manage`) need a grant on every set
//!   (`has_emote_flag`): an account's emotes aren't in any one set. `emote_transfer` is retired
//!   (amendment 2026/11/22): never granted, and a stored one grants nothing.
//!
//! Every change writes `audit_log` with before and after, in the change's transaction.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::http::StatusCode;
use cyex_tv_auth::Caller;
use cyex_tv_auth::app::reads_edited_sets;
use cyex_tv_db::editors::{self, Grant};
use cyex_tv_db::{accounts, channels, ids, reads, set_schedules, sets, webhooks};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountEditor, AccountSummary, AddAccountEditor, Channel, ChannelRole, EditableChannel,
    EditableSetName, EditedAccount, EditorPermission,
};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, forbidden, holds, not_found, parse_id, viewer};
use crate::errors::{Audit, bad, conflict, limited_as, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::state::AppState;
use crate::views;

pub type Flags = BTreeSet<EditorPermission>;

/// Stored names to the flags they grant. A name this version doesn't know grants nothing.
fn flags_of(names: &[String]) -> Flags {
    names
        .iter()
        .filter_map(|n| EditorPermission::parse(n))
        .collect()
}

/// Stored names as listed by the API: as stored, unknown names left out.
fn listed(names: &[String]) -> Vec<EditorPermission> {
    let flags: Flags = names
        .iter()
        .filter_map(|n| EditorPermission::parse(n))
        .collect();
    flags.into_iter().collect()
}

/// Which of the owner's sets a grant covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Every set, new ones included.
    All,
    Only(BTreeSet<Uuid>),
}

impl Scope {
    fn of(all_sets: bool, sets: &[Uuid]) -> Self {
        if all_sets {
            Self::All
        } else {
            Self::Only(sets.iter().copied().collect())
        }
    }

    /// Everything `self` covers, `other` covers too.
    fn within(&self, other: &Scope) -> bool {
        match (self, other) {
            (_, Scope::All) => true,
            (Scope::All, Scope::Only(_)) => false,
            (Scope::Only(mine), Scope::Only(theirs)) => mine.is_subset(theirs),
        }
    }

    pub fn is_all(&self) -> bool {
        matches!(self, Scope::All)
    }

    fn ids(&self) -> Vec<String> {
        match self {
            Scope::All => Vec::new(),
            Scope::Only(ids) => ids.iter().map(|id| ids::to_text(*id)).collect(),
        }
    }
}

fn names_of(flags: &Flags) -> Vec<String> {
    flags.iter().map(|f| f.as_str().to_owned()).collect()
}

fn all_flags() -> Flags {
    EditorPermission::ALL.into_iter().collect()
}

/// What staff give with `editors.manage_any`: every flag but the billing ones. Those open the
/// customer's payment portal, which only the account's owner lets anyone into.
fn staff_flags() -> Flags {
    let mut flags = all_flags();
    flags.remove(&EditorPermission::BillingPayment);
    flags.remove(&EditorPermission::BillingSubscription);
    flags
}

/// The flags and set scope `editor` holds on `owner`: everything for the owner, `None` for
/// anyone who isn't a live editor of a live account.
async fn access_on(
    conn: &mut PgConnection,
    owner: Uuid,
    editor: Uuid,
) -> ApiResult<Option<(Flags, Scope)>> {
    if owner == editor {
        return Ok(Some((all_flags(), Scope::All)));
    }
    let Some(names) = editors::permissions_of(conn, owner, editor)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    let scope = scope_of(conn, owner, editor).await?;
    Ok(Some((flags_of(&names), scope)))
}

async fn scope_of(conn: &mut PgConnection, owner: Uuid, editor: Uuid) -> ApiResult<Scope> {
    let all = editors::get(conn, owner, editor)
        .await
        .map_err(db_error)?
        .is_none_or(|g| g.all_sets);
    if all {
        return Ok(Scope::All);
    }
    let sets = editors::scoped_sets(conn, owner, editor)
        .await
        .map_err(db_error)?;
    Ok(Scope::Only(sets.into_iter().collect()))
}

/// True if `editor` is an account editor of `owner` holding `flag` whose grant covers every
/// set: what making new sets needs. False for the owner, as `has_flag`.
pub async fn has_flag_on_all_sets(
    conn: &mut PgConnection,
    owner: Uuid,
    editor: Uuid,
    flag: EditorPermission,
) -> ApiResult<bool> {
    if !has_flag(conn, owner, editor, flag).await? {
        return Ok(false);
    }
    Ok(scope_of(conn, owner, editor).await?.is_all())
}

/// True if `editor` may use an emote flag (`emote_upload`, `emote_manage`) on
/// `owner`'s emotes: an account editor holding it on a grant that covers every set. Emotes belong
/// to the account, not to a set, so a grant limited to some sets is too narrow for them. False for
/// the owner, as `has_flag`.
pub async fn has_emote_flag(
    conn: &mut PgConnection,
    owner: Uuid,
    editor: Uuid,
    flag: EditorPermission,
) -> ApiResult<bool> {
    debug_assert!(matches!(
        flag,
        EditorPermission::EmoteUpload | EditorPermission::EmoteManage
    ));
    has_flag_on_all_sets(conn, owner, editor, flag).await
}

/// True if `editor` is an account editor of `owner` holding `flag` and their grant covers `set`.
/// False for the owner, as `has_flag`.
pub async fn has_flag_on_set(
    conn: &mut PgConnection,
    owner: Uuid,
    editor: Uuid,
    flag: EditorPermission,
    set: Uuid,
) -> ApiResult<bool> {
    Ok(has_flag(conn, owner, editor, flag).await?
        && editors::covers_set(conn, owner, editor, set)
            .await
            .map_err(db_error)?)
}

/// The flags `editor` holds as an account editor of `owner`; none for the owner (as `has_flag`)
/// and for anyone who isn't a live editor of a live account.
pub async fn editor_flags(conn: &mut PgConnection, owner: Uuid, editor: Uuid) -> ApiResult<Flags> {
    if owner == editor {
        return Ok(Flags::new());
    }
    Ok(editors::permissions_of(conn, owner, editor)
        .await
        .map_err(db_error)?
        .map(|names| flags_of(&names))
        .unwrap_or_default())
}

/// True if `editor` is an account editor of `owner` holding `flag`. False for the owner: callers
/// check ownership first, so this answers only the editor part. Says nothing about which sets:
/// set changes use `has_flag_on_set`.
pub async fn has_flag(
    conn: &mut PgConnection,
    owner: Uuid,
    editor: Uuid,
    flag: EditorPermission,
) -> ApiResult<bool> {
    if owner == editor {
        return Ok(false);
    }
    Ok(editors::permissions_of(conn, owner, editor)
        .await
        .map_err(db_error)?
        .is_some_and(|names| flags_of(&names).contains(&flag)))
}

/// The `owner_protected` sentence for staff reaching the owners' editors.
const OWNER_EDITORS: &str = "Only the owner can manage their own editors.";

/// Who may manage an account's editors, and with what.
struct Manager {
    flags: Flags,
    scope: Scope,
    /// Through `editors.manage_any` rather than as the owner or through an account grant: a staff
    /// action, marked as such in the audit log.
    staff: bool,
}

/// The flags and sets the caller may manage editors of `owner` with: all of them for the owner,
/// theirs for an editor holding `editors`, [`staff_flags`] for staff with `editors.manage_any`.
/// Staff act only on accounts below their own highest role, and never on the owners'
/// (`CYEX_TV_OWNER_IDS`): otherwise an Admin could make themselves an editor of the owner.
async fn manager_access(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
) -> ApiResult<Manager> {
    if let Some((flags, scope)) = access_on(conn, owner, caller.account_id).await?
        && flags.contains(&EditorPermission::Editors)
    {
        return Ok(Manager {
            flags,
            scope,
            staff: false,
        });
    }
    if holds(conn, caller, permissions::EDITORS_MANAGE_ANY).await? {
        staff_target(state, conn, caller, owner, OWNER_EDITORS).await?;
        return Ok(Manager {
            flags: staff_flags(),
            scope: Scope::All,
            staff: true,
        });
    }
    Err(forbidden(
        "Only the account owner and editors with the editors permission can manage its editors.",
    ))
}

/// Staff reaching `owner`'s editors through a permission rather than a grant: the account
/// exists, is not one of the owners' (`owner_protected`, unless the caller is an owner too), and
/// its most senior role is below the caller's highest (`not_below_you`). `owner_message` is the
/// `owner_protected` sentence. Also the reach of `channels.manage_any` (ADR 0048).
pub(crate) async fn staff_target(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    owner_message: &str,
) -> ApiResult<()> {
    if accounts::get(conn, owner)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Err(not_found());
    }
    if !caller.owner
        && state
            .auth
            .is_owner(conn, owner)
            .await
            .map_err(ApiError::from)?
    {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "owner_protected",
            owner_message,
        ));
    }
    let target_highest = cyex_tv_db::roles::highest_position(conn, owner)
        .await
        .map_err(db_error)?;
    crate::admin::actor(conn, caller)
        .await?
        .may_act_on(target_highest)
        .map_err(crate::admin::rule)
}

/// What a grant asks for. The retired `EMOTE_TRANSFER` is dropped (a client may still send it
/// with others); asked for alone, it's refused with a sentence saying why.
fn requested(permissions: &[EditorPermission]) -> ApiResult<Flags> {
    // Every flag once, and the retired one.
    if permissions.len() > EditorPermission::ALL.len() + 1 {
        return Err(bad(
            "too_many",
            "That list is longer than there are permissions.",
        ));
    }
    let flags: Flags = permissions
        .iter()
        .copied()
        .filter(|p| *p != EditorPermission::EmoteTransfer)
        .collect();
    if flags.is_empty() && permissions.contains(&EditorPermission::EmoteTransfer) {
        return Err(bad(
            "retired_permission",
            "The transfer permission is retired. Only cyex.tv staff can transfer emote ownership.",
        ));
    }
    if flags.is_empty() {
        return Err(bad(
            "no_permissions",
            "Select at least one permission. To revoke all permissions, remove the editor.",
        ));
    }
    Ok(flags)
}

/// What `flags` grant is all within `manager`.
fn no_escalation(manager: &Flags, flags: &Flags) -> ApiResult<()> {
    if flags.is_subset(manager) {
        Ok(())
    } else {
        Err(forbidden("You can only grant permissions you hold."))
    }
}

fn no_wider_scope(manager: &Scope, scope: &Scope) -> ApiResult<()> {
    if scope.within(manager) {
        Ok(())
    } else {
        Err(forbidden("You can only grant access to sets you can edit."))
    }
}

fn outranked(manager: &Flags, current: &Flags) -> ApiResult<()> {
    if current.is_subset(manager) {
        Ok(())
    } else {
        Err(forbidden(
            "This editor has permissions you don't hold. Only the account owner can edit them.",
        ))
    }
}

fn outscoped(manager: &Scope, current: &Scope) -> ApiResult<()> {
    if current.within(manager) {
        Ok(())
    } else {
        Err(forbidden(
            "This editor has access to sets you don't. Only the account owner can edit them.",
        ))
    }
}

/// The sets asked for, as a scope: none means every set. Each must be one of the owner's.
async fn requested_scope(
    conn: &mut PgConnection,
    owner: Uuid,
    set_ids: Option<&[String]>,
) -> ApiResult<Scope> {
    let raw = set_ids.unwrap_or_default();
    if raw.is_empty() {
        return Ok(Scope::All);
    }
    if raw.len() > editors::MAX_SCOPED_SETS {
        return Err(ApiError::limit(
            "too_many_sets",
            "Select up to 200 sets, or grant access to all sets.",
            editors::MAX_SCOPED_SETS as u64,
            cyex_tv_shared::limit_errors::n(raw.len()),
        ));
    }
    let wanted: BTreeSet<Uuid> = raw
        .iter()
        .map(|r| {
            ids::from_text(r.trim())
                .ok_or_else(|| bad("bad_set", "Selected sets must belong to this account."))
        })
        .collect::<ApiResult<_>>()?;
    let list: Vec<Uuid> = wanted.iter().copied().collect();
    let owned = sets::owned_ids(conn, owner, &list)
        .await
        .map_err(db_error)?;
    if owned.len() != wanted.len() {
        return Err(bad("bad_set", "Selected sets must belong to this account."));
    }
    Ok(Scope::Only(wanted))
}

pub(crate) fn too_many_editors() -> ApiError {
    let max = editors::MAX_PER_ACCOUNT.unsigned_abs();
    ApiError::limit(
        "too_many_editors",
        "An account can have up to 50 editors. Remove one before adding another.",
        max,
        max,
    )
}

/// `website_only` unless the caller is the person on the website: for adding an editor, of an
/// account or a set, or giving one more.
pub(crate) fn website_only(caller: &Caller) -> ApiResult<()> {
    if caller.is_site() {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::FORBIDDEN,
        "website_only",
        "Use cyex.tv to add an editor or to give one more access.",
    ))
}

pub(crate) fn rate_limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    limited_as(
        state,
        AccountLimit::Editors,
        &caller.quota_key(),
        caller.account_id,
        "Too many editor changes. Try again in a while.",
    )
}

fn owner_of(caller: &Caller, raw: Option<&str>) -> ApiResult<Uuid> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => parse_id(raw),
        None => Ok(caller.account_id),
    }
}

fn summary_of(s: &reads::Summary) -> AccountSummary {
    AccountSummary::from(s)
}

async fn editor_views(
    conn: &mut PgConnection,
    owner: Uuid,
    grants: &[Grant],
) -> ApiResult<Vec<AccountEditor>> {
    let mut wanted: Vec<Uuid> = grants.iter().map(|g| g.editor_id).collect();
    wanted.extend(grants.iter().filter_map(|g| g.granted_by));
    let summaries = reads::summaries(conn, &wanted).await.map_err(db_error)?;
    let scoped = editors::scoped_sets_of_account(conn, owner)
        .await
        .map_err(db_error)?;
    Ok(grants
        .iter()
        .filter_map(|g| {
            let scope = Scope::of(
                g.all_sets,
                scoped.get(&g.editor_id).map_or(&[][..], Vec::as_slice),
            );
            Some(AccountEditor {
                account: summary_of(summaries.get(&g.editor_id)?),
                permissions: listed(&g.permissions),
                granted_by: g
                    .granted_by
                    .and_then(|id| summaries.get(&id))
                    .map(summary_of),
                granted_at: views::time(g.granted_at),
                updated_at: views::time(g.updated_at),
                all_sets: scope.is_all(),
                set_ids: scope.ids(),
            })
        })
        .collect())
}

/// How a change to `owner`'s account is marked in the audit log when someone else made it: through
/// `editors.manage_any` (a staff action, which the public feed leaves out), or as an account editor
/// (one with `EDITORS`, or an editor leaving), like other editor changes.
fn via(caller: &Caller, owner: Uuid, staff: bool) -> Option<&'static str> {
    if staff {
        Some(permissions::EDITORS_MANAGE_ANY)
    } else {
        (caller.account_id != owner).then_some("account_editor")
    }
}

async fn audit(
    conn: &mut PgConnection,
    caller: &Caller,
    action: &str,
    owner: Uuid,
    before: Option<(&Grant, &Scope)>,
    after: Option<(&Grant, &Scope)>,
    staff: bool,
) -> ApiResult<()> {
    let shape = |(g, scope): (&Grant, &Scope)| {
        json!({
            "editor_id": ids::to_text(g.editor_id),
            "permissions": g.permissions,
            "all_sets": scope.is_all(),
            "set_ids": scope.ids(),
        })
    };
    // Adding and removing editors shows on the owner's public activity feed (names only, never
    // the permissions; ADR 0016), so the row names its subject.
    let mut after = after.map(shape);
    if let Some(via) = via(caller, owner, staff) {
        after.get_or_insert_with(|| json!({}))["via"] = json!(via);
    }
    record_audit(
        conn,
        caller.account_id,
        Audit::new(action, "account", &ids::to_text(owner))
            .change(before.map(shape), after)
            .subject(Some(owner)),
    )
    .await?;
    Ok(())
}

// Reads

/// An account's editors: yours, those of an account you edit with `editors`, or anyone's with
/// `editors.manage_any` (to change them) or `accounts.view_private` (to read them). Staff reach
/// the same accounts either way: not the owners', and only below their highest role.
pub async fn account_editors(
    state: &AppState,
    caller: &Caller,
    owner_id: Option<&str>,
) -> ApiResult<Vec<AccountEditor>> {
    let owner = owner_of(caller, owner_id)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    if let Err(refused) = manager_access(state, &mut conn, caller, owner).await {
        if !holds(&mut conn, caller, permissions::ACCOUNTS_VIEW_PRIVATE).await? {
            return Err(refused);
        }
        staff_target(state, &mut conn, caller, owner, OWNER_EDITORS).await?;
    }
    let grants = editors::list_for_account(&mut conn, owner)
        .await
        .map_err(db_error)?;
    editor_views(&mut conn, owner, &grants).await
}

/// Who edits an account, for anyone: live editors, names only, never their permissions or sets.
pub async fn public_editors(
    conn: &mut PgConnection,
    owner: Uuid,
) -> ApiResult<Vec<AccountSummary>> {
    let ids = editors::live_editors_of(conn, owner)
        .await
        .map_err(db_error)?;
    let summaries = reads::summaries(conn, &ids).await.map_err(db_error)?;
    Ok(ids
        .iter()
        .filter_map(|id| summaries.get(id))
        .map(summary_of)
        .collect())
}

/// The accounts the caller edits, with their flags there. An app without a scope for sets gets no
/// set IDs (ADR 0021).
pub async fn editor_of(state: &AppState, caller: &Caller) -> ApiResult<Vec<EditedAccount>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let grants = editors::list_for_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let owners: Vec<Uuid> = grants.iter().map(|g| g.account_id).collect();
    let summaries = reads::summaries(&mut conn, &owners)
        .await
        .map_err(db_error)?;
    let scoped = editors::scoped_sets_of_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    Ok(grants
        .iter()
        .filter_map(|g| {
            let scope = Scope::of(
                g.all_sets,
                scoped.get(&g.account_id).map_or(&[][..], Vec::as_slice),
            );
            Some(EditedAccount {
                account: summary_of(summaries.get(&g.account_id)?),
                permissions: listed(&g.permissions),
                granted_at: views::time(g.granted_at),
                all_sets: scope.is_all(),
                set_ids: if reads_edited_sets(caller) {
                    scope.ids()
                } else {
                    vec![]
                },
            })
        })
        .collect())
}

/// Whether a grant lets its editor work on the owner's sets: `emotes`, `sets`, `channels` (which
/// picks a channel's active set) or `schedules` (which schedules them). A grant of only `profile`
/// or `editors`, say, lists no sets.
fn works_on_sets(grant: &Grant) -> bool {
    let flags = flags_of(&grant.permissions);
    [
        EditorPermission::Emotes,
        EditorPermission::Sets,
        EditorPermission::Channels,
        EditorPermission::Schedules,
    ]
    .iter()
    .any(|f| flags.contains(f))
}

/// The sets of every account the caller edits, by account then age: the ones each grant covers,
/// for grants that work on sets (`works_on_sets`).
pub async fn editor_sets(state: &AppState, caller: &Caller) -> ApiResult<Vec<views::OpenSet>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let grants: Vec<Grant> = editors::list_for_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .into_iter()
        .filter(works_on_sets)
        .collect();
    let scoped = editors::scoped_sets_of_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let owners: Vec<Uuid> = grants.iter().map(|g| g.account_id).collect();
    let mut by_owner: HashMap<Uuid, Vec<sets::Set>> = HashMap::new();
    for set in sets::list_for_owners(&mut conn, &owners)
        .await
        .map_err(db_error)?
    {
        if let Some(owner) = set.owner_account_id {
            by_owner.entry(owner).or_default().push(set);
        }
    }
    let mut all = Vec::new();
    for g in &grants {
        let owned = by_owner.remove(&g.account_id).unwrap_or_default();
        if g.all_sets {
            all.extend(owned);
        } else {
            let only = scoped.get(&g.account_id).map_or(&[][..], Vec::as_slice);
            all.extend(owned.into_iter().filter(|s| only.contains(&s.id)));
        }
    }
    let viewer = viewer(&mut conn, Some(caller)).await?;
    views::open_sets(&mut conn, &all, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)
}

/// The channels of every account the caller edits.
pub async fn editor_channels(state: &AppState, caller: &Caller) -> ApiResult<Vec<Channel>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let grants = editors::list_for_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let accounts: Vec<Uuid> = grants.iter().map(|g| g.account_id).collect();
    let mut by_account: HashMap<Uuid, Vec<channels::Channel>> = HashMap::new();
    for ch in channels::list_for_accounts(&mut conn, &accounts)
        .await
        .map_err(db_error)?
    {
        by_account.entry(ch.account_id).or_default().push(ch);
    }
    // In grant order, as before, with one query for every channel's account.
    let ordered: Vec<channels::Channel> = grants
        .iter()
        .flat_map(|g| by_account.remove(&g.account_id).unwrap_or_default())
        .collect();
    views::channels_of(&mut conn, &ordered)
        .await
        .map_err(db_error)
}

/// The channels the caller can manage, each once under their highest role, ordered by role, then
/// login (ignoring case), then platform. An account that limits the caller to some of its sets
/// names them: those of a grant for some sets, and those they are a set editor of. An app without a
/// scope for sets gets an empty list there: limited, but not to which (ADR 0021).
pub async fn my_editable_channels(
    state: &AppState,
    caller: &Caller,
) -> ApiResult<Vec<EditableChannel>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    // Accounts in the order of the role they give: the caller, account editors, set editors.
    let mut roles: Vec<(Uuid, ChannelRole)> = vec![(caller.account_id, ChannelRole::Owner)];
    // The sets of each account that limits the caller, by ID (so oldest first).
    let mut limited: HashMap<Uuid, BTreeMap<Uuid, String>> = HashMap::new();
    let mut scoped = editors::scoped_sets_of_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let mut in_scope = Vec::new();
    for g in editors::list_for_editor(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
    {
        roles.push((g.account_id, ChannelRole::AccountEditor));
        if !g.all_sets && works_on_sets(&g) {
            limited.entry(g.account_id).or_default();
            in_scope.extend(scoped.remove(&g.account_id).unwrap_or_default());
        }
    }
    let by_grant: BTreeSet<Uuid> = roles.iter().map(|(account, _)| *account).collect();
    for set in sets::get_many(&mut conn, &in_scope)
        .await
        .map_err(db_error)?
    {
        if let Some(names) = set.owner_account_id.and_then(|o| limited.get_mut(&o)) {
            names.insert(set.id, set.name);
        }
    }
    for set in sets::list_editable(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
    {
        let Some(owner) = set.owner_account_id else {
            continue;
        };
        roles.push((owner, ChannelRole::SetEditor));
        // A grant for every set (or their own account) already covers it.
        if !by_grant.contains(&owner) || limited.contains_key(&owner) {
            limited.entry(owner).or_default().insert(set.id, set.name);
        }
    }
    if !reads_edited_sets(caller) {
        limited.values_mut().for_each(BTreeMap::clear);
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (account, role) in roles {
        if !seen.insert(account) {
            continue;
        }
        // Set editors of an account that is blocked or deleted manage nothing.
        if role == ChannelRole::SetEditor
            && !accounts::get(&mut conn, account)
                .await
                .map_err(db_error)?
                .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none())
        {
            continue;
        }
        for ch in channels::list_for_account(&mut conn, account)
            .await
            .map_err(db_error)?
        {
            if let Some(channel) = views::channel(&mut conn, &ch).await.map_err(db_error)? {
                out.push(EditableChannel {
                    role,
                    channel,
                    only_sets: limited.get(&account).map(|sets| {
                        sets.iter()
                            .map(|(id, name)| EditableSetName {
                                id: ids::to_text(*id),
                                name: name.clone(),
                            })
                            .collect()
                    }),
                });
            }
        }
    }
    out.sort_by_cached_key(|e| {
        (
            e.role,
            e.channel.login.to_lowercase(),
            e.channel.platform.to_string(),
        )
    });
    Ok(out)
}

// Writes

/// The account to add: by ID, or by a Twitch or Kick login, which is asked of the platform when
/// ours may be out of date (`account::by_login`). An ID sent with the login its page showed counts
/// only while the login is still that account's. Unknown accounts are `not_found`. No connection is
/// held meanwhile.
async fn target(state: &AppState, input: &AddAccountEditor) -> ApiResult<Uuid> {
    match (
        input.account_id.as_deref().map(str::trim),
        input.platform,
        input.login.as_deref().map(str::trim),
    ) {
        (Some(raw), platform, login) if !raw.is_empty() => {
            let id = parse_id(raw)?;
            if let Some((platform, login)) = crate::account::shown_login(platform, login)
                && !crate::account::still_has_login(state, id, platform, login).await?
            {
                return Err(ApiError::new(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "That login isn't theirs any more. Search for them again and pick them.",
                ));
            }
            Ok(id)
        }
        (_, Some(platform), Some(login)) if !login.is_empty() && login.len() <= 64 => {
            crate::account::by_login(state, platform, login.trim_start_matches('@'))
                .await?
                .ok_or_else(not_found)
        }
        _ => Err(bad(
            "bad_editor",
            "Provide the editor's account ID, or a platform and login.",
        )),
    }
}

/// `not_found` for an unknown, deleted or blocked account.
async fn is_live(conn: &mut PgConnection, id: Uuid) -> ApiResult<()> {
    let live = accounts::get(conn, id)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if live { Ok(()) } else { Err(not_found()) }
}

async fn view_of(conn: &mut PgConnection, grant: &Grant) -> ApiResult<AccountEditor> {
    editor_views(conn, grant.account_id, std::slice::from_ref(grant))
        .await?
        .into_iter()
        .next()
        .ok_or_else(not_found)
}

/// `editor.added`, `editor.changed` and `editor.removed`: the editor hears unless they did it
/// themselves, the owner hears unless they did it on the website and nothing else ended. The
/// payload names both accounts and who acted, with display names as they read now, and the
/// permissions after the change; the owner's says what ended with it.
async fn notify_grant(
    conn: &mut PgConnection,
    caller: &Caller,
    kind: &str,
    owner: Uuid,
    editor: Uuid,
    permissions: &[String],
    ended: &Ended,
) -> ApiResult<()> {
    let names = reads::summaries(conn, &[owner, editor, caller.account_id])
        .await
        .map_err(db_error)?;
    let name = |id: Uuid| names.get(&id).map(|s| s.display_name.clone());
    let payload = |role: &str| {
        json!({
            "role": role,
            "owner_id": ids::to_text(owner),
            "owner_name": name(owner),
            "editor_id": ids::to_text(editor),
            "editor_name": name(editor),
            "actor_id": ids::to_text(caller.account_id),
            "actor_name": name(caller.account_id),
            "permissions": permissions,
        })
    };
    if caller.account_id != editor {
        crate::account::notify(conn, editor, kind, &payload("editor")).await?;
    }
    if caller.account_id != owner || !caller.is_site() || ended.anything() {
        let mut told = payload("owner");
        if ended.anything() {
            told["ended"] = json!({
                "channels": ended.channels,
                "webhooks": ended.webhooks,
                "set_editors": ended.set_editors,
            });
        }
        crate::account::notify(conn, owner, kind, &told).await?;
    }
    Ok(())
}

/// What ended with an editor's place, for the owner's notice.
#[derive(Debug, Default, PartialEq, Eq)]
struct Ended {
    /// The logins of the owner's channels that show no set now.
    channels: Vec<String>,
    /// Webhooks turned off.
    webhooks: usize,
    /// Per-set grants taken back.
    set_editors: usize,
}

impl Ended {
    fn anything(&self) -> bool {
        !self.channels.is_empty() || self.webhooks > 0 || self.set_editors > 0
    }
}

/// Ends what rested on `editor`'s place on `owner`'s account (ADR 0014: a removed or reduced editor
/// loses access at once). `had` are the flags they held, `has` the ones left, none for a removed
/// editor. Run after the change, in its transaction, with the owner's row locked.
/// - The per-set grants they gave or had, as far as the place no longer backs them.
/// - The sets on the owner's channels that go with their place (ADR 0048,
///   `editors::sets_shown_for`), once they may not pick a channel's set any more: whoever owns a
///   set decides what the chat shows. The channel goes back to no set.
/// - The webhooks they made on the owner's channels (ADR 0034), without `channels`: they are off
///   until the owner turns them on.
///
/// Each is audited on the owner's account.
async fn end_with_place(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    editor: Uuid,
    (had, has): (&Flags, &Flags),
    staff: bool,
) -> ApiResult<Ended> {
    let picks = |flags: &Flags| {
        flags.contains(&EditorPermission::Sets) || flags.contains(&EditorPermission::Channels)
    };
    let mut ended = Ended {
        set_editors: drop_set_grants(&mut *conn, caller, owner, editor).await?,
        ..Ended::default()
    };
    if picks(had) && !picks(has) {
        ended.channels = clear_shown_sets(&mut *conn, caller, owner, editor, staff).await?;
    }
    if !has.contains(&EditorPermission::Channels) {
        ended.webhooks = turn_off_webhooks(conn, caller, owner, editor, staff).await?;
    }
    Ok(ended)
}

/// Takes the sets that go with `editor`'s place off `owner`'s channels, telling clients, and out of
/// the way back from a running set schedule (ADR 0065). The logins of the channels that show no set
/// now.
async fn clear_shown_sets(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    editor: Uuid,
    staff: bool,
) -> ApiResult<Vec<String>> {
    let theirs = channels::lock_for_account(&mut *conn, owner)
        .await
        .map_err(db_error)?;
    let gone = editors::sets_shown_for(&mut *conn, owner, editor)
        .await
        .map_err(db_error)?;
    let mut cleared = Vec::new();
    if gone.is_empty() {
        return Ok(cleared);
    }
    for ch in &theirs {
        set_schedules::forget_normal(&mut *conn, ch.id, &gone)
            .await
            .map_err(db_error)?;
        let Some(active) = ch.active_set_id.filter(|id| gone.contains(id)) else {
            continue;
        };
        crate::catalog::switch_active_set(&mut *conn, ch, None).await?;
        let mut after = json!({ "active_set_id": null, "reason": "editor_removed" });
        if let Some(via) = via(caller, owner, staff) {
            after["via"] = json!(via);
        }
        record_audit(
            &mut *conn,
            caller.account_id,
            Audit::new("channel.settings_changed", "channel", &ids::to_text(ch.id))
                .change(
                    Some(json!({ "active_set_id": ids::to_text(active) })),
                    Some(after),
                )
                .subject(Some(owner)),
        )
        .await?;
        cleared.push(ch.login.clone());
    }
    Ok(cleared)
}

/// Turns off the webhooks `editor` made on `owner`'s channels, each with the owner's
/// `webhook.disabled` notice. How many there were.
async fn turn_off_webhooks(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    editor: Uuid,
    staff: bool,
) -> ApiResult<usize> {
    let off = webhooks::disable_of_editor(&mut *conn, owner, editor)
        .await
        .map_err(db_error)?;
    for hook in &off {
        let mut after = json!({ "enabled": false, "reason": "editor_removed" });
        if let Some(via) = via(caller, owner, staff) {
            after["via"] = json!(via);
        }
        record_audit(
            &mut *conn,
            caller.account_id,
            Audit::new("channel.webhook_updated", "webhook", &ids::to_text(hook.id))
                .change(Some(json!({ "enabled": true })), Some(after))
                .subject((owner != caller.account_id).then_some(owner)),
        )
        .await?;
        let Some(ch) = channels::get(&mut *conn, hook.channel_id)
            .await
            .map_err(db_error)?
        else {
            continue;
        };
        crate::account::notify(
            &mut *conn,
            owner,
            "webhook.disabled",
            &json!({
                "webhook_id": ids::to_text(hook.id),
                "platform": ch.platform,
                "channel_id": ch.platform_channel_id,
                "login": ch.login,
                "url": cyex_tv_shared::webhooks::redacted(&hook.url),
                "reason": "editor_removed",
            }),
        )
        .await?;
    }
    Ok(off.len())
}

/// The per-set grants that rested on `editor`'s place on `owner`'s account go with it. Audited per
/// set, on the owner's account. How many there were.
async fn drop_set_grants(
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
    editor: Uuid,
) -> ApiResult<usize> {
    let dropped = editors::drop_set_grants(&mut *conn, owner, editor)
        .await
        .map_err(db_error)?;
    for gone in &dropped {
        record_audit(
            &mut *conn,
            caller.account_id,
            Audit::new("set.editor_removed", "set", &ids::to_text(gone.set_id))
                .change(
                    Some(json!({ "account_id": ids::to_text(gone.account_id) })),
                    None,
                )
                .subject(Some(owner)),
        )
        .await?;
    }
    Ok(dropped.len())
}

pub async fn add(
    state: &AppState,
    caller: &Caller,
    input: &AddAccountEditor,
) -> ApiResult<AccountEditor> {
    website_only(caller)?;
    let owner = owner_of(caller, input.owner_id.as_deref())?;
    let flags = requested(&input.permissions)?;
    rate_limited(state, caller)?;
    // Looked up first, with no connection held, and judged after the caller's own rights.
    let editor = target(state, input).await;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    editors::lock_owner(&mut tx, owner)
        .await
        .map_err(db_error)?;
    let m = manager_access(state, &mut tx, caller, owner).await?;
    no_escalation(&m.flags, &flags)?;
    let scope = requested_scope(&mut tx, owner, input.set_ids.as_deref()).await?;
    no_wider_scope(&m.scope, &scope)?;
    let editor = editor?;
    is_live(&mut tx, editor).await?;
    if editor == owner {
        return Err(bad(
            "already_owner",
            "The account owner already has full access.",
        ));
    }
    let grant = editors::add(
        &mut tx,
        owner,
        editor,
        &names_of(&flags),
        Some(caller.account_id),
    )
    .await
    .map_err(|err| match err {
        cyex_tv_db::DbError::TooManyEditors => too_many_editors(),
        cyex_tv_db::DbError::AlreadyEditor => conflict(
            "already_editor",
            "That account is already an editor. Update their permissions instead.",
        ),
        err => db_error(err),
    })?;
    let grant = match &scope {
        Scope::All => grant,
        Scope::Only(sets) => {
            let list: Vec<Uuid> = sets.iter().copied().collect();
            editors::set_scope(&mut tx, owner, editor, Some(&list))
                .await
                .map_err(db_error)?
        }
    };
    audit(
        &mut tx,
        caller,
        "account.editor_added",
        owner,
        None,
        Some((&grant, &scope)),
        m.staff,
    )
    .await?;
    notify_grant(
        &mut tx,
        caller,
        "editor.added",
        owner,
        editor,
        &grant.permissions,
        &Ended::default(),
    )
    .await?;
    let view = view_of(&mut tx, &grant).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// Changes an editor's permissions and, when `set_ids` is given, their sets (empty: every set).
/// Giving them more takes the website's session (`website_only`); a token can only take away.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    owner_id: Option<&str>,
    account_id: &str,
    permissions: &[EditorPermission],
    set_ids: Option<&[String]>,
) -> ApiResult<AccountEditor> {
    let owner = owner_of(caller, owner_id)?;
    let editor = parse_id(account_id)?;
    let flags = requested(permissions)?;
    rate_limited(state, caller)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    editors::lock_owner(&mut tx, owner)
        .await
        .map_err(db_error)?;
    let m = manager_access(state, &mut tx, caller, owner).await?;
    let before = editors::get(&mut tx, owner, editor)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let before_scope = scope_of(&mut tx, owner, editor).await?;
    let held = flags_of(&before.permissions);
    if m.staff {
        // The billing flags aren't theirs to give, but an editor may keep the ones they have.
        let added: Flags = flags.difference(&held).copied().collect();
        no_escalation(&m.flags, &added)?;
    } else {
        outranked(&m.flags, &held)?;
        outscoped(&m.scope, &before_scope)?;
        no_escalation(&m.flags, &flags)?;
    }
    let scope = match set_ids {
        Some(ids) => requested_scope(&mut tx, owner, Some(ids)).await?,
        None => before_scope.clone(),
    };
    no_wider_scope(&m.scope, &scope)?;
    if !flags.is_subset(&held) || !scope.within(&before_scope) {
        website_only(caller)?;
    }
    let mut after = editors::update(&mut tx, owner, editor, &names_of(&flags))
        .await
        .map_err(db_error)?;
    if scope != before_scope {
        let list: Option<Vec<Uuid>> = match &scope {
            Scope::All => None,
            Scope::Only(sets) => Some(sets.iter().copied().collect()),
        };
        after = editors::set_scope(&mut tx, owner, editor, list.as_deref())
            .await
            .map_err(db_error)?;
    }
    // A place that only grows ends nothing: a grant another editor gave them stays, too.
    let ended = if held.is_subset(&flags) && before_scope.within(&scope) {
        Ended::default()
    } else {
        end_with_place(&mut tx, caller, owner, editor, (&held, &flags), m.staff).await?
    };
    audit(
        &mut tx,
        caller,
        "account.editor_updated",
        owner,
        Some((&before, &before_scope)),
        Some((&after, &scope)),
        m.staff,
    )
    .await?;
    if after.permissions != before.permissions || scope != before_scope || ended.anything() {
        notify_grant(
            &mut tx,
            caller,
            "editor.changed",
            owner,
            editor,
            &after.permissions,
            &ended,
        )
        .await?;
    }
    let view = view_of(&mut tx, &after).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// The owner or an editor with `editors` removes an editor, or an editor leaves. False when they
/// weren't one.
pub async fn remove(
    state: &AppState,
    caller: &Caller,
    owner_id: Option<&str>,
    account_id: &str,
) -> ApiResult<bool> {
    let owner = owner_of(caller, owner_id)?;
    let editor = parse_id(account_id)?;
    rate_limited(state, caller)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    editors::lock_owner(&mut tx, owner)
        .await
        .map_err(db_error)?;
    let current_scope = scope_of(&mut tx, owner, editor).await?;
    let mut staff = false;
    if editor != caller.account_id {
        let m = manager_access(state, &mut tx, caller, owner).await?;
        staff = m.staff;
        if let Some(current) = editors::get(&mut tx, owner, editor)
            .await
            .map_err(db_error)?
        {
            // Staff may take any editor off, one with billing flags too.
            if !staff {
                outranked(&m.flags, &flags_of(&current.permissions))?;
                outscoped(&m.scope, &current_scope)?;
            }
        }
    }
    let removed = editors::remove(&mut tx, owner, editor)
        .await
        .map_err(db_error)?;
    if let Some(grant) = &removed {
        audit(
            &mut tx,
            caller,
            "account.editor_removed",
            owner,
            Some((grant, &current_scope)),
            None,
            staff,
        )
        .await?;
        let had = flags_of(&grant.permissions);
        let ended =
            end_with_place(&mut tx, caller, owner, editor, (&had, &Flags::new()), staff).await?;
        notify_grant(
            &mut tx,
            caller,
            "editor.removed",
            owner,
            editor,
            &[],
            &ended,
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(removed.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(flags: &[EditorPermission]) -> Flags {
        flags.iter().copied().collect()
    }

    #[test]
    fn no_flag_beyond_your_own() {
        use EditorPermission::*;
        let mine = set(&[Emotes, Editors]);
        assert!(no_escalation(&mine, &set(&[Emotes])).is_ok());
        assert!(no_escalation(&mine, &set(&[Emotes, Editors])).is_ok());
        assert!(no_escalation(&mine, &set(&[Sets])).is_err());
        assert!(outranked(&mine, &set(&[Emotes, Sets])).is_err());
        assert!(outranked(&mine, &set(&[Emotes])).is_ok());
        assert!(no_escalation(&all_flags(), &set(&[Profile, Sets])).is_ok());
    }

    #[test]
    fn staff_give_everything_but_billing() {
        use EditorPermission::*;
        let staff = staff_flags();
        assert!(!staff.contains(&BillingPayment) && !staff.contains(&BillingSubscription));
        assert_eq!(staff.len() + 2, all_flags().len());
        assert!(no_escalation(&staff, &set(&[Emotes, Editors, Channels])).is_ok());
        assert!(no_escalation(&staff, &set(&[Emotes, BillingPayment])).is_err());
    }

    #[test]
    fn empty_grants_are_refused() {
        assert_eq!(requested(&[]).unwrap_err().code, "no_permissions");
        assert_eq!(
            requested(&[EditorPermission::Sets, EditorPermission::Sets])
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            requested(&[EditorPermission::Sets; 12]).unwrap_err().code,
            "too_many"
        );
    }

    #[test]
    fn stored_names_round_trip_and_unknown_ones_grant_nothing() {
        let flags = flags_of(&[
            "emotes".to_owned(),
            "profile".to_owned(),
            "admin".to_owned(),
        ]);
        assert_eq!(
            flags,
            set(&[EditorPermission::Emotes, EditorPermission::Profile])
        );
        assert_eq!(
            names_of(&all_flags()),
            [
                "emotes",
                "sets",
                "editors",
                "profile",
                "channels",
                "schedules",
                "emote_upload",
                "emote_manage",
                "billing_payment",
                "billing_subscription"
            ]
        );
    }

    /// `EMOTE_TRANSFER` is retired (amendment 2026/11/22): never granted, a stored one grants
    /// nothing and isn't listed, alone it's refused, with others it's dropped.
    #[test]
    fn transfer_flag_is_retired() {
        use EditorPermission::*;
        assert!(!EditorPermission::ALL.contains(&EmoteTransfer));
        assert_eq!(EditorPermission::parse("emote_transfer"), None);
        assert_eq!(
            requested(&[EmoteTransfer]).unwrap_err().code,
            "retired_permission"
        );
        assert_eq!(
            requested(&[EmoteManage, EmoteTransfer]).unwrap(),
            set(&[EmoteManage])
        );
        let stored = ["emote_manage".to_owned(), "emote_transfer".to_owned()];
        assert_eq!(flags_of(&stored), set(&[EmoteManage]));
        assert_eq!(listed(&stored), [EmoteManage]);
        assert!(!all_flags().contains(&EmoteTransfer));
    }

    #[test]
    fn sets_and_channels_are_separate() {
        use EditorPermission::*;
        assert_eq!(requested(&[Sets]).unwrap(), set(&[Sets]));
        assert_eq!(flags_of(&["sets".to_owned()]), set(&[Sets]));
        assert_eq!(listed(&["sets".to_owned(), "nope".to_owned()]), [Sets]);
        // `sets` alone is enough to grant `sets`, and grants nothing about channels.
        assert!(no_escalation(&set(&[Sets]), &set(&[Sets])).is_ok());
        let manager = flags_of(&["sets".to_owned(), "editors".to_owned()]);
        assert!(no_escalation(&manager, &set(&[Channels])).is_err());
        // And the other way round.
        let channels = flags_of(&["channels".to_owned(), "editors".to_owned()]);
        assert!(no_escalation(&channels, &set(&[Channels])).is_ok());
        assert!(no_escalation(&channels, &set(&[Sets])).is_err());
    }

    /// `schedules` is its own flag (amendment 2026/12/22): `channels` doesn't bring it, and it
    /// brings nothing else. Only a manager holding it grants it.
    #[test]
    fn schedules_stand_alone() {
        use EditorPermission::*;
        assert_eq!(EditorPermission::parse("schedules"), Some(Schedules));
        assert_eq!(Schedules.as_str(), "schedules");
        assert!(all_flags().contains(&Schedules));
        assert_eq!(flags_of(&["schedules".to_owned()]), set(&[Schedules]));
        assert_eq!(flags_of(&["channels".to_owned()]), set(&[Channels]));
        let channels = set(&[Channels, Editors]);
        assert!(no_escalation(&channels, &set(&[Schedules])).is_err());
        assert!(outranked(&channels, &set(&[Channels, Schedules])).is_err());
        let both = set(&[Channels, Schedules, Editors]);
        assert!(no_escalation(&both, &set(&[Schedules])).is_ok());
        assert!(no_escalation(&set(&[Schedules, Editors]), &set(&[Channels])).is_err());
    }

    #[test]
    fn a_schedules_grant_works_on_sets() {
        let grant = |names: &[&str]| Grant {
            account_id: Uuid::from_u128(1),
            editor_id: Uuid::from_u128(2),
            permissions: names.iter().map(|n| (*n).to_owned()).collect(),
            granted_by: None,
            granted_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            all_sets: true,
        };
        assert!(works_on_sets(&grant(&["schedules"])));
        assert!(works_on_sets(&grant(&["channels"])));
        assert!(!works_on_sets(&grant(&["profile", "editors"])));
    }

    #[test]
    fn scopes_never_widen() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let only = |ids: &[Uuid]| Scope::Only(ids.iter().copied().collect());
        assert!(only(&[a]).within(&Scope::All));
        assert!(only(&[a]).within(&only(&[a, b])));
        assert!(!only(&[a, b]).within(&only(&[a])));
        assert!(!Scope::All.within(&only(&[a, b])));
        assert!(Scope::All.within(&Scope::All));
        assert!(no_wider_scope(&only(&[a]), &Scope::All).is_err());
        assert!(outscoped(&only(&[a]), &only(&[b])).is_err());
        assert!(outscoped(&Scope::All, &only(&[b])).is_ok());
        assert_eq!(Scope::of(true, &[a]), Scope::All);
        assert_eq!(Scope::of(false, &[]), only(&[]));
    }
}
