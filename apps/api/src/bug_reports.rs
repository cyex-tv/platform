//! Bug reports (ADR 0062). Anyone signed in files one from any page, at most one every 10
//! minutes (checked in the database, so it holds across instances), unless their bug report hold
//! is on. Staff with `bugs.view` see the queue; `bugs.manage` also assigns reports and sets their
//! status and priority, each change audited (`bug_report.updated`).

use std::collections::HashMap;

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::bug_reports::{self as db, AssigneeFilter, Change, NewBugReport};
use cyex_tv_db::{accounts, ids, reads, roles};
use cyex_tv_shared::bug_reports::{
    self as rules, BugReport, BugReportCounts, BugReportFilter, BugReportInput, BugReportPage,
    BugReportPriority, BugReportStatus,
};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::AccountSummary;
use cyex_tv_shared::permissions;
use serde_json::{Map, Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::require_any;
use crate::errors::{Audit, bad, db_error, limited, not_found, parse_id, record_audit, sqlx_error};
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// Who sees bug reports: either bug permission (`bugs.manage` implies view).
const SEE: &[&str] = &[permissions::BUGS_VIEW, permissions::BUGS_MANAGE];

/// What a change asks for, already read: `None` leaves a value as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub status: Option<BugReportStatus>,
    /// `Some(None)` clears it.
    pub priority: Option<Option<BugReportPriority>>,
    /// `Some(None)` unassigns.
    pub assignee: Option<Option<Uuid>>,
}

/// The input's text as stored, or `invalid_input`.
fn clean(input: &BugReportInput) -> ApiResult<(String, String, String, String)> {
    let summary = rules::one_line(&input.summary, usize::MAX);
    let length = summary.chars().count();
    if length < rules::SUMMARY_MIN {
        return Err(bad(
            "invalid_input",
            "Write a summary of at least 3 characters.",
        ));
    }
    if length > rules::SUMMARY_MAX {
        return Err(bad(
            "invalid_input",
            "Keep the summary to 120 characters. Put the rest under What happened.",
        ));
    }
    let details = rules::details_text(&input.details);
    if details.chars().count() > rules::DETAILS_MAX {
        return Err(bad(
            "invalid_input",
            "Keep what happened to 4.000 characters.",
        ));
    }
    Ok((
        summary,
        details,
        rules::page_path(&input.page),
        rules::one_line(&input.client, rules::CLIENT_MAX),
    ))
}

/// The `bug_reports_blocked` answer, saying until when.
fn blocked(until: Option<chrono::DateTime<Utc>>) -> ApiError {
    let message = match until {
        Some(until) => format!(
            "Your account can't send bug reports until {}.",
            until.format("%Y/%m/%d %H:%M UTC")
        ),
        None => "Your account can't send bug reports.".to_owned(),
    };
    ApiError::new(StatusCode::FORBIDDEN, "bug_reports_blocked", message)
}

/// Takes one bug report off the caller's hourly allowance and off the IP's (skipped when the IP
/// isn't known, which would put everyone in one bucket).
fn limit_reports(state: &AppState, caller: &Caller, ip: &str) -> ApiResult<()> {
    let limits = &state.limits;
    limited(
        &limits.bug_reports_account,
        &ids::to_text(caller.account_id),
        "You've sent a lot of bug reports this hour. Please wait a bit before sending another.",
    )?;
    let ip = ip.trim();
    if ip.is_empty() || ip == "unknown" {
        return Ok(());
    }
    limited(
        &limits.bug_reports_ip,
        ip,
        "Too many bug reports have come from your network this hour. Please try again later.",
    )
}

/// Files a bug report for the caller, from `ip`.
pub async fn report(
    state: &AppState,
    caller: &Caller,
    ip: &str,
    input: &BugReportInput,
) -> ApiResult<BugReport> {
    let (summary, details, page, client) = clean(input)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let me = accounts::get(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if me.bug_reports_blocked_at.is_some() {
        return Err(blocked(me.bug_reports_blocked_until));
    }
    // One at a time per account, so two reports sent at once can't both pass the 10 minute check.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('bug_reports:' || $1::text, 0))")
        .bind(caller.account_id)
        .execute(&mut *tx)
        .await
        .map_err(sqlx_error)?;
    if let Some(last) = db::last_filed(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?
    {
        let next = last + chrono::Duration::minutes(rules::MINUTES_BETWEEN);
        let left = (next - Utc::now()).num_seconds();
        if left > 0 {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "bug_report_too_soon",
                rules::too_soon_message(rules::minutes_left(left)),
            )
            .retry_after(u64::try_from(left).unwrap_or(1)));
        }
    }
    limit_reports(state, caller, ip)?;
    let row = db::create(
        &mut tx,
        &NewBugReport {
            reporter_id: caller.account_id,
            summary: &summary,
            details: &details,
            page: &page,
            client: &client,
        },
    )
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    let mut built = views_of(&mut conn, std::slice::from_ref(&row)).await?;
    built.pop().ok_or_else(ApiError::internal)
}

