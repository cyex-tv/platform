//! The layout of the shop page (ADR 0119): one row, `shop_layout`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Stored {
    /// 0: nothing was saved yet.
    pub version: i32,
    /// `shelves` or `grid`.
    pub rest: String,
    /// The rows, as the api wrote them.
    pub rows: Value,
}

const COLS: &str = "version, rest, rows";

/// The layout, if one was saved.
pub async fn get(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM shop_layout WHERE id AND version > 0"
    ))
    .fetch_optional(conn)
    .await?)
}

/// The layout, locked until the transaction ends. Before the first save it makes the row at
/// version 0, so two first saves wait for each other too. Run it in a transaction.
pub async fn lock(conn: &mut PgConnection) -> DbResult<Stored> {
    sqlx::query("INSERT INTO shop_layout (id) VALUES (true) ON CONFLICT (id) DO NOTHING")
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM shop_layout WHERE id FOR UPDATE"
    ))
    .fetch_one(conn)
    .await?)
}

/// Replaces the layout locked by [`lock`]; its version goes up by one.
pub async fn save(conn: &mut PgConnection, rest: &str, rows: &Value, by: Uuid) -> DbResult<Stored> {
    Ok(sqlx::query_as(&format!(
        "UPDATE shop_layout SET version = version + 1, rest = $1, rows = $2,
                updated_at = now(), updated_by = $3
         WHERE id
         RETURNING {COLS}"
    ))
    .bind(rest)
    .bind(rows)
    .bind(by)
    .fetch_one(conn)
    .await?)
}

/// Which of `items` aren't deleted; with a time, which of them are on sale then, as
/// [`crate::shop::items`] lists them.
pub async fn listed(
    conn: &mut PgConnection,
    items: &[Uuid],
    on_sale_at: Option<DateTime<Utc>>,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT id FROM shop_items WHERE {} AND id = ANY($2)",
        crate::shop::LISTED
    ))
    .bind(on_sale_at)
    .bind(items)
    .fetch_all(conn)
    .await?)
}
