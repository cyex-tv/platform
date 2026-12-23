//! The media worker's queries on offline screens (ADR 0093). Everyone else's are in
//! `offline_screens`.
//!
//! A row the worker holds is `checking` or `converting`. Anyone may take it away meanwhile (its
//! owner deletes it, staff stop the account), so each write names those states and says whether
//! it still found the row.
//!
//! Lock order: a hash's files ([`lock_content`]) before an account row.

use chrono::{DateTime, Utc};
use cyex_tv_shared::offline_screens::{HISTORY, JOB_CONVERT, JOB_DELETE, failure};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::avatars::hex;
use crate::error::DbResult;

/// What an open report on a screen says when newer uploads pushed the screen out.
pub const GONE_BY_OWNER: &str = "The offline screen was deleted.";

/// The upload a job is about.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Upload {
    pub id: Uuid,
    pub account_id: Uuid,
    pub declared_bytes: i64,
}

/// Starts (or starts again) on an upload. `None`: gone, finished, or already failed.
pub async fn begin(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Upload>> {
    Ok(sqlx::query_as(
        "UPDATE offline_screens SET state = 'checking', progress = 0
          WHERE id = $1 AND state IN ('checking', 'converting')
         RETURNING id, account_id, declared_bytes",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Whether the worker should go on with an upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    Yes,
    /// Deleted, or failed by someone else.
    Gone,
    /// The account may not upload any more.
    Restricted,
}

/// Records how far an upload is; `converting` is `None` while it is still being checked. The
/// progress never goes back within one try.
pub async fn progress(
    conn: &mut PgConnection,
    id: Uuid,
    converting: Option<i16>,
) -> DbResult<Wanted> {
    let restricted: Option<bool> = sqlx::query_scalar(
        "UPDATE offline_screens s
            SET state = CASE WHEN $2::smallint IS NULL THEN s.state ELSE 'converting' END,
                progress = greatest(s.progress, coalesce($2, 0))
          WHERE s.id = $1 AND s.state IN ('checking', 'converting')
         RETURNING EXISTS (
             SELECT 1 FROM offline_screen_restrictions r
              WHERE r.account_id = s.account_id AND r.lifted_at IS NULL
                AND (r.until IS NULL OR r.until > now()))",
    )
    .bind(id)
    .bind(converting)
    .fetch_optional(conn)
    .await?;
    Ok(match restricted {
        None => Wanted::Gone,
        Some(true) => Wanted::Restricted,
        Some(false) => Wanted::Yes,
    })
}

/// Records what the bytes hash to. False when the row was taken away.
pub async fn set_hash(conn: &mut PgConnection, id: Uuid, sha256: &[u8]) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE offline_screens SET sha256 = $2
          WHERE id = $1 AND state IN ('checking', 'converting')",
    )
    .bind(id)
    .bind(sha256)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

pub async fn is_blocked(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM offline_screen_blocked_hashes WHERE sha256 = $1)",
    )
    .bind(sha256)
    .fetch_one(conn)
    .await?)
}

/// What a finished screen's row says about its files.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Facts {
    pub animated: bool,
    pub width: i32,
    pub height: i32,
    /// `None` for a still.
    pub duration_ms: Option<i32>,
    pub flashing: bool,
    pub flash_score: Option<f32>,
    /// `[{ "height": 1080, "bytes": 1234 }]`, largest first.
    pub files: Value,
}

