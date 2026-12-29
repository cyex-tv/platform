//! Animated offline screens (ADR 0093): an account's uploads and the last 3 finished screens, which
//! one shows and where, staff restrictions on uploading, and the block list. See
//! `20270304000101_offline_screens.sql`. The media worker's own queries are in
//! `offline_screen_jobs`.
//!
//! Lock order: a hash's files ([`lock_content`]) before an account row ([`lock_account`]).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::Platform;
use cyex_tv_shared::offline_screens::{JOB_DELETE, failure};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

pub use crate::avatars::{Blocked, Restriction, hex};
use crate::error::DbResult;
use crate::ids::new_id;
use crate::keyset::{self, Key, KeyType, Page};

/// What an open report on a screen says when its owner (or an erase) deletes the screen.
pub const GONE_BY_OWNER: &str = "The offline screen was deleted.";

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct OfflineScreen {
    pub id: Uuid,
    pub account_id: Uuid,
    /// `uploading`, `checking`, `converting`, `ready` or `failed`.
    pub state: String,
    pub progress: i16,
    pub error_code: Option<String>,
    pub error: Option<String>,
    pub declared_bytes: i64,
    pub declared_mime: String,
    /// Null until the media worker has read the file; always set once `ready`.
    pub sha256: Option<Vec<u8>>,
    pub animated: Option<bool>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub duration_ms: Option<i32>,
    pub flashing: bool,
    /// `[{ "height": 1080, "bytes": 1234 }]`, largest first; empty for a still.
    pub files: Value,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ready_at: Option<DateTime<Utc>>,
}

/// The columns of [`OfflineScreen`]; the table is `s` wherever they are read.
const SCREEN: &str = "s.id, s.account_id, s.state, s.progress, s.error_code, s.error, \
     s.declared_bytes, s.declared_mime, s.sha256, s.animated, s.width, s.height, s.duration_ms, \
     s.flashing, s.files, s.created_at, s.expires_at, s.ready_at";

/// An upload that takes the account's one place: still waiting for its bytes in time, or being
/// checked or converted.
const IN_PROGRESS: &str =
    "(s.state IN ('checking', 'converting') OR (s.state = 'uploading' AND s.expires_at > now()))";

/// A live account that isn't blocked.
const LIVE: &str = "a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())";

// Locks

/// Takes the lock on a hash's files for the rest of the transaction: making them, removing them
/// and blocking the hash don't interleave.
pub async fn lock_content(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<()> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(
             hashtextextended('offline_screen_files:' || encode($1, 'hex'), 0))",
    )
    .bind(sha256)
    .execute(conn)
    .await?;
    Ok(())
}

/// Locks the account row for the rest of the transaction (uploads, picks, restrictions).
pub async fn lock_account(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    crate::avatars::lock_account(conn, account).await
}

// Uploads

/// An upload to open.
#[derive(Clone, Copy, Debug)]
pub struct NewUpload<'a> {
    pub id: Uuid,
    pub account_id: Uuid,
    pub declared_bytes: i64,
    pub declared_mime: &'a str,
    pub expires_at: DateTime<Utc>,
}

