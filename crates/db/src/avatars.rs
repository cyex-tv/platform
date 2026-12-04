//! Custom profile pictures (ADR 0051): an account's history of up to 5, which one shows, and
//! staff restrictions on uploading them. See `20270114000101_profile_pictures.sql`.

use chrono::{DateTime, Utc};
use cyex_tv_shared::avatars::{HISTORY_CAP, to_drop};
use cyex_tv_shared::model::Platform;
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;

/// Lower-case hex of a hash.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// The worker job that makes a picture's files.
pub const TRANSCODE_JOB: &str = "avatar.transcode";
/// The worker job that deletes a hash's files once nothing names it (or at once, `force`).
pub const DELETE_JOB: &str = "avatar.delete";
/// What an open report on a picture says when its owner (or an erase) deletes the picture.
pub const GONE_BY_OWNER: &str = "The picture was deleted.";

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Avatar {
    pub id: Uuid,
    pub account_id: Uuid,
    pub sha256: Vec<u8>,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    pub frame_count: i32,
    pub animated: bool,
    /// `processing`, `ready` or `failed`.
    pub state: String,
    pub error: Option<String>,
    pub variants: Value,
    pub created_at: DateTime<Utc>,
}

const AVATAR: &str = "id, account_id, sha256, mime, width, height, frame_count, animated, state, error, variants, created_at";

/// A picture to record.
#[derive(Clone, Copy, Debug)]
pub struct NewAvatar<'a> {
    pub sha256: &'a [u8],
    pub mime: &'a str,
    pub width: i32,
    pub height: i32,
    pub frame_count: i32,
    pub animated: bool,
}

/// What recording an upload did.
#[derive(Clone, Debug, PartialEq)]
pub struct Inserted {
    pub avatar: Avatar,
    /// False when the account had uploaded the same bytes before: that row is current again.
    pub created: bool,
    /// The picture the upload pushed out of the history (its row is gone).
    pub dropped: Option<Avatar>,
}

