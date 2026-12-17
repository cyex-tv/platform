//! The site announcement: one line staff put under the header for everyone. See
//! `20261208001301_announcements_prefs.sql`.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Announcement {
    pub id: Uuid,
    /// `info`, `maintenance` or `campaign`.
    pub kind: String,
    pub body: String,
    pub link_url: Option<String>,
    pub link_label: Option<String>,
    pub emote_id: Option<Uuid>,
    pub badge_id: Option<Uuid>,
    /// One or more of `banner`, `popup` and `inbox`.
    pub types: Vec<String>,
    /// The heading of the pop-up and the inbox item.
    pub title: Option<String>,
    /// The longer text of the pop-up and the inbox item.
    pub details: Option<String>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// What staff write: everything but the times the database keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    pub kind: String,
    pub body: String,
    pub link_url: Option<String>,
    pub link_label: Option<String>,
    pub emote_id: Option<Uuid>,
    pub badge_id: Option<Uuid>,
    pub types: Vec<String>,
    pub title: Option<String>,
    pub details: Option<String>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str = "id, kind, body, link_url, link_label, emote_id, badge_id, types, title, \
                       details, starts_at, ends_at, ended_at, created_by, created_at, updated_at";

/// The banner shown at `at`: a banner, not ended, started (or without a start) and not over; the latest start
/// wins (one without a start counts from when it was made).
pub async fn live_at(conn: &mut PgConnection, at: DateTime<Utc>) -> DbResult<Option<Announcement>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM announcements
         WHERE ended_at IS NULL AND 'banner' = ANY(types)
           AND (starts_at IS NULL OR starts_at <= $1)
           AND (ends_at IS NULL OR ends_at > $1)
         ORDER BY coalesce(starts_at, created_at) DESC, created_at DESC, id DESC
         LIMIT 1"
    ))
    .bind(at)
    .fetch_optional(conn)
    .await?)
}

/// The pop-ups shown at `at`, newest first, at most `limit`: the same window as the banner.
pub async fn live_popups(
    conn: &mut PgConnection,
    at: DateTime<Utc>,
    limit: i64,
) -> DbResult<Vec<Announcement>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM announcements
         WHERE ended_at IS NULL AND 'popup' = ANY(types)
           AND (starts_at IS NULL OR starts_at <= $1)
           AND (ends_at IS NULL OR ends_at > $1)
         ORDER BY coalesce(starts_at, created_at) DESC, created_at DESC, id DESC
         LIMIT $2"
    ))
    .bind(at)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The newest first, at most `limit`, ended ones too.
pub async fn list(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<Announcement>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM announcements ORDER BY created_at DESC, id DESC LIMIT $1"
    ))
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Locks the row for a change.
pub async fn lock(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Announcement>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM announcements WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

pub async fn create(conn: &mut PgConnection, by: Uuid, f: &Fields) -> DbResult<Announcement> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO announcements
             (id, kind, body, link_url, link_label, emote_id, badge_id, types, title, details,
              starts_at, ends_at, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING {COLUMNS}"
    ))
    .bind(new_id())
    .bind(&f.kind)
    .bind(&f.body)
    .bind(&f.link_url)
    .bind(&f.link_label)
    .bind(f.emote_id)
    .bind(f.badge_id)
    .bind(&f.types)
    .bind(&f.title)
    .bind(&f.details)
    .bind(f.starts_at)
    .bind(f.ends_at)
    .bind(by)
    .fetch_one(conn)
    .await?)
}

