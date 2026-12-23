//! Reports on emotes, on profile pictures and on offline screens. See
//! `20261118000006_moderation.sql`, `20270116000101_picture_reports.sql` and
//! `20270304000101_offline_screens.sql`.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, unique_violation};
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Report {
    pub id: Uuid,
    /// The reported emote; null for a picture report.
    pub emote_id: Option<Uuid>,
    /// `emote`, `avatar` or `offline_screen`.
    pub kind: String,
    /// The reported picture (`account_avatars`); null for an emote report, and once the picture is gone.
    pub avatar_id: Option<Uuid>,
    /// The reported picture's hash, kept after the picture is gone; null for an emote report.
    pub avatar_sha256: Option<Vec<u8>>,
    /// The reported offline screen; null for the other kinds, and once the screen is gone.
    pub offline_screen_id: Option<Uuid>,
    /// Its hash, kept after the screen is gone.
    pub offline_screen_sha256: Option<Vec<u8>>,
    pub reporter_id: Option<Uuid>,
    pub reason: String,
    /// `open`, `dismissed` or `actioned`.
    pub state: String,
    pub resolved_by: Option<Uuid>,
    pub resolution: Option<String>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

const REPORT: &str = "id, emote_id, kind, avatar_id, avatar_sha256, offline_screen_id, offline_screen_sha256, reporter_id, reason, state, resolved_by, resolution, created_at, resolved_at";

/// The reports an account filed, newest first (for the data export).
pub async fn filed_by(conn: &mut PgConnection, reporter_id: Uuid) -> DbResult<Vec<Report>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REPORT} FROM reports WHERE reporter_id = $1 ORDER BY created_at DESC, id DESC"
    ))
    .bind(reporter_id)
    .fetch_all(conn)
    .await?)
}

/// Files a report. `AlreadyInSet` stands for "this reporter has an open report on it".
pub async fn create(
    conn: &mut PgConnection,
    emote_id: Uuid,
    reporter_id: Uuid,
    reason: &str,
) -> DbResult<Report> {
    sqlx::query_as(&format!(
        "INSERT INTO reports (id, emote_id, reporter_id, reason) VALUES ($1, $2, $3, $4)
         RETURNING {REPORT}"
    ))
    .bind(new_id())
    .bind(emote_id)
    .bind(reporter_id)
    .bind(reason)
    .fetch_one(conn)
    .await
    .map_err(|err| match unique_violation(&err) {
        Some("reports_one_open") => DbError::AlreadyInSet,
        _ => err.into(),
    })
}

/// Files a report on one picture of an account (`account_avatars` row), keeping its hash.
/// `AlreadyInSet` stands for "this reporter has an open report on it".
pub async fn create_avatar(
    conn: &mut PgConnection,
    avatar_id: Uuid,
    sha256: &[u8],
    reporter_id: Uuid,
    reason: &str,
) -> DbResult<Report> {
    sqlx::query_as(&format!(
        "INSERT INTO reports (id, kind, avatar_id, avatar_sha256, reporter_id, reason)
         VALUES ($1, 'avatar', $2, $3, $4, $5)
         RETURNING {REPORT}"
    ))
    .bind(new_id())
    .bind(avatar_id)
    .bind(sha256)
    .bind(reporter_id)
    .bind(reason)
    .fetch_one(conn)
    .await
    .map_err(|err| match unique_violation(&err) {
        Some("reports_one_open_avatar") => DbError::AlreadyInSet,
        _ => err.into(),
    })
}

/// Files a report on one offline screen, keeping its hash. `AlreadyInSet` stands for "this reporter
/// has an open report on it".
pub async fn create_offline_screen(
    conn: &mut PgConnection,
    screen_id: Uuid,
    sha256: &[u8],
    reporter_id: Uuid,
    reason: &str,
) -> DbResult<Report> {
    sqlx::query_as(&format!(
        "INSERT INTO reports (id, kind, offline_screen_id, offline_screen_sha256, reporter_id, reason)
         VALUES ($1, 'offline_screen', $2, $3, $4, $5)
         RETURNING {REPORT}"
    ))
    .bind(new_id())
    .bind(screen_id)
    .bind(sha256)
    .bind(reporter_id)
    .bind(reason)
    .fetch_one(conn)
    .await
    .map_err(|err| match unique_violation(&err) {
        Some("reports_one_open_offline_screen") => DbError::AlreadyInSet,
        _ => err.into(),
    })
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Report>> {
    Ok(
        sqlx::query_as(&format!("SELECT {REPORT} FROM reports WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Open reports, oldest first, and how many there are.
pub async fn open(
    conn: &mut PgConnection,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<Report>, i64)> {
    let items = sqlx::query_as(&format!(
        "SELECT {REPORT} FROM reports WHERE state = 'open'
         ORDER BY created_at, id LIMIT $1 OFFSET $2"
    ))
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar("SELECT count(*) FROM reports WHERE state = 'open'")
        .fetch_one(conn)
        .await?;
    Ok((items, total))
}

/// Reports on emotes `owner` owns and on pictures and offline screens of their account, in every state, newest first.
pub async fn about_owner(
    conn: &mut PgConnection,
    owner: Uuid,
    limit: i64,
) -> DbResult<Vec<Report>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REPORT} FROM reports
         WHERE emote_id IN (SELECT id FROM emotes WHERE owner_account_id = $1)
            OR avatar_id IN (SELECT id FROM account_avatars WHERE account_id = $1)
            OR offline_screen_id IN (SELECT id FROM offline_screens WHERE account_id = $1)
         ORDER BY created_at DESC, id DESC LIMIT $2"
    ))
    .bind(owner)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Reports `reporter` filed, in every state, newest first.
pub async fn by_reporter(
    conn: &mut PgConnection,
    reporter: Uuid,
    limit: i64,
) -> DbResult<Vec<Report>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {REPORT} FROM reports WHERE reporter_id = $1
         ORDER BY created_at DESC, id DESC LIMIT $2"
    ))
    .bind(reporter)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Closes an open report. `None` if it wasn't open.
