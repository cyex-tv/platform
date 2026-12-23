//! API tokens staff make for an account (ADR 0091). See `20270303000101_issued_tokens.sql`.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::sessions::TokenHash;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct IssuedToken {
    pub id: Uuid,
    pub account_id: Uuid,
    pub name: String,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    /// `None`: it doesn't expire.
    pub expires_at: Option<DateTime<Utc>>,
    /// When its account's owner was shown the token; it works from then on.
    pub revealed_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

const TOKEN: &str =
    "id, account_id, name, created_by, created_at, expires_at, revealed_at, last_used_at";

/// Makes a token's row, still without a token, unless the account already has `max` (then
/// `None`). Counted under a lock on the account's row, so two at once can't pass the limit.
pub async fn create(
    conn: &mut PgConnection,
    account_id: Uuid,
    name: &str,
    expires_at: Option<DateTime<Utc>>,
    created_by: Uuid,
    max: i64,
) -> DbResult<Option<IssuedToken>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    let have: i64 = sqlx::query_scalar("SELECT count(*) FROM issued_tokens WHERE account_id = $1")
        .bind(account_id)
        .fetch_one(&mut *conn)
        .await?;
    if have >= max {
        return Ok(None);
    }
    Ok(Some(
        sqlx::query_as(&format!(
            "INSERT INTO issued_tokens (id, account_id, name, expires_at, created_by)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING {TOKEN}"
        ))
        .bind(crate::ids::new_id())
        .bind(account_id)
        .bind(name)
        .bind(expires_at)
        .bind(created_by)
        .fetch_one(conn)
        .await?,
    ))
}

/// The account's tokens, oldest first, expired ones too.
pub async fn list(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Vec<IssuedToken>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {TOKEN} FROM issued_tokens WHERE account_id = $1 ORDER BY created_at, id"
    ))
    .bind(account_id)
    .fetch_all(conn)
    .await?)
}

/// Gives the token its hash, once: `None` when the account has no such token, or it was revealed
/// or has expired already.
pub async fn reveal(
    conn: &mut PgConnection,
    account_id: Uuid,
    id: Uuid,
    hash: &TokenHash,
) -> DbResult<Option<IssuedToken>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE issued_tokens SET token_hash = $3, revealed_at = now()
          WHERE account_id = $1 AND id = $2 AND revealed_at IS NULL
            AND (expires_at IS NULL OR expires_at > now())
         RETURNING {TOKEN}"
    ))
    .bind(account_id)
    .bind(id)
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// The token for a hash, if it hasn't expired and its account isn't deleted or blocked.
pub async fn find_active(
    conn: &mut PgConnection,
    hash: &TokenHash,
) -> DbResult<Option<IssuedToken>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.account_id, t.name, t.created_by, t.created_at, t.expires_at,
                t.revealed_at, t.last_used_at
         FROM issued_tokens t
         JOIN accounts a ON a.id = t.account_id
         WHERE t.token_hash = $1 AND (t.expires_at IS NULL OR t.expires_at > now())
           AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())",
    )
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// Marks the token used. Callers decide how often.
pub async fn touch(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query("UPDATE issued_tokens SET last_used_at = now() WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Ends one token, returning it if it existed. With `account_id`, only that account's.
pub async fn delete(
    conn: &mut PgConnection,
    id: Uuid,
    account_id: Option<Uuid>,
) -> DbResult<Option<IssuedToken>> {
    Ok(sqlx::query_as(&format!(
        "DELETE FROM issued_tokens
          WHERE id = $1 AND ($2::uuid IS NULL OR account_id = $2)
         RETURNING {TOKEN}"
    ))
    .bind(id)
    .bind(account_id)
    .fetch_optional(conn)
    .await?)
}

/// Ends every token of the account (deletion, a staff block). Returns how many.
pub async fn delete_for_account(conn: &mut PgConnection, account_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query("DELETE FROM issued_tokens WHERE account_id = $1")
        .bind(account_id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}

/// Removes tokens that expired over 30 days ago; until then they are listed as expired. Run with
/// the hourly clean-up.
pub async fn delete_expired(conn: &mut PgConnection) -> DbResult<u64> {
    let done =
        sqlx::query("DELETE FROM issued_tokens WHERE expires_at <= now() - interval '30 days'")
            .execute(conn)
            .await?;
    Ok(done.rows_affected())
}
