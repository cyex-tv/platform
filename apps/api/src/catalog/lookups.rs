use super::*;
use crate::views::OpenSet;
use cyex_tv_db::accounts::Hidden;

// Reads

/// A channel by its platform ID. One of a blocked account is for staff only.
pub async fn channel(
    state: &AppState,
    caller: Option<&Caller>,
    platform: Platform,
    id: &str,
) -> ApiResult<Option<Channel>> {
    let mut conn = conn(state).await?;
    let Some(ch) = channels::find(&mut conn, platform, id.trim())
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    let mut open = open_channels(&mut conn, caller, vec![ch]).await?;
    match open.pop() {
        Some(ch) => views::channel(&mut conn, &ch).await.map_err(db_error),
        None => Ok(None),
    }
}

/// `rows` without the channels of deleted accounts and, unless the caller is staff who see them,
/// of blocked ones.
async fn open_channels(
    conn: &mut PgConnection,
    caller: Option<&Caller>,
    mut rows: Vec<channels::Channel>,
) -> ApiResult<Vec<channels::Channel>> {
    let owners: Vec<Uuid> = rows.iter().map(|c| c.account_id).collect();
    let hidden = accounts::hidden_among(conn, &owners)
        .await
        .map_err(db_error)?;
    let blocked = hidden.values().any(|why| *why == Hidden::Blocked);
    let staff = blocked && sees_blocked(conn, caller).await?;
    rows.retain(|c| match hidden.get(&c.account_id) {
        None => true,
        Some(Hidden::Blocked) => staff,
        Some(Hidden::Deleted) => false,
    });
    Ok(rows)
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

/// Whether anyone may see the emote and what happens to it: approved or waiting for review, not private, not deleted,
/// and not of an account that is blocked or whose deletion is pending (ADR 0017, 0019). Unlisted
/// emotes count: their page is open to anyone with the link.
pub(crate) async fn public_emote(conn: &mut PgConnection, id: Uuid) -> ApiResult<bool> {
    let row = reads::emotes(conn, &[id])
        .await
        .map_err(db_error)?
        .into_iter()
        .next()
        .filter(|e| e.state.open(e.private) && !e.private);
    let Some(emote) = row else {
        return Ok(false);
    };
    let Some(owner) = emote.owner else {
        return Ok(true);
    };
    Ok(accounts::hidden_among(conn, &[owner])
        .await
        .map_err(db_error)?
        .is_empty())
}

/// Channels showing a public emote, `offset` rows in (for paging). Unknown, refused, private and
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
/// With `per_account`, each account comes once, its other channels in `others`.
pub async fn emote_channel_uses(
    state: &AppState,
    id: &str,
    limit: Option<u32>,
    offset: Option<u32>,
    per_account: bool,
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
    let uses = reads::emote_channel_uses(
        &mut conn,
        id,
        i64::from(limit),
        i64::from(offset),
        per_account,
    )
    .await
    .map_err(db_error)?;
    let mut others = if per_account && !uses.is_empty() {
        let accounts: Vec<_> = uses.iter().map(|u| u.channel.account_id).collect();
        reads::emote_channel_uses_of(&mut conn, id, &accounts)
            .await
            .map_err(db_error)?
    } else {
        Vec::new()
    };
    others.retain(|o| uses.iter().all(|u| u.channel.id != o.channel.id));
    let chs: Vec<_> = uses
        .iter()
        .chain(&others)
        .map(|u| u.channel.clone())
        .collect();
    let built = views::channels_of(&mut conn, &chs)
        .await
        .map_err(db_error)?;
    // `channels_of` leaves out channels whose account is gone: match the rest back by login.
    let view = |u: &reads::ChannelUse| {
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
            set_name: u.set_name.clone(),
            alias: u.alias.clone(),
            aliases: u.aliases.clone(),
            added_at: views::time(u.added_at),
            others: Vec::new(),
        })
    };
    Ok(uses
        .iter()
        .filter_map(|u| {
            let mut first = view(u)?;
            first.others = others
                .iter()
                .filter(|o| o.channel.account_id == u.channel.account_id)
                .filter_map(view)
                .collect();
            Some(first)
        })
        .collect())
}

pub async fn channel_by_login(
    state: &AppState,
    caller: Option<&Caller>,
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
    let mut open = open_channels(&mut conn, caller, vec![ch]).await?;
    match open.pop() {
        Some(ch) => views::channel(&mut conn, &ch).await.map_err(db_error),
        None => Ok(None),
    }
}

/// A set the caller may open, its emotes still unread; `None` when there is none, or it is hidden.
pub async fn open_set(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
) -> ApiResult<Option<OpenSet>> {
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
    let mut open = views::open_sets(&mut conn, &[set], &viewer, &state.cdn_url)
        .await
        .map_err(db_error)?;
    Ok(open.pop())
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
    let hidden = accounts::hidden_among(conn, &owners)
        .await
        .map_err(db_error)?;
    let why = |s: &Set| s.owner_account_id.and_then(|o| hidden.get(&o)).copied();
    // A blocked account's sets: open where someone else's channel shows them, else for staff.
    let blocked: Vec<Uuid> = rows
        .iter()
        .filter(|s| why(s) == Some(Hidden::Blocked))
        .map(|s| s.id)
        .collect();
    let rows = if blocked.is_empty() || sees_blocked(conn, caller).await? {
        rows
    } else {
        let on_live = sets::active_on_live(conn, &blocked)
            .await
            .map_err(db_error)?;
        rows.into_iter()
            .filter(|s| why(s) != Some(Hidden::Blocked) || on_live.contains(&s.id))
            .collect()
    };
    let private: Vec<Uuid> = rows
        .iter()
        .filter(|s| s.visibility == SetVisibility::Private)
        .map(|s| s.id)
        .collect();
    let shown = sets::active(conn, &private).await.map_err(db_error)?;
    let access: HashMap<Uuid, cyex_tv_db::editors::SetAccess> = match caller {
        Some(c) if !private.is_empty() && cyex_tv_auth::app::reads_edited_sets(c) => {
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
        let hidden_owner = why(&set) == Some(Hidden::Deleted);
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

/// Several sets at once, in the order asked, each once: the ones `caller` may open, their emotes
/// still unread. Unknown and hidden ones are left out. At most [`SETS_LOOKUP_LIMIT`] IDs
/// (`too_many`). A fixed handful of queries however many sets.
pub async fn sets_by_ids<S: AsRef<str>>(
    state: &AppState,
    caller: Option<&Caller>,
    raw: &[S],
) -> ApiResult<Vec<OpenSet>> {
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
    views::open_sets(&mut conn, &open, &viewer, &state.cdn_url)
        .await
        .map_err(db_error)
}

/// Several channels of one platform at once, in the order asked, each once. Channels not on
/// cyex.tv (or whose account is gone, or blocked unless the caller is staff) are left out. At
/// most [`CHANNELS_LOOKUP_LIMIT`] IDs (`too_many`). A fixed few queries however many channels.
pub async fn channels_by_ids<S: AsRef<str>>(
    state: &AppState,
    caller: Option<&Caller>,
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
    let found = channels::find_many(&mut conn, platform, &wanted)
        .await
        .map_err(db_error)?;
    let mut found = open_channels(&mut conn, caller, found).await?;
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
