//! The shop's pause switch and banner (ADR 0076): one row, `shop_settings`.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Stored {
    pub paused: bool,
    pub paused_at: Option<DateTime<Utc>>,
    pub banner_text: Option<String>,
    pub banner_link: Option<String>,
    /// `neutral`, `info` or `warning`.
    pub banner_tone: String,
    pub banner_enabled: bool,
    pub banner_starts_at: Option<DateTime<Utc>>,
    pub banner_ends_at: Option<DateTime<Utc>>,
    pub banner_version: i32,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Option<Uuid>,
}

/// A banner as the api checked it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub text: String,
    pub link: Option<String>,
    pub tone: String,
    pub enabled: bool,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
}

const COLS: &str = "paused, paused_at, banner_text, banner_link, banner_tone, banner_enabled, \
                    banner_starts_at, banner_ends_at, banner_version, updated_at, updated_by";

/// The row, if there is one (the migration writes it).
pub async fn get(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(
        sqlx::query_as(&format!("SELECT {COLS} FROM shop_settings WHERE id"))
            .fetch_optional(conn)
            .await?,
    )
}

/// Whether new checkouts are paused.
pub async fn paused(conn: &mut PgConnection) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT paused FROM shop_settings WHERE id")
            .fetch_optional(conn)
            .await?
            .unwrap_or(false),
    )
}

/// The row, locked until the transaction ends.
pub async fn lock(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM shop_settings WHERE id FOR UPDATE"
    ))
    .fetch_optional(conn)
    .await?)
}

/// Pauses or resumes new checkouts.
pub async fn set_paused(conn: &mut PgConnection, paused: bool, by: Uuid) -> DbResult<Stored> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO shop_settings (id, paused, paused_at, updated_at, updated_by)
         VALUES (true, $1, CASE WHEN $1 THEN now() END, now(), $2)
         ON CONFLICT (id) DO UPDATE SET
             paused = EXCLUDED.paused,
             paused_at = CASE WHEN EXCLUDED.paused THEN coalesce(shop_settings.paused_at, now()) END,
             updated_at = now(), updated_by = EXCLUDED.updated_by
         RETURNING {COLS}"
    ))
    .bind(paused)
    .bind(by)
    .fetch_one(conn)
    .await?)
}

/// Saves the banner (`None` removes it). The version goes up when its text, link or tone
/// changes, so a dismissed banner shows again.
pub async fn set_banner(
    conn: &mut PgConnection,
    banner: Option<&Banner>,
    by: Uuid,
) -> DbResult<Stored> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO shop_settings (id, banner_text, banner_link, banner_tone, banner_enabled,
                                    banner_starts_at, banner_ends_at, banner_version,
                                    updated_at, updated_by)
         VALUES (true, $1, $2, coalesce($3, 'info'), coalesce($4, false), $5, $6,
                 CASE WHEN $1::text IS NULL THEN 0 ELSE 1 END, now(), $7)
         ON CONFLICT (id) DO UPDATE SET
             banner_version = shop_settings.banner_version
                 + CASE WHEN EXCLUDED.banner_text IS NOT NULL
                         AND (shop_settings.banner_text IS DISTINCT FROM EXCLUDED.banner_text
                              OR shop_settings.banner_link IS DISTINCT FROM EXCLUDED.banner_link
                              OR shop_settings.banner_tone IS DISTINCT FROM EXCLUDED.banner_tone)
                        THEN 1 ELSE 0 END,
             banner_text = EXCLUDED.banner_text,
             banner_link = EXCLUDED.banner_link,
             banner_tone = EXCLUDED.banner_tone,
             banner_enabled = EXCLUDED.banner_enabled,
             banner_starts_at = EXCLUDED.banner_starts_at,
             banner_ends_at = EXCLUDED.banner_ends_at,
             updated_at = now(), updated_by = EXCLUDED.updated_by
         RETURNING {COLS}"
    ))
    .bind(banner.map(|b| b.text.as_str()))
    .bind(banner.and_then(|b| b.link.as_deref()))
    .bind(banner.map(|b| b.tone.as_str()))
    .bind(banner.map(|b| b.enabled))
    .bind(banner.and_then(|b| b.starts_at))
    .bind(banner.and_then(|b| b.ends_at))
    .bind(by)
    .fetch_one(conn)
    .await?)
}
