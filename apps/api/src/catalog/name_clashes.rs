//! Name clash check: which names in a channel set are also used by the same channel's
//! 7TV, BTTV or FFZ sets or by their global sets. On demand, for people who may edit the set; the
//! provider reading, caching and request budget are in [`crate::import::names`].

use async_graphql::SimpleObject;
use cyex_tv_shared::model::{EditorPermission, SetEmote, SetKind};

use super::access::edit_grant_entries;
use super::set_writes::load_set;
use super::*;
use crate::errors::limited;
use crate::import::Provider;
use crate::import::names::{self, Scope, Source};

/// Where a clashing name is also used.
#[derive(Clone, Debug, PartialEq, Eq, SimpleObject)]
pub struct NameClashSource {
    pub provider: Provider,
    /// The provider's set for this channel, or its global set.
    pub scope: Scope,
}

/// One name of the set that another provider's set uses too.
#[derive(Clone, Debug, SimpleObject)]
pub struct NameClash {
    /// The name, as typed in chat.
    pub name: String,
    /// Our emote with that name.
    pub emote: SetEmote,
    pub sources: Vec<NameClashSource>,
}

/// The result of a name clash check.
#[derive(Clone, Debug, SimpleObject)]
pub struct NameClashReport {
    /// The channel the set was compared for (login). Null when the set is shown in no channel.
    pub channel: Option<String>,
    /// Names in the set that clash, in the set's order.
    pub clashes: Vec<NameClash>,
    /// Providers that were compared.
    pub checked: Vec<Provider>,
    /// Providers that couldn't be read just now, so their names weren't compared. Try again later.
    pub unavailable: Vec<Provider>,
    /// What was not compared, in words (Twitch's and Kick's own emotes; BTTV and FFZ on Kick).
    pub note: Option<String>,
}

const NOTE: &str = "Twitch's and Kick's own emotes aren't compared.";
const NOTE_KICK: &str =
    "Twitch's and Kick's own emotes aren't compared, and BTTV and FFZ only know Twitch channels.";
const NOTE_NO_CHANNEL: &str =
    "This set isn't shown in any channel yet, so there is nothing to compare it with.";

/// The channel that shows set `id` (a Twitch one when there are several) and the set's members,
/// for a caller who may check it; `None` when no channel shows it.
async fn shown_in(
    state: &AppState,
    caller: &Caller,
    id: Uuid,
) -> ApiResult<Option<(channels::Channel, Vec<sets::Member>)>> {
    let mut conn = conn(state).await?;
    let set = load_set(&mut conn, id).await?;
    edit_grant_entries(state, &mut conn, caller, &set, EditorPermission::Emotes).await?;
    if matches!(set.kind, SetKind::Global | SetKind::Event) {
        return Err(forbidden("Only channel and personal sets can be checked."));
    }
    limited(
        &state.limits.name_clashes,
        &ids::to_text(caller.account_id),
        "You've checked a lot of sets this hour. Please wait a bit before checking another.",
    )?;
    let mut shown = channels::using_set(&mut conn, set.id)
        .await
        .map_err(db_error)?;
    shown.sort_by_key(|c| c.platform != Platform::Twitch);
    let Some(channel) = shown.into_iter().next() else {
        return Ok(None);
    };
    let members = sets::members(&mut conn, set.id).await.map_err(db_error)?;
    Ok(Some((channel, members)))
}

/// Checks the names of set `id` against the channel that shows it (a Twitch channel when there are
/// several). Needs the right to edit the set's emotes; at most [`crate::limits::NAME_CLASH_CHECKS_PER_HOUR`]
/// checks an hour per account. Keep the places until the report is written.
pub(crate) async fn set_name_clashes(
    state: &AppState,
    reader: &Reader<'_>,
    caller: &Caller,
    id: &str,
) -> ApiResult<(NameClashReport, Places)> {
    let set_id = parse_id(id)?;
    let Some((channel, members)) = shown_in(state, caller, set_id).await? else {
        let report = NameClashReport {
            channel: None,
            clashes: Vec::new(),
            checked: Vec::new(),
            unavailable: Vec::new(),
            note: Some(NOTE_NO_CHANNEL.to_owned()),
        };
        return Ok((report, Places::default()));
    };

    let ours: Vec<String> = members.iter().map(|m| m.name.clone()).collect();
    // The providers can take seconds to answer: no database connection waits for them.
    let found = state
        .imports
        .names
        .check(
            state.imports.fetcher(),
            channel.platform,
            &channel.platform_channel_id,
        )
        .await;
    let hits = names::clashes(&ours, &found.read);

    let by_name: HashMap<&str, Uuid> = members
        .iter()
        .map(|m| (m.name.as_str(), m.emote_id))
        .collect();
    let clashing: Vec<Uuid> = hits
        .iter()
        .filter_map(|(n, _)| by_name.get(n).copied())
        .collect();
    // Every slot of a clashing emote is read. Waited for without a connection: whoever has places
    // needs one.
    let listed: HashSet<Uuid> = clashing.iter().copied().collect();
    let slots = members.iter().filter(|m| listed.contains(&m.emote_id));
    let places = reader
        .places(u32::try_from(slots.count()).unwrap_or(u32::MAX))
        .await?;
    let mut conn = conn(state).await?;
    // Both may have changed meanwhile: the set, and whether the caller may edit it.
    let set = load_set(&mut conn, set_id).await?;
    edit_grant_entries(state, &mut conn, caller, &set, EditorPermission::Emotes).await?;
    let viewer = viewer(&mut conn, Some(caller)).await?;
    let mut shown_emotes: HashMap<String, SetEmote> =
        views::set_members_among(&mut conn, &set, &viewer, &state.cdn_url, &clashing)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|emote| (emote.name.clone(), emote))
            .collect();
    let mut clashes = Vec::new();
    for (name, sources) in hits {
        // An emote the viewer can't see (private to someone else) isn't listed.
        if let Some(emote) = shown_emotes.remove(name) {
            clashes.push(NameClash {
                name: name.to_owned(),
                emote,
                sources: sources
                    .into_iter()
                    .map(|(provider, scope): Source| NameClashSource { provider, scope })
                    .collect(),
            });
        }
    }
    let mut checked: Vec<Provider> = found.read.iter().map(|((p, _), _)| *p).collect();
    checked.dedup();
    checked.retain(|p| !found.unreadable.contains(p));
    let report = NameClashReport {
        channel: Some(channel.login),
        clashes,
        checked,
        unavailable: found.unreadable,
        note: Some(
            if channel.platform == Platform::Kick {
                NOTE_KICK
            } else {
                NOTE
            }
            .to_owned(),
        ),
    };
    Ok((report, places))
}