/// Opens an upload that becomes the account's screen once ready. Failed ones before it go: they
/// were only kept to say why. Call under [`lock_account`].
pub async fn open_upload(conn: &mut PgConnection, new: &NewUpload<'_>) -> DbResult<()> {
    sqlx::query("DELETE FROM offline_screens WHERE account_id = $1 AND state = 'failed'")
        .bind(new.account_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO offline_screens (id, account_id, declared_bytes, declared_mime, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(new.id)
    .bind(new.account_id)
    .bind(new.declared_bytes)
    .bind(new.declared_mime)
    .bind(new.expires_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// How many uploads of the account are in progress.
pub async fn in_progress(conn: &mut PgConnection, account: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT count(*) FROM offline_screens s WHERE s.account_id = $1 AND {IN_PROGRESS}"
    ))
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// Hands an uploaded file to the media worker: `uploading` to `checking`, once. False when it was
/// finalized, cancelled or ran out meanwhile.
pub async fn finalize(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE offline_screens SET state = 'checking'
          WHERE id = $1 AND state = 'uploading' AND expires_at > now()",
    )
    .bind(id)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// Gives up an upload whose bytes never arrived or were refused: it leaves every list now, and
/// the media worker's clean-up deletes the staging object and the row.
pub async fn expire_upload(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE offline_screens SET expires_at = least(expires_at, now()), use_when_ready = false
          WHERE id = $1 AND state = 'uploading'",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Uploads opened in the last 24 hours, and when the oldest of them was.
pub async fn recent_attempts(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<(i64, Option<DateTime<Utc>>)> {
    Ok(sqlx::query_as(
        "SELECT count(*), min(at) FROM offline_screen_upload_attempts
          WHERE account_id = $1 AND at > now() - interval '24 hours'",
    )
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// Counts an upload (and forgets this account's older than 24 hours).
pub async fn record_attempt(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "DELETE FROM offline_screen_upload_attempts
          WHERE account_id = $1 AND at <= now() - interval '24 hours'",
    )
    .bind(account)
    .execute(&mut *conn)
    .await?;
    sqlx::query("INSERT INTO offline_screen_upload_attempts (account_id) VALUES ($1)")
        .bind(account)
        .execute(conn)
        .await?;
    Ok(())
}

/// Stops the account's uploads in progress (a restriction): one being checked or converted fails
/// as `restricted`, which the media worker sees before it finishes; one still waiting for its
/// bytes runs out now. Call under [`lock_account`].
pub async fn cancel_in_progress(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE offline_screens
            SET state = 'failed', error_code = $2, error = $3, use_when_ready = false
          WHERE account_id = $1 AND state IN ('checking', 'converting')",
    )
    .bind(account)
    .bind(failure::RESTRICTED)
    .bind(failure::text(failure::RESTRICTED))
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE offline_screens SET expires_at = least(expires_at, now()), use_when_ready = false
          WHERE account_id = $1 AND state = 'uploading'",
    )
    .bind(account)
    .execute(conn)
    .await?;
    Ok(())
}

/// An upload in progress no longer becomes the account's screen.
pub async fn cancel_pending(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE offline_screens SET use_when_ready = false
          WHERE account_id = $1 AND use_when_ready AND state <> 'ready'",
    )
    .bind(account)
    .execute(conn)
    .await?;
    Ok(())
}

// The account's own

/// The account's screens and its upload in progress, newest first. Uploads that ran out are left
/// out (the clean-up deletes them).
pub async fn list(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<OfflineScreen>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SCREEN} FROM offline_screens s
          WHERE s.account_id = $1 AND (s.state <> 'uploading' OR s.expires_at > now())
          ORDER BY s.created_at DESC, s.id DESC"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<OfflineScreen>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SCREEN} FROM offline_screens s WHERE s.id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The screens with these ids (reports, for staff).
pub async fn get_many(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<OfflineScreen>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SCREEN} FROM offline_screens s WHERE s.id = ANY($1)"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// Which screen is set, and on which platforms it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub struct Choice {
    pub current_offline_screen_id: Option<Uuid>,
    pub offline_screen_twitch: bool,
    pub offline_screen_kick: bool,
}

pub async fn choice(conn: &mut PgConnection, account: Uuid) -> DbResult<Choice> {
    Ok(sqlx::query_as(
        "SELECT current_offline_screen_id, offline_screen_twitch, offline_screen_kick
           FROM accounts WHERE id = $1",
    )
    .bind(account)
    .fetch_one(conn)
    .await?)
}

/// Shows one of the account's own screens, or none. One still in progress shows once it is ready,
/// and the one shown now stays until then. False when `id` isn't one of its screens or failed.
/// Call in a transaction.
pub async fn set_current(
    conn: &mut PgConnection,
    account: Uuid,
    id: Option<Uuid>,
) -> DbResult<bool> {
    lock_account(conn, account).await?;
    if let Some(id) = id {
        let state: Option<String> = sqlx::query_scalar(&format!(
            "SELECT s.state FROM offline_screens s
              WHERE s.id = $1 AND s.account_id = $2 AND (s.state = 'ready' OR {IN_PROGRESS})
              FOR UPDATE"
        ))
        .bind(id)
        .bind(account)
        .fetch_optional(&mut *conn)
        .await?;
        match state.as_deref() {
            None => return Ok(false),
            Some("ready") => {}
            Some(_) => {
                sqlx::query("UPDATE offline_screens SET use_when_ready = true WHERE id = $1")
                    .bind(id)
                    .execute(conn)
                    .await?;
                return Ok(true);
            }
        }
    }
    sqlx::query("UPDATE accounts SET current_offline_screen_id = $2 WHERE id = $1")
        .bind(account)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    // Your pick wins over an upload still in progress.
    cancel_pending(conn, account).await?;
    Ok(true)
}

/// Where the screen shows; `None` leaves a platform as it is.
pub async fn set_platforms(
    conn: &mut PgConnection,
    account: Uuid,
    twitch: Option<bool>,
    kick: Option<bool>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE accounts SET offline_screen_twitch = coalesce($2, offline_screen_twitch),
                             offline_screen_kick = coalesce($3, offline_screen_kick)
          WHERE id = $1",
    )
    .bind(account)
    .bind(twitch)
    .bind(kick)
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes one of the account's screens, or gives up its upload in progress. The media worker
/// stops when it finds the row gone; the deletion of the files is queued here. The row, when there
/// was one. Call in a transaction.
pub async fn delete(
    conn: &mut PgConnection,
    account: Uuid,
    id: Uuid,
) -> DbResult<Option<OfflineScreen>> {
    lock_account(conn, account).await?;
    let found: Option<OfflineScreen> = sqlx::query_as(&format!(
        "SELECT {SCREEN} FROM offline_screens s
          WHERE s.id = $1 AND s.account_id = $2
            AND (s.state <> 'uploading' OR s.expires_at > now())
          FOR UPDATE"
    ))
    .bind(id)
    .bind(account)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(screen) = found else {
        return Ok(None);
    };
    if screen.state == "uploading" {
        expire_upload(conn, id).await?;
        return Ok(Some(screen));
    }
    crate::reports::close_for_offline_screens(conn, &[id], "dismissed", None, GONE_BY_OWNER)
        .await?;
    sqlx::query("DELETE FROM offline_screens WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    if let Some(sha) = &screen.sha256 {
        queue_delete(conn, sha).await?;
    }
    Ok(Some(screen))
}

/// Queues the deletion of a hash's files, which happens once nothing names it.
pub async fn queue_delete(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<()> {
    crate::jobs::enqueue(
        conn,
        JOB_DELETE,
        &json!({ "sha256": hex(sha256) }),
        // The most there are, about four days: a removed screen has to go, however long storage
        // or the CDN is down.
        100,
    )
    .await?;
    Ok(())
}

/// Deletes every screen of an account (erase) and queues their files' deletion. An upload still
/// waiting for its bytes runs out now instead, so the clean-up deletes what arrived with its row.
pub async fn delete_all(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM offline_screens WHERE account_id = $1")
        .bind(account)
        .fetch_all(&mut *conn)
        .await?;
    crate::reports::close_for_offline_screens(conn, &ids, "dismissed", None, GONE_BY_OWNER).await?;
    sqlx::query("UPDATE accounts SET current_offline_screen_id = NULL WHERE id = $1")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE offline_screens SET expires_at = least(expires_at, now()), use_when_ready = false
          WHERE account_id = $1 AND state = 'uploading'",
    )
    .bind(account)
    .execute(&mut *conn)
    .await?;
    let mut hashes: Vec<Vec<u8>> = sqlx::query_scalar::<_, Option<Vec<u8>>>(
        "DELETE FROM offline_screens WHERE account_id = $1 AND state <> 'uploading'
         RETURNING sha256",
    )
    .bind(account)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .flatten()
    .collect();
    hashes.sort();
    hashes.dedup();
    for sha in hashes {
        queue_delete(conn, &sha).await?;
    }
    Ok(())
}

// Clients

/// The screen a channel shows while offline, for `GET /v1/offline-screens/{platform}/{id}`: the
/// current one, ready, of a live, unblocked account that is a subscriber now, with that platform
/// switched on.
pub async fn for_channel(
    conn: &mut PgConnection,
    platform: Platform,
    platform_user_id: &str,
) -> DbResult<Option<OfflineScreen>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SCREEN}
           FROM identities i
           JOIN accounts a ON a.id = i.account_id AND {LIVE}
                          AND CASE i.platform WHEN 'twitch' THEN a.offline_screen_twitch
                                              WHEN 'kick' THEN a.offline_screen_kick
                                              ELSE false END
           JOIN offline_screens s ON s.id = a.current_offline_screen_id AND s.state = 'ready'
          WHERE i.platform = $1 AND i.platform_user_id = $2 AND account_is_subscriber(a.id)"
    ))
    .bind(platform)
    .bind(platform_user_id)
    .fetch_optional(conn)
    .await?)
}

