//! Developer apps (ADR 0083): public clients that accounts register for app sign-in. See
//! `20270227000501_developer_apps_and_device_grants.sql`. Deleting one signs out every session
//! it made (a trigger), so every way an app goes ends its sign-ins.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::sessions::ENDED;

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
    /// Staff revoked it (ADR 0100): it signs nobody in until they restore it.
    pub revoked_at: Option<DateTime<Utc>>,
    pub revoked_by: Option<Uuid>,
    pub revoked_reason: Option<String>,
    /// Scopes staff took off; only staff give them back.
    pub blocked_scopes: Vec<String>,
    /// The last request of anyone signed in with it, to the minute or so.
    pub last_used_at: Option<DateTime<Utc>>,
    /// The first UTC day its counts cover.
    pub counted_from: NaiveDate,
}

impl DeveloperApp {
    /// Staff revoked it or took scopes off it, so its owner can't delete it and start over.
    pub fn held(&self) -> bool {
        self.revoked_at.is_some() || !self.blocked_scopes.is_empty()
    }
}

const APP: &str = "id, client_id, owner_id, name, description, homepage, scopes, device_sign_in,
                   redirect_path, redirect_uris, created_at, updated_at, revoked_at, revoked_by,
                   revoked_reason, blocked_scopes, last_used_at, counted_from";
/// [`APP`] of `developer_apps d`, for joins. Never `d.*`: a column added while an instance runs
/// would break the statements it has prepared.
const APP_D: &str = "d.id, d.client_id, d.owner_id, d.name, d.description, d.homepage, d.scopes,
                     d.device_sign_in, d.redirect_path, d.redirect_uris, d.created_at,
                     d.updated_at, d.revoked_at, d.revoked_by, d.revoked_reason,
                     d.blocked_scopes, d.last_used_at, d.counted_from";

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

/// An app as the sign-in flows see it: only while staff haven't revoked it and its owner is neither
/// deleted nor blocked, with the name its owner goes by.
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

/// One of the owner's apps, locked for a change of theirs, so it can't cross one staff are making.
/// `None` when it isn't theirs.
pub async fn get_owned(
    conn: &mut PgConnection,
    owner_id: Uuid,
    id: Uuid,
) -> DbResult<Option<DeveloperApp>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {APP} FROM developer_apps WHERE owner_id = $1 AND id = $2 FOR UPDATE"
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

