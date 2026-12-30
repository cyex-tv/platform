//! Importing your own emotes from 7TV, BTTV and FFZ (ADR 0043): the import jobs, what happened to
//! each emote, and which provider emotes were brought in already. See
//! `20270102000101_emote_import.sql`.

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::ApprovalState;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;

/// A running import that hasn't moved for this long was cut off and reads as failed.
pub const STALE_SECS: i64 = 600;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Import {
    pub id: Uuid,
    pub account_id: Uuid,
    pub provider: String,
    /// `running`, `done` or `failed`. A stale running one is returned as `failed`.
    pub state: String,
    pub total: i32,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Item {
    pub external_id: String,
    pub name: String,
    /// `imported`, `skipped` or `failed`.
    pub outcome: String,
    pub reason: Option<String>,
    pub emote_id: Option<Uuid>,
}

const IMPORT: &str = "id, account_id, provider,
    CASE WHEN state = 'running' AND updated_at < now() - make_interval(secs => $STALE)
         THEN 'failed' ELSE state END AS state,
    total,
    CASE WHEN state = 'running' AND updated_at < now() - make_interval(secs => $STALE)
         THEN 'The import stopped before it finished. Start it again to bring in the rest.'
         ELSE error END AS error,
    created_at, updated_at, finished_at";

fn import_cols() -> String {
    IMPORT.replace("$STALE", &STALE_SECS.to_string())
}

/// Closes the account's running import if it went stale, so a new one may start.
pub async fn close_stale(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE emote_imports
            SET state = 'failed', finished_at = now(),
                error = 'The import stopped before it finished. Start it again to bring in the rest.'
          WHERE account_id = $1 AND state = 'running'
            AND updated_at < now() - make_interval(secs => $2)",
    )
    .bind(account_id)
    .bind(STALE_SECS as f64)
    .execute(conn)
    .await?;
    Ok(())
}

/// Starts an import. `None` when the account already has one running (the unique index).
pub async fn create(
    conn: &mut PgConnection,
    account_id: Uuid,
    provider: &str,
    total: i32,
) -> DbResult<Option<Import>> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO emote_imports (id, account_id, provider, total) VALUES ($1, $2, $3, $4)
         ON CONFLICT (account_id) WHERE state = 'running' DO NOTHING
         RETURNING {}",
        import_cols()
    ))
    .bind(new_id())
    .bind(account_id)
    .bind(provider)
    .bind(total)
    .fetch_optional(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Import>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {} FROM emote_imports WHERE id = $1",
        import_cols()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The account's running import, if any (a stale one doesn't count).
pub async fn running(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Option<Import>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {} FROM emote_imports
          WHERE account_id = $1 AND state = 'running'
            AND updated_at >= now() - make_interval(secs => {STALE_SECS})",
        import_cols()
    ))
    .bind(account_id)
    .fetch_optional(conn)
    .await?)
}

/// Records what happened to one emote and moves the import's clock.
pub async fn record(conn: &mut PgConnection, import_id: Uuid, item: &Item) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO emote_import_items (import_id, external_id, name, outcome, reason, emote_id)
         VALUES ($1, $2, left($3, 200), $4, left($5, 300), $6)
         ON CONFLICT (import_id, external_id) DO NOTHING",
    )
    .bind(import_id)
    .bind(&item.external_id)
    .bind(&item.name)
    .bind(&item.outcome)
    .bind(item.reason.as_deref())
    .bind(item.emote_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE emote_imports SET updated_at = now() WHERE id = $1")
        .bind(import_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Ends an import: `done`, or `failed` with what went wrong.
pub async fn finish(conn: &mut PgConnection, import_id: Uuid, error: Option<&str>) -> DbResult<()> {
    sqlx::query(
        "UPDATE emote_imports
            SET state = CASE WHEN $2::text IS NULL THEN 'done' ELSE 'failed' END,
                error = left($2, 500), finished_at = now(), updated_at = now()
          WHERE id = $1 AND state = 'running'",
    )
    .bind(import_id)
    .bind(error)
    .execute(conn)
    .await?;
    Ok(())
}

/// What happened to each emote so far, in the order they were done.
pub async fn items(conn: &mut PgConnection, import_id: Uuid) -> DbResult<Vec<Item>> {
    Ok(sqlx::query_as(
        "SELECT external_id, name, outcome, reason, emote_id FROM emote_import_items
          WHERE import_id = $1 ORDER BY done_at, external_id",
    )
    .bind(import_id)
    .fetch_all(conn)
    .await?)
}

/// Of `external_ids` from `provider`, the ones already brought in as an emote that isn't deleted,
/// with that emote.
pub async fn already_imported(
    conn: &mut PgConnection,
    provider: &str,
    external_ids: &[String],
) -> DbResult<Vec<(String, Uuid)>> {
    Ok(sqlx::query_as(
        "SELECT i.external_id, i.emote_id FROM imported_emotes i
           JOIN emotes e ON e.id = i.emote_id AND e.deleted_at IS NULL
          WHERE i.provider = $1 AND i.external_id = ANY($2)",
    )
    .bind(provider)
    .bind(external_ids)
    .fetch_all(conn)
    .await?)
}

/// Of `external_ids` from `provider`, the ones that came before as an emote deleted since: they
/// can come again ([`Remembered::Again`]).
pub async fn came_before(
    conn: &mut PgConnection,
    provider: &str,
    external_ids: &[String],
) -> DbResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT i.external_id FROM imported_emotes i
           JOIN emotes e ON e.id = i.emote_id AND e.deleted_at IS NOT NULL
          WHERE i.provider = $1 AND i.external_id = ANY($2)",
    )
    .bind(provider)
    .bind(external_ids)
    .fetch_all(conn)
    .await?)
}

