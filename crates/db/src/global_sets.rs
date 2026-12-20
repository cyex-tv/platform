//! Switchable global sets (ADR 0045): staff keep several global-kind sets and pick which one is
//! active, now or at a set time (and optionally back). Exactly one is active: the row in
//! `global_set_state` names it. Reads take the schedule into account to the second
//! ([`EFFECTIVE`]); the api's minute loop writes a due switch down and tells clients
//! ([`apply_due`]).

use chrono::{DateTime, Utc};
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult};
use crate::ids::new_id;
use crate::sets::{GLOBAL_CAPACITY, Set};

/// The active set's ID as an expression over `global_set_state`: a due revert wins, then a due
/// switch, else the stored one.
pub const EFFECTIVE: &str = "CASE
        WHEN revert_at IS NOT NULL AND revert_at <= now() THEN revert_set_id
        WHEN scheduled_at IS NOT NULL AND scheduled_at <= now() THEN scheduled_set_id
        ELSE active_set_id END";

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct State {
    /// The active set now (the schedule applied).
    pub active_set_id: Uuid,
    pub scheduled_set_id: Option<Uuid>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub revert_set_id: Option<Uuid>,
    pub revert_at: Option<DateTime<Utc>>,
}

/// The state with a due switch already applied, as reads see it. `None` before the global set
/// was first made.
pub async fn state(conn: &mut PgConnection) -> DbResult<Option<State>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EFFECTIVE} AS active_set_id,
                CASE WHEN scheduled_at <= now() THEN NULL ELSE scheduled_set_id END AS scheduled_set_id,
                CASE WHEN scheduled_at <= now() THEN NULL ELSE scheduled_at END AS scheduled_at,
                CASE WHEN revert_at <= now() THEN NULL ELSE revert_set_id END AS revert_set_id,
                CASE WHEN revert_at <= now() THEN NULL ELSE revert_at END AS revert_at
         FROM global_set_state"
    ))
    .fetch_optional(conn)
    .await?)
}

/// Every global set, oldest first.
pub async fn list(conn: &mut PgConnection) -> DbResult<Vec<Set>> {
    let ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM emote_sets WHERE kind = 'global' ORDER BY id")
            .fetch_all(&mut *conn)
            .await?;
    let mut sets = crate::sets::get_many(conn, &ids).await?;
    sets.sort_by_key(|s| s.id);
    Ok(sets)
}

/// A new, inactive global set. With `copy_from`, it starts with that set's members (names and
/// zero-width flags kept), up to the new set's capacity.
pub async fn create(
    conn: &mut PgConnection,
    name: &str,
    copy_from: Option<Uuid>,
    added_by: Option<Uuid>,
) -> DbResult<Set> {
    // The first global set exists before any other.
    crate::sets::ensure_global(&mut *conn).await?;
    let mut tx = conn.begin().await?;
    let id = new_id();
    let capacity = match copy_from {
        Some(from) => {
            let source = crate::sets::get(&mut tx, from)
                .await?
                .ok_or(DbError::NotFound)?;
            source.capacity.max(GLOBAL_CAPACITY)
        }
        None => GLOBAL_CAPACITY,
    };
    sqlx::query(
        "INSERT INTO emote_sets (id, name, kind, capacity, visibility)
         VALUES ($1, $2, 'global', $3, 'listed')",
    )
    .bind(id)
    .bind(name)
    .bind(capacity)
    .execute(&mut *tx)
    .await?;
    if let Some(from) = copy_from {
        sqlx::query(
            "INSERT INTO emote_set_members (set_id, emote_id, name, zero_width, added_by)
             SELECT $1, m.emote_id, m.name, e.zero_width, $3
             FROM emote_set_members m
             JOIN emotes e ON e.id = m.emote_id AND e.deleted_at IS NULL
             WHERE m.set_id = $2
             ORDER BY m.added_at, m.emote_id, m.name
             LIMIT $4",
        )
        .bind(id)
        .bind(from)
        .bind(added_by)
        .bind(i64::from(capacity))
        .execute(&mut *tx)
        .await?;
    }
    let set = crate::sets::get(&mut tx, id)
        .await?
        .ok_or(DbError::NotFound)?;
    tx.commit().await?;
    Ok(set)
}