/// Records an upload and makes it the current picture. The account row is locked, so two
/// uploads at once can't both keep 5. The same bytes again reuse their row (moved to the front);
/// otherwise, with 5 kept, the oldest that isn't current is deleted.
pub async fn insert(
    conn: &mut PgConnection,
    account: Uuid,
    new: &NewAvatar<'_>,
) -> DbResult<Inserted> {
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_avatar_id FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(account)
            .fetch_one(&mut *conn)
            .await?;
    let again: Option<Avatar> = sqlx::query_as(&format!(
        "UPDATE account_avatars SET created_at = now(),
                state = CASE WHEN state = 'failed' THEN 'processing' ELSE state END,
                error = NULL
          WHERE account_id = $1 AND sha256 = $2 RETURNING {AVATAR}"
    ))
    .bind(account)
    .bind(new.sha256)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(avatar) = again {
        use_when_ready(conn, account, avatar.id).await?;
        return Ok(Inserted {
            avatar,
            created: false,
            dropped: None,
        });
    }
    let history = list(conn, account).await?;
    let marks: Vec<(Uuid, bool, bool)> = history
        .iter()
        .map(|a| (a.id, Some(a.id) == current, a.state == "failed"))
        .collect();
    let mut dropped = None;
    if let Some(drop_id) = to_drop(&marks) {
        crate::reports::close_for_avatars(conn, &[drop_id], "dismissed", None, GONE_BY_OWNER)
            .await?;
        dropped = sqlx::query_as(&format!(
            "DELETE FROM account_avatars WHERE id = $1 RETURNING {AVATAR}"
        ))
        .bind(drop_id)
        .fetch_optional(&mut *conn)
        .await?;
    }
    debug_assert!(history.len() <= HISTORY_CAP);
    let avatar: Avatar = sqlx::query_as(&format!(
        "INSERT INTO account_avatars (id, account_id, sha256, mime, width, height, frame_count, animated)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {AVATAR}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(new.sha256)
    .bind(new.mime)
    .bind(new.width)
    .bind(new.height)
    .bind(new.frame_count)
    .bind(new.animated)
    .fetch_one(&mut *conn)
    .await?;
    use_when_ready(conn, account, avatar.id).await?;
    Ok(Inserted {
        avatar,
        created: true,
        dropped,
    })
}

/// Marks a new upload to become the account's picture once its files are made (at once when
/// they already are), so the old picture keeps showing meanwhile.
async fn use_when_ready(conn: &mut PgConnection, account: Uuid, id: Uuid) -> DbResult<()> {
    sqlx::query("UPDATE account_avatars SET use_when_ready = (id = $2) WHERE account_id = $1")
        .bind(account)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    promote(conn, "a.id = $1", id).await
}

/// Makes ready uploads that wait for it their account's picture. `which` picks the rows by
/// `$1` (one id, or a hash).
async fn promote<T>(conn: &mut PgConnection, which: &str, key: T) -> DbResult<()>
where
    T: for<'q> sqlx::Encode<'q, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send,
{
    sqlx::query(&format!(
        "WITH r AS (
             UPDATE account_avatars a SET use_when_ready = false
              WHERE {which} AND a.state = 'ready' AND a.use_when_ready
              RETURNING a.account_id, a.id)
         UPDATE accounts SET current_avatar_id = r.id FROM r WHERE accounts.id = r.account_id"
    ))
    .bind(key)
    .execute(conn)
    .await?;
    Ok(())
}

/// The account's pictures, newest first.
pub async fn list(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Avatar>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {AVATAR} FROM account_avatars WHERE account_id = $1 ORDER BY created_at DESC, id DESC"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Avatar>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {AVATAR} FROM account_avatars WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Which picture is set and whether its animated version shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Choice {
    pub current_avatar_id: Option<Uuid>,
    pub avatar_animated: bool,
}

pub async fn choice(conn: &mut PgConnection, account: Uuid) -> DbResult<Choice> {
    Ok(
        sqlx::query_as("SELECT current_avatar_id, avatar_animated FROM accounts WHERE id = $1")
            .bind(account)
            .fetch_one(conn)
            .await?,
    )
}

/// Sets the current picture to one of the account's own, or none (its connection's picture).
/// False when `id` isn't one of its pictures.
pub async fn set_current(
    conn: &mut PgConnection,
    account: Uuid,
    id: Option<Uuid>,
) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE accounts SET current_avatar_id = $2
          WHERE id = $1
            AND ($2::uuid IS NULL OR EXISTS (
                 SELECT 1 FROM account_avatars WHERE id = $2 AND account_id = $1))",
    )
    .bind(account)
    .bind(id)
    .execute(&mut *conn)
    .await?
    .rows_affected()
        == 1;
    if done {
        // Your pick wins over an upload still waiting for its files.
        cancel_pending(conn, account).await?;
    }
    Ok(done)
}

pub async fn set_animated(conn: &mut PgConnection, account: Uuid, on: bool) -> DbResult<()> {
    sqlx::query("UPDATE accounts SET avatar_animated = $2 WHERE id = $1")
        .bind(account)
        .bind(on)
        .execute(conn)
        .await?;
    Ok(())
}

/// Deletes one of the account's pictures (a current one leaves the account on its connection's
/// picture). The row, when there was one.
pub async fn delete(conn: &mut PgConnection, account: Uuid, id: Uuid) -> DbResult<Option<Avatar>> {
    // Open reports on it close with it (the link to the row is cleared by the delete).
    sqlx::query(
        "UPDATE reports SET state = 'dismissed', resolution = $3, resolved_at = now()
          WHERE avatar_id = $1 AND state = 'open'
            AND EXISTS (SELECT 1 FROM account_avatars WHERE id = $1 AND account_id = $2)",
    )
    .bind(id)
    .bind(account)
    .bind(GONE_BY_OWNER)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_as(&format!(
        "DELETE FROM account_avatars WHERE id = $1 AND account_id = $2 RETURNING {AVATAR}"
    ))
    .bind(id)
    .bind(account)
    .fetch_optional(conn)
    .await?)
}

/// The accounts with a picture of these bytes.
pub async fn holders(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT account_id FROM account_avatars WHERE sha256 = $1 ORDER BY account_id",
    )
    .bind(sha256)
    .fetch_all(conn)
    .await?)
}

/// Deletes these accounts' pictures with these bytes (a staff removal of the content). The rows.
pub async fn delete_content(
    conn: &mut PgConnection,
    sha256: &[u8],
    accounts: &[Uuid],
) -> DbResult<Vec<Avatar>> {
    Ok(sqlx::query_as(&format!(
        "DELETE FROM account_avatars WHERE sha256 = $1 AND account_id = ANY($2) RETURNING {AVATAR}"
    ))
    .bind(sha256)
    .bind(accounts)
    .fetch_all(conn)
    .await?)
}

