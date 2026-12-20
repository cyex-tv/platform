//! Private staff planner. Only task IDs and actions go into the audit log.
use super::{api_error, caller, state};
use crate::catalog::require_any;
use crate::errors::{Audit, bad, parse_id, record_audit, sqlx_error};
use async_graphql::{Context, InputObject, Object, Result, SimpleObject};
use chrono::NaiveDate;
use cyex_tv_db::ids;
use cyex_tv_shared::{error::ApiResult, permissions};
use sqlx::{Connection, PgConnection, Row};

#[derive(Default)]
pub struct PlannerQuery;
#[derive(Default)]
pub struct PlannerMutation;

#[derive(SimpleObject)]
struct PlannerTask {
    id: String,
    title: String,
    notes: String,
    milestone: String,
    assignee_id: Option<String>,
    assignee_name: String,
    deadline: Option<String>,
    status: String,
    revision: i32,
}

#[derive(InputObject)]
struct PlannerTaskInput {
    title: String,
    notes: String,
    milestone: String,
    assignee_id: Option<String>,
    assignee_name: String,
    deadline: Option<String>,
    status: String,
}

async fn list(conn: &mut PgConnection) -> ApiResult<Vec<PlannerTask>> {
    sqlx::query(
        "SELECT t.id, t.title, t.notes, t.milestone, a.id AS assignee_id,
                COALESCE(i.display_name,t.assignee_name) AS assignee_name,
                t.deadline, t.status, t.revision
         FROM planner_tasks t
         LEFT JOIN accounts a ON a.id=t.assignee_id AND a.deleted_at IS NULL
         LEFT JOIN LATERAL (
             SELECT display_name FROM identities WHERE account_id=a.id
             ORDER BY (platform=a.display_platform) DESC, platform LIMIT 1
         ) i ON true
         ORDER BY t.deadline NULLS LAST, t.id DESC",
    )
    .try_map(|r: sqlx::postgres::PgRow| {
        Ok(PlannerTask {
            id: ids::to_text(r.try_get("id")?),
            title: r.try_get("title")?,
            notes: r.try_get("notes")?,
            milestone: r.try_get("milestone")?,
            assignee_id: r
                .try_get::<Option<uuid::Uuid>, _>("assignee_id")?
                .map(ids::to_text),
            assignee_name: r.try_get("assignee_name")?,
            deadline: r
                .try_get::<Option<NaiveDate>, _>("deadline")?
                .map(|date| date.to_string()),
            status: r.try_get("status")?,
            revision: r.try_get("revision")?,
        })
    })
    .fetch_all(conn)
    .await
    .map_err(sqlx_error)
}

#[Object]
impl PlannerQuery {
    /// Staff tasks, ordered by deadline. Requires planner.view or planner.manage.
    async fn planner_tasks(&self, ctx: &Context<'_>) -> Result<Vec<PlannerTask>> {
        let who = caller(ctx)?;
        let mut conn = state(ctx)
            .db
            .acquire()
            .await
            .map_err(sqlx_error)
            .map_err(api_error)?;
        require_any(
            &mut conn,
            who,
            &[permissions::PLANNER_VIEW, permissions::PLANNER_MANAGE],
        )
        .await
        .map_err(api_error)?;
        list(&mut conn).await.map_err(api_error)
    }
}

fn validate(t: &PlannerTaskInput) -> ApiResult<Option<NaiveDate>> {
    if t.title.trim().is_empty()
        || t.title.chars().count() > 160
        || t.notes.chars().count() > 4000
        || t.milestone.chars().count() > 80
        || t.assignee_name.chars().count() > 80
        || (t.assignee_id.is_some() && !t.assignee_name.is_empty())
        || !matches!(t.status.as_str(), "todo" | "doing" | "blocked" | "done")
    {
        return Err(bad(
            "invalid_input",
            "Check the task title, length, assignee and status.",
        ));
    }
    t.deadline
        .as_deref()
        .map(|v| {
            NaiveDate::parse_from_str(v, "%Y-%m-%d")
                .ok()
                .filter(|d| d.to_string() == v && v.len() == 10 && !v.starts_with("0000"))
                .ok_or_else(|| bad("invalid_input", "Use a valid deadline."))
        })
        .transpose()
}

