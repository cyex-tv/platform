//! API tokens staff make for an account (ADR 0091): the long-lasting kind of the person's own
//! 3-day token (ADR 0028), beside it and independent of it.
//!
//! - Staff with `users.api_tokens` make them, with a name and an end, or none; an account may have
//!   several. Staff never see the token itself. They reach the accounts other staff actions do:
//!   not the owners', and only below their own highest role ([`reach`]).
//! - The account's owner reveals a token once, on the website; only its hash is kept. Nobody can
//!   show it again or renew it. A lost one is revoked and staff make another.
//! - The owner and staff can revoke it. A block and deleting the account end it; signing out
//!   doesn't.
//! - It acts as the account, without staff permissions (`catalog::permissions_of`), and the
//!   website-only actions stay website only.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::{Caller, Via, tokens};
use cyex_tv_db::{accounts, ids, issued_tokens};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{IssuedToken, IssuedTokenInput, RevealedToken};
use cyex_tv_shared::permissions::{
    USERS_API_TOKENS, USERS_API_TOKENS_CREATE, USERS_API_TOKENS_REVOKE, USERS_API_TOKENS_VIEW,
};
use cyex_tv_shared::text::has_unsafe;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{not_found, parse_id, require_any};
use crate::errors::{Audit, bad, db_error, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views;

/// The most tokens one account may have, expired ones still listed included.
pub const MAX_TOKENS: i64 = 20;
const NAME_MAX: usize = 64;

fn view(t: &issued_tokens::IssuedToken, staff: bool) -> IssuedToken {
    IssuedToken {
        id: ids::to_text(t.id),
        name: t.name.clone(),
        created_at: views::time(t.created_at),
        expires_at: t.expires_at.map(views::time),
        expired: t.expires_at.is_some_and(|at| at <= Utc::now()),
        revealed_at: t.revealed_at.map(views::time),
        last_used_at: t.last_used_at.map(views::time),
        created_by_id: t.created_by.filter(|_| staff).map(ids::to_text),
    }
}

fn audited(t: &issued_tokens::IssuedToken) -> Value {
    json!({
        "token_id": ids::to_text(t.id),
        "name": t.name,
        "expires_at": t.expires_at.map(views::time),
    })
}

fn website_only(caller: &Caller) -> ApiResult<()> {
    if caller.via == Via::Cookie {
        return Ok(());
    }
    Err(ApiError::new(
        StatusCode::FORBIDDEN,
        "website_only",
        "Use cyex.tv to manage API tokens.",
    ))
}

fn name_of(raw: &str) -> ApiResult<String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX || has_unsafe(name, false) {
        return Err(bad("bad_name", "Token names must be 1 to 64 characters."));
    }
    Ok(name.to_owned())
}

/// When it ends: a time in the future, or `None` for a token that doesn't expire. Text that isn't
/// a time is refused, never read as "doesn't expire".
fn end_of(raw: Option<&str>) -> ApiResult<Option<DateTime<Utc>>> {
    let Some(raw) = raw else { return Ok(None) };
    let at = DateTime::parse_from_rfc3339(raw.trim())
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| {
            bad(
                "bad_time",
                "expiresAt must be a time like 2027-01-31T00:00:00Z.",
            )
        })?;
    if at <= Utc::now() {
        return Err(bad("bad_time", "The expiry must be in the future."));
    }
    Ok(Some(at))
}

/// The caller's own, oldest first.
pub async fn mine(state: &AppState, caller: &Caller) -> ApiResult<Vec<IssuedToken>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    Ok(issued_tokens::list(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        .iter()
        .map(|t| view(t, false))
        .collect())
}

/// Shows the caller one of their tokens, the only time it is ever shown.
pub async fn reveal(state: &AppState, caller: &Caller, id: &str) -> ApiResult<RevealedToken> {
    website_only(caller)?;
    let id = parse_id(id)?;
    let token = tokens::random_token();
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    crate::account::still_signed_in(&mut tx, caller).await?;
    let row = issued_tokens::reveal(&mut tx, caller.account_id, id, &tokens::hash(&token))
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "account.api_token_revealed",
            "account",
            &ids::to_text(caller.account_id),
        )
        .change(None, Some(audited(&row))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(RevealedToken {
        token,
        token_type: "Bearer".to_owned(),
        issued_token: view(&row, false),
    })
}

/// Ends one of the caller's tokens. False when it isn't theirs or is gone already.
pub async fn revoke(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    website_only(caller)?;
    end(state, caller, id, true).await
}