/// What [`remember`] found of a provider's emote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remembered {
    /// It never came before.
    New,
    /// It came before, as an emote that was deleted since.
    Again,
    /// It is here already, as an emote that isn't deleted: the import lost a race and must not
    /// keep its emote.
    Taken,
}

/// Remembers that `external_id` from `provider` is now `emote_id`. A mapping to a deleted emote is
/// replaced: deleting an imported emote lets it come back.
pub async fn remember(
    conn: &mut PgConnection,
    provider: &str,
    external_id: &str,
    emote_id: Uuid,
    account_id: Uuid,
) -> DbResult<Remembered> {
    // `xmax` is 0 on a row this statement inserted, and set on one it updated.
    let inserted: Option<bool> = sqlx::query_scalar(
        "INSERT INTO imported_emotes (provider, external_id, emote_id, account_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (provider, external_id) DO UPDATE
           SET emote_id = EXCLUDED.emote_id, account_id = EXCLUDED.account_id,
               imported_at = now()
         WHERE EXISTS (SELECT 1 FROM emotes e WHERE e.id = imported_emotes.emote_id
                         AND e.deleted_at IS NOT NULL)
         RETURNING xmax = 0",
    )
    .bind(provider)
    .bind(external_id)
    .bind(emote_id)
    .bind(account_id)
    .fetch_optional(conn)
    .await?;
    Ok(match inserted {
        Some(true) => Remembered::New,
        Some(false) => Remembered::Again,
        None => Remembered::Taken,
    })
}

/// Whether the account may go on importing: not restricted from uploading, not blocked and not
/// being deleted. Locks its row `FOR SHARE`: a restriction placed meanwhile waits for the emote
/// under way, and the next one sees it.
pub async fn may_go_on(conn: &mut PgConnection, account_id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT deleted_at IS NULL
                AND (restricted_at IS NULL OR coalesce(restricted_until <= now(), false))
                AND (blocked_at IS NULL OR coalesce(blocked_until <= now(), false))
         FROM accounts WHERE id = $1 FOR SHARE",
    )
    .bind(account_id)
    .fetch_optional(conn)
    .await?
    .unwrap_or(false))
}

/// Whether staff rejected, took down or kept out of the listing an emote the account made from the
/// same file before, deleted since or not.
pub async fn refused_before(
    conn: &mut PgConnection,
    account_id: Uuid,
    file_id: Uuid,
) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM emotes
                        WHERE owner_account_id = $1 AND file_id = $2
                          AND (state IN ('rejected', 'taken_down')
                               OR listing_review = 'denied'))",
    )
    .bind(account_id)
    .bind(file_id)
    .fetch_one(conn)
    .await?)
}

/// How many emotes the account brought in from `provider` that aren't deleted.
pub async fn count_imported(
    conn: &mut PgConnection,
    account_id: Uuid,
    provider: &str,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM imported_emotes i
           JOIN emotes e ON e.id = i.emote_id AND e.deleted_at IS NULL
          WHERE i.account_id = $1 AND i.provider = $2",
    )
    .bind(account_id)
    .bind(provider)
    .fetch_one(conn)
    .await?)
}

/// The approvals an imported emote starts with (ADR 0043). `listing` approved or denied makes the
/// emote usable (`approved`), with no reviewer; pending leaves it in the review queue. Either way
/// it is counted for karma at once, so a reviewer's approval never earns points or adds to the
/// streak (ADR 0041, amendment 2); penalties still apply. A personal-use verdict carries
/// `personal_reason`.
pub async fn set_carried_status(
    conn: &mut PgConnection,
    emote_id: Uuid,
    provider: &str,
    listing: ApprovalState,
    personal: ApprovalState,
    personal_reason: Option<&str>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE emotes
            SET imported_from = $2,
                karma_counted = true,
                state = CASE WHEN $3 = 'pending' THEN 'pending' ELSE 'approved' END,
                listing_review = $3,
                reviewed_by = NULL,
                reviewed_at = CASE WHEN $3 = 'pending' THEN NULL ELSE now() END,
                review_reason = NULL,
                personal_review = $4,
                personal_reviewed_by = NULL,
                personal_reviewed_at = CASE WHEN $4 = 'pending' THEN NULL ELSE now() END,
                personal_review_reason = $5,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(emote_id)
    .bind(provider)
    .bind(listing)
    .bind(personal)
    .bind(personal_reason)
    .execute(conn)
    .await?;
    Ok(())
}

/// How long after sign-up the website may still offer the import (`prompt_seen`).
pub const PROMPT_WINDOW_HOURS: i32 = 24;

/// Whether the website's import prompt is over for the account: it was shown or settled once, or
/// the account is older than [`PROMPT_WINDOW_HOURS`]. The prompt belongs to signing up, so an
/// account that never got it (made before the import existed, or its first visit never reached a
/// page that shows it) isn't asked on some later sign-in, on another device or after its cookies
/// were cleared.
pub async fn prompt_seen(conn: &mut PgConnection, account_id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(p.import_prompt_seen, false)
                OR a.created_at < now() - make_interval(hours => $2)
         FROM accounts a
         LEFT JOIN account_prefs p ON p.account_id = a.id
         WHERE a.id = $1",
    )
    .bind(account_id)
    .bind(PROMPT_WINDOW_HOURS)
    .fetch_optional(conn)
    .await?
    .unwrap_or(true))
}

pub async fn set_prompt_seen(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO account_prefs (account_id, import_prompt_seen) VALUES ($1, true)
         ON CONFLICT (account_id) DO UPDATE SET import_prompt_seen = true, updated_at = now()",
    )
    .bind(account_id)
    .execute(conn)
    .await?;
    Ok(())
}
