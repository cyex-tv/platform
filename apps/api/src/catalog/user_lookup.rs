use super::*;

use cyex_tv_db::cosmetics;
use cyex_tv_shared::model::{PublicIdentity, UserByConnection, UserRef, UserSets};

/// How many accounts one `POST /v1/users/lookup` takes: the same as the channel lookup.
pub const USERS_LOOKUP_LIMIT: usize = CHANNELS_LOOKUP_LIMIT;

/// Longest platform user ID looked up; anything longer names no one.
const PLATFORM_ID_MAX: usize = 64;

/// The cyex.tv account behind a platform user ID (ADR 0084): its public profile, the cosmetics it
/// shows and its set IDs. `None` when no account has this connection, or the profile hides the
/// account (deleted, or blocked now; a block that has run out counts as none). Every rule is the
/// profile's own, because the profile is built by [`account_profile`] and this only adds to it.
pub async fn user_by_connection(
    state: &AppState,
    platform: Platform,
    platform_id: &str,
) -> ApiResult<Option<UserByConnection>> {
    let Some(account) = account_by_connection(state, platform, platform_id).await? else {
        return Ok(None);
    };
    let Some(profile) = account_profile(state, &ids::to_text(account)).await? else {
        return Ok(None);
    };
    let mut conn = conn(state).await?;
    let identities = accounts::identities(&mut conn, account)
        .await
        .map_err(db_error)?;
    let asked = platform_id.trim();
    // The ID asked and Discord's (public on the profile) show; a Twitch or Kick ID nobody asked
    // for stays private. `identities` and the profile's list run in the same order.
    let mut connections: Vec<PublicIdentity> = identities
        .into_iter()
        .map(|i| {
            let shown = i.platform == Platform::Discord
                || (i.platform == platform && i.platform_user_id == asked);
            PublicIdentity {
                platform: i.platform,
                login: i.login,
                display_name: i.display_name,
                platform_user_id: shown.then_some(i.platform_user_id),
            }
        })
        .collect();
    connections.sort_by_key(|c| c.platform != platform);
    let (badge, paint) = cosmetics::shown_selection(&mut conn, account)
        .await
        .map_err(db_error)?;
    let personal = match sets::personal_for(&mut conn, account)
        .await
        .map_err(db_error)?
    {
        // The rule of any set read: a private one stays hidden.
        Some(set) => visible_sets(&mut conn, None, vec![set])
            .await?
            .into_iter()
            .next()
            .map(|set| ids::to_text(set.id)),
        None => None,
    };
    let active = |on: Platform| {
        profile
            .active_sets
            .iter()
            .find(|s| s.platform == on)
            .map(|s| s.set_id.clone())
    };
    Ok(Some(UserByConnection {
        sets: UserSets {
            twitch_set_id: active(Platform::Twitch),
            kick_set_id: active(Platform::Kick),
            personal_set_id: personal,
        },
        account: profile.account,
        created_at: profile.created_at,
        connections,
        roles: profile.roles,
        badge_id: badge.map(ids::to_text),
        paint_id: paint.map(ids::to_text),
    }))
}

/// The account that has the identity `platform_id` on `platform`, as its row ID. The identity
/// is the connection, so this works for Discord too, which has no channel.
pub async fn account_by_connection(
    state: &AppState,
    platform: Platform,
    platform_id: &str,
) -> ApiResult<Option<Uuid>> {
    let asked = platform_id.trim();
    if asked.is_empty() || asked.len() > PLATFORM_ID_MAX {
        return Ok(None);
    }
    let mut conn = conn(state).await?;
    Ok(accounts::find_identity(&mut conn, platform, asked)
        .await
        .map_err(db_error)?
        .map(|i| i.account_id))
}

/// The pairs of a batch lookup, each once, in the order asked, without the ones that can't be an
/// ID. `too_many` over [`USERS_LOOKUP_LIMIT`], counted before anything is dropped.
pub fn lookup_pairs(raw: &[UserRef]) -> ApiResult<Vec<(Platform, String)>> {
    if raw.len() > USERS_LOOKUP_LIMIT {
        return Err(too_many_ids("users", USERS_LOOKUP_LIMIT, raw.len()));
    }
    let mut seen = HashSet::new();
    Ok(raw
        .iter()
        .map(|r| (r.platform, r.id.trim().to_owned()))
        .filter(|(_, id)| !id.is_empty() && id.len() <= PLATFORM_ID_MAX)
        .filter(|pair| seen.insert(pair.clone()))
        .collect())
}
