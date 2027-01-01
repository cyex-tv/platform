use super::*;
use crate::views::OpenSet;

// Writes

pub(crate) async fn load_set(conn: &mut PgConnection, id: Uuid) -> ApiResult<Set> {
    sets::get(conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// The set a write answers with, its emotes still unread.
async fn opened(state: &AppState, caller: &Caller, set_id: Uuid) -> ApiResult<OpenSet> {
    let mut conn = conn(state).await?;
    let set = load_set(&mut conn, set_id).await?;
    let viewer = viewer(&mut conn, Some(caller)).await?;
    let mut open = views::open_sets(&mut conn, &[set], &viewer, &state.cdn_url)
        .await
        .map_err(db_error)?;
    open.pop().ok_or_else(ApiError::internal)
}

pub async fn create_set(
    state: &AppState,
    caller: &Caller,
    input: &CreateSet,
) -> ApiResult<OpenSet> {
    count_set_edit(state, caller)?;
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
    // A personal set by staff who may make further ones (ADR 0120). For everyone else it is the
    // account's own one, which it has from sign-up (`personal_set_exists`).
    let extra =
        input.kind == SetKind::Personal && holds_any(&mut tx, caller, PERSONAL_SETS).await?;
    if extra {
        may_give_personal_set(state, &mut tx, caller, owner).await?;
    } else if by_editor {
        may_make_sets(&mut tx, owner, caller.account_id).await?;
    }
    staff_only_visibility(&mut tx, caller, input.visibility).await?;
    if input.kind == SetKind::Channel {
        room_for_a_set(&mut tx, owner).await?;
    }
    let set = if extra {
        let most = sets::EXTRA_PERSONAL_SETS_MAX;
        sets::create_extra_personal(&mut tx, owner, &name, input.visibility)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                ApiError::limit(
                    "limit_reached",
                    format!("An account can have up to {most} extra personal sets. Delete one to make another."),
                    most.unsigned_abs(),
                    most.unsigned_abs(),
                )
            })?
    } else {
        sets::create_with(&mut tx, owner, &name, input.kind, input.visibility)
            .await
            .map_err(db_error)?
    };
    let grant = if extra {
        Grant::Permission(permissions::SETS_PERSONAL)
    } else if by_editor {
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
    opened(state, caller, set.id).await
}

/// Staff make further personal sets for themselves and for accounts below their highest role that
/// are neither an owner's, blocked nor deleted. Being the account's editor doesn't stand in for it.
async fn may_give_personal_set(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    owner: Uuid,
) -> ApiResult<()> {
    if owner == caller.account_id {
        return Ok(());
    }
    if !accounts::hidden_among(&mut *conn, &[owner])
        .await
        .map_err(db_error)?
        .is_empty()
    {
        return Err(not_found());
    }
    crate::editors::staff_target(state, conn, caller, owner, OWNER_SETS).await
}

/// Every set is public: asking for `UNLISTED` or `PRIVATE` needs `sets.edit_any` (staff hiding a
/// set, moderation). `LISTED`, or nothing, is fine for anyone.
pub(super) async fn staff_only_visibility(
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

pub(super) fn public_only() -> ApiError {
    bad(
        "bad_visibility",
        "Sets are public by default. Only staff can unlist a set.",
    )
}

/// An account editor making a set for the owner needs `sets` on every set: one limited to some
/// sets couldn't work on the new one.
pub(super) async fn may_make_sets(
    conn: &mut PgConnection,
    owner: Uuid,
    editor: Uuid,
) -> ApiResult<()> {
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

/// What [`clone_set`] made.
pub struct Copied {
    pub set: OpenSet,
    pub copied: u32,
    pub skipped: u32,
}

/// Copies a set the caller may open into a new channel set owned by the caller, or by an account
/// they edit with `sets`. Emotes go in as `addSetEmote` would put them (capacity, approved only,
/// others' private emotes left out), in the source's order, keeping the source's names. A copy is
/// listed, so a set staff took off the listings is only copied by who may open hidden sets.
pub async fn clone_set(
    state: &AppState,
    caller: &Caller,
    id: &str,
    name: Option<&str>,
    owner_id: Option<&str>,
    visibility: Option<SetVisibility>,
) -> ApiResult<Copied> {
    let source_id = parse_id(id)?;
    let owner = match owner_id.map(str::trim) {
        Some(raw) if !raw.is_empty() => parse_id(raw)?,
        _ => caller.account_id,
    };
    let name = name.map(set_name).transpose()?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let source = load_set(&mut tx, source_id).await?;
    if !may_view(&mut tx, Some(caller), &source).await? {
        return Err(not_found());
    }
    if source.visibility != SetVisibility::Listed
        && !holds_any(&mut tx, caller, HIDDEN_SETS).await?
    {
        return Err(forbidden(
            "Staff took this set off the listings, so it can't be copied.",
        ));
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
    room_for_a_set(&mut tx, owner).await?;
    // Counted once it is allowed: a refused copy isn't one of the hour's.
    limited_as(
        state,
        AccountLimit::SetClones,
        &ids::to_text(caller.account_id),
        caller.account_id,
        "Too many copied sets. Try again in a while.",
    )?;
    let set = sets::create_with(&mut tx, owner, &name, SetKind::Channel, visibility)
        .await
        .map_err(db_error)?;

    // Private emotes that may come along: the caller's own, or, for an account editor, the new
    // owner's own.
    let users = [caller.account_id, owner];
    let total = sets::count(&mut tx, source.id).await.map_err(db_error)?;
    let copied = sets::copy_members(&mut tx, source.id, &set, &users, caller.account_id)
        .await
        .map_err(db_error)?;
    let copied = u32::try_from(copied).unwrap_or(u32::MAX);
    let skipped = u32::try_from(total).unwrap_or(0).saturating_sub(copied);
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
    Ok(Copied {
        set: opened(state, caller, set.id).await?,
        copied,
        skipped,
    })
}

pub async fn update_set(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &UpdateSet,
) -> ApiResult<OpenSet> {
    count_set_edit(state, caller)?;
    let id = parse_id(id)?;
    let name = input.name.as_deref().map(set_name).transpose()?;
    let tags = input
        .tags
        .as_deref()
        .map(crate::moderation::clean_tags)
        .transpose()
        .map_err(|mut err| {
            if err.code == "too_many_tags" {
                err.message = "A set can have up to 10 tags.".into();
            }
            err
        })?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, id).await?;
    let tags = tags.filter(|t| *t != set.tags);
    let wants_words = name.is_some() || tags.is_some();
    // Staff with only finer permissions pass when each change asked for has its own: name and tags
    // `sets.edit_entries`, capacity `sets.capacity`, visibility `sets.visibility`.
    let wants_capacity = input.capacity.is_some() || input.reset_capacity == Some(true);
    let wants_visibility = input.visibility.is_some_and(|v| v != set.visibility);
    let mut staff = vec![permissions::SETS_EDIT_ANY];
    if wants_words || wants_capacity || wants_visibility {
        let held = permissions_of(&mut tx, caller).await?;
        let covered = (!wants_words || has(&held, permissions::SETS_EDIT_ENTRIES))
            && (!wants_capacity || has(&held, permissions::SETS_CAPACITY))
            && (!wants_visibility || has(&held, permissions::SETS_VISIBILITY));
        if covered {
            staff.extend(
                [
                    (wants_words, permissions::SETS_EDIT_ENTRIES),
                    (wants_capacity, permissions::SETS_CAPACITY),
                    (wants_visibility, permissions::SETS_VISIBILITY),
                ]
                .into_iter()
                .filter_map(|(wanted, p)| wanted.then_some(p)),
            );
        }
    }
    let grant = edit_grant_as(state, &mut tx, caller, &set, EditorPermission::Sets, &staff).await?;

    let mut after = set.clone();
    if name.is_some() && set.kind == SetKind::Personal && !set.is_extra {
        // Every account's own personal set is called the same. Further ones have names.
        return Err(conflict("set_protected", "A personal set keeps its name."));
    }
    // Slots earned since the last raise are stored first (ADR 0103), so a set put at the most its
    // owner may pick is at that number and moves up with the next step. Before anything is written
    // to the set: a raise of everyone locks accounts before their sets too.
    if let (Some(_), SetKind::Channel, Some(owner)) =
        (input.capacity, set.kind, set.owner_account_id)
    {
        cyex_tv_db::set_slots::raise(&mut tx, owner)
            .await
            .map_err(db_error)?;
    }
    // The name it has is nothing to write or to tell anyone.
    let renamed = name.filter(|name| *name != set.name);
    if let Some(name) = &renamed {
        after = sets::rename(&mut tx, id, name).await.map_err(db_error)?;
    }
    if let Some(tags) = &tags {
        after = sets::set_tags(&mut tx, id, tags).await.map_err(db_error)?;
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
        if personal && !may_exceed(state, &mut tx, caller, &set).await? {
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
        let mine = user_capacity_max(state, &mut tx, &set).await;
        let mut grant_used = grant;
        if set.kind == SetKind::Event {
            // Shown for every holder in chat, so it stays small (ADR 0044).
            if capacity > sets::EVENT_CAPACITY_MAX as u32 {
                return Err(bad("bad_capacity", "An event set takes 1 to 100 slots."));
            }
        } else if personal || (capacity > mine && set.kind != SetKind::Global) {
            if !may_exceed(state, &mut tx, caller, &set).await? {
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
        if !staff_may(
            state,
            &mut tx,
            caller,
            &set,
            &[permissions::SETS_EDIT_ANY, permissions::SETS_VISIBILITY],
        )
        .await?
        {
            return Err(public_only());
        }
        let grant = Grant::Permission(permissions::SETS_EDIT_ANY);
        if visibility == SetVisibility::Private {
            // The channels before the set, as a pick locks them.
            channels::lock_using_set(&mut tx, id)
                .await
                .map_err(db_error)?;
        }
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
    // Renames, tags and visibility changes make no client event; every instance's cached reads of the
    // set (and of channels showing it) still have to go.
    let forget = if renamed.is_some() || tags.is_some() || after.visibility != set.visibility {
        Some(forget_set_reads(&mut tx, &set).await?)
    } else {
        None
    };
    if renamed.is_some() {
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
    if tags.is_some() {
        audit_if_permission(
            &mut tx,
            caller,
            grant,
            "set.tags_changed",
            &set,
            Some(json!({ "tags": set.tags })),
            Some(json!({ "tags": after.tags })),
        )
        .await?;
    }
    if after.visibility == SetVisibility::Private && set.visibility != SetVisibility::Private {
        take_off_channels(&mut tx, caller, &set).await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    if let Some(keys) = forget {
        state.forget_cached(&keys);
    }
    drop(conn);
    opened(state, caller, id).await
}

/// A set staff hid leaves the channels that show it, and those that would go back to it after a set
/// schedule: everyone can open the set a channel shows (ADR 0017). Their owners are told.
async fn take_off_channels(conn: &mut PgConnection, caller: &Caller, set: &Set) -> ApiResult<()> {
    let mut left = channels::lock_using_set(&mut *conn, set.id)
        .await
        .map_err(db_error)?;
    for ch in &left {
        switch_active_set(&mut *conn, ch, None).await?;
        record_audit(
            &mut *conn,
            caller.account_id,
            Audit::new("channel.settings_changed", "channel", &ids::to_text(ch.id))
                .change(
                    Some(json!({ "active_set_id": ids::to_text(set.id) })),
                    Some(json!({
                        "active_set_id": null,
                        "reason": "set_hidden",
                        "via": permissions::SETS_VISIBILITY,
                    })),
                )
                .subject(Some(ch.account_id)),
        )
        .await?;
    }
    let showed = left.len();
    for id in cyex_tv_db::set_schedules::forget_set(&mut *conn, set.id)
        .await
        .map_err(db_error)?
    {
        if left.iter().all(|ch| ch.id != id)
            && let Some(ch) = channels::get(&mut *conn, id).await.map_err(db_error)?
        {
            left.push(ch);
        }
    }
    for (at, ch) in left.iter().enumerate() {
        if ch.account_id == caller.account_id {
            continue;
        }
        // Those after the ones that showed it have a schedule's set on until it is over.
        let reason = if at < showed {
            "set_hidden"
        } else {
            "set_hidden_later"
        };
        tell_active_set(&mut *conn, ch, Some(set), Some(reason)).await?;
    }
    Ok(())
}

/// Publishes `cache.forget` for the cached reads showing `set` (itself, the global set read for
/// the global set, and the channels showing it) and returns their keys, for the caller to drop
/// on its own instance after the commit.
pub(super) async fn forget_set_reads(conn: &mut PgConnection, set: &Set) -> ApiResult<Vec<String>> {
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
    count_set_edit(state, caller)?;
    let id = parse_id(id)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, id).await?;
    if set.kind == SetKind::Global {
        // Another global set than the active or a scheduled one (ADR 0045).
        let grant = edit_grant(state, &mut tx, caller, &set, EditorPermission::Sets).await?;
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
        edit_grant(state, &mut tx, caller, &set, EditorPermission::Sets).await?;
        return Err(conflict(
            "set_protected",
            "An event set can't be deleted on its own. Delete its event instead.",
        ));
    }
    let mut grant = delete_grant(state, &mut tx, caller, &set).await?;
    // The sets every account gets (its default set and its personal set) only go with
    // `sets.edit_any` or `sets.delete`, also when the owner holds it; a deleted personal set is made again, empty.
    let personal = set.kind == SetKind::Personal && !set.is_extra;
    if personal || set.is_default {
        if !staff_may(state, &mut tx, caller, &set, DELETE_SETS).await? {
            return Err(conflict(
                "set_protected",
                if personal {
                    "A personal set can't be deleted. Remove its emotes instead."
                } else {
                    "The default set can't be deleted. Remove its emotes or rename it instead."
                },
            ));
        }
        grant = Grant::Permission(permissions::SETS_EDIT_ANY);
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
    if set.kind == SetKind::Personal {
        // Chats showing its owner's emotes look them up again.
        let topics = set_topics(&mut tx, &set).await?;
        if !topics.is_empty() {
            outbox::publish(
                &mut tx,
                &outbox::NewEvent {
                    event_type: EventType::PersonalUpdated,
                    topics,
                    set_id: Some(set.id),
                    payload: json!({ "set_id": ids::to_text(set.id) }),
                },
            )
            .await
            .map_err(db_error)?;
        }
    }
    let deleted = sets::delete(&mut tx, id).await.map_err(db_error)?;
    let forget = forget_set_reads(&mut tx, &set).await?;
    if personal && let Some(owner) = set.owner_account_id {
        sets::ensure_personal(&mut tx, owner)
            .await
            .map_err(db_error)?;
    }
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.deleted",
        &set,
        Some(json!({ "name": set.name, "kind": set.kind, "default": set.is_default })),
        None,
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    state.forget_cached(&forget);
    Ok(deleted)
}
