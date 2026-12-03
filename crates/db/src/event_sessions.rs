//! Event WebSocket sessions. See `20261118000004_event_sessions.sql`.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::DbResult;

/// Who may write a session's row. The row's `updated_at` is the stamp of the last write by its
/// owning connection: a connection writes only while the row still carries the stamp it got from
/// its own last write, so a connection that was taken over (a `resume` wrote since) cannot
/// overwrite what the new owner saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    /// A session this connection made: there is no row yet.
    New,
    /// The stamp of this connection's last write (or the one it read when it took over).
    Stamp(DateTime<Utc>),
    /// A `resume` takes the session from whoever has it.
    Takeover,
}

/// Saves the session's topics (creating it if new) when `claim` still holds. Returns the new
/// stamp, or `None` when another connection owns the session now and nothing was written.
pub async fn save(
    conn: &mut PgConnection,
    id: Uuid,
    topics: &[String],
    claim: Claim,
) -> DbResult<Option<DateTime<Utc>>> {
    let (stamp, take) = match claim {
        Claim::New => (None, false),
        Claim::Stamp(at) => (Some(at), false),
        Claim::Takeover => (None, true),
    };
    Ok(sqlx::query_scalar(
        "INSERT INTO event_sessions (id, topics, updated_at) VALUES ($1, $2, clock_timestamp())
         ON CONFLICT (id) DO UPDATE
            SET topics = EXCLUDED.topics, updated_at = EXCLUDED.updated_at
            WHERE $4 OR event_sessions.updated_at = $3
         RETURNING updated_at",
    )
    .bind(id)
    .bind(topics)
    .bind(stamp)
    .bind(take)
    .fetch_optional(conn)
    .await?)
}

/// A session's topics and its stamp, if it was used within `max_age`.
pub async fn topics(
    conn: &mut PgConnection,
    id: Uuid,
    max_age: Duration,
) -> DbResult<Option<(Vec<String>, DateTime<Utc>)>> {
    Ok(sqlx::query_as(
        "SELECT topics, updated_at FROM event_sessions WHERE id = $1 AND updated_at > now() - $2",
    )
    .bind(id)
    .bind(max_age)
    .fetch_optional(conn)
    .await?)
}

/// Marks a session as still in use, so it stays resumable, while `stamp` is still the row's.
/// Returns the new stamp, or `None` when the row is not this connection's any more.
pub async fn touch(
    conn: &mut PgConnection,
    id: Uuid,
    stamp: DateTime<Utc>,
) -> DbResult<Option<DateTime<Utc>>> {
    Ok(sqlx::query_scalar(
        "UPDATE event_sessions SET updated_at = clock_timestamp()
         WHERE id = $1 AND updated_at = $2 RETURNING updated_at",
    )
    .bind(id)
    .bind(stamp)
    .fetch_optional(conn)
    .await?)
}

pub async fn delete_older_than(conn: &mut PgConnection, cutoff: DateTime<Utc>) -> DbResult<u64> {
    let done = sqlx::query("DELETE FROM event_sessions WHERE updated_at < $1")
        .bind(cutoff)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}