/// The facts of a finished screen with the same bytes, whoever uploaded it: its files are there
/// and can be shared. Ask under [`lock_content`].
pub async fn finished_before(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<Option<Facts>> {
    Ok(sqlx::query_as(
        "SELECT coalesce(animated, false) AS animated, width, height, duration_ms, flashing,
                flash_score, files
           FROM offline_screens WHERE sha256 = $1 AND state = 'ready'
          ORDER BY ready_at DESC LIMIT 1",
    )
    .bind(sha256)
    .fetch_optional(conn)
    .await?)
}

/// Takes the lock on a hash's files for the rest of the transaction: making them, removing them
/// and blocking the hash don't interleave. The same lock as `offline_screens` takes.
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

/// Marks an upload finished, makes it the account's screen when it waits for that, and trims the
/// history. Its files must be stored already. False when the row was taken away meanwhile. Call
/// in a transaction, under [`lock_content`].
pub async fn finish(
    conn: &mut PgConnection,
    upload: &Upload,
    sha256: &[u8],
    facts: &Facts,
) -> DbResult<bool> {
    crate::avatars::lock_account(conn, upload.account_id).await?;
    if progress(conn, upload.id, None).await? != Wanted::Yes {
        return Ok(false);
    }
    let use_it: bool = sqlx::query_scalar(
        "UPDATE offline_screens s
            SET state = 'ready', progress = 100, error_code = NULL, error = NULL, ready_at = now(),
                use_when_ready = false, sha256 = $2, animated = $3, width = $4, height = $5,
                duration_ms = $6, flashing = $7, flash_score = $8, files = $9
           FROM (SELECT id, use_when_ready FROM offline_screens WHERE id = $1) before
          WHERE s.id = before.id
         RETURNING before.use_when_ready",
    )
    .bind(upload.id)
    .bind(sha256)
    .bind(facts.animated)
    .bind(facts.width)
    .bind(facts.height)
    .bind(facts.duration_ms)
    .bind(facts.flashing)
    .bind(facts.flash_score)
    .bind(&facts.files)
    .fetch_one(&mut *conn)
    .await?;
    if use_it {
        sqlx::query("UPDATE accounts SET current_offline_screen_id = $2 WHERE id = $1")
            .bind(upload.account_id)
            .bind(upload.id)
            .execute(&mut *conn)
            .await?;
    }
    trim(conn, upload, sha256).await?;
    Ok(true)
}

/// Deletes the account's finished screens past the last 3, never the one it shows. An older one
/// with the same bytes as `kept` goes first, and its open reports move over.
async fn trim(conn: &mut PgConnection, kept: &Upload, sha256: &[u8]) -> DbResult<()> {
    let shown: Option<Uuid> =
        sqlx::query_scalar("SELECT current_offline_screen_id FROM accounts WHERE id = $1")
            .bind(kept.account_id)
            .fetch_one(&mut *conn)
            .await?;
    let finished: Vec<(Uuid, Vec<u8>)> = sqlx::query_as(
        "SELECT id, sha256 FROM offline_screens
          WHERE account_id = $1 AND state = 'ready' ORDER BY ready_at DESC, id DESC",
    )
    .bind(kept.account_id)
    .fetch_all(&mut *conn)
    .await?;
    let history: Vec<Entry> = finished
        .iter()
        .map(|(id, sha)| Entry {
            id: *id,
            shown: Some(*id) == shown,
            same: sha == sha256 && *id != kept.id,
        })
        .collect();
    let dropped = to_drop(&history, kept.id);
    if dropped.is_empty() {
        return Ok(());
    }
    sqlx::query(
        // One per reporter: nobody has two open reports on one screen.
        "UPDATE reports SET offline_screen_id = $2
          WHERE id IN (
             SELECT DISTINCT ON (reporter_id) id FROM reports
              WHERE state = 'open' AND offline_screen_sha256 = $3 AND offline_screen_id = ANY($1)
              ORDER BY reporter_id, id)",
    )
    .bind(&dropped)
    .bind(kept.id)
    .bind(sha256)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE reports SET state = 'dismissed', resolution = $2, resolved_at = now()
          WHERE state = 'open' AND offline_screen_id = ANY($1)",
    )
    .bind(&dropped)
    .bind(GONE_BY_OWNER)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM offline_screens WHERE id = ANY($1)")
        .bind(&dropped)
        .execute(&mut *conn)
        .await?;
    for (id, sha) in &finished {
        if dropped.contains(id) && sha != sha256 {
            queue_delete(conn, sha).await?;
        }
    }
    Ok(())
}

/// A finished screen in an account's history.
#[derive(Clone, Copy, Debug)]
struct Entry {
    id: Uuid,
    /// The one the account shows.
    shown: bool,
    /// The same bytes as the new one, uploaded before.
    same: bool,
}

/// Which screens of `history` (newest first) go, now that `kept` is finished.
fn to_drop(history: &[Entry], kept: Uuid) -> Vec<Uuid> {
    let mut dropped: Vec<Uuid> = history
        .iter()
        .filter(|e| e.same && !e.shown)
        .map(|e| e.id)
        .collect();
    let mut over = (history.len() - dropped.len()).saturating_sub(HISTORY);
    for entry in history.iter().rev() {
        if over == 0 {
            break;
        }
        if !entry.shown && entry.id != kept && !dropped.contains(&entry.id) {
            dropped.push(entry.id);
            over -= 1;
        }
    }
    dropped
}

