use super::*;

// Permissions

/// The permissions the caller holds: every one for the owner (ADR 0010), otherwise the union of
/// their roles'. An app sign-in session (ADR 0021) holds only what every account holds (the
/// built-in User role): staff grants and the owner's never count for an app, so a deck token
/// can't edit any set through `sets.edit_any` or read what staff read. The same goes for an API
/// token staff made for the account (ADR 0091).
pub async fn permissions_of(conn: &mut PgConnection, caller: &Caller) -> ApiResult<Vec<String>> {
    if caller.app_client.is_some() || caller.issued_token.is_some() {
        // The owners hold everything, so none of their roles denies anything.
        let held = if caller.owner {
            roles::everyones_permissions(conn).await
        } else {
            roles::everyday_permissions_of(conn, caller.account_id).await
        };
        return held.map_err(db_error);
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
pub(super) fn needs(any: &[&str]) -> String {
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
pub(super) const HIDDEN_SETS: &[&str] = &[
    permissions::SETS_EDIT_ANY,
    permissions::SETS_VIEW_HIDDEN,
    permissions::SETS_EDIT_ENTRIES,
    permissions::SETS_VISIBILITY,
    permissions::SETS_CAPACITY,
    permissions::SETS_DELETE,
];

/// Whether the caller sees the emotes, sets and channels of blocked accounts: staff, so anyone
/// with a permission not everybody has. Private sets and emotes keep their own rule on top.
pub(crate) async fn sees_blocked(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
) -> ApiResult<bool> {
    let Some(caller) = caller else {
        return Ok(false);
    };
    Ok(permissions_of(conn, caller)
        .await?
        .iter()
        .any(|p| !permissions::USER_ROLE_ALLOWED.contains(&p.as_str())))
}

/// Who may delete anyone's set: `sets.edit_any` and `sets.delete`.
pub(super) const DELETE_SETS: &[&str] = &[permissions::SETS_EDIT_ANY, permissions::SETS_DELETE];

/// Who may make further personal sets (ADR 0120): `sets.edit_any` and `sets.personal`.
pub(super) const PERSONAL_SETS: &[&str] = &[permissions::SETS_EDIT_ANY, permissions::SETS_PERSONAL];

/// Who may override a set's capacity: `sets.edit_any` and `sets.capacity`.
pub(super) const CAPACITY_SETS: &[&str] = &[permissions::SETS_EDIT_ANY, permissions::SETS_CAPACITY];

/// `owner_protected` for a set of the site's owner.
pub(super) const OWNER_SETS: &str = "Only the owner can change their own sets.";

/// Whether staff reach what `owner` has: their own, and what an account below their highest role
/// has that isn't an owner's ([`crate::editors::staff_target`]).
pub(super) async fn staff_reach(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
) -> ApiResult<bool> {
    if owner == caller.account_id {
        return Ok(true);
    }
    match crate::editors::staff_target(state, conn, caller, owner, OWNER_SETS).await {
        Ok(()) => Ok(true),
        Err(err) if err.status == axum::http::StatusCode::FORBIDDEN => Ok(false),
        Err(err) => Err(err),
    }
}

/// Whether the caller may do to `set` what one of the staff permissions `any` allows. Staff who
/// hold one but don't reach the set's owner get the refusal that says so.
pub(super) async fn staff_may(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    any: &[&str],
) -> ApiResult<bool> {
    if !holds_any(conn, caller, any).await? {
        return Ok(false);
    }
    if let Some(owner) = set.owner_account_id.filter(|o| *o != caller.account_id) {
        crate::editors::staff_target(state, conn, caller, owner, OWNER_SETS).await?;
    }
    Ok(true)
}

/// Whether the caller may give `set` slots past what its owner has: staff who reach it, but not for
/// a set of their own unless they are the site's owner. Nobody gives themselves more.
pub(super) async fn may_exceed(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
) -> ApiResult<bool> {
    if !caller.owner && set.owner_account_id == Some(caller.account_id) {
        return Ok(false);
    }
    staff_may(state, conn, caller, set, CAPACITY_SETS).await
}

/// Whose eyes an answer is built for.
pub async fn viewer(conn: &mut PgConnection, caller: Option<&Caller>) -> ApiResult<Viewer> {
    let Some(caller) = caller else {
        return Ok(Viewer::public());
    };
    Ok(Viewer {
        account_id: Some(caller.account_id),
        edits_sets: cyex_tv_auth::app::reads_edited_sets(caller),
        reviewer: holds(conn, caller, permissions::EMOTES_REVIEW).await?,
    })
}

/// How the caller came to be allowed a set change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grant {
    Owner,
    /// A per-set editor.
    Editor,
    /// An account editor of the set's owner holding this flag (ADR 0014): audited.
    AccountEditor(EditorPermission),
    /// Through a permission rather than the set: audited.
    Permission(&'static str),
}

/// May the caller change `set` in a way an account editor needs `need` for? Per-set editors may
/// rename the set and change its members, as before. Staff need `sets.edit_any`, for sets of
/// accounts they reach ([`staff_may`]).
pub(super) async fn edit_grant(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
) -> ApiResult<Grant> {
    edit_grant_as(
        state,
        conn,
        caller,
        set,
        need,
        &[permissions::SETS_EDIT_ANY],
    )
    .await
}

/// Like [`edit_grant`] for changing a set's emotes: `sets.edit_entries` passes too.
pub(super) async fn edit_grant_entries(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
) -> ApiResult<Grant> {
    edit_grant_as(
        state,
        conn,
        caller,
        set,
        need,
        &[permissions::SETS_EDIT_ANY, permissions::SETS_EDIT_ENTRIES],
    )
    .await
}

/// [`edit_grant`] with the permissions that let staff through named by the caller.
pub(super) async fn edit_grant_as(
    state: &AppState,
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
    if staff_may(state, conn, caller, set, staff).await? {
        return Ok(Grant::Permission(permissions::SETS_EDIT_ANY));
    }
    Err(forbidden("Only the set's owner and editors can edit it."))
}

/// May the caller manage `set`'s editors? Per-set editors may not.
pub(super) async fn owner_grant(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    need: EditorPermission,
) -> ApiResult<Grant> {
    match edit_grant(state, conn, caller, set, need).await? {
        Grant::Editor => Err(forbidden("Only the set's owner can do this.")),
        grant => Ok(grant),
    }
}

/// May the caller delete `set`? Per-set editors may not; `sets.delete` passes too.
pub(super) async fn delete_grant(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
) -> ApiResult<Grant> {
    match edit_grant_as(
        state,
        conn,
        caller,
        set,
        EditorPermission::Sets,
        DELETE_SETS,
    )
    .await?
    {
        // A per-set editor who is also staff deletes as staff.
        Grant::Editor if staff_may(state, conn, caller, set, DELETE_SETS).await? => {
            Ok(Grant::Permission(permissions::SETS_EDIT_ANY))
        }
        Grant::Editor => Err(forbidden("Only the set's owner can do this.")),
        grant => Ok(grant),
    }
}

/// Audits a set change. The owner's own changes and those made through an account grant are
/// audited too, and tagged with the owner as their subject: they are what the owner's public
/// activity feed shows (`activity.rs`). Staff acting on a permission are audited as before and
/// never reach the feed. Per-set editors are not audited.
pub(super) async fn audit_if_permission(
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
pub(super) fn via_account_editor(after: Option<serde_json::Value>) -> serde_json::Value {
    match after {
        Some(serde_json::Value::Object(mut map)) => {
            map.insert("via".to_owned(), json!("account_editor"));
            serde_json::Value::Object(map)
        }
        None => json!({ "via": "account_editor" }),
        Some(other) => json!({ "via": "account_editor", "value": other }),
    }
}