/// Deletes every picture of an account (erase). The hashes it had.
pub async fn delete_all(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Vec<u8>>> {
    sqlx::query(
        "UPDATE reports SET state = 'dismissed', resolution = $2, resolved_at = now()
          WHERE state = 'open'
            AND avatar_id IN (SELECT id FROM account_avatars WHERE account_id = $1)",
    )
    .bind(account)
    .bind(GONE_BY_OWNER)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE accounts SET current_avatar_id = NULL WHERE id = $1")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    Ok(
        sqlx::query_scalar("DELETE FROM account_avatars WHERE account_id = $1 RETURNING sha256")
            .bind(account)
            .fetch_all(conn)
            .await?,
    )
}

/// Takes the lock on a hash's files for the rest of the transaction: an upload of the same bytes
/// and their deletion don't interleave.
pub async fn lock_content(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<()> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('avatar_files:' || encode($1, 'hex'), 0))",
    )
    .bind(sha256)
    .execute(conn)
    .await?;
    Ok(())
}

/// How many pictures name these bytes.
pub async fn references(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM account_avatars WHERE sha256 = $1")
            .bind(sha256)
            .fetch_one(conn)
            .await?,
    )
}

/// Records the files made; `ready` once a WebP exists.
pub async fn set_ready(conn: &mut PgConnection, id: Uuid, variants: &Value) -> DbResult<()> {
    sqlx::query(
        "UPDATE account_avatars SET variants = $2, state = 'ready', error = NULL WHERE id = $1",
    )
    .bind(id)
    .bind(variants)
    .execute(&mut *conn)
    .await?;
    promote(conn, "a.id = $1", id).await
}

/// Marks every picture with these bytes ready with these files (the files are shared).
pub async fn set_ready_content(
    conn: &mut PgConnection,
    sha256: &[u8],
    variants: &Value,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE account_avatars SET variants = $2, state = 'ready', error = NULL WHERE sha256 = $1",
    )
    .bind(sha256)
    .bind(variants)
    .execute(&mut *conn)
    .await?;
    promote(conn, "a.sha256 = $1", sha256).await
}

