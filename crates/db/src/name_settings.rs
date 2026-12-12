//! The scripts switched off for new emote names (ADR 0071): one row, `name_settings`.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Stored {
    /// Script ids (`name_rules::SCRIPTS`), sorted.
    pub blocked_scripts: Vec<String>,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Option<Uuid>,
}

const COLS: &str = "blocked_scripts, updated_at, updated_by";

/// The row, if there is one (the migration writes it).
pub async fn get(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(
        sqlx::query_as(&format!("SELECT {COLS} FROM name_settings WHERE id"))
            .fetch_optional(conn)
            .await?,
    )
}

/// The row, locked until the transaction ends.
pub async fn lock(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM name_settings WHERE id FOR UPDATE"
    ))
    .fetch_optional(conn)
    .await?)
}

/// Saves the switched off scripts (already checked and sorted by the api).
pub async fn set(conn: &mut PgConnection, blocked: &[String], by: Uuid) -> DbResult<Stored> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO name_settings (id, blocked_scripts, updated_at, updated_by)
         VALUES (true, $1, now(), $2)
         ON CONFLICT (id) DO UPDATE SET
             blocked_scripts = EXCLUDED.blocked_scripts,
             updated_at = now(), updated_by = EXCLUDED.updated_by
         RETURNING {COLS}"
    ))
    .bind(blocked)
    .bind(by)
    .fetch_one(conn)
    .await?)
}
