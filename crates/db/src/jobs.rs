//! The worker's job queue. See the migration `20261118000002_jobs.sql`.

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

/// The `LISTEN` channel a new job notifies.
pub const NOTIFY_CHANNEL: &str = "cyex_tv_jobs";

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Job {
    pub id: i64,
    pub kind: String,
    pub payload: Value,
    pub state: String,
    pub attempts: i32,
    pub max_attempts: i32,
    pub run_after: DateTime<Utc>,
    pub locked_until: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

const JOB: &str = "id, kind, payload, state, attempts, max_attempts, run_after, locked_until, last_error, created_at";

/// The first place of an emote's pictures ([`enqueue_turn`]).
const TURNS: i64 = 3;
/// The place of what nobody waits for.
const LAST: i64 = i64::MAX;

/// Where a job stands in line: of the due ones [`claim`] takes the lowest place, then the oldest.
/// Making pictures takes seconds to minutes each time and can come by the thousand (an import), so
/// everything else goes first: a takedown or a payment never waits behind it. Then come the
/// pictures of a person, of a badge or paint, and of emotes. An emote's that is queued without an
/// account is only made again, so it goes last, like the backfill.
fn place(kind: &str) -> i64 {
    match kind {
        "avatar.transcode" => 1,
        "cosmetic.transcode" => 2,
        "emote.transcode" | "emotes.avif_backfill" => LAST,
        _ => 0,
    }
}

/// Queues a job. Returns its ID.
pub async fn enqueue(
    conn: &mut PgConnection,
    kind: &str,
    payload: &Value,
    max_attempts: i32,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO jobs (kind, payload, max_attempts, place) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(kind)
    .bind(payload)
    .bind(max_attempts)
    .bind(place(kind))
    .fetch_one(conn)
    .await?)
}

/// [`enqueue`] for the pictures of an emote `account` is waiting for. Accounts take turns: this one
/// stands behind the account's own that aren't done, and level with the first of all the others, so
/// a thousand of one account hold up nobody else's.
pub async fn enqueue_turn(
    conn: &mut PgConnection,
    kind: &str,
    payload: &Value,
    max_attempts: i32,
    account: Uuid,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO jobs (kind, payload, max_attempts, turn_of, place)
         VALUES ($1, $2, $3, hashtextextended($4::text, 0), greatest($5,
             (SELECT min(place) FROM jobs
               WHERE state IN ('queued', 'running') AND place >= $5 AND place < $6),
             (SELECT max(place) + 1 FROM jobs
               WHERE state IN ('queued', 'running')
                 AND turn_of = hashtextextended($4::text, 0))))
         RETURNING id",
    )
    .bind(kind)
    .bind(payload)
    .bind(max_attempts)
    .bind(account)
    .bind(TURNS)
    .bind(LAST)
    .fetch_one(conn)
    .await?)
}

/// [`enqueue`], due only after `wait`.
pub async fn enqueue_in(
    conn: &mut PgConnection,
    kind: &str,
    payload: &Value,
    max_attempts: i32,
    wait: Duration,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO jobs (kind, payload, max_attempts, run_after, place)
         VALUES ($1, $2, $3, now() + $4, $5) RETURNING id",
    )
    .bind(kind)
    .bind(payload)
    .bind(max_attempts)
    .bind(wait)
    .bind(place(kind))
    .fetch_one(conn)
    .await?)
}

/// [`enqueue`] for many payloads at once, in one statement.
pub async fn enqueue_all(
    conn: &mut PgConnection,
    kind: &str,
    payloads: &[Value],
    max_attempts: i32,
) -> DbResult<u64> {
    let done = sqlx::query(
        "INSERT INTO jobs (kind, payload, max_attempts, place)
         SELECT $1, p, $3, $4 FROM unnest($2::jsonb[]) AS p",
    )
    .bind(kind)
    .bind(payloads)
    .bind(max_attempts)
    .bind(place(kind))
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Whether a job of `kind` is queued or running (a job waiting for its retry counts as queued).
pub async fn active(conn: &mut PgConnection, kind: &str) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM jobs WHERE kind = $1 AND state IN ('queued', 'running'))",
    )
    .bind(kind)
    .fetch_one(conn)
    .await?)
}

/// Jobs that delete files someone must no longer see (a takedown, a removal, an erased account).
/// They never give up for good: [`requeue_failed`] puts them back.
pub const REMOVALS: [&str; 4] = [
    "files.delete",
    "avatar.delete",
    "offline_screen.delete",
    "offline_screen.forget_upload",
];
/// The attempts a removal gets: the most the table allows, days with the worker's back-off.
pub const REMOVAL_ATTEMPTS: i32 = 100;

/// Claims the due job of one of `kinds` that is first in line ([`place`]) and leases it for
/// `lease`. Several workers can call this at once; each gets a different job or none.
pub async fn claim(
    conn: &mut PgConnection,
    kinds: &[String],
    lease: Duration,
) -> DbResult<Option<Job>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE jobs SET state = 'running', attempts = attempts + 1,
                         locked_until = now() + $2, updated_at = now()
         WHERE id = (
             SELECT id FROM jobs
             WHERE kind = ANY($1) AND state IN ('queued', 'running')
               AND ((state = 'queued' AND run_after <= now())
                    OR (state = 'running' AND locked_until < now()
                        AND attempts < max_attempts))
             ORDER BY place, run_after, id
             LIMIT 1
             FOR UPDATE SKIP LOCKED
         )
         RETURNING {JOB}"
    ))
    .bind(kinds)
    .bind(lease)
    .fetch_optional(conn)
    .await?)
}

