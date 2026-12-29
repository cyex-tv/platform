use super::*;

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
    // Every topic is public: an event never names an emote public reads hide (ADR 0092), such as
    // a private one nobody has reviewed. Clients learn it when it is approved.
    if name.is_some() {
        let open = emotes::get(conn, emote_id)
            .await
            .map_err(db_error)?
            .is_some_and(|e| e.state.open(e.private));
        if !open {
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

/// An emote left a set because it was deleted or taken down (`emotes::remove_from_all_sets`): a
/// slot that only showed it as a theme's version (ADR 0063) shows its normal emote again.
pub(crate) async fn publish_emote_left(
    conn: &mut PgConnection,
    set: &Set,
    emote_id: Uuid,
    name: &str,
) -> ApiResult<()> {
    publish_member_event(
        &mut *conn,
        set,
        EventType::SetEmoteRemoved,
        emote_id,
        Some(name),
    )
    .await?;
    if let Some(back) = reads::member(&mut *conn, set.id, name)
        .await
        .map_err(db_error)?
    {
        publish_member_event(
            conn,
            set,
            EventType::SetEmoteAdded,
            back.emote_id,
            Some(name),
        )
        .await?;
    }
    Ok(())
}

/// `set.created` on the owner's `user:` topics, for listed sets only: an unlisted or private
/// set's ID is its secret, and every topic is public.
pub(super) async fn publish_set_created(conn: &mut PgConnection, set: &Set) -> ApiResult<()> {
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
pub(super) fn set_name(raw: &str) -> ApiResult<String> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > 100 || text::has_unsafe(name, false) {
        return Err(bad("bad_name", "Set names must be 1 to 100 characters."));
    }
    Ok(name.to_owned())
}

/// New emote names and names in a set (ADR 0071): 1 to 100 characters of the name rule
/// (`name_rules`), none of a script in `blocked` (switched off by staff, `name_settings`).
pub(crate) fn member_name<'a>(raw: &'a str, blocked: &[String]) -> ApiResult<&'a str> {
    crate::name_settings::check_name(raw, blocked)
}

pub(super) fn default_capacity(kind: SetKind) -> i32 {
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
/// `set` without a staff permission: a channel set the owner's `set_capacity_max` role limit (when
/// a role raises it) or the slots their subscribed time unlocked (ADR 0057), whichever is
/// more, and never less than it has now (staff may have raised it: lowering it
/// again stays allowed). A personal set's owner may not change it at all. The global set is staff-only anyway.
/// `set_full` with the set's capacity and what it holds. A personal set whose owner lost a role
/// may hold more than its capacity: `current` then says so (ADR 0038).
pub(crate) fn set_full(capacity: i32, held: i64) -> ApiError {
    let capacity = u64::try_from(capacity).unwrap_or(0);
    let held = u64::try_from(held).unwrap_or(0).max(capacity);
    ApiError::limit("set_full", "The set is full.", capacity, held)
}

pub(crate) async fn user_capacity_max(state: &AppState, conn: &mut PgConnection, set: &Set) -> u32 {
    let current = u32::try_from(set.capacity).unwrap_or(0);
    let limit = match (set.kind, set.owner_account_id) {
        (SetKind::Channel, Some(owner)) => {
            let role = state
                .limits
                .load_on(&mut *conn, owner)
                .await
                .get(AccountLimit::SetCapacityMax);
            let role = crate::emote_slots::granted(i32::try_from(role).unwrap_or(i32::MAX));
            let role = u32::try_from(role).unwrap_or(0);
            role.max(unlocked_slots(conn, owner).await)
        }
        // A personal set's number is read from its owner's roles or a staff override; its owner
        // can't pick one (ADR 0038), so it is what the set has.
        (SetKind::Personal, _) => current,
        (kind, _) => u32::try_from(default_capacity(kind)).unwrap_or(1),
    };
    limit.max(current)
}

/// The slots `owner`'s subscribed time unlocked (ADR 0057; the default base when it can't be read).
pub(super) async fn unlocked_slots(conn: &mut PgConnection, owner: Uuid) -> u32 {
    let slots = cyex_tv_db::set_slots::standing(conn, owner)
        .await
        .map_or(cyex_tv_db::set_slots::Rules::DEFAULTS.base, |s| {
            s.unlocked()
        });
    u32::try_from(slots).unwrap_or(0)
}

/// Refuses one more channel set for an `owner` with [`sets::CHANNEL_SETS_MAX`] (`limit_reached`).
/// Holds the account's row until the transaction ends.
pub(super) async fn room_for_a_set(conn: &mut PgConnection, owner: Uuid) -> ApiResult<()> {
    let has = sets::count_channel_sets(conn, owner)
        .await
        .map_err(db_error)?;
    let max = sets::CHANNEL_SETS_MAX;
    if has < max {
        return Ok(());
    }
    Err(ApiError::limit(
        "limit_reached",
        format!("An account can have up to {max} channel sets. Delete one to make another."),
        max.unsigned_abs(),
        has.unsigned_abs(),
    ))
}

/// Counts a change to a set (made, changed or deleted) or to its emotes (added, renamed, removed;
/// a restore counts as several) against the caller's `set_edits` limit: each writes to the audit
/// log, and drops the set's reads or tells every chat showing it. Apps and tokens count apart from
/// the website, so they can't use up the person's own.
pub(crate) fn count_set_edit(state: &AppState, caller: &Caller) -> ApiResult<()> {
    limited_as(
        state,
        AccountLimit::SetEdits,
        &caller.quota_key(),
        caller.account_id,
        "You've changed a lot in your sets in a short time. Try again in a minute.",
    )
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
        state,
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
    let owner_max = user_capacity_max(state, &mut conn, &set).await;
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
    let staff = set.kind == SetKind::Global
        || ((caller.owner || set.owner_account_id != Some(caller.account_id))
            && holds_any(&mut conn, caller, CAPACITY_SETS).await?
            && match set.owner_account_id {
                Some(owner) => staff_reach(state, &mut conn, caller, owner).await?,
                None => true,
            });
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
            Some(unlocked_slots(&mut conn, owner).await)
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
pub(crate) fn dotted(n: u32) -> String {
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