/// Ends an account's apps when its deletion starts: every sign-in they made, and the apps
/// themselves. One staff revoked or took scopes off stays, working for nobody, until the account
/// is erased, so undoing the deletion doesn't undo what staff did (ADR 0100). Returns how many
/// went.
pub async fn close_for_owner(conn: &mut PgConnection, owner_id: Uuid) -> DbResult<u64> {
    end_sign_ins_for_owner(conn, owner_id).await?;
    let done = sqlx::query(
        "DELETE FROM developer_apps
         WHERE owner_id = $1 AND revoked_at IS NULL AND cardinality(blocked_scopes) = 0",
    )
    .bind(owner_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Signs out every session, and drops every code and device grant, of the account's apps, keeping
/// the apps (a staff block: they must not keep working for others while their owner is blocked).
pub async fn end_sign_ins_for_owner(conn: &mut PgConnection, owner_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query(&format!(
        "UPDATE sessions SET expires_at = {ENDED}
         WHERE app_client_id IN (SELECT client_id FROM developer_apps WHERE owner_id = $1)
           AND expires_at > now()"
    ))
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

/// The app for a `client_id`, while staff haven't revoked it and its owner is neither deleted nor
/// blocked.
pub async fn find_live(conn: &mut PgConnection, client_id: &str) -> DbResult<Option<LiveApp>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {APP_D},
                (SELECT i.display_name FROM identities i
                  WHERE i.account_id = d.owner_id
                  ORDER BY i.platform IS NOT DISTINCT FROM o.display_platform DESC, i.platform DESC
                  LIMIT 1) AS owner_name
         FROM developer_apps d
         JOIN accounts o ON o.id = d.owner_id
         WHERE d.client_id = $1 AND d.revoked_at IS NULL AND o.deleted_at IS NULL
           AND (o.blocked_at IS NULL OR o.blocked_until <= now())"
    ))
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

// Staff (ADR 0100)

/// Whether staff revoked any of the account's apps, and every scope they took off one.
pub async fn owner_holds(conn: &mut PgConnection, owner_id: Uuid) -> DbResult<(bool, Vec<String>)> {
    Ok(sqlx::query_as(
        "SELECT coalesce(bool_or(revoked_at IS NOT NULL), false),
                ARRAY(SELECT DISTINCT unnest(blocked_scopes) FROM developer_apps WHERE owner_id = $1)
           FROM developer_apps WHERE owner_id = $1",
    )
    .bind(owner_id)
    .fetch_one(conn)
    .await?)
}

/// Any app, whatever its state.
pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<DeveloperApp>> {
    Ok(
        sqlx::query_as(&format!("SELECT {APP} FROM developer_apps WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Any app, locked for a change by staff.
pub async fn lock(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<DeveloperApp>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {APP} FROM developer_apps WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Signs out every session of one app and drops its codes and device grants. Returns how many
/// sessions ended.
pub async fn end_sign_ins(conn: &mut PgConnection, client_id: &str) -> DbResult<u64> {
    let done = sqlx::query(&format!(
        "UPDATE sessions SET expires_at = {ENDED} WHERE app_client_id = $1 AND expires_at > now()"
    ))
    .bind(client_id)
    .execute(&mut *conn)
    .await?;
    for sql in [
        "DELETE FROM app_auth_codes WHERE client_id = $1",
        "DELETE FROM app_device_grants WHERE client_id = $1",
    ] {
        sqlx::query(sql).bind(client_id).execute(&mut *conn).await?;
    }
    Ok(done.rows_affected())
}

/// Marks an app revoked. Its sign-ins are ended separately ([`end_sign_ins`]).
pub async fn revoke(
    conn: &mut PgConnection,
    id: Uuid,
    by: Uuid,
    reason: Option<&str>,
) -> DbResult<DeveloperApp> {
    Ok(sqlx::query_as(&format!(
        "UPDATE developer_apps SET revoked_at = now(), revoked_by = $2, revoked_reason = $3
         WHERE id = $1 RETURNING {APP}"
    ))
    .bind(id)
    .bind(by)
    .bind(reason)
    .fetch_one(conn)
    .await?)
}

/// Lets a revoked app sign people in again.
pub async fn restore(conn: &mut PgConnection, id: Uuid) -> DbResult<DeveloperApp> {
    Ok(sqlx::query_as(&format!(
        "UPDATE developer_apps SET revoked_at = NULL, revoked_by = NULL, revoked_reason = NULL
         WHERE id = $1 RETURNING {APP}"
    ))
    .bind(id)
    .fetch_one(conn)
    .await?)
}

/// Sets an app's scopes and the ones its owner can't put back. Sign-ins there are keep only what
/// they were allowed that is in `kept` (the scopes the app had before and has now): one taken off
/// is gone from them for good, and one added was never allowed on them.
pub async fn set_scopes(
    conn: &mut PgConnection,
    app: &DeveloperApp,
    scopes: &[String],
    blocked: &[String],
    kept: &[String],
) -> DbResult<DeveloperApp> {
    // `NULL` on a session or a code means all of the app's scopes: what it had until now.
    for sql in [
        "UPDATE sessions
            SET app_scopes = ARRAY(SELECT s FROM unnest(coalesce(app_scopes, $2)) AS s WHERE s = ANY($3))
          WHERE app_client_id = $1 AND (app_scopes IS NULL OR NOT app_scopes <@ $3)",
        "UPDATE app_auth_codes
            SET scopes = ARRAY(SELECT s FROM unnest(coalesce(scopes, $2)) AS s WHERE s = ANY($3))
          WHERE client_id = $1 AND (scopes IS NULL OR NOT scopes <@ $3)",
    ] {
        sqlx::query(sql)
            .bind(&app.client_id)
            .bind(&app.scopes)
            .bind(kept)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query(
        "UPDATE app_device_grants
            SET scopes = ARRAY(SELECT s FROM unnest(scopes) AS s WHERE s = ANY($2))
          WHERE client_id = $1 AND NOT scopes <@ $2",
    )
    .bind(&app.client_id)
    .bind(kept)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_as(&format!(
        "UPDATE developer_apps SET scopes = $2, blocked_scopes = $3, updated_at = now()
         WHERE id = $1 RETURNING {APP}"
    ))
    .bind(app.id)
    .bind(scopes)
    .bind(blocked)
    .fetch_one(conn)
    .await?)
}

/// Which state an app is in, for the staff list's filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Signs people in.
    Active,
    /// Its owner is blocked or deleted their account.
    Paused,
    Revoked,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Revoked => "revoked",
        }
    }
}

/// How the staff list is ordered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Newest,
    LastUsed,
    /// Most signed-in people first.
    Users,
    Name,
}

/// Which apps staff list.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter<'a> {
    /// Part of the name, the client ID or the owner's name or login.
    pub search: Option<&'a str>,
    pub state: Option<State>,
    pub scope: Option<&'a str>,
    /// Only apps staff took scopes off.
    pub limited: bool,
    pub sort: Sort,
}

/// An app as staff list it.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct StaffApp {
    #[sqlx(flatten)]
    pub app: DeveloperApp,
    /// Its owner is blocked or deleted their account.
    pub paused: bool,
    /// People signed in with it.
    pub users: i64,
}

