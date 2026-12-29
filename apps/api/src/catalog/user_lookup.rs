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
    let connections = public_connections(identities, Some((platform, platform_id)));
    let (badge, paint) = cosmetics::shown_selection(&mut conn, account)
        .await
        .map_err(db_error)?;
    let (_, font) = cosmetics::font(&mut conn, account)
        .await
        .map_err(db_error)?;
    let personal = personal_set_id(&mut conn, account).await?;
    Ok(Some(UserByConnection {
        sets: user_sets(&profile, personal),
        account: profile.account,
        created_at: profile.created_at,
        connections,
        roles: profile.roles,
        badge_id: badge.map(ids::to_text),
        paint_id: paint.map(ids::to_text),
        font_id: crate::cosmetics::fonts::shown(font),
    }))
}

/// An account's linked platforms as anyone may see them (ADR 0084): every one, in `identities`
/// order. `platform_user_id` is filled for Discord (whose ID the profile shows) and, when the
/// account was found by a connection (`asked`), for that one, which then comes first; a Twitch
/// or Kick ID nobody asked for stays private. `user`, `userByConnection` and
/// `GET /v1/users/{platform}/{id}` all show connections this way.
pub fn public_connections(
    identities: Vec<accounts::Identity>,
    asked: Option<(Platform, &str)>,
) -> Vec<PublicIdentity> {
    let asked = asked.map(|(p, id)| (p, id.trim()));
    let mut connections: Vec<PublicIdentity> = identities
        .into_iter()
        .map(|i| {
            let shown = i.platform == Platform::Discord
                || asked.is_some_and(|(p, id)| i.platform == p && i.platform_user_id == id);
            PublicIdentity {
                platform: i.platform,
                login: i.login,
                display_name: i.display_name,
                platform_user_id: shown.then_some(i.platform_user_id),
            }
        })
        .collect();
    if let Some((platform, _)) = asked {
        connections.sort_by_key(|c| c.platform != platform);
    }
    connections
}

/// The account's personal set, when it has one anyone may open (the rule of any set read: a
/// private one stays hidden).
pub async fn personal_set_id(conn: &mut PgConnection, account: Uuid) -> ApiResult<Option<String>> {
    match sets::personal_for(conn, account).await.map_err(db_error)? {
        Some(set) => Ok(visible_sets(conn, None, vec![set])
            .await?
            .into_iter()
            .next()
            .map(|set| ids::to_text(set.id))),
        None => Ok(None),
    }
}

/// The sets an account is found by: each channel's active set, from its profile, and its
/// personal set.
pub fn user_sets(
    profile: &cyex_tv_shared::model::AccountProfile,
    personal_set_id: Option<String>,
) -> UserSets {
    let active = |on: Platform| {
        profile
            .active_sets
            .iter()
            .find(|s| s.platform == on)
            .map(|s| s.set_id.clone())
    };
    UserSets {
        twitch_set_id: active(Platform::Twitch),
        kick_set_id: active(Platform::Kick),
        personal_set_id,
    }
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
        .filter_map(|r| {
            Some((
                r.platform,
                crate::read_cache::platform_id(&r.id)?.to_owned(),
            ))
        })
        .filter(|pair| seen.insert(pair.clone()))
        .collect())
}