#[Object]
impl PlannerMutation {
    /// Create a task, or edit one with its ID and revision. Requires planner.manage.
    async fn save_planner_task(
        &self,
        ctx: &Context<'_>,
        input: PlannerTaskInput,
        id: Option<String>,
        revision: Option<i32>,
    ) -> Result<Vec<PlannerTask>> {
        change(ctx, id, revision, Some(input)).await
    }
    /// Delete a task at its current revision. Requires planner.manage.
    async fn delete_planner_task(
        &self,
        ctx: &Context<'_>,
        id: String,
        revision: i32,
    ) -> Result<Vec<PlannerTask>> {
        change(ctx, Some(id), Some(revision), None).await
    }
}

async fn change(
    ctx: &Context<'_>,
    id: Option<String>,
    revision: Option<i32>,
    input: Option<PlannerTaskInput>,
) -> Result<Vec<PlannerTask>> {
    let who = caller(ctx)?;
    let mut conn = state(ctx)
        .db
        .acquire()
        .await
        .map_err(sqlx_error)
        .map_err(api_error)?;
    require_any(&mut conn, who, &[permissions::PLANNER_MANAGE])
        .await
        .map_err(api_error)?;
    let mut tx = conn.begin().await.map_err(sqlx_error).map_err(api_error)?;
    let create = id.is_none();
    if create != revision.is_none() {
        return Err(api_error(bad(
            "invalid_input",
            "Supply both task ID and revision to edit.",
        )));
    }
    let key = id
        .as_deref()
        .map(parse_id)
        .transpose()
        .map_err(api_error)?
        .unwrap_or_else(ids::new_id);
    let (action, result) = if let Some(t) = input {
        let due = validate(&t).map_err(api_error)?;
        let user = t
            .assignee_id
            .as_deref()
            .map(parse_id)
            .transpose()
            .map_err(api_error)?;
        if let Some(uid) = user {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=$1 AND deleted_at IS NULL)",
            )
            .bind(uid)
            .fetch_one(&mut *tx)
            .await
            .map_err(sqlx_error)
            .map_err(api_error)?;
            if !exists {
                return Err(api_error(bad(
                    "invalid_input",
                    "Choose an existing account.",
                )));
            }
        }
        let sql = if create {
            "INSERT INTO planner_tasks (id,title,notes,milestone,assignee_id,assignee_name,deadline,status) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)"
        } else {
            "UPDATE planner_tasks SET title=$2,notes=$3,milestone=$4,assignee_id=$5,assignee_name=$6,deadline=$7,status=$8,revision=revision+1 WHERE id=$1 AND revision=$9"
        };
        let mut query = sqlx::query(sql)
            .bind(key)
            .bind(t.title.trim())
            .bind(t.notes.trim())
            .bind(t.milestone.trim())
            .bind(user)
            .bind(t.assignee_name.trim())
            .bind(due)
            .bind(t.status);
        if let Some(r) = revision {
            query = query.bind(r);
        }
        (
            if create {
                "planner.created"
            } else {
                "planner.updated"
            },
            query.execute(&mut *tx).await,
        )
    } else {
        (
            "planner.deleted",
            sqlx::query("DELETE FROM planner_tasks WHERE id=$1 AND revision=$2")
                .bind(key)
                .bind(revision)
                .execute(&mut *tx)
                .await,
        )
    };
    if result
        .map_err(sqlx_error)
        .map_err(api_error)?
        .rows_affected()
        != 1
    {
        return Err(api_error(bad(
            "invalid_input",
            "This task changed or was deleted. Refresh before editing it again.",
        )));
    }
    record_audit(
        &mut tx,
        who.account_id,
        Audit::new(action, "planner_task", &ids::to_text(key)),
    )
    .await
    .map_err(api_error)?;
    let tasks = list(&mut tx).await.map_err(api_error)?;
    tx.commit().await.map_err(sqlx_error).map_err(api_error)?;
    Ok(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planner_validation() {
        let mut t = PlannerTaskInput {
            title: "Review release".into(),
            notes: String::new(),
            milestone: "Winter".into(),
            assignee_id: None,
            assignee_name: "Alex".into(),
            deadline: Some("2028-02-29".into()),
            status: "doing".into(),
        };
        assert!(validate(&t).unwrap().is_some());
        t.deadline = Some("2027-02-29".into());
        assert!(validate(&t).is_err());
        t.deadline = None;
        t.assignee_id = Some("42".into());
        assert!(validate(&t).is_err());
        t.assignee_name.clear();
        assert!(validate(&t).unwrap().is_none());
        t.status = "invalid".into();
        assert!(validate(&t).is_err());
        t.status = "done".into();
        t.title = " ".into();
        assert!(validate(&t).is_err());
    }
}
