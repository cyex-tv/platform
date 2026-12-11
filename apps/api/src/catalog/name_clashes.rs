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

/// Checks the names of set `id` against the channel that shows it (a Twitch channel when there are
/// several). Needs the right to edit the set's emotes; at most [`crate::limits::NAME_CLASH_CHECKS_PER_HOUR`]
/// checks an hour per account.
pub async fn set_name_clashes(
    state: &AppState,
    caller: &Caller,
    id: &str,
) -> ApiResult<NameClashReport> {
    let set_id = parse_id(id)?;
    let mut conn = conn(state).await?;
    let set = load_set(&mut conn, set_id).await?;
    edit_grant_entries(&mut conn, caller, &set, EditorPermission::Emotes).await?;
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
        return Ok(NameClashReport {
            channel: None,
            clashes: Vec::new(),
            checked: Vec::new(),
            unavailable: Vec::new(),
            note: Some(NOTE_NO_CHANNEL.to_owned()),
        });
    };

    let members = sets::members(&mut conn, set.id).await.map_err(db_error)?;
    let ours: Vec<String> = members.iter().map(|m| m.name.clone()).collect();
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
    let viewer = viewer(&mut conn, Some(caller)).await?;
    let shown_emotes =
        views::set_members_among(&mut conn, &set, &viewer, &state.cdn_url, &clashing)
            .await
            .map_err(db_error)?;
    let mut clashes = Vec::new();
    for (name, sources) in hits {
        // An emote the viewer can't see (private to someone else) isn't listed.
        if let Some(emote) = shown_emotes.iter().find(|e| e.name == name) {
            clashes.push(NameClash {
                name: name.to_owned(),
                emote: emote.clone(),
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
    Ok(NameClashReport {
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
    })
}
