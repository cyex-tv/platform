//! Messages staff write to chosen accounts (ADR 0123). See `20270406000101_staff_messages.sql`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct StaffMessage {
    pub id: Uuid,
    pub tone: String,
    pub types: Vec<String>,
    pub title: String,
    pub body: String,
    pub show_sender: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub withdrawn_at: Option<DateTime<Utc>>,
    pub withdrawn_by: Option<Uuid>,
}

const MESSAGE: &str = "m.id, m.tone, m.types, m.title, m.body, m.show_sender, m.created_by, \
                       m.created_at, m.withdrawn_at, m.withdrawn_by";

pub struct NewMessage<'a> {
    pub tone: &'a str,
    pub types: &'a [String],
    pub title: &'a str,
    pub body: &'a str,
    pub show_sender: bool,
    pub created_by: Uuid,
}

/// Locks the sender's account row, so two sends at once count each other, and returns how many
/// messages it sent since `since` and when the oldest of those was.
pub async fn sent_since(
    conn: &mut PgConnection,
    sender: Uuid,
    since: DateTime<Utc>,
) -> DbResult<(i64, Option<DateTime<Utc>>)> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(sender)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(
        "SELECT count(*), min(created_at) FROM staff_messages
         WHERE created_by = $1 AND created_at > $2",
    )
    .bind(sender)
    .bind(since)
    .fetch_one(conn)
    .await?)
}

/// Which of `accounts` exist and aren't deleted. Locked against an erase until the send commits.
pub async fn reachable(conn: &mut PgConnection, accounts: &[Uuid]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM accounts WHERE id = ANY($1) AND deleted_at IS NULL ORDER BY id FOR KEY SHARE",
    )
    .bind(accounts)
    .fetch_all(conn)
    .await?)
}

/// The most senior role among `accounts`, invisible ones included. None when none of them has one.
pub async fn highest_position(conn: &mut PgConnection, accounts: &[Uuid]) -> DbResult<Option<i32>> {
    Ok(sqlx::query_scalar(
        "SELECT max(r.position) FROM account_roles ar JOIN roles r ON r.id = ar.role_id
         WHERE ar.account_id = ANY($1)",
    )
    .bind(accounts)
    .fetch_one(conn)
    .await?)
}

/// Stores a message for `accounts`; with `notice` (kind and payload, for the `inbox` type) each
/// also gets a notification.
pub async fn create(
    conn: &mut PgConnection,
    new: &NewMessage<'_>,
    accounts: &[Uuid],
    notice: Option<(&str, Value)>,
) -> DbResult<StaffMessage> {
    let row: StaffMessage = sqlx::query_as(&format!(
        "INSERT INTO staff_messages AS m (id, tone, types, title, body, show_sender, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {MESSAGE}"
    ))
    .bind(new_id())
    .bind(new.tone)
    .bind(new.types)
    .bind(new.title)
    .bind(new.body)
    .bind(new.show_sender)
    .bind(new.created_by)
    .fetch_one(&mut *conn)
    .await?;
    let notes: Vec<Option<Uuid>> = accounts
        .iter()
        .map(|_| notice.as_ref().map(|_| new_id()))
        .collect();
    sqlx::query(
        "INSERT INTO staff_message_recipients (message_id, account_id, notification_id)
         SELECT $1, t.account_id, t.note FROM unnest($2::uuid[], $3::uuid[]) AS t(account_id, note)",
    )
    .bind(row.id)
    .bind(accounts)
    .bind(&notes)
    .execute(&mut *conn)
    .await?;
    if let Some((kind, payload)) = notice {
        sqlx::query(
            "INSERT INTO notifications (id, account_id, kind, payload)
             SELECT r.notification_id, r.account_id, $2, $3
             FROM staff_message_recipients r WHERE r.message_id = $1",
        )
        .bind(row.id)
        .bind(kind)
        .bind(payload)
        .execute(conn)
        .await?;
    }
    Ok(row)
}

/// A message still open for an account: where it hasn't been closed yet.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct OpenMessage {
    #[sqlx(flatten)]
    pub message: StaffMessage,
    pub banner: bool,
    pub popup: bool,
}

/// The messages `account` hasn't closed everywhere they show as a banner or a pop-up, newest
/// first. Withdrawn ones are gone.
pub async fn open_for(
    conn: &mut PgConnection,
    account: Uuid,
    limit: i64,
) -> DbResult<Vec<OpenMessage>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {MESSAGE},
                ('banner' = ANY(m.types) AND r.banner_closed_at IS NULL) AS banner,
                ('popup' = ANY(m.types) AND r.popup_closed_at IS NULL) AS popup
         FROM staff_message_recipients r JOIN staff_messages m ON m.id = r.message_id
         WHERE r.account_id = $1 AND m.withdrawn_at IS NULL
           AND (('banner' = ANY(m.types) AND r.banner_closed_at IS NULL)
             OR ('popup' = ANY(m.types) AND r.popup_closed_at IS NULL))
         ORDER BY r.message_id DESC LIMIT $2"
    ))
    .bind(account)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Closes a message's banner (or its pop-up) for `account` and marks its inbox item read. False
