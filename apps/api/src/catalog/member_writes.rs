use super::*;

pub async fn add_set_emote(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    emote_id: &str,
    input: &AddSetEmote,
) -> ApiResult<SetEmote> {
    count_set_edit(state, caller)?;
    let set_id = parse_id(set_id)?;
    let emote_id = parse_id(emote_id)?;
    let blocked = if input.name.is_some() || input.keep_as.is_some() {
        crate::name_settings::blocked_now(state).await?
    } else {
        Vec::new()
    };
    let alias = input
        .name
        .as_deref()
        .map(|n| member_name(n, &blocked))
        .transpose()?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    let grant = edit_grant_entries(state, &mut tx, caller, &set, EditorPermission::Emotes).await?;

    check_add(&mut tx, caller, &set, grant, emote_id).await?;
    // Both writes and their events share the outer transaction. The slot helpers
    // lock the set and check the exact (name, id) before touching the old member.
    if let Some(expected) = input.replace_emote_id.as_deref() {
        let old = parse_id(expected)?;
        let name = alias.ok_or_else(|| conflict("bad_name", "Choose the name to replace."))?;
        if old == emote_id {
            return Err(db_error(DbError::AlreadyInSet));
        }
        let keep = input
            .keep_as
            .as_deref()
            .map(|n| member_name(n, &blocked))
            .transpose()?;
        let changed = if let Some(next) = keep {
            if next == name {
                return Err(db_error(DbError::NameTaken));
            }
            sets::update_member(&mut tx, set_id, old, Some(name), next).await
        } else {
            sets::remove_member(&mut tx, set_id, old, Some(name)).await
        };
        changed.map_err(|err| match err {
            DbError::NotFound => conflict(
                "slot_changed",
                "That name changed. Check the set and try again.",
            ),
            other => db_error(other),
        })?;
        let (event, action) = if keep.is_some() {
            (EventType::SetEmoteRenamed, "set.emote_updated")
        } else {
            (EventType::SetEmoteRemoved, "set.emote_removed")
        };
        history::log(
            &mut tx,
            caller,
            set_id,
            if keep.is_some() { "renamed" } else { "removed" },
            name,
            keep,
        )
        .await?;
        publish_member_event(&mut tx, &set, event, old, Some(keep.unwrap_or(name))).await?;
        audit_if_permission(
            &mut tx,
            caller,
            grant,
            action,
            &set,
            Some(json!({ "emote_id": ids::to_text(old), "name": name })),
            keep.map(|next| json!({ "emote_id": ids::to_text(old), "name": next })),
        )
        .await?;
    } else if input.keep_as.is_some() {
        return Err(conflict("bad_name", "Choose the emote to rename."));
    }
    // A version of the theme that is on (ADR 0063): the set keeps the original as its normal
    // emote, under the original's name, and shows the version in its slot.
    let version = themes::as_version(&mut tx, &set, emote_id).await?;
    let named = |v: &themes::AsVersion| {
        // Clients that always send the emote's own name don't mean another name by it.
        alias.filter(|a| *a != v.version_name || v.slots.iter().any(|s| s == a))
    };
    if let Some(v) = &version
        && let Some(slot) = match named(v) {
            Some(a) => v.slots.iter().find(|s| *s == a),
            None => v.slots.first(),
        }
    {
        // The original is in the set already: only its look in this theme changes, unless it has
        // that look already.
        let slot = slot.clone();
        let shown = reads::member(&mut tx, set_id, &slot)
            .await
            .map_err(db_error)?;
        if shown.is_none_or(|m| m.emote_id != emote_id) {
            themes::pick_active(&mut tx, caller, &set, v, &slot, emote_id).await?;
            audit_if_permission(
                &mut tx,
                caller,
                grant,
                "set.theme_picked",
                &set,
                None,
                Some(json!({
                    "theme": v.theme.name,
                    "name": slot,
                    "emote_id": ids::to_text(emote_id),
                })),
            )
            .await?;
        }
        tx.commit().await.map_err(sqlx_error)?;
        return views::member(&mut conn, set_id, &slot, &state.cdn_url)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found);
    }
    let (new_id, new_name) = match &version {
        Some(v) => (v.original, Some(named(v).unwrap_or(&v.original_name))),
        None => (emote_id, alias),
    };
    let added = sets::add_member(
        &mut tx,
        set_id,
        NewMember {
            emote_id: new_id,
            name: new_name,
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
    history::log(&mut tx, caller, set_id, "added", &member.name, None).await?;
    publish_member_event(
        &mut tx,
        &set,
        EventType::SetEmoteAdded,
        new_id,
        Some(&member.name),
    )
    .await?;
    if let Some(v) = &version {
        themes::pick_active(&mut tx, caller, &set, v, &member.name, emote_id).await?;
    }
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

    views::member(&mut conn, set_id, &member.name, &state.cdn_url)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// Renames one slot of an emote in a set. `slot` is the slot's name now; without it the emote's
/// only slot in the set (`member_ambiguous` if it has several, ADR 0071). `input.zero_width` is
/// ignored: zero-width is the emote's own flag (ADR 0071, addendum). A call without a name, or with
/// the one the slot has, writes nothing, tells nobody and answers with the slot as it is.
pub async fn update_set_emote(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    emote_id: &str,
    slot: Option<&str>,
    input: &UpdateSetEmote,
) -> ApiResult<SetEmote> {
    count_set_edit(state, caller)?;
    let set_id = parse_id(set_id)?;
    let emote_id = parse_id(emote_id)?;
    let blocked = match input.name {
        Some(_) => crate::name_settings::blocked_now(state).await?,
        None => Vec::new(),
    };
    let name = input
        .name
        .as_deref()
        .map(|n| member_name(n, &blocked))
        .transpose()?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    let grant = edit_grant_entries(state, &mut tx, caller, &set, EditorPermission::Emotes).await?;
    let current = sets::slot_name(&mut tx, set_id, emote_id, slot)
        .await
        .map_err(db_error)?;
    let Some(name) = name.filter(|n| *n != current) else {
        tx.commit().await.map_err(sqlx_error)?;
        return views::member(&mut conn, set_id, &current, &state.cdn_url)
            .await
            .map_err(db_error)?
            .ok_or_else(not_found);
    };
    let previous = reads::member(&mut tx, set_id, &current)
        .await
        .map_err(db_error)?;
    let member = sets::update_member(&mut tx, set_id, emote_id, Some(&current), name)
        .await
        .map_err(db_error)?;
    history::log(
        &mut tx,
        caller,
        set_id,
        "renamed",
        &current,
        Some(&member.name),
    )
    .await?;
    publish_member_event(
        &mut tx,
        &set,
        EventType::SetEmoteRenamed,
        member.emote_id,
        Some(&member.name),
    )
    .await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.emote_updated",
        &set,
        previous.map(|p| json!({ "emote_id": ids::to_text(emote_id), "name": p.name })),
        Some(json!({ "emote_id": ids::to_text(emote_id), "name": member.name })),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    views::member(&mut conn, set_id, &member.name, &state.cdn_url)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// Takes one slot of an emote out of a set: `slot` names it, else the emote's only slot there
/// (`member_ambiguous` if it has several, ADR 0071). False when there was no such slot.
pub async fn remove_set_emote(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    emote_id: &str,
    slot: Option<&str>,
) -> ApiResult<bool> {
    count_set_edit(state, caller)?;
    let set_id = parse_id(set_id)?;
    let emote_id = parse_id(emote_id)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    let grant = edit_grant_entries(state, &mut tx, caller, &set, EditorPermission::Emotes).await?;
    let member = match sets::remove_member(&mut tx, set_id, emote_id, slot).await {
        Ok(member) => member,
        Err(DbError::NotFound) => return Ok(false),
        Err(err) => return Err(db_error(err)),
    };
    history::log(&mut tx, caller, set_id, "removed", &member.name, None).await?;
    publish_member_event(
        &mut tx,
        &set,
        EventType::SetEmoteRemoved,
        member.emote_id,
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

/// False when they were an editor already. Always audited: it grants access. On the website only,
/// as adding an account editor (`editors::website_only`), at most `editors::MAX_PER_SET` per set.
pub async fn add_set_editor(
    state: &AppState,
    caller: &Caller,
    set_id: &str,
    account_id: &str,
) -> ApiResult<bool> {
    crate::editors::website_only(caller)?;
    let set_id = parse_id(set_id)?;
    let account_id = parse_id(account_id)?;
    crate::editors::rate_limited(state, caller)?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, set_id).await?;
    if matches!(set.kind, SetKind::Global | SetKind::Event) {
        return Err(db_error(DbError::InvalidSetKind));
    }
    // An editor who is being removed can't add one meanwhile, and two at once can't pass the limit.
    if let Some(owner) = set.owner_account_id {
        cyex_tv_db::editors::lock_owner(&mut tx, owner)
            .await
            .map_err(db_error)?;
    }
    let grant = owner_grant(state, &mut tx, caller, &set, EditorPermission::Editors).await?;
    // A grant stays when the staff member's permission goes.
    if matches!(grant, Grant::Permission(_)) {
        return Err(forbidden(
            "Only the set's owner and their account editors can add editors to it.",
        ));
    }
    // A set editor can change emotes, so granting one needs `emotes` as well.
    if let (Grant::AccountEditor(_), Some(owner)) = (grant, set.owner_account_id)
        && !has_flag(&mut tx, owner, caller.account_id, EditorPermission::Emotes).await?
    {
        return Err(forbidden("You can only grant permissions you hold."));
    }
    // An account editor has this access already, for as long as the owner keeps them.
    if matches!(grant, Grant::AccountEditor(_)) && account_id == caller.account_id {
        return Err(bad(
            "own_account",
            "You can edit this set already, as an editor of its owner's account.",
        ));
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
        let max = cyex_tv_db::editors::MAX_PER_SET;
        if cyex_tv_db::editors::count_of_set(&mut tx, set_id)
            .await
            .map_err(db_error)?
            > max
        {
            return Err(ApiError::limit(
                "too_many_editors",
                "A set can have up to 50 editors. Remove one before adding another.",
                max.unsigned_abs(),
                max.unsigned_abs(),
            ));
        }
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("set.editor_added", "set", &ids::to_text(set_id))
                .change(None, Some(json!({ "account_id": ids::to_text(target.id) })))
                .subject(set.owner_account_id),
        )
        .await?;
        if let Some(owner) = set.owner_account_id {
            notify_set_editor(&mut tx, caller, &set, owner, target.id).await?;
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(added)
}

/// Tells the set's owner and its new editor, each unless they did it themselves.
async fn notify_set_editor(
    conn: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    owner: Uuid,
    editor: Uuid,
) -> ApiResult<()> {
    let names = reads::summaries(&mut *conn, &[owner, editor, caller.account_id])
        .await
        .map_err(db_error)?;
    let name = |id: Uuid| names.get(&id).map(|s| s.display_name.clone());
    for (to, role) in [(editor, "editor"), (owner, "owner")] {
        if to == caller.account_id {
            continue;
        }
        crate::account::notify(
            &mut *conn,
            to,
            "set.editor_added",
            &json!({
                "role": role,
                "set_id": ids::to_text(set.id),
                "set_name": set.name,
                "owner_id": ids::to_text(owner),
                "owner_name": name(owner),
                "editor_id": ids::to_text(editor),
                "editor_name": name(editor),
                "actor_id": ids::to_text(caller.account_id),
                "actor_name": name(caller.account_id),
            }),
        )
        .await?;
    }
    Ok(())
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
        owner_grant(state, &mut tx, caller, &set, EditorPermission::Editors).await?;
    }
    let removed = sets::remove_editor(&mut tx, set_id, account_id)
        .await
        .map_err(db_error)?;
    if removed {
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("set.editor_removed", "set", &ids::to_text(set_id))
                .change(
                    Some(json!({ "account_id": ids::to_text(account_id) })),
                    None,
                )
                .subject(set.owner_account_id),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(removed)
}

pub(super) async fn check_add(
    tx: &mut PgConnection,
    caller: &Caller,
    set: &Set,
    grant: Grant,
    emote_id: Uuid,
) -> ApiResult<()> {
    let emote = emotes::get(&mut *tx, emote_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| db_error(DbError::EmoteUnavailable))?;
    // An emote of an account whose deletion is pending is hidden with it (ADR 0019).
    if emote.owner_account_id != Some(caller.account_id)
        && crate::moderation::owner_hidden(&mut *tx, emote.owner_account_id).await?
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
    Ok(())
}