/// Marks a picture whose files couldn't be made: it never becomes the account's picture, and an
/// account showing it goes back to its newest ready picture (none: its connection's).
pub async fn set_failed(conn: &mut PgConnection, id: Uuid, error: &str) -> DbResult<()> {
    sqlx::query("UPDATE account_avatars SET state = 'failed', error = $2, use_when_ready = false WHERE id = $1 AND state <> 'ready'")
        .bind(id)
        .bind(error)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE accounts a SET current_avatar_id = (
             SELECT v.id FROM account_avatars v
              WHERE v.account_id = a.id AND v.state = 'ready'
              ORDER BY v.created_at DESC LIMIT 1)
          WHERE a.current_avatar_id = $1
            AND EXISTS (SELECT 1 FROM account_avatars f WHERE f.id = $1 AND f.state = 'failed')",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A ready picture with these bytes, if any account has one: its files can be reused.
pub async fn ready_files(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<Option<Value>> {
    Ok(sqlx::query_scalar(
        "SELECT variants FROM account_avatars WHERE sha256 = $1 AND state = 'ready' LIMIT 1",
    )
    .bind(sha256)
    .fetch_optional(conn)
    .await?)
}

/// The account's picture as everyone sees it now, for reporting it: the current one, ready, on
/// a live, unblocked account that is a subscriber (the rule `for_users` and the summaries use).
pub async fn shown(conn: &mut PgConnection, account: Uuid) -> DbResult<Option<Avatar>> {
    Ok(sqlx::query_as(
        "SELECT av.id, av.account_id, av.sha256, av.mime, av.width, av.height, av.frame_count,
                av.animated, av.state, av.error, av.variants, av.created_at
           FROM accounts a
           JOIN account_avatars av ON av.id = a.current_avatar_id AND av.state = 'ready'
          WHERE a.id = $1 AND a.deleted_at IS NULL
            AND (a.blocked_at IS NULL OR a.blocked_until <= now())
            AND account_is_subscriber(a.id)",
    )
    .bind(account)
    .fetch_optional(conn)
    .await?)
}

/// The pictures with these ids, as rows (a report's pictures, for staff).
pub async fn get_many(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Avatar>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {AVATAR} FROM account_avatars WHERE id = ANY($1)"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

// The block list: hashes of pictures staff removed

/// A blocked hash.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Blocked {
    pub sha256: Vec<u8>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// Which of these hashes are blocked.
pub async fn blocked_among(conn: &mut PgConnection, hashes: &[Vec<u8>]) -> DbResult<Vec<Vec<u8>>> {
    Ok(
        sqlx::query_scalar("SELECT sha256 FROM avatar_blocked_hashes WHERE sha256 = ANY($1)")
            .bind(hashes)
            .fetch_all(conn)
            .await?,
    )
}

/// The picture each of these accounts has set, where it has one.
pub async fn currents(conn: &mut PgConnection, accounts: &[Uuid]) -> DbResult<Vec<(Uuid, Uuid)>> {
    Ok(sqlx::query_as(
        "SELECT id, current_avatar_id FROM accounts
          WHERE id = ANY($1) AND current_avatar_id IS NOT NULL",
    )
    .bind(accounts)
    .fetch_all(conn)
    .await?)
}

/// Blocks a hash from being uploaded again. False when it already was.
pub async fn block(conn: &mut PgConnection, sha256: &[u8], by: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "INSERT INTO avatar_blocked_hashes (sha256, created_by) VALUES ($1, $2)
         ON CONFLICT (sha256) DO NOTHING",
    )
    .bind(sha256)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

pub async fn is_blocked(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM avatar_blocked_hashes WHERE sha256 = $1)")
            .bind(sha256)
            .fetch_one(conn)
            .await?,
    )
}

/// The newest `limit` blocked hashes, and how many there are.
pub async fn blocked(conn: &mut PgConnection, limit: i64) -> DbResult<(Vec<Blocked>, i64)> {
    let items = sqlx::query_as(
        "SELECT sha256, created_by, created_at FROM avatar_blocked_hashes
          ORDER BY created_at DESC, sha256 LIMIT $1",
    )
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar("SELECT count(*) FROM avatar_blocked_hashes")
        .fetch_one(conn)
        .await?;
    Ok((items, total))
}

/// Lifts a block. False when the hash wasn't blocked.
pub async fn unblock(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<bool> {
    Ok(
        sqlx::query("DELETE FROM avatar_blocked_hashes WHERE sha256 = $1")
            .bind(sha256)
            .execute(conn)
            .await?
            .rows_affected()
            == 1,
    )
}

// Restrictions

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Restriction {
    pub id: Uuid,
    pub account_id: Uuid,
    pub until: Option<DateTime<Utc>>,
    pub reason: String,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub lifted_at: Option<DateTime<Utc>>,
    pub lifted_by: Option<Uuid>,
}

impl Restriction {
    /// Running at `now`: not lifted and not past its end.
    pub fn active(&self, now: DateTime<Utc>) -> bool {
        restriction_active(self.until, self.lifted_at, now)
    }
}

/// A restriction runs while it isn't lifted and its end (none: for good) is still ahead.
pub fn restriction_active(
    until: Option<DateTime<Utc>>,
    lifted_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    lifted_at.is_none() && until.is_none_or(|u| u > now)
}

const RESTRICTION: &str =
    "id, account_id, until, reason, created_by, created_at, lifted_at, lifted_by";

/// The restriction running now, if any.
pub async fn running_restriction(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<Restriction>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RESTRICTION} FROM avatar_restrictions
          WHERE account_id = $1 AND lifted_at IS NULL AND (until IS NULL OR until > now())
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(account)
    .fetch_optional(conn)
    .await?)
}