pub async fn resolve(
    conn: &mut PgConnection,
    id: Uuid,
    state: &str,
    by: Uuid,
    resolution: Option<&str>,
) -> DbResult<Option<Report>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE reports SET state = $2, resolved_by = $3, resolution = $4, resolved_at = now()
         WHERE id = $1 AND state = 'open'
         RETURNING {REPORT}"
    ))
    .bind(id)
    .bind(state)
    .bind(by)
    .bind(resolution)
    .fetch_optional(conn)
    .await?)
}

/// Closes every open report on `emote_ids` as actioned (after a takedown). Returns how many.
pub async fn action_all(
    conn: &mut PgConnection,
    emote_ids: &[Uuid],
    by: Uuid,
    resolution: &str,
) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE reports
         SET state = 'actioned', resolved_by = $2, resolution = $3, resolved_at = now()
         WHERE emote_id = ANY($1) AND state = 'open'",
    )
    .bind(emote_ids)
    .bind(by)
    .bind(resolution)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Closes the open reports on these pictures (call before the rows are deleted: the link to a
/// deleted row is cleared). `by` is the moderator, or null when the owner or an erase did it.
/// Returns how many.
pub async fn close_for_avatars(
    conn: &mut PgConnection,
    avatar_ids: &[Uuid],
    state: &str,
    by: Option<Uuid>,
    resolution: &str,
) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE reports
         SET state = $2, resolved_by = $3, resolution = $4, resolved_at = now()
         WHERE avatar_id = ANY($1) AND state = 'open'",
    )
    .bind(avatar_ids)
    .bind(state)
    .bind(by)
    .bind(resolution)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Closes the open reports on these accounts' pictures of these bytes as actioned, before a staff
/// removal deletes the rows. Returns how many.
pub async fn action_for_picture_content(
    conn: &mut PgConnection,
    sha256: &[u8],
    accounts: &[Uuid],
    by: Uuid,
    resolution: &str,
) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE reports
         SET state = 'actioned', resolved_by = $3, resolution = $4, resolved_at = now()
         WHERE state = 'open' AND avatar_id IN (
             SELECT id FROM account_avatars WHERE sha256 = $1 AND account_id = ANY($2))",
    )
    .bind(sha256)
    .bind(accounts)
    .bind(by)
    .bind(resolution)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Closes the open reports on these offline screens, as [`close_for_avatars`] does for pictures.
pub async fn close_for_offline_screens(
    conn: &mut PgConnection,
    screen_ids: &[Uuid],
    state: &str,
    by: Option<Uuid>,
    resolution: &str,
) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE reports
         SET state = $2, resolved_by = $3, resolution = $4, resolved_at = now()
         WHERE offline_screen_id = ANY($1) AND state = 'open'",
    )
    .bind(screen_ids)
    .bind(state)
    .bind(by)
    .bind(resolution)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Closes the open reports on these accounts' offline screens of these bytes as actioned, before a
/// staff removal deletes the rows. Returns how many.
pub async fn action_for_offline_screen_content(
    conn: &mut PgConnection,
    sha256: &[u8],
    accounts: &[Uuid],
    by: Uuid,
    resolution: &str,
) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE reports
         SET state = 'actioned', resolved_by = $3, resolution = $4, resolved_at = now()
         WHERE state = 'open' AND offline_screen_id IN (
             SELECT id FROM offline_screens WHERE sha256 = $1 AND account_id = ANY($2))",
    )
    .bind(sha256)
    .bind(accounts)
    .bind(by)
    .bind(resolution)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Reports filed by `reporter` since `since`, for the per-account limit: every report
/// here and reports on seasonal links (ADR 0063) share it.
pub async fn count_by_since(
    conn: &mut PgConnection,
    reporter: Uuid,
    since: DateTime<Utc>,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM reports WHERE reporter_id = $1 AND created_at >= $2)
              + (SELECT count(*) FROM seasonal_link_reports
                  WHERE reporter_id = $1 AND created_at >= $2)",
    )
    .bind(reporter)
    .bind(since)
    .fetch_one(conn)
    .await?)
}
