//! Uploader karma (ADR 0041): an account's points and streak, and whether an emote's public
//! listing has already counted. See `20270101000101_uploader_karma.sql`. No row means nothing has
//! happened yet: 0 points, no streak. The rules (steps, penalties, decay) live in the api.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

/// What is stored: `points` as of the last write, with `decayed_periods` of the decay since
/// `last_approved_at` already taken off.
#[derive(Clone, Debug, Default, PartialEq, Eq, FromRow)]
pub struct Karma {
    pub points: i32,
    pub streak: i32,
    pub last_approved_at: Option<DateTime<Utc>>,
    pub decayed_periods: i32,
}

const COLS: &str = "points, streak, last_approved_at, decayed_periods";

pub async fn get(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Karma> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM uploader_karma WHERE account_id = $1"
    ))
    .bind(account_id)
    .fetch_optional(conn)
    .await?
    .unwrap_or_default())
}

/// The same as [`get`], but locks the row until the transaction ends (made first when there is
/// none), so two outcomes for one account at once take turns.
pub async fn lock(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Karma> {
    sqlx::query("INSERT INTO uploader_karma (account_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM uploader_karma WHERE account_id = $1 FOR UPDATE"
    ))
    .bind(account_id)
    .fetch_one(conn)
    .await?)
}

/// Writes the row [`lock`] read, changed.
pub async fn save(conn: &mut PgConnection, account_id: Uuid, k: &Karma) -> DbResult<()> {
    sqlx::query(
        "UPDATE uploader_karma
         SET points = $2, streak = $3, last_approved_at = $4, decayed_periods = $5,
             updated_at = now()
         WHERE account_id = $1",
    )
    .bind(account_id)
    .bind(k.points)
    .bind(k.streak)
    .bind(k.last_approved_at)
    .bind(k.decayed_periods)
    .execute(conn)
    .await?;
    Ok(())
}

/// Marks an emote's listing as counted. True the first time only: the one call that may earn.
pub async fn count_emote(conn: &mut PgConnection, emote_id: Uuid) -> DbResult<bool> {
    let done =
        sqlx::query("UPDATE emotes SET karma_counted = true WHERE id = $1 AND NOT karma_counted")
            .bind(emote_id)
            .execute(conn)
            .await?;
    Ok(done.rows_affected() > 0)
}