/// The API shapes of `rows`, with their reporters and assignees.
async fn views_of(conn: &mut PgConnection, rows: &[db::BugReport]) -> ApiResult<Vec<BugReport>> {
    let mut people: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| [r.reporter_id, r.assignee_id])
        .flatten()
        .collect();
    people.sort_unstable();
    people.dedup();
    let summaries: HashMap<Uuid, AccountSummary> = reads::summaries(conn, &people)
        .await
        .map_err(db_error)?
        .iter()
        .map(|(id, s)| (*id, AccountSummary::from(s)))
        .collect();
    let who = |id: Option<Uuid>| id.and_then(|id| summaries.get(&id).cloned());
    Ok(rows
        .iter()
        .map(|r| BugReport {
            id: ids::to_text(r.id),
            summary: r.summary.clone(),
            details: r.details.clone(),
            page: r.page.clone(),
            client: r.client.clone(),
            status: BugReportStatus::parse(&r.status).unwrap_or(BugReportStatus::Open),
            priority: r.priority.as_deref().and_then(BugReportPriority::parse),
            reporter: who(r.reporter_id),
            assignee: who(r.assignee_id),
            created_at: views::time(r.created_at),
            updated_at: views::time(r.updated_at),
            done_at: r.done_at.map(views::time),
        })
        .collect())
}

/// The `assignee` filter: "me", "none", or an account ID (Snowflake or ULID).
fn assignee_filter(raw: Option<&str>, caller: &Caller) -> ApiResult<AssigneeFilter> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(AssigneeFilter::Anyone);
    };
    match raw.to_ascii_lowercase().as_str() {
        "me" => Ok(AssigneeFilter::Account(caller.account_id)),
        "none" => Ok(AssigneeFilter::Nobody),
        _ => ids::from_text(raw)
            .map(AssigneeFilter::Account)
            .ok_or_else(|| {
                bad(
                    "invalid_input",
                    "assignee is \"me\", \"none\" or an account ID.",
                )
            }),
    }
}

/// A page of bug reports, newest first. Needs `bugs.view` or `bugs.manage`.
pub async fn list(
    state: &AppState,
    caller: &Caller,
    page: u32,
    per_page: u32,
    filter: Option<&BugReportFilter>,
) -> ApiResult<BugReportPage> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    let filter = filter.cloned().unwrap_or_default();
    let mut statuses: Vec<&str> = filter
        .statuses
        .unwrap_or_default()
        .into_iter()
        .map(BugReportStatus::as_str)
        .collect();
    if statuses.is_empty() {
        statuses = vec![
            BugReportStatus::Open.as_str(),
            BugReportStatus::InProgress.as_str(),
        ];
    }
    statuses.sort_unstable();
    statuses.dedup();
    let assignee = assignee_filter(filter.assignee.as_deref(), caller)?;
    let paged = Paged::BugReports.paging(Some(page), Some(per_page));
    let (rows, total) = db::list(
        &mut conn,
        &db::Filter {
            statuses: &statuses,
            priority: filter.priority.map(BugReportPriority::as_str),
            assignee,
        },
        paged.limit,
        paged.offset,
    )
    .await
    .map_err(db_error)?;
    Ok(BugReportPage {
        items: views_of(&mut conn, &rows).await?,
        total: u64::try_from(total).unwrap_or(0),
        page: paged.page,
        per_page: paged.per_page,
    })
}

/// One bug report, or `None` when there is no such report. Needs `bugs.view` or `bugs.manage`.
pub async fn get(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Option<BugReport>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let Some(row) = db::get(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    Ok(views_of(&mut conn, std::slice::from_ref(&row)).await?.pop())
}

/// How many reports each status has, and how many open or in progress are yours. Needs
/// `bugs.view` or `bugs.manage`.
pub async fn counts(state: &AppState, caller: &Caller) -> ApiResult<BugReportCounts> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, SEE).await?;
    let c = db::counts(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?;
    let n = |v: i64| u64::try_from(v).unwrap_or(0);
    Ok(BugReportCounts {
        open: n(c.open),
        in_progress: n(c.in_progress),
        done: n(c.done),
        closed: n(c.closed),
        mine: n(c.mine),
    })
}

/// Whether `account_id` may be given bug reports: a live account holding either bug permission
/// through its roles, or an owner.
async fn assignable(
    state: &AppState,
    conn: &mut PgConnection,
    account_id: Uuid,
) -> ApiResult<bool> {
    let live = accounts::get(conn, account_id)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if !live {
        return Ok(false);
    }
    if state
        .auth
        .is_owner(conn, account_id)
        .await
        .map_err(ApiError::from)?
    {
        return Ok(true);
    }
    let held = roles::permissions_of(conn, account_id)
        .await
        .map_err(db_error)?;
    Ok(SEE.iter().any(|p| held.iter().any(|h| h == p)))
}