/// Fails the jobs whose lease expired with no attempts left (the worker died during the last
/// one), the same final state [`fail`] gives. Returns their IDs, kinds and payloads.
pub async fn sweep_exhausted(conn: &mut PgConnection) -> DbResult<Vec<(i64, String, Value)>> {
    Ok(sqlx::query_as(
        "UPDATE jobs
         SET state = 'failed', locked_until = NULL,
             last_error = 'lease expired after last attempt', updated_at = now()
         WHERE state = 'running' AND locked_until < now() AND attempts >= max_attempts
         RETURNING id, kind, payload",
    )
    .fetch_all(conn)
    .await?)
}

/// Puts the failed jobs of `kinds` back in the queue with all their attempts, due now. How many
/// there were of each kind; kinds with none are missing.
pub async fn requeue_failed(
    conn: &mut PgConnection,
    kinds: &[&str],
) -> DbResult<Vec<(String, i64)>> {
    Ok(sqlx::query_as(
        "WITH again AS (
             UPDATE jobs SET state = 'queued', attempts = 0, run_after = now(),
                             locked_until = NULL, updated_at = now()
             WHERE state = 'failed' AND kind = ANY($1)
             RETURNING kind
         )
         SELECT kind, count(*) FROM again GROUP BY kind ORDER BY kind",
    )
    .bind(kinds)
    .fetch_all(conn)
    .await?)
}

/// Marks a claimed job done.
pub async fn complete(conn: &mut PgConnection, id: i64) -> DbResult<()> {
    sqlx::query(
        "UPDATE jobs SET state = 'done', locked_until = NULL, last_error = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Notes in a claimed job what its next try has to know.
pub async fn set_payload(conn: &mut PgConnection, id: i64, payload: &Value) -> DbResult<()> {
    sqlx::query("UPDATE jobs SET payload = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(payload)
        .execute(conn)
        .await?;
    Ok(())
}

/// Gives a claimed job back the attempt it is on: it waited for something else (a lock) rather
/// than failing, so the retry that follows doesn't count towards `max_attempts`.
pub async fn give_back_attempt(conn: &mut PgConnection, id: i64) -> DbResult<()> {
    sqlx::query("UPDATE jobs SET attempts = greatest(attempts - 1, 0) WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Puts the running jobs of `kind` back in the queue with their attempt given back: the worker is
/// shutting down in the middle of them. Returns how many.
pub async fn give_back_running(conn: &mut PgConnection, kind: &str) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE jobs SET state = 'queued', locked_until = NULL, updated_at = now(),
                         attempts = greatest(attempts - 1, 0)
         WHERE kind = $1 AND state = 'running'",
    )
    .bind(kind)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Records a failed attempt. The job runs again after `retry_in`, or is `failed` for good once
/// it has used its attempts (or when `permanent`). Returns the new state.
pub async fn fail(
    conn: &mut PgConnection,
    id: i64,
    error: &str,
    retry_in: Duration,
    permanent: bool,
) -> DbResult<String> {
    let error: String = error.chars().take(2000).collect();
    Ok(sqlx::query_scalar(
        "UPDATE jobs
         SET state = CASE WHEN $4 OR attempts >= max_attempts THEN 'failed' ELSE 'queued' END,
             run_after = now() + $3, locked_until = NULL, last_error = $2, updated_at = now()
         WHERE id = $1
         RETURNING state",
    )
    .bind(id)
    .bind(error)
    .bind(retry_in)
    .bind(permanent)
    .fetch_one(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: i64) -> DbResult<Option<Job>> {
    Ok(
        sqlx::query_as(&format!("SELECT {JOB} FROM jobs WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Removes finished jobs older than `cutoff`, 10 000 at a time. Failed ones are kept for a look.
pub async fn delete_done_before(conn: &mut PgConnection, cutoff: DateTime<Utc>) -> DbResult<u64> {
    let mut n = 0;
    loop {
        let done = sqlx::query(
            "DELETE FROM jobs WHERE ctid IN (
                 SELECT ctid FROM jobs
                 WHERE state = 'done' AND updated_at < $1 LIMIT 10000)",
        )
        .bind(cutoff)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        n += done;
        if done < 10_000 {
            return Ok(n);
        }
    }
}

/// Jobs not yet done, by kind and state, for metrics. A queued job is `due` once its
/// `run_after` has passed and `waiting` before that; `running` and `failed` are as stored.
pub async fn counts(conn: &mut PgConnection) -> DbResult<Vec<(String, String, i64)>> {
    let rows = sqlx::query_as(
        "SELECT kind,
                CASE WHEN state = 'queued' AND run_after <= now() THEN 'due'
                     WHEN state = 'queued' THEN 'waiting'
                     ELSE state END AS state,
                count(*)
           FROM jobs
          WHERE state <> 'done'
          GROUP BY 1, 2
          ORDER BY 1, 2",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows)
}