/// when the message didn't go to this account.
pub async fn close(
    conn: &mut PgConnection,
    account: Uuid,
    message: Uuid,
    popup: bool,
) -> DbResult<bool> {
    let note: Option<Option<Uuid>> = sqlx::query_scalar(
        "UPDATE staff_message_recipients
         SET banner_closed_at = CASE WHEN $3 THEN banner_closed_at ELSE coalesce(banner_closed_at, now()) END,
             popup_closed_at = CASE WHEN $3 THEN coalesce(popup_closed_at, now()) ELSE popup_closed_at END
         WHERE account_id = $1 AND message_id = $2
         RETURNING notification_id",
    )
    .bind(account)
    .bind(message)
    .bind(popup)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(note) = note else {
        return Ok(false);
    };
    if let Some(note) = note {
        crate::notifications::mark_read_ids(conn, account, &[note]).await?;
    }
    Ok(true)
}

/// A message with how many it went to and how many have seen it (closed it, or read it in their
/// inbox).
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct SentMessage {
    #[sqlx(flatten)]
    pub message: StaffMessage,
    pub recipients: i64,
    pub seen: i64,
}

const SEEN_AT: &str = "least(r.banner_closed_at, r.popup_closed_at, n.read_at)";

/// The sent messages, newest first, older than `before`; only those that went to `account` when
/// one is given.
pub async fn sent(
    conn: &mut PgConnection,
    before: Option<Uuid>,
    account: Option<Uuid>,
    limit: i64,
) -> DbResult<Vec<SentMessage>> {
    Ok(sqlx::query_as(&format!(
        "WITH page AS (
             SELECT {MESSAGE} FROM staff_messages m
             WHERE ($1::uuid IS NULL OR m.id < $1)
               AND ($2::uuid IS NULL OR EXISTS (SELECT 1 FROM staff_message_recipients r
                                                WHERE r.message_id = m.id AND r.account_id = $2))
             ORDER BY m.id DESC LIMIT $3)
         SELECT m.*, c.recipients, c.seen
         FROM page m, LATERAL (
             SELECT count(*) AS recipients, count({SEEN_AT}) AS seen
             FROM staff_message_recipients r
             JOIN accounts a ON a.id = r.account_id AND a.deleted_at IS NULL
             LEFT JOIN notifications n ON n.id = r.notification_id
             WHERE r.message_id = m.id) c
         ORDER BY m.id DESC"
    ))
    .bind(before)
    .bind(account)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

pub async fn sent_one(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<SentMessage>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {MESSAGE}, c.recipients, c.seen
         FROM staff_messages m, LATERAL (
             SELECT count(*) AS recipients, count({SEEN_AT}) AS seen
             FROM staff_message_recipients r
             JOIN accounts a ON a.id = r.account_id AND a.deleted_at IS NULL
             LEFT JOIN notifications n ON n.id = r.notification_id
             WHERE r.message_id = m.id) c
         WHERE m.id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Whom a message went to, and when each saw it.
pub async fn recipients(
    conn: &mut PgConnection,
    message: Uuid,
) -> DbResult<Vec<(Uuid, Option<DateTime<Utc>>)>> {
    Ok(sqlx::query_as(&format!(
        "SELECT r.account_id, {SEEN_AT}
         FROM staff_message_recipients r
         LEFT JOIN notifications n ON n.id = r.notification_id
         WHERE r.message_id = $1 ORDER BY r.account_id"
    ))
    .bind(message)
    .fetch_all(conn)
    .await?)
}

/// Takes a message back: it leaves every banner, pop-up and inbox. Who had read it in their inbox
/// still counts as having seen it. False when it was withdrawn already or never was.
pub async fn withdraw(conn: &mut PgConnection, id: Uuid, by: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE staff_messages SET withdrawn_at = now(), withdrawn_by = $2
         WHERE id = $1 AND withdrawn_at IS NULL",
    )
    .bind(id)
    .bind(by)
    .execute(&mut *conn)
    .await?
    .rows_affected()
        == 1;
    if !done {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE staff_message_recipients r
         SET banner_closed_at = least(r.banner_closed_at, n.read_at)
         FROM notifications n
         WHERE r.message_id = $1 AND n.id = r.notification_id AND n.read_at IS NOT NULL",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM notifications n USING staff_message_recipients r
         WHERE r.message_id = $1 AND n.id = r.notification_id",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(true)
}

/// Every message an account got, newest first (for its data export).
pub async fn all_for(
    conn: &mut PgConnection,
    account: Uuid,
    limit: i64,
) -> DbResult<Vec<StaffMessage>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {MESSAGE} FROM staff_message_recipients r JOIN staff_messages m ON m.id = r.message_id
         WHERE r.account_id = $1 ORDER BY r.message_id DESC LIMIT $2"
    ))
    .bind(account)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}