pub async fn update(conn: &mut PgConnection, id: Uuid, f: &Fields) -> DbResult<Announcement> {
    Ok(sqlx::query_as(&format!(
        "UPDATE announcements
         SET kind = $2, body = $3, link_url = $4, link_label = $5, emote_id = $6, badge_id = $7,
             types = $8, title = $9, details = $10, starts_at = $11, ends_at = $12,
             updated_at = now()
         WHERE id = $1
         RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(&f.kind)
    .bind(&f.body)
    .bind(&f.link_url)
    .bind(&f.link_label)
    .bind(f.emote_id)
    .bind(f.badge_id)
    .bind(&f.types)
    .bind(&f.title)
    .bind(&f.details)
    .bind(f.starts_at)
    .bind(f.ends_at)
    .fetch_one(conn)
    .await?)
}

/// Ends it now. `None` when it was already ended.
pub async fn end(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Announcement>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE announcements SET ended_at = now(), updated_at = now()
         WHERE id = $1 AND ended_at IS NULL
         RETURNING {COLUMNS}"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Whether a badge with this ID exists.
pub async fn badge_exists(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM badges WHERE id = $1)")
            .bind(id)
            .fetch_one(conn)
            .await?,
    )
}

// The inbox: announcements of type `inbox` are one row for everyone, not a notification per
// account (ADR 0075). An account sees one from when it was published for 60 days, unless staff
// end it early or the account turned `site.announcement` notifications off, and not before the
// account existed. What it has read is one row each in `announcement_reads`.

/// Which inbox announcements an account sees (`$1` is its ID).
const INBOX_VISIBLE: &str = "a.ended_at IS NULL AND 'inbox' = ANY(a.types)
    AND coalesce(a.starts_at, a.created_at) <= now()
    AND coalesce(a.starts_at, a.created_at) > now() - interval '60 days'
    AND coalesce(a.starts_at, a.created_at) >= (SELECT created_at FROM accounts WHERE id = $1)
    AND NOT EXISTS (SELECT 1 FROM account_prefs p
                    WHERE p.account_id = $1 AND 'site.announcement' = ANY(p.notify_off))";

/// The inbox announcements of an account as notifications (kind `site.announcement`, the
/// announcement's ID as the notification's), newest first, at most `limit`.
pub async fn inbox_list(
    conn: &mut PgConnection,
    account_id: Uuid,
    unread_only: bool,
    limit: i64,
) -> DbResult<Vec<crate::notifications::Notification>> {
    Ok(sqlx::query_as(&format!(
        "SELECT a.id, $1::uuid AS account_id, 'site.announcement' AS kind,
                jsonb_strip_nulls(jsonb_build_object(
                    'title', a.title, 'text', a.body, 'details', a.details,
                    'link_url', a.link_url, 'link_label', a.link_label)) AS payload,
                coalesce(a.starts_at, a.created_at) AS created_at, r.read_at
         FROM announcements a
         LEFT JOIN announcement_reads r ON r.announcement_id = a.id AND r.account_id = $1
         WHERE {INBOX_VISIBLE} AND (NOT $2 OR r.read_at IS NULL)
         ORDER BY coalesce(a.starts_at, a.created_at) DESC, a.id DESC
         LIMIT $3"
    ))
    .bind(account_id)
    .bind(unread_only)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// How many inbox announcements an account sees and hasn't read.
pub async fn inbox_unread(conn: &mut PgConnection, account_id: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT count(*) FROM announcements a
         WHERE {INBOX_VISIBLE}
           AND NOT EXISTS (SELECT 1 FROM announcement_reads r
                           WHERE r.announcement_id = a.id AND r.account_id = $1)"
    ))
    .bind(account_id)
    .fetch_one(conn)
    .await?)
}

/// Marks the inbox announcements an account sees read: the given ones, or all when `only` is
/// `None`. Returns how many changed.
pub async fn inbox_mark_read(
    conn: &mut PgConnection,
    account_id: Uuid,
    only: Option<&[Uuid]>,
) -> DbResult<u64> {
    let done = sqlx::query(&format!(
        "INSERT INTO announcement_reads (account_id, announcement_id)
         SELECT $1, a.id FROM announcements a
         WHERE {INBOX_VISIBLE} AND ($2::uuid[] IS NULL OR a.id = ANY($2))
         ON CONFLICT DO NOTHING"
    ))
    .bind(account_id)
    .bind(only)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}