/// Places a restriction; one running is lifted by the same person first. The account row is
/// locked, so an upload checking the restriction under the same lock sees it, and an upload
/// still waiting for its files no longer becomes the picture.
pub async fn restrict(
    conn: &mut PgConnection,
    account: Uuid,
    until: Option<DateTime<Utc>>,
    reason: &str,
    by: Uuid,
) -> DbResult<Restriction> {
    lock_account(conn, account).await?;
    cancel_pending(conn, account).await?;
    lift(conn, account, by).await?;
    Ok(sqlx::query_as(&format!(
        "INSERT INTO avatar_restrictions (id, account_id, until, reason, created_by)
         VALUES ($1, $2, $3, $4, $5) RETURNING {RESTRICTION}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(until)
    .bind(reason)
    .bind(by)
    .fetch_one(conn)
    .await?)
}

/// Lifts the running restriction. False when none ran.
pub async fn lift(conn: &mut PgConnection, account: Uuid, by: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE avatar_restrictions SET lifted_at = now(), lifted_by = $2
          WHERE account_id = $1 AND lifted_at IS NULL AND (until IS NULL OR until > now())",
    )
    .bind(account)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected()
        > 0)
}

/// Locks the account row for the rest of the transaction (uploads, restrictions).
pub async fn lock_account(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(conn)
        .await?;
    Ok(())
}

/// An upload still waiting for its files no longer becomes the account's picture.
pub async fn cancel_pending(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE account_avatars SET use_when_ready = false WHERE account_id = $1 AND use_when_ready",
    )
    .bind(account)
    .execute(conn)
    .await?;
    Ok(())
}

/// Upload attempts in the last hour (each counted before its file is looked at).
pub async fn recent_attempts(conn: &mut PgConnection, account: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM avatar_upload_attempts
          WHERE account_id = $1 AND at > now() - interval '1 hour'",
    )
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// Counts an upload attempt (and forgets this account's attempts older than an hour).
pub async fn record_attempt(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "DELETE FROM avatar_upload_attempts WHERE account_id = $1 AND at <= now() - interval '1 hour'",
    )
    .bind(account)
    .execute(&mut *conn)
    .await?;
    sqlx::query("INSERT INTO avatar_upload_attempts (account_id) VALUES ($1)")
        .bind(account)
        .execute(conn)
        .await?;
    Ok(())
}

/// Every restriction of an account, newest first (data export).
pub async fn restrictions(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Restriction>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RESTRICTION} FROM avatar_restrictions WHERE account_id = $1 ORDER BY created_at DESC"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// Every restriction of an account (erase).
pub async fn delete_restrictions(conn: &mut PgConnection, account: Uuid) -> DbResult<u64> {
    Ok(
        sqlx::query("DELETE FROM avatar_restrictions WHERE account_id = $1")
            .bind(account)
            .execute(conn)
            .await?
            .rows_affected(),
    )
}

// Chat clients

/// What a chatter shows, for `GET /v1/avatars/users`.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct UserAvatar {
    pub platform_user_id: String,
    /// The identity's own picture on that platform.
    pub platform_avatar: Option<String>,
    /// Set while a custom picture shows (set, ready, subscriber now).
    pub custom_sha256: Option<Vec<u8>>,
    pub custom_animated: Option<bool>,
    pub avatar_animated: bool,
}

/// Up to 100 chatters of live, unblocked accounts.
pub async fn for_users(
    conn: &mut PgConnection,
    platform: Platform,
    platform_user_ids: &[String],
) -> DbResult<Vec<UserAvatar>> {
    Ok(sqlx::query_as(
        "SELECT i.platform_user_id, i.avatar AS platform_avatar,
                av.sha256 AS custom_sha256, av.animated AS custom_animated, a.avatar_animated
           FROM identities i
           JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL
                          AND (a.blocked_at IS NULL OR a.blocked_until <= now())
           LEFT JOIN account_avatars av ON av.id = a.current_avatar_id AND av.state = 'ready'
                                       AND account_is_subscriber(a.id)
          WHERE i.platform = $1 AND i.platform_user_id = ANY($2)
          ORDER BY i.platform_user_id",
    )
    .bind(platform)
    .bind(platform_user_ids)
    .fetch_all(conn)
    .await?)
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn a_restriction_runs_until_its_end_or_a_lift() {
        let now = Utc::now();
        assert!(restriction_active(None, None, now), "for good");
        assert!(restriction_active(Some(now + Duration::days(1)), None, now));
        assert!(
            !restriction_active(Some(now - Duration::seconds(1)), None, now),
            "over"
        );
        assert!(!restriction_active(None, Some(now), now), "lifted");
    }

    #[test]
    fn hashes_are_lower_hex() {
        assert_eq!(hex(&[0, 171, 255]), "00abff");
    }
}
