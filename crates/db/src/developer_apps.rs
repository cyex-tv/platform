//! Developer apps (ADR 0083): public clients that accounts register for app sign-in. See
//! `20270227000101_developer_apps_and_device_grants.sql`. Deleting one signs out every session
//! it made (a trigger), so every way an app goes ends its sign-ins.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct DeveloperApp {
    pub id: Uuid,
    pub client_id: String,
    pub owner_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub scopes: Vec<String>,
    pub device_sign_in: bool,
    pub redirect_path: Option<String>,
    /// Registered https redirects (websites), matched exactly.
    pub redirect_uris: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const APP: &str = "id, client_id, owner_id, name, description, homepage, scopes, device_sign_in,
                   redirect_path, redirect_uris, created_at, updated_at";

/// What an app is made or changed with, checked by the caller.
#[derive(Clone, Copy, Debug)]
pub struct AppFields<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub homepage: Option<&'a str>,
    pub scopes: &'a [String],
    pub device_sign_in: bool,
    pub redirect_path: Option<&'a str>,
    pub redirect_uris: &'a [String],
}

/// An app as the sign-in flows see it: only while its owner is neither deleted nor blocked, with
/// the name its owner goes by.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct LiveApp {
    #[sqlx(flatten)]
    pub app: DeveloperApp,
    /// The owner's display name (the identity they go by), if any is left.
    pub owner_name: Option<String>,
}

/// Makes an app, unless the account already has `max` (then `None`). The count and the insert run
/// under a lock on the account's row, so two at once can't pass the limit together.
pub async fn create(
    conn: &mut PgConnection,
    owner_id: Uuid,
    client_id: &str,
    fields: &AppFields<'_>,
    max: i64,
) -> DbResult<Option<DeveloperApp>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(owner_id)
        .execute(&mut *conn)
        .await?;
    let have: i64 = sqlx::query_scalar("SELECT count(*) FROM developer_apps WHERE owner_id = $1")
        .bind(owner_id)
        .fetch_one(&mut *conn)
        .await?;
    if have >= max {
        return Ok(None);
    }
    Ok(Some(
        sqlx::query_as(&format!(
            "INSERT INTO developer_apps (id, client_id, owner_id, name, description, homepage,
                                         scopes, device_sign_in, redirect_path, redirect_uris)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             RETURNING {APP}"
        ))
        .bind(crate::ids::new_id())
        .bind(client_id)
        .bind(owner_id)
        .bind(fields.name)
        .bind(fields.description)
        .bind(fields.homepage)
        .bind(fields.scopes)
        .bind(fields.device_sign_in)
        .bind(fields.redirect_path)
        .bind(fields.redirect_uris)
        .fetch_one(conn)
        .await?,
    ))
}

/// Changes one of the owner's apps. `None` when it isn't theirs.
pub async fn update(
    conn: &mut PgConnection,
    owner_id: Uuid,
    id: Uuid,
    fields: &AppFields<'_>,
) -> DbResult<Option<DeveloperApp>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE developer_apps
         SET name = $3, description = $4, homepage = $5, scopes = $6, device_sign_in = $7,
             redirect_path = $8, redirect_uris = $9, updated_at = now()
         WHERE owner_id = $1 AND id = $2
         RETURNING {APP}"
    ))
    .bind(owner_id)
    .bind(id)
    .bind(fields.name)
    .bind(fields.description)
    .bind(fields.homepage)
    .bind(fields.scopes)
    .bind(fields.device_sign_in)
    .bind(fields.redirect_path)
    .bind(fields.redirect_uris)
    .fetch_optional(conn)
    .await?)
}