/// Which of these screens clients show now, on one platform at least (the rule of
/// [`for_channel`]).
pub async fn shown_among(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT s.id FROM offline_screens s
           JOIN accounts a ON a.id = s.account_id AND a.current_offline_screen_id = s.id AND {LIVE}
          WHERE s.id = ANY($1) AND s.state = 'ready'
            AND (a.offline_screen_twitch OR a.offline_screen_kick)
            AND account_is_subscriber(a.id)"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

// Staff

/// The accounts with a screen of these bytes.
pub async fn holders(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT account_id FROM offline_screens WHERE sha256 = $1 ORDER BY account_id",
    )
    .bind(sha256)
    .fetch_all(conn)
    .await?)
}

/// Deletes these accounts' screens with these bytes (a staff removal of the content). The
/// accounts that lost one.
pub async fn delete_content(
    conn: &mut PgConnection,
    sha256: &[u8],
    accounts: &[Uuid],
) -> DbResult<Vec<Uuid>> {
    // Their rows first: the delete clears `current_offline_screen_id`, and a pick or a delete by
    // the owner takes the account before the screen.
    sqlx::query("SELECT 1 FROM accounts WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind(accounts)
        .execute(&mut *conn)
        .await?;
    let mut owners: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM offline_screens WHERE sha256 = $1 AND account_id = ANY($2)
         RETURNING account_id",
    )
    .bind(sha256)
    .bind(accounts)
    .fetch_all(conn)
    .await?;
    owners.sort();
    owners.dedup();
    Ok(owners)
}

