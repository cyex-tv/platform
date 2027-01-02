//! Favorite emotes (ADR 0122): a private list of `provider:id` keys per account, for the
//! browser extension. The website shows no favorites.
//!
//! Only the caller's own list: nothing here takes an account, and an API token made by staff
//! (ADR 0091) neither reads nor changes it. Other providers' IDs are stored as
//! they come and never looked up. Changes count against a limit of their own, one per call and one
//! more for every 50 keys.

use cyex_tv_auth::Caller;
use cyex_tv_db::favorites::{self as db, Changed};
use cyex_tv_db::{ids, public_ids, reads};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::limit_errors::n;
use cyex_tv_shared::model::FavoriteEmotes;
use sqlx::{Connection, PgConnection};

use crate::errors::{bad, conn, db_error, insufficient_scope, rate_limited_in, sqlx_error};
use crate::state::AppState;

/// Favorites one account may have.
pub const FAVORITES_MAX: usize = 1_000;
/// Keys one call may add, and as many to remove.
pub const KEYS_MAX: usize = 200;
/// The longest ID of another provider.
const ID_MAX: usize = 64;
/// How many keys count as one more call against the limit.
const KEYS_PER_CHARGE: usize = 50;

/// What the answer needs: only what was asked for is read.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub keys: bool,
    pub account_name: bool,
}

/// Whether `key` names an emote: a known provider and its ID. A cyex.tv ID is a Snowflake.
pub fn is_key(key: &str) -> bool {
    match key.split_once(':') {
        Some(("cyextv", id)) => public_ids::parse(id).is_some(),
        Some(("7tv" | "bttv" | "ffz" | "twitch" | "kick", id)) => {
            (1..=ID_MAX).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        }
        _ => false,
    }
}

/// Favorites are for the person's own sign-ins, not for an API token staff made (ADR 0091).
fn own_sign_in(caller: &Caller) -> ApiResult<()> {
    if caller.issued_token.is_some() {
        return Err(insufficient_scope());
    }
    Ok(())
}

/// Checks a change before anything is read: the lengths, then every key.
fn check(add: &[String], remove: &[String]) -> ApiResult<()> {
    for list in [add, remove] {
        if list.len() > KEYS_MAX {
            return Err(ApiError::limit(
                "too_many_keys",
                format!("Add or remove at most {KEYS_MAX} favorites at once."),
                n(KEYS_MAX),
                n(list.len()),
            ));
        }
    }
    if !add.iter().chain(remove).all(|key| is_key(key)) {
        return Err(bad(
            "bad_favorites",
            "A favorite is written provider:id, such as bttv:5f1b0186cf6d2144653d2970.",
        ));
    }
    let added: std::collections::HashSet<&String> = add.iter().collect();
    if remove.iter().any(|key| added.contains(key)) {
        return Err(bad(
            "bad_favorites",
            "The same favorite can't be added and removed at once.",
        ));
    }
    Ok(())
}

/// What a change of `keys` keys counts against the limit.
fn charge(keys: usize) -> u32 {
    u32::try_from(1 + keys / KEYS_PER_CHARGE).unwrap_or(u32::MAX)
}

async fn view(
    conn: &mut PgConnection,
    caller: &Caller,
    list: db::Favorites,
    wanted: Wanted,
) -> ApiResult<FavoriteEmotes> {
    let account_name = if wanted.account_name {
        reads::summaries(conn, &[caller.account_id])
            .await
            .map_err(db_error)?
            .remove(&caller.account_id)
            .map(|s| s.display_name)
            .unwrap_or_default()
    } else {
        String::new()
    };
    Ok(FavoriteEmotes {
        account_id: ids::to_text(caller.account_id),
        account_name,
        keys: list.keys,
        version: list.version,
        limit: i32::try_from(FAVORITES_MAX).unwrap_or(i32::MAX),
    })
}

/// The caller's favorites.
pub async fn mine(state: &AppState, caller: &Caller, wanted: Wanted) -> ApiResult<FavoriteEmotes> {
    own_sign_in(caller)?;
    let mut conn = conn(state).await?;
    let list = if wanted.keys {
        db::get(&mut conn, caller.account_id).await
    } else {
        db::version(&mut conn, caller.account_id)
            .await
            .map(|version| db::Favorites {
                version,
                keys: Vec::new(),
            })
    }
    .map_err(db_error)?;
    view(&mut conn, caller, list, wanted).await
}

