//! Bug reports (ADR 0062). See `20270126000101_bug_reports.sql`.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct BugReport {
    pub id: Uuid,
    pub reporter_id: Option<Uuid>,
    pub summary: String,
    pub details: String,
    pub page: String,
    pub client: String,
    /// `open`, `in_progress`, `done` or `closed`.
    pub status: String,
    /// `low`, `medium`, `high` or `critical`; `None` until set.
    pub priority: Option<String>,
    pub assignee_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub done_at: Option<DateTime<Utc>>,
}

const BUG_REPORT: &str = "id, reporter_id, summary, details, page, client, status, priority, assignee_id, created_at, updated_at, done_at";

/// A report to file, its text already checked.
#[derive(Clone, Copy, Debug)]
pub struct NewBugReport<'a> {
    pub reporter_id: Uuid,
    pub summary: &'a str,
    pub details: &'a str,
    pub page: &'a str,
    pub client: &'a str,
}

/// Files a report.
pub async fn create(conn: &mut PgConnection, new: &NewBugReport<'_>) -> DbResult<BugReport> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO bug_reports (id, reporter_id, summary, details, page, client)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING {BUG_REPORT}"
    ))
    .bind(new_id())
    .bind(new.reporter_id)
    .bind(new.summary)
    .bind(new.details)
    .bind(new.page)
    .bind(new.client)
    .fetch_one(conn)
    .await?)
}

/// When the account last filed one, if ever.
pub async fn last_filed(
    conn: &mut PgConnection,
    reporter_id: Uuid,
) -> DbResult<Option<DateTime<Utc>>> {
    Ok(sqlx::query_scalar(
        "SELECT created_at FROM bug_reports WHERE reporter_id = $1
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(reporter_id)
    .fetch_optional(conn)
    .await?)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<BugReport>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {BUG_REPORT} FROM bug_reports WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The report, locked for a change in the caller's transaction.
pub async fn get_for_update(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<BugReport>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {BUG_REPORT} FROM bug_reports WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Whose reports to list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssigneeFilter {
    Anyone,
    Nobody,
    Account(Uuid),
}

/// Which reports to list.
#[derive(Clone, Debug)]
pub struct Filter<'a> {
    /// Stored status values; never empty.
    pub statuses: &'a [&'a str],
    pub priority: Option<&'a str>,
    pub assignee: AssigneeFilter,
}

const MATCHES: &str = "status = ANY($1)
    AND ($2::text IS NULL OR priority = $2)
    AND CASE $3 WHEN 'none' THEN assignee_id IS NULL
                WHEN 'account' THEN assignee_id = $4
                ELSE true END";

impl AssigneeFilter {
    fn parts(self) -> (&'static str, Option<Uuid>) {
        match self {
            Self::Anyone => ("any", None),
            Self::Nobody => ("none", None),
            Self::Account(id) => ("account", Some(id)),
        }
    }
}

/// A page of the reports `filter` matches, newest first, and how many match in all.
pub async fn list(
    conn: &mut PgConnection,
    filter: &Filter<'_>,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<BugReport>, i64)> {
    let (who, account) = filter.assignee.parts();
    let total: i64 =
        sqlx::query_scalar(&format!("SELECT count(*) FROM bug_reports WHERE {MATCHES}"))
            .bind(filter.statuses)
            .bind(filter.priority)
            .bind(who)
            .bind(account)
            .fetch_one(&mut *conn)
            .await?;
    if limit == 0 {
        return Ok((Vec::new(), total));
    }
    let rows = sqlx::query_as(&format!(
        "SELECT {BUG_REPORT} FROM bug_reports WHERE {MATCHES}
         ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
    ))
    .bind(filter.statuses)
    .bind(filter.priority)
    .bind(who)
    .bind(account)
    .bind(limit)
    .bind(offset)
    .fetch_all(conn)
    .await?;
    Ok((rows, total))
}

/// How many reports each status has, and how many open or in progress are assigned to `me`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct Counts {
    pub open: i64,
    pub in_progress: i64,
    pub done: i64,
    pub closed: i64,
    pub mine: i64,
}

pub async fn counts(conn: &mut PgConnection, me: Uuid) -> DbResult<Counts> {
    Ok(sqlx::query_as(
        "SELECT count(*) FILTER (WHERE status = 'open') AS open,
                count(*) FILTER (WHERE status = 'in_progress') AS in_progress,
                count(*) FILTER (WHERE status = 'done') AS done,
                count(*) FILTER (WHERE status = 'closed') AS closed,
                count(*) FILTER (WHERE status IN ('open', 'in_progress') AND assignee_id = $1) AS mine
         FROM bug_reports",
    )
    .bind(me)
    .fetch_one(conn)
    .await?)
}

/// What a report becomes: every value, changed or not.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    pub status: &'a str,
    pub priority: Option<&'a str>,
    pub assignee_id: Option<Uuid>,
}

/// Writes `change` and bumps `updated_at`. `done_at` is set when the status becomes done or
/// closed (kept when it moves between the two) and cleared when it goes back.
pub async fn update(
    conn: &mut PgConnection,
    id: Uuid,
    change: &Change<'_>,
) -> DbResult<Option<BugReport>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE bug_reports
         SET status = $2, priority = $3, assignee_id = $4, updated_at = now(),
             done_at = CASE WHEN $2 IN ('done', 'closed') THEN
                     CASE WHEN status IN ('done', 'closed') THEN done_at ELSE now() END
                 END
         WHERE id = $1
         RETURNING {BUG_REPORT}"
    ))
    .bind(id)
    .bind(change.status)
    .bind(change.priority)
    .bind(change.assignee_id)
    .fetch_optional(conn)
    .await?)
}