/// A screen in the staff queue, and since when it is there (converted, or first reported).
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Queued {
    #[sqlx(flatten)]
    pub screen: OfflineScreen,
    pub at: DateTime<Utc>,
}

/// The order of [`recent`]: newest first.
pub fn recent_keys() -> Vec<Key> {
    vec![
        Key::desc("s.ready_at", KeyType::Time),
        Key::desc("s.id", KeyType::Uuid),
    ]
}

/// Finished screens, newest first.
pub async fn recent(
    conn: &mut PgConnection,
    after: Option<&[keyset::Value]>,
    limit: i64,
) -> DbResult<Page<Queued>> {
    let keys = recent_keys();
    let sql = format!(
        "SELECT {SCREEN}, s.ready_at AS at{}
           FROM offline_screens s
          WHERE s.state = 'ready' AND s.ready_at IS NOT NULL AND {}
          ORDER BY {} LIMIT $1",
        keyset::columns(&keys),
        position(&keys, after),
        keyset::order(&keys),
    );
    page(conn, &sql, &keys, after, limit).await
}

/// The order of [`reported`]: the longest waiting first. A further report doesn't move a screen.
pub fn reported_keys() -> Vec<Key> {
    vec![
        Key::asc("r.first_at", KeyType::Time),
        Key::asc("s.id", KeyType::Uuid),
    ]
}

/// Screens with open reports, by when the first of those was filed.
pub async fn reported(
    conn: &mut PgConnection,
    after: Option<&[keyset::Value]>,
    limit: i64,
) -> DbResult<Page<Queued>> {
    let keys = reported_keys();
    let sql = format!(
        "SELECT {SCREEN}, r.first_at AS at{}
           FROM (SELECT offline_screen_id, min(created_at) AS first_at FROM reports
                  WHERE state = 'open' AND offline_screen_id IS NOT NULL
                  GROUP BY offline_screen_id) r
           JOIN offline_screens s ON s.id = r.offline_screen_id
          WHERE {}
          ORDER BY {} LIMIT $1",
        keyset::columns(&keys),
        position(&keys, after),
        keyset::order(&keys),
    );
    page(conn, &sql, &keys, after, limit).await
}

/// How many screens have open reports: the length of [`reported`].
pub async fn reported_count(conn: &mut PgConnection) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(DISTINCT offline_screen_id) FROM reports
          WHERE state = 'open' AND offline_screen_id IS NOT NULL",
    )
    .fetch_one(conn)
    .await?)
}

/// The condition for `after`, whose values are bound from `$2`.
fn position(keys: &[Key], after: Option<&[keyset::Value]>) -> String {
    after.map_or_else(|| "TRUE".to_owned(), |_| keyset::after(keys, 2))
}

