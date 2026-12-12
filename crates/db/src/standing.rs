//! Upload standing settings (ADR 0070): the numbers of uploader karma (ADR 0041), one row. See
//! `20270203000101_standing_settings.sql`. The api checks the numbers before saving; the table's
//! CHECKs are the backstop, answered as [`DbError::BadStandingSettings`].

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult};

/// The numbers. The defaults of the table are the ones the code used before.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Settings {
    pub threshold: i32,
    pub floor: i32,
    pub decay_floor: i32,
    pub denied_penalty: i32,
    pub removed_penalty: i32,
    pub decay_points: i32,
    pub decay_days: i32,
    pub imported_points: i32,
    pub step1_points: i32,
    pub step1_up_to: i32,
    pub step2_points: i32,
    pub step2_up_to: i32,
    pub step3_points: i32,
    pub seasonal_min_points: i32,
}

/// The settings, with when and by whom they were last saved.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Stored {
    #[sqlx(flatten)]
    pub settings: Settings,
    pub updated_at: DateTime<Utc>,
    pub updated_by: Option<Uuid>,
}

const COLS: &str = "threshold, floor, decay_floor, denied_penalty, removed_penalty, decay_points,
    decay_days, imported_points, step1_points, step1_up_to, step2_points, step2_up_to,
    step3_points, seasonal_min_points, updated_at, updated_by";

/// The settings row (the migration makes it; `None` only if it was removed by hand).
pub async fn get(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(
        sqlx::query_as(&format!("SELECT {COLS} FROM standing_settings WHERE id"))
            .fetch_optional(conn)
            .await?,
    )
}

/// The same as [`get`], but locks the row until the transaction ends, so two staff saving at once
/// take turns (the second sees the first's numbers as its `before`).
pub async fn lock(conn: &mut PgConnection) -> DbResult<Option<Stored>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLS} FROM standing_settings WHERE id FOR UPDATE"
    ))
    .fetch_optional(conn)
    .await?)
}

/// Saves `s` as the settings, by `by`. A CHECK the numbers break is
/// [`DbError::BadStandingSettings`] with the constraint's name.
pub async fn set(conn: &mut PgConnection, s: &Settings, by: Uuid) -> DbResult<Stored> {
    sqlx::query_as(&format!(
        "INSERT INTO standing_settings (id, threshold, floor, decay_floor, denied_penalty,
             removed_penalty, decay_points, decay_days, imported_points, step1_points,
             step1_up_to, step2_points, step2_up_to, step3_points, seasonal_min_points,
             updated_at, updated_by)
         VALUES (true, $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, now(), $15)
         ON CONFLICT (id) DO UPDATE SET
             threshold = EXCLUDED.threshold, floor = EXCLUDED.floor,
             decay_floor = EXCLUDED.decay_floor, denied_penalty = EXCLUDED.denied_penalty,
             removed_penalty = EXCLUDED.removed_penalty, decay_points = EXCLUDED.decay_points,
             decay_days = EXCLUDED.decay_days, imported_points = EXCLUDED.imported_points,
             step1_points = EXCLUDED.step1_points, step1_up_to = EXCLUDED.step1_up_to,
             step2_points = EXCLUDED.step2_points, step2_up_to = EXCLUDED.step2_up_to,
             step3_points = EXCLUDED.step3_points,
             seasonal_min_points = EXCLUDED.seasonal_min_points,
             updated_at = now(), updated_by = EXCLUDED.updated_by
         RETURNING {COLS}"
    ))
    .bind(s.threshold)
    .bind(s.floor)
    .bind(s.decay_floor)
    .bind(s.denied_penalty)
    .bind(s.removed_penalty)
    .bind(s.decay_points)
    .bind(s.decay_days)
    .bind(s.imported_points)
    .bind(s.step1_points)
    .bind(s.step1_up_to)
    .bind(s.step2_points)
    .bind(s.step2_up_to)
    .bind(s.step3_points)
    .bind(s.seasonal_min_points)
    .bind(by)
    .fetch_one(conn)
    .await
    .map_err(|err| match check_violation(&err) {
        Some(constraint) => DbError::BadStandingSettings(constraint),
        None => err.into(),
    })
}

/// The constraint a CHECK violation (`23514`) hit.
fn check_violation(err: &sqlx::Error) -> Option<String> {
    let db = err.as_database_error()?;
    (db.code().as_deref() == Some("23514"))
        .then(|| db.constraint().unwrap_or("standing_settings").to_owned())
}