/// Who sees an account's tokens: the finer write permissions pass too.
const SEE: &[&str] = &[
    USERS_API_TOKENS,
    USERS_API_TOKENS_VIEW,
    USERS_API_TOKENS_CREATE,
    USERS_API_TOKENS_REVOKE,
];
const CREATE: &[&str] = &[USERS_API_TOKENS, USERS_API_TOKENS_CREATE];
const REVOKE: &[&str] = &[USERS_API_TOKENS, USERS_API_TOKENS_REVOKE];

/// Whether staff may see or change the tokens of `account`: their own, or one below their highest
/// role that isn't an owner's.
async fn reach(
    state: &AppState,
    conn: &mut PgConnection,
    caller: &Caller,
    account: Uuid,
) -> ApiResult<()> {
    if account == caller.account_id {
        return Ok(());
    }
    crate::editors::staff_target(
        state,
        conn,
        caller,
        account,
        "Only an owner can manage an owner's API tokens.",
    )
    .await
}

/// An account's tokens, for staff.
pub async fn of_account(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<IssuedToken>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    let account_id = parse_id(account_id)?;
    reach(state, &mut conn, caller, account_id).await?;
    Ok(issued_tokens::list(&mut conn, account_id)
        .await
        .map_err(db_error)?
        .iter()
        .map(|t| view(t, true))
        .collect())
}

/// Makes a token for an account and tells its owner, who reveals it on the website.
pub async fn create(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
    input: &IssuedTokenInput,
) -> ApiResult<IssuedToken> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    require_any(&mut tx, caller, CREATE).await?;
    let account_id = parse_id(account_id)?;
    let name = name_of(&input.name)?;
    let ends = end_of(input.expires_at.as_deref())?;
    accounts::get(&mut tx, account_id)
        .await
        .map_err(db_error)?
        .filter(|a| a.deleted_at.is_none())
        .ok_or_else(not_found)?;
    reach(state, &mut tx, caller, account_id).await?;
    let row = issued_tokens::create(
        &mut tx,
        account_id,
        &name,
        ends,
        caller.account_id,
        MAX_TOKENS,
    )
    .await
    .map_err(db_error)?
    .ok_or_else(|| {
        ApiError::limit(
            "too_many_api_tokens",
            "This account has 20 API tokens. Revoke one first.",
            MAX_TOKENS.unsigned_abs(),
            MAX_TOKENS.unsigned_abs(),
        )
    })?;
    record_audit(
        &mut tx,
        caller.account_id,
        Audit::new(
            "account.api_token_created",
            "account",
            &ids::to_text(account_id),
        )
        .change(None, Some(audited(&row))),
    )
    .await?;
    crate::account::notify(
        &mut tx,
        account_id,
        "account.api_token_added",
        &json!({ "name": name, "expires_at": ends.map(views::time) }),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view(&row, true))
}

/// Ends any account's token, for staff; its owner is told. False when it is gone already.
pub async fn staff_revoke(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, REVOKE).await?;
    drop(conn);
    end(state, caller, id, false).await
}

async fn end(state: &AppState, caller: &Caller, id: &str, own: bool) -> ApiResult<bool> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(false);
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let gone = issued_tokens::delete(&mut tx, id, own.then_some(caller.account_id))
        .await
        .map_err(db_error)?;
    if let Some(row) = &gone {
        // Whose it was is known now; a refusal takes the delete back with the transaction.
        if !own {
            reach(state, &mut tx, caller, row.account_id).await?;
        }
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new(
                "account.api_token_revoked",
                "account",
                &ids::to_text(row.account_id),
            )
            .change(Some(audited(row)), None),
        )
        .await?;
        if row.account_id != caller.account_id {
            crate::account::notify(
                &mut tx,
                row.account_id,
                "account.api_token_revoked",
                &json!({ "name": row.name }),
            )
            .await?;
        }
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(gone.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_end_is_a_future_time_or_none() {
        assert_eq!(end_of(None).unwrap(), None);
        assert!(end_of(Some("2999-01-01T00:00:00Z")).unwrap().is_some());
        for bad in ["", "never", "2999-01-01", "2020-01-01T00:00:00Z"] {
            assert_eq!(end_of(Some(bad)).unwrap_err().code, "bad_time", "{bad}");
        }
    }

    #[test]
    fn names_are_short_plain_text() {
        assert_eq!(name_of("  Susgee bot ").unwrap(), "Susgee bot");
        for bad in ["", "   ", "a\u{200b}b", &"x".repeat(65)] {
            assert_eq!(name_of(bad).unwrap_err().code, "bad_name");
        }
    }
}