async fn page(
    conn: &mut PgConnection,
    sql: &str,
    keys: &[Key],
    after: Option<&[keyset::Value]>,
    limit: i64,
) -> DbResult<Page<Queued>> {
    let rows = keyset::bind(sqlx::query(sql).bind(limit + 1), after.unwrap_or_default())
        .fetch_all(conn)
        .await?;
    Ok(keyset::split(keyset::decode(&rows, keys)?, limit))
}

/// The open reports on these screens: how many, and the newest 20 reasons.
pub async fn open_reports(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> DbResult<HashMap<Uuid, (i64, Vec<String>)>> {
    let rows: Vec<(Uuid, i64, Vec<String>)> = sqlx::query_as(
        "SELECT offline_screen_id, count(*),
                (array_agg(reason ORDER BY created_at DESC, id DESC))[1:20]
           FROM reports WHERE state = 'open' AND offline_screen_id = ANY($1)
          GROUP BY offline_screen_id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, n, reasons)| (id, (n, reasons)))
        .collect())
}

// The block list: hashes of screens staff removed

/// Which of these hashes are blocked.
pub async fn blocked_among(conn: &mut PgConnection, hashes: &[Vec<u8>]) -> DbResult<Vec<Vec<u8>>> {
    Ok(sqlx::query_scalar(
        "SELECT sha256 FROM offline_screen_blocked_hashes WHERE sha256 = ANY($1)",
    )
    .bind(hashes)
    .fetch_all(conn)
    .await?)
}

/// Blocks a hash from being used again. False when it already was.
pub async fn block(conn: &mut PgConnection, sha256: &[u8], by: Uuid) -> DbResult<bool> {
    Ok(sqlx::query(
        "INSERT INTO offline_screen_blocked_hashes (sha256, created_by) VALUES ($1, $2)
         ON CONFLICT (sha256) DO NOTHING",
    )
    .bind(sha256)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// The newest `limit` blocked hashes, and how many there are.
pub async fn blocked(conn: &mut PgConnection, limit: i64) -> DbResult<(Vec<Blocked>, i64)> {
    let items = sqlx::query_as(
        "SELECT sha256, created_by, created_at FROM offline_screen_blocked_hashes
          ORDER BY created_at DESC, sha256 LIMIT $1",
    )
    .bind(limit)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar("SELECT count(*) FROM offline_screen_blocked_hashes")
        .fetch_one(conn)
        .await?;
    Ok((items, total))
}

/// Lifts a block. False when the hash wasn't blocked.
pub async fn unblock(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<bool> {
    Ok(
        sqlx::query("DELETE FROM offline_screen_blocked_hashes WHERE sha256 = $1")
            .bind(sha256)
            .execute(conn)
            .await?
            .rows_affected()
            == 1,
    )
}

// Restrictions

const RESTRICTION: &str =
    "id, account_id, until, reason, created_by, created_at, lifted_at, lifted_by";

/// The restriction running now, if any.
pub async fn running_restriction(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<Restriction>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RESTRICTION} FROM offline_screen_restrictions
          WHERE account_id = $1 AND lifted_at IS NULL AND (until IS NULL OR until > now())
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(account)
    .fetch_optional(conn)
    .await?)
}

/// Places a restriction; one running is lifted by the same person first. Under the account's
/// lock, so an upload checking the restriction there sees it, and one in progress stops.
pub async fn restrict(
    conn: &mut PgConnection,
    account: Uuid,
    until: Option<DateTime<Utc>>,
    reason: &str,
    by: Uuid,
) -> DbResult<Restriction> {
    lock_account(conn, account).await?;
    cancel_in_progress(conn, account).await?;
    lift(conn, account, by).await?;
    Ok(sqlx::query_as(&format!(
        "INSERT INTO offline_screen_restrictions (id, account_id, until, reason, created_by)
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
        "UPDATE offline_screen_restrictions SET lifted_at = now(), lifted_by = $2
          WHERE account_id = $1 AND lifted_at IS NULL AND (until IS NULL OR until > now())",
    )
    .bind(account)
    .bind(by)
    .execute(conn)
    .await?
    .rows_affected()
        > 0)
}

/// Every restriction of an account, newest first (data export).
pub async fn restrictions(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Restriction>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RESTRICTION} FROM offline_screen_restrictions
          WHERE account_id = $1 ORDER BY created_at DESC"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}