/// One of the owner's apps, as it was before a change. `None` when it isn't theirs.
pub async fn get_owned(
    conn: &mut PgConnection,
    owner_id: Uuid,
    id: Uuid,
) -> DbResult<Option<DeveloperApp>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {APP} FROM developer_apps WHERE owner_id = $1 AND id = $2"
    ))
    .bind(owner_id)
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The owner's apps, oldest first.
pub async fn list(conn: &mut PgConnection, owner_id: Uuid) -> DbResult<Vec<DeveloperApp>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {APP} FROM developer_apps WHERE owner_id = $1 ORDER BY created_at, id"
    ))
    .bind(owner_id)
    .fetch_all(conn)
    .await?)
}

/// Deletes one of the owner's apps; its sessions, codes and device grants go with it. The deleted
/// app, or `None` when it wasn't theirs.
pub async fn delete(
    conn: &mut PgConnection,
    owner_id: Uuid,
    id: Uuid,
) -> DbResult<Option<DeveloperApp>> {
    Ok(sqlx::query_as(&format!(
        "DELETE FROM developer_apps WHERE owner_id = $1 AND id = $2 RETURNING {APP}"
    ))
    .bind(owner_id)
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Deletes every app of an account (its deletion). Returns how many.
pub async fn delete_for_owner(conn: &mut PgConnection, owner_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query("DELETE FROM developer_apps WHERE owner_id = $1")
        .bind(owner_id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}

/// Signs out every session, and drops every code and device grant, of the account's apps, keeping
/// the apps (a staff block: they must not keep working for others while their owner is blocked).
pub async fn end_sign_ins_for_owner(conn: &mut PgConnection, owner_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query(
        "DELETE FROM sessions
         WHERE app_client_id IN (SELECT client_id FROM developer_apps WHERE owner_id = $1)",
    )
    .bind(owner_id)
    .execute(&mut *conn)
    .await?;
    for sql in [
        "DELETE FROM app_auth_codes
         WHERE client_id IN (SELECT client_id FROM developer_apps WHERE owner_id = $1)",
        "DELETE FROM app_device_grants
         WHERE client_id IN (SELECT client_id FROM developer_apps WHERE owner_id = $1)",
    ] {
        sqlx::query(sql).bind(owner_id).execute(&mut *conn).await?;
    }
    Ok(done.rows_affected())
}

/// The app for a `client_id`, while its owner is neither deleted nor blocked.
pub async fn find_live(conn: &mut PgConnection, client_id: &str) -> DbResult<Option<LiveApp>> {
    Ok(sqlx::query_as(
        "SELECT d.id, d.client_id, d.owner_id, d.name, d.description, d.homepage, d.scopes,
                d.device_sign_in, d.redirect_path, d.redirect_uris, d.created_at, d.updated_at,
                (SELECT i.display_name FROM identities i
                  WHERE i.account_id = d.owner_id
                  ORDER BY i.platform IS NOT DISTINCT FROM o.display_platform DESC, i.platform DESC
                  LIMIT 1) AS owner_name
         FROM developer_apps d
         JOIN accounts o ON o.id = d.owner_id
         WHERE d.client_id = $1 AND o.deleted_at IS NULL
           AND (o.blocked_at IS NULL OR o.blocked_until <= now())",
    )
    .bind(client_id)
    .fetch_optional(conn)
    .await?)
}

/// The names of the apps among `client_ids`, for `mySessions`. Deleted apps are left out.
pub async fn names(
    conn: &mut PgConnection,
    client_ids: &[String],
) -> DbResult<Vec<(String, String)>> {
    if client_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(
        sqlx::query_as("SELECT client_id, name FROM developer_apps WHERE client_id = ANY($1)")
            .bind(client_ids)
            .fetch_all(conn)
            .await?,
    )
}

/// What an app session was allowed, as stored: the scopes picked when it was fewer than all of
/// the app's (`None`: all of them). `None` overall when the session is gone.
pub async fn session_scopes(
    conn: &mut PgConnection,
    session_id: Uuid,
) -> DbResult<Option<Option<Vec<String>>>> {
    Ok(
        sqlx::query_scalar("SELECT app_scopes FROM sessions WHERE id = $1")
            .bind(session_id)
            .fetch_optional(conn)
            .await?,
    )
}
