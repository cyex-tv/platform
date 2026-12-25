use super::*;
use cyex_tv_db::accounts::Hidden;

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
        removed_names: Vec::new(),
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
    // Each touched emote once, in the order first touched; the kinds of change each slot had
    // (by emote and name, ADR 0071); rows from before slots had names apply to every slot of
    // their emote. Every name a change row mentions may have left the set.
    let mut touched: Vec<Uuid> = Vec::new();
    let mut slot_kinds: HashMap<(Uuid, String), HashSet<String>> = HashMap::new();
    let mut emote_kinds: HashMap<Uuid, HashSet<String>> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    for change in changes {
        let Some(emote) = change.emote_id else {
            continue;
        };
        if !touched.contains(&emote) {
            touched.push(emote);
        }
        for name in [&change.name, &change.old_name].into_iter().flatten() {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        match change.name {
            Some(name) => {
                // A rename carries the slot's earlier changes over to its new name, so a slot
                // added and then renamed still reads as added.
                let earlier = change
                    .old_name
                    .as_ref()
                    .filter(|old| **old != name)
                    .and_then(|old| slot_kinds.remove(&(emote, old.clone())));
                let kinds = slot_kinds.entry((emote, name)).or_default();
                kinds.extend(earlier.into_iter().flatten());
                kinds.insert(change.kind)
            }
            None => emote_kinds.entry(emote).or_default().insert(change.kind),
        };
    }
    let present = views::set_members_among(&mut tx, &set, &viewer, &state.cdn_url, &touched)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    let mut still: HashSet<Uuid> = HashSet::new();
    let mut still_names: HashSet<String> = HashSet::new();
    for member in present {
        let Some(emote) = ids::from_text(&member.emote.id) else {
            continue;
        };
        still.insert(emote);
        still_names.insert(member.name.clone());
        let slot = slot_kinds.get(&(emote, member.name.clone()));
        let all = emote_kinds.get(&emote);
        let has =
            |k: &str| slot.is_some_and(|h| h.contains(k)) || all.is_some_and(|h| h.contains(k));
        if slot.is_none() && all.is_none() {
            // Another slot of a touched emote: unchanged.
            continue;
        }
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
    answer.removed_names = names
        .into_iter()
        .filter(|n| !still_names.contains(n))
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
    // everyone but staff. So are a blocked account's, unless someone else's channel shows them.
    if let Some(owner) = set.owner_account_id {
        let hidden = accounts::hidden_among(conn, &[owner])
            .await
            .map_err(db_error)?;
        match hidden.get(&owner) {
            Some(Hidden::Deleted) => {
                return match caller {
                    Some(c) => holds_any(conn, c, HIDDEN_SETS).await,
                    None => Ok(false),
                };
            }
            Some(Hidden::Blocked) => {
                let shown = !sets::active_on_live(conn, &[set.id])
                    .await
                    .map_err(db_error)?
                    .is_empty();
                if !shown && !sees_blocked(conn, caller).await? {
                    return Ok(false);
                }
            }
            None => {}
        }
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
    use cyex_tv_shared::model::{
        AccountProfile, ActiveChannelSet, Platform, PublicIdentity, PublicRole,
    };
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
        // Every linked login shows, Discord's too (ADR 0067, amendment). Discord also shows its
        // user ID (owner, 2026/12/22): it has no page to open, the ID is what someone can use.
        // Twitch and Kick IDs stay private.
        .map(|i| PublicIdentity {
            platform: i.platform,
            login: i.login,
            display_name: i.display_name,
            platform_user_id: (i.platform == Platform::Discord).then_some(i.platform_user_id),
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
pub(super) fn lookup_ids(user_ids: &[String]) -> ApiResult<Vec<String>> {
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
    account_channels(state, caller.account_id).await
}

/// An account's channels, as `channel` shows each (`myChannels` for the caller's own,
/// `User.channels` for anyone's).
pub async fn account_channels(state: &AppState, account: Uuid) -> ApiResult<Vec<Channel>> {
    let mut conn = conn(state).await?;
    let chs = channels::list_for_account(&mut conn, account)
        .await
        .map_err(db_error)?;
    views::channels_of(&mut conn, &chs).await.map_err(db_error)
}
