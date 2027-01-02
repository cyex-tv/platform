use super::*;

/// How the caller may pick a channel's active set (ADR 0048).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChannelPicker {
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
pub(super) async fn channel_picker(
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
pub(super) const INVALID_ACTIVE_SET: &str = "The active set must be a channel set of the channel's owner, or of an account whose sets you manage.";

/// May the caller, picking as `picker`, make `set` the active set of a channel of `owner`
/// (ADR 0048)? Only channel sets. One of the owner's: the owner, an editor whose grant covers it,
/// or staff (when they may open it). Another account's: that account itself, or its account
/// editor with `sets` whose grant covers it; staff pick the owner's only, not their own either. A
/// set staff hid (ADR 0017) is for staff who see hidden sets only, whoever owns it: everyone can
/// open the set a channel shows.
pub(super) async fn may_activate(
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
        match picker {
            ChannelPicker::Owner => {}
            ChannelPicker::Editor => {
                if !cyex_tv_db::editors::covers_set(conn, owner, caller.account_id, set.id)
                    .await
                    .map_err(db_error)?
                {
                    return Err(access());
                }
            }
            ChannelPicker::Staff => {
                if !may_view(conn, Some(caller), set).await? {
                    return Err(not_found());
                }
            }
        }
    } else if picker == ChannelPicker::Staff {
        return Err(bad("invalid_active_set", INVALID_ACTIVE_SET));
    } else if set_owner != caller.account_id
        && !has_flag_on_set(
            conn,
            set_owner,
            caller.account_id,
            EditorPermission::Sets,
            set.id,
        )
        .await?
    {
        if has_flag(conn, set_owner, caller.account_id, EditorPermission::Sets).await? {
            return Err(access());
        }
        return Err(bad("invalid_active_set", INVALID_ACTIVE_SET));
    }
    // Held until the pick is made: staff who hide the set meanwhile find it on the channel.
    let visibility = sets::hold_visibility(conn, set.id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if visibility == SetVisibility::Private && !holds_any(conn, caller, HIDDEN_SETS).await? {
        return Err(forbidden(
            "Staff hid this set, so it can't be a channel's active set.",
        ));
    }
    Ok(())
}

/// Makes `set_id` the channel's active set and tells clients (`channel.active_set_changed` on the
/// channel's topic). The one path a hand pick and a set schedule (ADR 0065) take.
pub(crate) async fn switch_active_set(
    conn: &mut PgConnection,
    ch: &channels::Channel,
    set_id: Option<Uuid>,
) -> ApiResult<channels::Channel> {
    let updated = channels::set_active_set(&mut *conn, ch.id, set_id)
        .await
        .map_err(db_error)?;
    outbox::publish(
        conn,
        &outbox::NewEvent {
            event_type: EventType::ChannelActiveSetChanged,
            topics: vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)],
            set_id,
            payload: json!({ "set_id": set_id.map(ids::to_text) }),
        },
    )
    .await
    .map_err(db_error)?;
    Ok(updated)
}

/// Tells a channel's owner that staff changed the set it shows (`channel.active_set_changed`): to
/// `set`, or to none, with a `reason` when it isn't a pick.
pub(super) async fn tell_active_set(
    conn: &mut PgConnection,
    ch: &channels::Channel,
    set: Option<&Set>,
    reason: Option<&str>,
) -> ApiResult<()> {
    crate::account::notify(
        conn,
        ch.account_id,
        "channel.active_set_changed",
        &json!({
            "platform": ch.platform,
            "channel_id": ch.platform_channel_id,
            "login": ch.login,
            "set_id": set.map(|s| ids::to_text(s.id)),
            "set_name": set.map(|s| &s.name),
            "reason": reason,
        }),
    )
    .await
}