const PAUSED: &str = "(o.deleted_at IS NOT NULL
      OR (o.blocked_at IS NOT NULL AND (o.blocked_until IS NULL OR o.blocked_until > now())))";
const USERS: &str = "(SELECT count(DISTINCT s.account_id) FROM sessions s
      WHERE s.app_client_id = d.client_id AND s.expires_at > now())";

fn matches() -> String {
    format!(
        "($1::text IS NULL OR d.name ILIKE $1 OR d.client_id ILIKE $1 OR EXISTS (
              SELECT 1 FROM identities i WHERE i.account_id = d.owner_id
                 AND (i.login ILIKE $1 OR i.display_name ILIKE $1)))
         AND CASE $2 WHEN 'revoked' THEN d.revoked_at IS NOT NULL
                     WHEN 'paused' THEN d.revoked_at IS NULL AND {PAUSED}
                     WHEN 'active' THEN d.revoked_at IS NULL AND NOT {PAUSED}
                     ELSE true END
         AND ($3::text IS NULL OR $3 = ANY(d.scopes))
         AND (NOT $4 OR cardinality(d.blocked_scopes) > 0)"
    )
}

/// A page of the apps `filter` matches, and how many match in all.
pub async fn staff_list(
    conn: &mut PgConnection,
    filter: &Filter<'_>,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<StaffApp>, i64)> {
    let search = filter
        .search
        .map(|q| format!("%{}%", crate::search::like_escape(q)));
    let state = filter.state.map_or("any", State::as_str);
    let from = format!(
        "developer_apps d JOIN accounts o ON o.id = d.owner_id WHERE {}",
        matches()
    );
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {from}"))
        .bind(&search)
        .bind(state)
        .bind(filter.scope)
        .bind(filter.limited)
        .fetch_one(&mut *conn)
        .await?;
    if limit == 0 {
        return Ok((Vec::new(), total));
    }
    let order = match filter.sort {
        Sort::Newest => "d.created_at DESC",
        Sort::LastUsed => "d.last_used_at DESC NULLS LAST",
        Sort::Users => "users DESC",
        Sort::Name => "lower(d.name)",
    };
    let rows = sqlx::query_as(&format!(
        "SELECT {APP_D}, {PAUSED} AS paused, {USERS} AS users FROM {from}
         ORDER BY {order}, d.id DESC LIMIT $5 OFFSET $6"
    ))
    .bind(&search)
    .bind(state)
    .bind(filter.scope)
    .bind(filter.limited)
    .bind(limit)
    .bind(offset)
    .fetch_all(conn)
    .await?;
    Ok((rows, total))
}

