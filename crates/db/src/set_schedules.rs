//! Channel set schedules (ADR 0065): the schedules of a channel and what they did to it.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult};
use crate::ids::new_id;

/// One schedule, with its set's name.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Schedule {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub set_id: Uuid,
    pub set_name: String,
    /// `once` or `weekly`.
    pub kind: String,
    pub time_zone: String,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub days: Option<i16>,
    pub start_minute: Option<i16>,
    pub end_minute: Option<i16>,
    pub created_at: DateTime<Utc>,
}

/// A new schedule: a one-off (`starts_at`, `ends_at`) or a weekly one (`days`, minutes).
#[derive(Clone, Debug)]
pub struct NewSchedule<'a> {
    pub channel_id: Uuid,
    pub set_id: Uuid,
    pub kind: &'a str,
    pub time_zone: &'a str,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub days: Option<i16>,
    pub start_minute: Option<i16>,
    pub end_minute: Option<i16>,
    pub created_by: Uuid,
}

/// What the schedules did to a channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, FromRow)]
pub struct State {
    pub running_id: Option<Uuid>,
    pub running_from: Option<DateTime<Utc>>,
    pub normal_set_id: Option<Uuid>,
}

const SCHEDULE: &str = "s.id, s.channel_id, s.set_id, e.name AS set_name, s.kind, s.time_zone, \
                        s.starts_at, s.ends_at, s.days, s.start_minute, s.end_minute, s.created_at";

/// A channel's schedules, oldest first. Only those whose set is still a channel set of the
/// channel's owner, and one staff haven't hidden (ADR 0017): a set given away or hidden stops being
/// scheduled.
pub async fn list(conn: &mut PgConnection, channel_id: Uuid) -> DbResult<Vec<Schedule>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SCHEDULE}
         FROM set_schedules s
         JOIN channels c ON c.id = s.channel_id
         JOIN emote_sets e ON e.id = s.set_id
         WHERE s.channel_id = $1 AND e.kind = 'channel' AND e.owner_account_id = c.account_id
           AND e.visibility <> 'private'
         ORDER BY s.created_at, s.id"
    ))
    .bind(channel_id)
    .fetch_all(conn)
    .await?)
}

/// How many schedules a channel has.
pub async fn count(conn: &mut PgConnection, channel_id: Uuid) -> DbResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM set_schedules WHERE channel_id = $1")
            .bind(channel_id)
            .fetch_one(conn)
            .await?,
    )
}

pub async fn insert(conn: &mut PgConnection, new: &NewSchedule<'_>) -> DbResult<Uuid> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO set_schedules (id, channel_id, set_id, kind, time_zone, starts_at, ends_at,
                                    days, start_minute, end_minute, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(new.channel_id)
    .bind(new.set_id)
    .bind(new.kind)
    .bind(new.time_zone)
    .bind(new.starts_at)
    .bind(new.ends_at)
    .bind(new.days)
    .bind(new.start_minute)
    .bind(new.end_minute)
    .bind(new.created_by)
    .execute(conn)
    .await?;
    Ok(id)
}

/// The set a channel's schedule switches to.
pub async fn set_of(conn: &mut PgConnection, channel_id: Uuid, id: Uuid) -> DbResult<Option<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT set_id FROM set_schedules WHERE id = $1 AND channel_id = $2")
            .bind(id)
            .bind(channel_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Removes a schedule of the channel; `NotFound` when it has none by that ID.
pub async fn delete(conn: &mut PgConnection, channel_id: Uuid, id: Uuid) -> DbResult<()> {
    let done = sqlx::query("DELETE FROM set_schedules WHERE id = $1 AND channel_id = $2")
        .bind(id)
        .bind(channel_id)
        .execute(conn)
        .await?;
    if done.rows_affected() == 0 {
        return Err(DbError::NotFound);
    }
    Ok(())
}

/// Drops the channel's one-off schedules that have ended.
pub async fn delete_ended(
    conn: &mut PgConnection,
    channel_id: Uuid,
    now: DateTime<Utc>,
) -> DbResult<()> {
    sqlx::query(
        "DELETE FROM set_schedules WHERE channel_id = $1 AND kind = 'once' AND ends_at <= $2",
    )
    .bind(channel_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// The channels the minute loop looks at: those with a schedule, and those a window still runs on.
pub async fn due_channels(conn: &mut PgConnection) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT channel_id FROM set_schedules
         UNION
         SELECT channel_id FROM set_schedule_state WHERE running_id IS NOT NULL",
    )
    .fetch_all(conn)
    .await?)
}

/// Locks the channel row, then its schedule state (made empty on first use), and reads both: the
/// channel's active set and the state. Hand picks lock in the same order. `None` for a channel
/// that is gone. A normal set staff have hidden since reads as none: the channel doesn't go back to
/// it.
pub async fn lock(
    conn: &mut PgConnection,
    channel_id: Uuid,
) -> DbResult<Option<(Option<Uuid>, State)>> {
    let active: Option<(Option<Uuid>,)> =
        sqlx::query_as("SELECT active_set_id FROM channels WHERE id = $1 FOR UPDATE")
            .bind(channel_id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some((active,)) = active else {
        return Ok(None);
    };
    sqlx::query("INSERT INTO set_schedule_state (channel_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(channel_id)
        .execute(&mut *conn)
        .await?;
    let state: State = sqlx::query_as(
        "SELECT t.running_id, t.running_from,
                (SELECT e.id FROM emote_sets e
                  WHERE e.id = t.normal_set_id AND e.visibility <> 'private') AS normal_set_id
         FROM set_schedule_state t WHERE t.channel_id = $1 FOR UPDATE OF t",
    )
    .bind(channel_id)
    .fetch_one(conn)
    .await?;
    Ok(Some((active, state)))
}

pub async fn save_state(conn: &mut PgConnection, channel_id: Uuid, state: &State) -> DbResult<()> {
    sqlx::query(
        "UPDATE set_schedule_state
         SET running_id = $2, running_from = $3, normal_set_id = $4, updated_at = now()
         WHERE channel_id = $1",
    )
    .bind(channel_id)
    .bind(state.running_id)
    .bind(state.running_from)
    .bind(state.normal_set_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A hand pick: while a window runs, the picked set becomes the one to go back to.
pub async fn hand_pick(
    conn: &mut PgConnection,
    channel_id: Uuid,
    set_id: Option<Uuid>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE set_schedule_state SET normal_set_id = $2, updated_at = now()
         WHERE channel_id = $1 AND running_id IS NOT NULL AND normal_set_id IS DISTINCT FROM $2",
    )
    .bind(channel_id)
    .bind(set_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// No channel goes back to this set after a window any more. The channels that would have.
pub async fn forget_set(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE set_schedule_state SET normal_set_id = NULL, updated_at = now()
         WHERE normal_set_id = $1 RETURNING channel_id",
    )
    .bind(set_id)
    .fetch_all(conn)
    .await?)
}

/// The channel goes back to no set after a window when it would go back to one of `sets`.
pub async fn forget_normal(
    conn: &mut PgConnection,
    channel_id: Uuid,
    sets: &[Uuid],
) -> DbResult<()> {
    sqlx::query(
        "UPDATE set_schedule_state SET normal_set_id = NULL, updated_at = now()
         WHERE channel_id = $1 AND normal_set_id = ANY($2)",
    )
    .bind(channel_id)
    .bind(sets)
    .execute(conn)
    .await?;
    Ok(())
}