/// Adds and removes favorites in one step, all or nothing.
pub async fn change(
    state: &AppState,
    caller: &Caller,
    add: &[String],
    remove: &[String],
    wanted: Wanted,
) -> ApiResult<FavoriteEmotes> {
    own_sign_in(caller)?;
    check(add, remove)?;
    state
        .limits
        .favorites
        .check_cost(&caller.quota_key(), charge(add.len() + remove.len()))
        .map_err(|wait| {
            rate_limited_in(
                "Too many changes to your favorites. Try again in a moment.",
                wait,
            )
        })?;
    let mut conn = conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    crate::account::still_signed_in(&mut tx, caller).await?;
    let list = match db::change(&mut tx, caller.account_id, add, remove, FAVORITES_MAX)
        .await
        .map_err(db_error)?
    {
        Changed::Done(list) => list,
        Changed::Full => {
            return Err(ApiError::limit(
                "favorites_full",
                "You can have up to 1.000 favorite emotes. Remove some first.",
                n(FAVORITES_MAX),
                n(FAVORITES_MAX),
            ));
        }
    };
    tx.commit().await.map_err(sqlx_error)?;
    view(&mut conn, caller, list, wanted).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_a_provider_and_its_id() {
        for good in [
            "cyextv:0",
            "cyextv:9223372036854775807",
            "7tv:01F6MQ33FG000FFJ97ZB8MWV52",
            "bttv:a-b_c",
            "ffz:9",
            "twitch:emotesv2_1",
            "kick:7",
        ] {
            assert!(is_key(good), "{good}");
        }
        for bad in [
            "",
            "7tv",
            "7tv:",
            ":a",
            "7TV:a",
            "youtube:a",
            "7tv:a:b",
            "7tv:a b",
            "7tv:a\n",
            "7tv:é",
            // Not a Snowflake.
            "cyextv:",
            "cyextv:abc",
            "cyextv:007",
            "cyextv:-1",
            "cyextv:9223372036854775808",
            "cyextv:01JD8XIMG00000000000000101",
        ] {
            assert!(!is_key(bad), "{bad:?}");
        }
        assert!(is_key(&format!("7tv:{}", "a".repeat(64))));
        assert!(!is_key(&format!("7tv:{}", "a".repeat(65))));
    }

    #[test]
    fn a_change_is_checked_lengths_first() {
        let keys = |n: usize| vec!["not a key".to_owned(); n];
        let code = |add: &[String], remove: &[String]| check(add, remove).unwrap_err().code;
        assert_eq!(code(&keys(KEYS_MAX + 1), &[]), "too_many_keys");
        assert_eq!(code(&[], &keys(KEYS_MAX + 1)), "too_many_keys");
        assert_eq!(code(&keys(KEYS_MAX), &[]), "bad_favorites");
        let a = ["7tv:a".to_owned()];
        assert_eq!(code(&a, &a), "bad_favorites");
        assert!(check(&a, &["7tv:b".to_owned()]).is_ok());
    }

    #[test]
    fn a_token_made_by_staff_is_refused() {
        use cyex_tv_auth::Via;
        use cyex_tv_db::sessions::SessionKind;
        let mut caller = Caller {
            account_id: uuid::Uuid::nil(),
            owner: false,
            token_hash: [0; 32],
            kind: SessionKind::Console,
            via: Via::Bearer,
            app_client: None,
            app_scopes: Vec::new(),
            only_scopes: false,
            issued_token: None,
            uploads_stopped: false,
        };
        assert!(own_sign_in(&caller).is_ok());
        caller.issued_token = Some(uuid::Uuid::nil());
        assert_eq!(own_sign_in(&caller).unwrap_err().code, "insufficient_scope");
    }

    #[test]
    fn more_keys_count_for_more() {
        assert_eq!((charge(0), charge(1), charge(49)), (1, 1, 1));
        assert_eq!((charge(50), charge(200), charge(400)), (2, 5, 9));
    }
}