/// The channel's owner, or the owner's account editors (audited): picking the active set needs
/// `sets` or `channels`, the other settings need `channels` (ADR 0014, amendment 2026/11/22).
/// Activating a scheduled or seasonal set by hand is a pick like any other: `sets` (owner,
/// 2026/12/22), or `channels` as before; changing set schedules is `schedules` (amendment
/// 2026/12/22, `set_schedules`).
/// Staff with `channels.manage_any` may pick the active set too, among the owner's channel sets,
/// audited (ADR 0048); the owner is told. For the others the active set is a channel set of the
/// owner (one an editor's grant covers), or of an account whose sets the caller manages: their own,
/// or one they edit with `sets` covering it (ADR 0048). An empty `activeSetId` clears it.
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
    // Serialize picks with new connections and lock sibling channels in a stable order.
    let ch = if input.active_set_id.is_some() || input.separate_sets.is_some() {
        sqlx::query("SELECT id FROM accounts WHERE id=$1 FOR NO KEY UPDATE")
            .bind(ch.account_id)
            .execute(&mut *tx)
            .await
            .map_err(sqlx_error)?;
        sqlx::query("SELECT id FROM channels WHERE account_id=$1 ORDER BY id FOR NO KEY UPDATE")
            .bind(ch.account_id)
            .execute(&mut *tx)
            .await
            .map_err(sqlx_error)?;
        channels::get(&mut tx, ch.id)
            .await
            .map_err(db_error)?
            .filter(|locked| locked.account_id == ch.account_id)
            .ok_or_else(not_found)?
    } else {
        ch
    };
    let by_other = ch.account_id != caller.account_id;
    if let Some(separate) = input.separate_sets {
        if by_other {
            return Err(forbidden(
                "Only the channel owner can change how sets are shared.",
            ));
        }
        if !separate && input.active_set_id.is_none() {
            return Err(bad(
                "invalid_active_set",
                "Choose which set to use on all platforms.",
            ));
        }
        sqlx::query("UPDATE channels SET separate_sets=$2, updated_at=now() WHERE account_id=$1 AND separate_sets<>$2")
            .bind(ch.account_id).bind(separate).execute(&mut *tx).await.map_err(sqlx_error)?;
    }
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
        if (input.allow_personal_emotes.is_some() || input.modifiers.is_some()) && !channels {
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
    updated.separate_sets = input.separate_sets.unwrap_or(ch.separate_sets);
    if let Some(raw) = input.active_set_id.as_deref() {
        let set = if raw.trim().is_empty() {
            None
        } else {
            let set = load_set(&mut tx, parse_id(raw)?).await?;
            let picker = picker.unwrap_or(ChannelPicker::Owner);
            may_activate(&mut tx, caller, picker, ch.account_id, &set).await?;
            Some(set)
        };
        let set_id = set.as_ref().map(|s| s.id);
        if !updated.separate_sets {
            for peer in channels::list_for_account(&mut tx, ch.account_id)
                .await
                .map_err(db_error)?
            {
                if peer.id == ch.id {
                    continue;
                }
                if peer.active_set_id != set_id {
                    switch_active_set(&mut tx, &peer, set_id).await?;
                    if by_staff {
                        tell_active_set(&mut tx, &peer, set.as_ref(), None).await?;
                    }
                    record_audit(&mut tx,caller.account_id,
                        Audit::new("channel.settings_changed","channel",&ids::to_text(peer.id))
                            .change(Some(json!({"active_set_id":peer.active_set_id.map(ids::to_text)})),
                            Some(json!({"active_set_id":set_id.map(ids::to_text),"shared":true,"via":if by_staff {Some(permissions::CHANNELS_MANAGE_ANY)} else {None}})))
                            .subject(Some(ch.account_id))).await?;
                }
                crate::set_schedules::hand_pick(&mut tx, peer.id, set_id).await?;
            }
        }
        if set_id != ch.active_set_id {
            updated = switch_active_set(&mut tx, &ch, set_id).await?;
            if by_staff {
                tell_active_set(&mut tx, &ch, set.as_ref(), None).await?;
            }
        }
        if set_id != ch.active_set_id || !updated.separate_sets {
            // A hand pick wins over a running set schedule until its next start (ADR 0065).
            crate::set_schedules::hand_pick(&mut tx, ch.id, set_id).await?;
        }
    }
    if let Some(allow) = input
        .allow_personal_emotes
        .filter(|a| *a != ch.allow_personal_emotes)
    {
        updated = channels::set_allow_personal_emotes(&mut tx, ch.id, allow)
            .await
            .map_err(db_error)?;
    }
    if let Some(mode) = input.modifiers.filter(|m| *m != ch.modifiers) {
        updated = channels::set_modifiers(&mut tx, ch.id, mode)
            .await
            .map_err(db_error)?;
    }
    // Settings clients aren't told about by an event: the cached channel read is dropped.
    let settings_changed = updated.separate_sets != ch.separate_sets
        || updated.allow_personal_emotes != ch.allow_personal_emotes
        || updated.modifiers != ch.modifiers;
    let forget = if settings_changed {
        let keys = if updated.separate_sets != ch.separate_sets {
            channels::list_for_account(&mut tx, ch.account_id)
                .await
                .map_err(db_error)?
                .into_iter()
                .map(|c| outbox::channel_topic(c.platform, &c.platform_channel_id))
                .collect()
        } else {
            vec![outbox::channel_topic(ch.platform, &ch.platform_channel_id)]
        };
        outbox::publish_cache_forget(&mut tx, &keys)
            .await
            .map_err(db_error)?;
        Some(keys)
    } else {
        None
    };
    // Every change is audited, the owner's own too, for their activity feed. Staff rows are marked
    // with their permission, which the feed leaves out. Sending what is set already changes nothing.
    if updated.active_set_id != ch.active_set_id || settings_changed {
        let mut after = json!({
            "active_set_id": updated.active_set_id.map(ids::to_text),
            "separate_sets": updated.separate_sets,
            "allow_personal_emotes": updated.allow_personal_emotes,
            "modifiers": updated.modifiers,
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
                        "separate_sets": ch.separate_sets,
                        "allow_personal_emotes": ch.allow_personal_emotes,
                        "modifiers": ch.modifiers,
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
    if let Some(keys) = forget {
        state.forget_cached(&keys);
    }
    views::channel(&mut conn, &updated)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// Whether a channel reads as absent for the caller, as `channel` answers it: its account is
/// deleted, or blocked and the caller isn't staff (ADR 0017, amendment 2026/12/25).
async fn absent(
    conn: &mut PgConnection,
    caller: &Caller,
    ch: &channels::Channel,
) -> ApiResult<bool> {
    let hidden = accounts::hidden_among(&mut *conn, &[ch.account_id])
        .await
        .map_err(db_error)?;
    Ok(match hidden.get(&ch.account_id) {
        None => false,
        Some(accounts::Hidden::Deleted) => true,
        Some(accounts::Hidden::Blocked) => !sees_blocked(conn, Some(caller)).await?,
    })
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
    use cyex_tv_shared::model::{ChannelEditableSets, EditableSet};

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
    if absent(&mut conn, caller, &ch).await? {
        return Ok(None);
    }
    let Some(channel) = views::channel(&mut conn, &ch).await.map_err(db_error)? else {
        return Ok(None);
    };

    let rows = sets_to_check(&mut conn, &ch).await?;
    let (editable, access, role) = editable_among(state, &mut conn, caller, &ch, rows).await?;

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

/// The sets an emote change for the channel can go to: its account's, then the active one when
/// another account owns it.
async fn sets_to_check(
    conn: &mut PgConnection,
    ch: &channels::Channel,
) -> ApiResult<Vec<sets::Set>> {
    let mut rows = sets::list_for_owner(&mut *conn, ch.account_id)
        .await
        .map_err(db_error)?;
    rows.retain(|s| !matches!(s.kind, SetKind::Global | SetKind::Event));
    rows.truncate(CHANNEL_EDITABLE_SETS_MAX);
    // The channel may show another account's set (ADR 0048): it is checked like the rest, so
    // `canEditActiveSet` answers for it too.
    if let Some(active) = ch.active_set_id
        && !rows.iter().any(|s| s.id == active)
        && let Some(set) = sets::get(&mut *conn, active).await.map_err(db_error)?
        && set.owner_account_id != Some(ch.account_id)
    {
        rows.push(set);
    }
    Ok(rows)
}

/// The sets of `rows` whose emotes `who` may change, how they may, and their role on the channel.
/// The rule is `edit_grant_entries`'s, read once for all of the channel account's sets.
async fn editable_among(
    state: &AppState,
    conn: &mut PgConnection,
    who: &Caller,
    ch: &channels::Channel,
    rows: Vec<sets::Set>,
) -> ApiResult<(
    Vec<sets::Set>,
    Vec<cyex_tv_shared::model::SetAccess>,
    Option<cyex_tv_shared::model::ChannelRole>,
)> {
    use cyex_tv_shared::model::{ChannelRole, SetAccess};

    let own: Vec<Uuid> = rows
        .iter()
        .filter(|s| s.owner_account_id == Some(ch.account_id))
        .map(|s| s.id)
        .collect();
    let held: HashMap<Uuid, cyex_tv_db::editors::SetAccess> =
        cyex_tv_db::editors::set_access(&mut *conn, who.account_id, &own)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|a| (a.set_id, a))
            .collect();
    let staff = holds_any(
        &mut *conn,
        who,
        &[permissions::SETS_EDIT_ANY, permissions::SETS_EDIT_ENTRIES],
    )
    .await?
        && staff_reach(state, &mut *conn, who, ch.account_id).await?;
    let mut editable = Vec::new();
    let mut access = Vec::new();
    for set in rows {
        let how = if set.owner_account_id == Some(ch.account_id) {
            let held = held.get(&set.id);
            if set.owner_account_id == Some(who.account_id) {
                Some(SetAccess::Owner)
            } else if held.is_some_and(|a| a.edits_emotes) {
                Some(SetAccess::AccountEditor)
            } else if held.is_some_and(|a| a.direct) {
                Some(SetAccess::SetEditor)
            } else {
                staff.then_some(SetAccess::Staff)
            }
        } else {
            // The active set of another account, one at most.
            match edit_grant_entries(state, &mut *conn, who, &set, EditorPermission::Emotes).await {
                Ok(Grant::Owner) => Some(SetAccess::Owner),
                Ok(Grant::AccountEditor(_)) => Some(SetAccess::AccountEditor),
                Ok(Grant::Editor) => Some(SetAccess::SetEditor),
                Ok(Grant::Permission(_)) => Some(SetAccess::Staff),
                Err(err)
                    if matches!(
                        err.status,
                        axum::http::StatusCode::FORBIDDEN | axum::http::StatusCode::NOT_FOUND
                    ) =>
                {
                    None
                }
                Err(err) => return Err(err),
            }
        };
        if let Some(how) = how {
            access.push(how);
            editable.push(set);
        }
    }

    let role = if ch.account_id == who.account_id {
        Some(ChannelRole::Owner)
    } else if cyex_tv_db::editors::get(&mut *conn, ch.account_id, who.account_id)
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
    Ok((editable, access, role))
}

/// Whether the person behind `user_id` on `platform` may change emotes for a channel (ADR 0090):
/// the check `addSetEmote` would make for them, without staff permissions. Only for someone who
/// edits emotes there themselves (`forbidden` otherwise), and only about the sets they edit, so
/// nobody learns of a set they couldn't change. `None` when the channel is unknown or hidden.
pub async fn channel_edit_access(
    state: &AppState,
    caller: &Caller,
    platform: Platform,
    id: &str,
    user_id: &str,
) -> ApiResult<Option<cyex_tv_shared::model::ChannelEditAccess>> {
    use cyex_tv_shared::model::ChannelEditAccess;

    let (id, user_id) = (id.trim(), user_id.trim());
    if [id, user_id].iter().any(|v| v.is_empty() || v.len() > 64) {
        return Err(bad(
            "bad_channel",
            "Provide the channel ID and the user’s ID on that platform (up to 64 characters each).",
        ));
    }
    let mut conn = conn(state).await?;
    let Some(ch) = channels::find(&mut conn, platform, id)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    if absent(&mut conn, caller, &ch).await? {
        return Ok(None);
    }
    let rows = sets_to_check(&mut conn, &ch).await?;
    let (mine, _, role) = editable_among(state, &mut conn, caller, &ch, rows).await?;
    // The owner may ask before they have a set.
    if role.is_none() || (mine.is_empty() && ch.account_id != caller.account_id) {
        return Err(forbidden(
            "Only the channel’s owner and editors who can change its emotes can check this.",
        ));
    }

    let nobody = ChannelEditAccess {
        role: None,
        can_edit_active_set: false,
        set_ids: Vec::new(),
    };
    let Some(identity) = accounts::find_identity(&mut conn, platform, user_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(Some(nobody));
    };
    // A blocked or deleted account can't sign in, so it can't edit either.
    if accounts::get(&mut conn, identity.account_id)
        .await
        .map_err(db_error)?
        .is_none_or(|a| a.deleted_at.is_some() || a.blocked_at.is_some())
    {
        return Ok(Some(nobody));
    }
    // They are checked as an app acting for them would be, so staff grants never count.
    let them = Caller {
        account_id: identity.account_id,
        owner: false,
        token_hash: [0; 32],
        kind: cyex_tv_db::sessions::SessionKind::App,
        via: cyex_tv_auth::Via::Bearer,
        app_client: Some(String::new()),
        app_scopes: Vec::new(),
        only_scopes: false,
        issued_token: None,
        uploads_stopped: false,
    };
    let (theirs, _, role) = editable_among(state, &mut conn, &them, &ch, mine).await?;
    Ok(Some(ChannelEditAccess {
        role,
        can_edit_active_set: theirs.iter().any(|s| Some(s.id) == ch.active_set_id),
        set_ids: theirs.iter().map(|s| ids::to_text(s.id)).collect(),
    }))
}

/// Accounts one `channelActivatableSets` answer lists besides the channel owner and the caller,
/// at most; each group holds at most [`CHANNEL_EDITABLE_SETS_MAX`] sets.
pub const ACTIVATABLE_EDITED_ACCOUNTS_MAX: usize = 50;

/// The sets the caller may make the active set of a channel (ADR 0048), grouped by owner: the
/// channel owner's, the caller's own (when they are not the owner), then the accounts they edit
/// with `sets`, by display name. The same rules as `updateChannelSettings`: channel sets only, none
/// that staff hid (but for staff who see them), editors' grants limit the sets, staff with
/// `channels.manage_any` see the owner's sets and nobody else's. Empty when the caller may not
/// pick the channel's active set, the channel is unknown or its account is hidden.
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
    if absent(&mut conn, caller, &ch).await? {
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
            // Staff pick among the owner's sets only.
            picker != ChannelPicker::Staff
                && g.account_id != owner
                && g.account_id != me
                && g.permissions
                    .iter()
                    .any(|p| EditorPermission::parse(p) == Some(EditorPermission::Sets))
        })
        .map(|g| g.account_id)
        .collect();

    // Every channel set of the accounts that may have a group, by owner, oldest first.
    let mut accounts = vec![owner];
    if me != owner && picker != ChannelPicker::Staff {
        accounts.push(me);
    }
    accounts.extend(edited.iter().copied());
    let mut by_owner: HashMap<Uuid, Vec<Set>> = HashMap::new();
    let sees_hidden = holds_any(&mut conn, caller, HIDDEN_SETS).await?;
    for set in sets::list_for_owners(&mut conn, &accounts)
        .await
        .map_err(db_error)?
    {
        if set.kind == SetKind::Channel
            && (sees_hidden || set.visibility != SetVisibility::Private)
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
        ChannelPicker::Editor => owned.retain(|s| covers(owner, s.id)),
        ChannelPicker::Owner | ChannelPicker::Staff => {}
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