/// Locks the state row and writes a due switch down. Returns the state and the set that was
/// active before, when a due switch was written now.
async fn lock_applied(conn: &mut PgConnection) -> DbResult<(State, Option<Uuid>)> {
    let stored: State = sqlx::query_as(
        "SELECT active_set_id, scheduled_set_id, scheduled_at, revert_set_id, revert_at
         FROM global_set_state FOR UPDATE",
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(DbError::NotFound)?;
    let now = Utc::now();
    let mut next = stored.clone();
    if next.revert_at.is_some_and(|t| t <= now) {
        next.active_set_id = next.revert_set_id.unwrap_or(next.active_set_id);
        next.scheduled_set_id = None;
        next.scheduled_at = None;
        next.revert_set_id = None;
        next.revert_at = None;
    } else if next.scheduled_at.is_some_and(|t| t <= now) {
        next.active_set_id = next.scheduled_set_id.unwrap_or(next.active_set_id);
        next.scheduled_set_id = None;
        next.scheduled_at = None;
    }
    if next == stored {
        return Ok((next, None));
    }
    write(&mut *conn, &next).await?;
    let before = (next.active_set_id != stored.active_set_id).then_some(stored.active_set_id);
    Ok((next, before))
}

async fn write(conn: &mut PgConnection, s: &State) -> DbResult<()> {
    sqlx::query(
        "UPDATE global_set_state
         SET active_set_id = $1, scheduled_set_id = $2, scheduled_at = $3,
             revert_set_id = $4, revert_at = $5, updated_at = now()",
    )
    .bind(s.active_set_id)
    .bind(s.scheduled_set_id)
    .bind(s.scheduled_at)
    .bind(s.revert_set_id)
    .bind(s.revert_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// What changed: the active set before and after, when it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub from: Uuid,
    pub to: Uuid,
}

async fn must_be_global(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    let global: Option<bool> =
        sqlx::query_scalar("SELECT kind = 'global' FROM emote_sets WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?;
    match global {
        Some(true) => Ok(()),
        Some(false) => Err(DbError::InvalidSetKind),
        None => Err(DbError::NotFound),
    }
}

/// Makes `id` the active global set now. A pending schedule is dropped. In the caller's
/// transaction. `None` when it was active already.
pub async fn set_active(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Switch>> {
    pick(conn, id, false).await
}

/// Start a scheduled set early without losing its end, or switch the baseline
/// under a future window. Switching away during a live window ends it now.
pub async fn pick(conn: &mut PgConnection, id: Uuid, keep: bool) -> DbResult<Option<Switch>> {
    must_be_global(&mut *conn, id).await?;
    crate::sets::ensure_global(&mut *conn).await?;
    let (mut s, before) = lock_applied(&mut *conn).await?;
    let from = before.unwrap_or(s.active_set_id);
    if keep && s.scheduled_set_id == Some(id) {
        s.scheduled_set_id = None;
        s.scheduled_at = None;
    } else if keep && s.scheduled_set_id.is_some() {
        s.revert_set_id = s.revert_at.map(|_| id);
    } else if !keep || s.active_set_id != id {
        s.scheduled_set_id = None;
        s.scheduled_at = None;
        s.revert_set_id = None;
        s.revert_at = None;
    }
    s.active_set_id = id;
    write(&mut *conn, &s).await?;
    Ok((from != id).then_some(Switch { from, to: id }))
}

/// Schedules a switch to `id` at `starts_at`, and with `ends_at` back to the set active now.
/// Replaces a pending schedule. In the caller's transaction.
pub async fn schedule(
    conn: &mut PgConnection,
    id: Uuid,
    starts_at: DateTime<Utc>,
    ends_at: Option<DateTime<Utc>>,
) -> DbResult<State> {
    must_be_global(&mut *conn, id).await?;
    crate::sets::ensure_global(&mut *conn).await?;
    let (mut s, _) = lock_applied(&mut *conn).await?;
    s.scheduled_set_id = Some(id);
    s.scheduled_at = Some(starts_at);
    s.revert_set_id = ends_at.map(|_| s.active_set_id);
    s.revert_at = ends_at;
    write(&mut *conn, &s).await?;
    Ok(s)
}

/// Drops a pending schedule. False when there was none.
pub async fn cancel_schedule(conn: &mut PgConnection) -> DbResult<bool> {
    crate::sets::ensure_global(&mut *conn).await?;
    let (mut s, _) = lock_applied(&mut *conn).await?;
    if s.scheduled_set_id.is_none() && s.revert_set_id.is_none() {
        return Ok(false);
    }
    s.scheduled_set_id = None;
    s.scheduled_at = None;
    s.revert_set_id = None;
    s.revert_at = None;
    write(&mut *conn, &s).await?;
    Ok(true)
}

/// Writes a due switch down, in the caller's transaction. `None` when nothing was due (or
/// another instance wrote it first).
pub async fn apply_due(conn: &mut PgConnection) -> DbResult<Option<Switch>> {
    let due: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM global_set_state
                        WHERE scheduled_at <= now() OR revert_at <= now())",
    )
    .fetch_one(&mut *conn)
    .await?;
    if !due {
        return Ok(None);
    }
    let (s, before) = lock_applied(conn).await?;
    Ok(before.map(|from| Switch {
        from,
        to: s.active_set_id,
    }))
}

/// Deletes a global set that is neither active nor named by the schedule. `Ok(false)` when it
/// doesn't exist; `GlobalSetInUse` when it is in use.
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let mut tx = conn.begin().await?;
    must_be_global(&mut tx, id).await.or_else(|e| match e {
        DbError::NotFound => Ok(()),
        e => Err(e),
    })?;
    let used: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM global_set_state
                        WHERE $1 IN (active_set_id, scheduled_set_id, revert_set_id)
                           OR $1 = {EFFECTIVE})"
    ))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if used {
        return Err(DbError::GlobalSetInUse);
    }
    let done = sqlx::query("DELETE FROM emote_sets WHERE id = $1 AND kind = 'global'")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done.rows_affected() > 0)
}