/// The accounts that can be assigned bug reports, by name. Needs `bugs.manage`.
pub async fn assignees(state: &AppState, caller: &Caller) -> ApiResult<Vec<AccountSummary>> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    require_any(&mut conn, caller, &[permissions::BUGS_MANAGE]).await?;
    let mut people = Vec::new();
    for permission in SEE {
        people.extend(
            roles::holders_of(&mut conn, permission)
                .await
                .map_err(db_error)?,
        );
    }
    // The owners hold everything without a role; the one asking can take reports too.
    if caller.owner {
        people.push(caller.account_id);
    }
    people.sort_unstable();
    people.dedup();
    let blocked: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounts WHERE id = ANY($1)
            AND blocked_at IS NOT NULL AND (blocked_until IS NULL OR blocked_until > now())",
    )
    .bind(&people)
    .fetch_all(&mut *conn)
    .await
    .map_err(sqlx_error)?;
    people.retain(|id| !blocked.contains(id));
    let mut out: Vec<AccountSummary> = reads::summaries(&mut conn, &people)
        .await
        .map_err(db_error)?
        .values()
        .map(AccountSummary::from)
        .collect();
    out.sort_by(|a, b| {
        a.display_name
            .to_lowercase()
            .cmp(&b.display_name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(out)
}

/// Changes a report's status, priority or assignee (`read` gives the change, after the
/// permission check). Needs `bugs.manage`. A change that changes
/// nothing writes nothing; anything else bumps `updated_at` and is audited with the old and new
/// value of each field that changed.
pub async fn update(
    state: &AppState,
    caller: &Caller,
    id: &str,
    read: impl FnOnce() -> ApiResult<Update>,
) -> ApiResult<BugReport> {
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    // The permission first, so the input says nothing to anyone without it.
    require_any(&mut conn, caller, &[permissions::BUGS_MANAGE]).await?;
    let update = read()?;
    let id = parse_id(id)?;
    if let Some(Some(assignee)) = update.assignee
        && !assignable(state, &mut conn, assignee).await?
    {
        return Err(bad(
            "invalid_assignee",
            "That account can't be assigned bug reports: it needs bugs.view or bugs.manage.",
        ));
    }
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::get_for_update(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let status = update
        .status
        .or_else(|| BugReportStatus::parse(&before.status))
        .unwrap_or(BugReportStatus::Open)
        .as_str();
    let priority = update
        .priority
        .unwrap_or_else(|| {
            before
                .priority
                .as_deref()
                .and_then(BugReportPriority::parse)
        })
        .map(BugReportPriority::as_str);
    let assignee_id = update.assignee.unwrap_or(before.assignee_id);

    let mut old = Map::new();
    let mut new = Map::new();
    if status != before.status {
        old.insert("status".into(), json!(before.status));
        new.insert("status".into(), json!(status));
    }
    if priority != before.priority.as_deref() {
        old.insert("priority".into(), json!(before.priority));
        new.insert("priority".into(), json!(priority));
    }
    if assignee_id != before.assignee_id {
        old.insert(
            "assignee_id".into(),
            json!(before.assignee_id.map(ids::to_text)),
        );
        new.insert("assignee_id".into(), json!(assignee_id.map(ids::to_text)));
    }
    let after = if new.is_empty() {
        before
    } else {
        let after = db::update(
            &mut tx,
            id,
            &Change {
                status,
                priority,
                assignee_id,
            },
        )
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
        record_audit(
            &mut tx,
            caller.account_id,
            Audit::new("bug_report.updated", "bug_report", &ids::to_text(id))
                .change(Some(Value::Object(old)), Some(Value::Object(new))),
        )
        .await?;
        after
    };
    tx.commit().await.map_err(sqlx_error)?;
    let mut built = views_of(&mut conn, std::slice::from_ref(&after)).await?;
    built.pop().ok_or_else(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(summary: &str, details: &str, page: &str) -> BugReportInput {
        BugReportInput {
            summary: summary.to_owned(),
            details: details.to_owned(),
            page: page.to_owned(),
            client: "Firefox 140\n1920x1080".to_owned(),
        }
    }

    #[test]
    fn input_is_trimmed_and_checked() {
        let (summary, details, page, client) = clean(&input(
            "  The button is gone \n",
            " \r\nIt was there.\r\n",
            "https://x/",
        ))
        .unwrap();
        assert_eq!(summary, "The button is gone");
        assert_eq!(details, "It was there.");
        assert_eq!(page, "/");
        assert_eq!(client, "Firefox 140 1920x1080");
        for bad_input in [
            input("  ab  ", "", "/"),
            input(&"x".repeat(121), "", "/"),
            input("Fine", &"y".repeat(4001), "/"),
        ] {
            assert_eq!(clean(&bad_input).unwrap_err().code, "invalid_input");
        }
        assert!(clean(&input(&"x".repeat(120), &"y".repeat(4000), "/a")).is_ok());
    }

    #[test]
    fn the_hold_says_until_when() {
        let until = chrono::DateTime::parse_from_rfc3339("2027-01-02T03:04:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let e = blocked(Some(until));
        assert_eq!(e.code, "bug_reports_blocked");
        assert_eq!(e.status, StatusCode::FORBIDDEN);
        assert_eq!(
            e.message,
            "Your account can't send bug reports until 2027/01/02 03:04 UTC."
        );
        assert_eq!(
            blocked(None).message,
            "Your account can't send bug reports."
        );
    }
}