/// One app as staff see it.
pub async fn staff_get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<StaffApp>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {APP_D}, {PAUSED} AS paused, {USERS} AS users
           FROM developer_apps d JOIN accounts o ON o.id = d.owner_id WHERE d.id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Who is signed in with an app, in numbers only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct SignedIn {
    pub users: i64,
    pub sessions: i64,
    /// Of those people, the ones who used it in the last 7 and 30 days.
    pub active_7d: i64,
    pub active_30d: i64,
}

pub async fn signed_in(conn: &mut PgConnection, client_id: &str) -> DbResult<SignedIn> {
    Ok(sqlx::query_as(
        "SELECT count(DISTINCT account_id) AS users, count(*) AS sessions,
                count(DISTINCT account_id) FILTER (WHERE last_seen_at > now() - interval '7 days') AS active_7d,
                count(DISTINCT account_id) FILTER (WHERE last_seen_at > now() - interval '30 days') AS active_30d
           FROM sessions WHERE app_client_id = $1 AND expires_at > now()",
    )
    .bind(client_id)
    .fetch_one(conn)
    .await?)
}

/// How many of the people signed in with an app allowed each of `scopes`.
pub async fn scope_users(
    conn: &mut PgConnection,
    client_id: &str,
    scopes: &[String],
) -> DbResult<Vec<(String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT w.scope, count(DISTINCT s.account_id)
           FROM unnest($2::text[]) AS w (scope)
           LEFT JOIN sessions s ON s.app_client_id = $1 AND s.expires_at > now()
                AND (s.app_scopes IS NULL OR w.scope = ANY(s.app_scopes))
          GROUP BY w.scope",
    )
    .bind(client_id)
    .bind(scopes)
    .fetch_all(conn)
    .await?)
}

/// Days of counts kept.
pub const USAGE_KEEP_DAYS: i64 = 90;

/// Counts of one app: its client ID, the metric, how many.
pub type UsageCount = (String, String, i64);

/// Adds counts under `day` and marks the apps used now. An app deleted in the meantime is
/// skipped. All of it or none, so a failed write can be tried again.
pub async fn add_usage(
    conn: &mut PgConnection,
    day: NaiveDate,
    counts: &[UsageCount],
) -> DbResult<()> {
    if counts.is_empty() {
        return Ok(());
    }
    let clients: Vec<&str> = counts.iter().map(|c| c.0.as_str()).collect();
    let metrics: Vec<&str> = counts.iter().map(|c| c.1.as_str()).collect();
    let numbers: Vec<i64> = counts.iter().map(|c| c.2).collect();
    let mut tx = sqlx::Connection::begin(conn).await?;
    // The apps first, in one order, so this can't wait on a change of staff's in a circle.
    sqlx::query(
        "UPDATE developer_apps d SET last_used_at = now()
           FROM (SELECT id FROM developer_apps WHERE client_id = ANY($1) ORDER BY id FOR UPDATE) a
          WHERE d.id = a.id",
    )
    .bind(&clients)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO developer_app_usage (app_id, day, metric, count)
         SELECT d.id, $1, u.metric, u.count
           FROM unnest($2::text[], $3::text[], $4::bigint[]) AS u (client_id, metric, count)
           JOIN developer_apps d ON d.client_id = u.client_id
          ORDER BY d.id, u.metric
         ON CONFLICT (app_id, day, metric) DO UPDATE
         SET count = developer_app_usage.count + EXCLUDED.count",
    )
    .bind(day)
    .bind(&clients)
    .bind(&metrics)
    .bind(&numbers)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// An app's counts since `from`, by day and metric.
pub async fn usage_since(
    conn: &mut PgConnection,
    id: Uuid,
    from: NaiveDate,
) -> DbResult<Vec<(NaiveDate, String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT day, metric, count FROM developer_app_usage
          WHERE app_id = $1 AND day >= $2 ORDER BY day, metric",
    )
    .bind(id)
    .bind(from)
    .fetch_all(conn)
    .await?)
}

/// Removes counts from before `before`. Run with the hourly clean-up.
pub async fn delete_usage_before(conn: &mut PgConnection, before: NaiveDate) -> DbResult<u64> {
    let done = sqlx::query("DELETE FROM developer_app_usage WHERE day < $1")
        .bind(before)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}