/// Marks an upload failed with one of `failure`'s codes. Whatever of its files was stored is
/// queued for deletion. Call in a transaction.
pub async fn fail(conn: &mut PgConnection, id: Uuid, code: &str) -> DbResult<()> {
    let sha256: Option<Option<Vec<u8>>> = sqlx::query_scalar(
        "UPDATE offline_screens
            SET state = 'failed', error_code = $2, error = $3, use_when_ready = false
          WHERE id = $1 AND state IN ('checking', 'converting')
         RETURNING sha256",
    )
    .bind(id)
    .bind(code)
    .bind(failure::text(code))
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(Some(sha256)) = sha256 {
        queue_delete(conn, &sha256).await?;
    }
    Ok(())
}

/// Queues the deletion of a hash's files, which happens once nothing names it.
pub async fn queue_delete(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<()> {
    crate::jobs::enqueue(
        conn,
        JOB_DELETE,
        &json!({ "sha256": hex(sha256), "force": false }),
        10,
    )
    .await?;
    Ok(())
}

/// Whether a screen uses this hash's files, or will. A failed upload has none.
pub async fn in_use(conn: &mut PgConnection, sha256: &[u8]) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM offline_screens
                         WHERE sha256 = $1 AND state IN ('checking', 'converting', 'ready'))",
    )
    .bind(sha256)
    .fetch_one(conn)
    .await?)
}

// The clean-up round

/// Uploads never finalized: run out, and opened before `opened_before` (their signed URL can't
/// be used any more, so nothing arrives after the clean-up).
pub async fn abandoned(
    conn: &mut PgConnection,
    opened_before: DateTime<Utc>,
    limit: i64,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM offline_screens
          WHERE state = 'uploading' AND expires_at < now() AND created_at < $1
          ORDER BY expires_at LIMIT $2",
    )
    .bind(opened_before)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Forgets an upload never finalized.
pub async fn forget(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "DELETE FROM offline_screens
          WHERE id = $1 AND state = 'uploading' AND expires_at < now()",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Uploads marked as being worked on that no job will finish (the worker was killed during the
/// last try). `to_text` of the ID is what the job carries.
pub async fn stranded(conn: &mut PgConnection) -> DbResult<Vec<Uuid>> {
    let held: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM offline_screens WHERE state IN ('checking', 'converting')",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut stranded = Vec::new();
    for id in held {
        let has_job: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM jobs
                             WHERE kind = $1 AND payload->>'id' = $2
                               AND state IN ('queued', 'running'))",
        )
        .bind(JOB_CONVERT)
        .bind(crate::ids::to_text(id))
        .fetch_one(&mut *conn)
        .await?;
        if !has_job {
            stranded.push(id);
        }
    }
    Ok(stranded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(entries: &[(u128, bool, bool)]) -> Vec<Entry> {
        entries
            .iter()
            .map(|&(id, shown, same)| Entry {
                id: Uuid::from_u128(id),
                shown,
                same,
            })
            .collect()
    }

    fn dropped(entries: &[(u128, bool, bool)], kept: u128) -> Vec<u128> {
        to_drop(&history(entries), Uuid::from_u128(kept))
            .iter()
            .map(Uuid::as_u128)
            .collect()
    }

    #[test]
    fn the_history_keeps_three_and_the_one_shown() {
        let no = false;
        assert!(dropped(&[(3, true, no), (2, no, no), (1, no, no)], 3).is_empty());
        let four = [(4, true, no), (3, no, no), (2, no, no), (1, no, no)];
        assert_eq!(dropped(&four, 4), [1]);
        // Another pick was made while this one converted: the shown one stays.
        let old_shown = [(4, no, no), (3, no, no), (2, no, no), (1, true, no)];
        assert_eq!(dropped(&old_shown, 4), [2]);
    }

    #[test]
    fn the_same_file_again_replaces_its_older_entry() {
        let no = false;
        let again = [(4, true, no), (3, no, no), (2, no, true), (1, no, no)];
        assert_eq!(dropped(&again, 4), [2]);
        let shown = [(4, no, no), (3, no, no), (2, true, true), (1, no, no)];
        assert_eq!(dropped(&shown, 4), [1], "never the one shown");
    }
}
