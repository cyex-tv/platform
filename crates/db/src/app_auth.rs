//! App sign-in (ADR 0021): authorization codes, the app session they turn into, and its rotating
//! refresh tokens. Tokens and codes never reach the database; callers pass their sha256.

use chrono::{DateTime, Duration, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::sessions::{ENDED, SESSION, Session, SessionKind, TokenHash, USER_AGENT_MAX};

/// An authorization code, as stored.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct AuthCode {
    pub client_id: String,
    pub account_id: Uuid,
    pub redirect_uri: String,
    pub code_challenge: String,
    /// What the person allowed; `None` for a code made before this was kept.
    pub scopes: Option<Vec<String>>,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
    /// The session the code was traded for, once it was.
    pub session_id: Option<Uuid>,
    /// The website session that allowed it is still signed in.
    pub approver_live: bool,
}

/// Whether the website session that allowed a sign-in (`approved_by`) is still signed in.
const APPROVER_LIVE: &str = "EXISTS (SELECT 1 FROM sessions s
                                     WHERE s.id = approved_by AND s.expires_at > now()) AS approver_live";

#[derive(Clone, Copy, Debug)]
pub struct NewAuthCode<'a> {
    pub client_id: &'a str,
    pub account_id: Uuid,
    /// The website session that allowed it, by its public ID (`sessions::lock_live`).
    pub approved_by: Uuid,
    pub redirect_uri: &'a str,
    pub code_challenge: &'a str,
    /// What the person allowed: the app's scopes as they saw them.
    pub scopes: &'a [String],
    pub ttl: Duration,
}

/// Stores a code. Codes that expired over a day ago are cleared on the way, so the table stays
/// small without a job.
pub async fn create_code(
    conn: &mut PgConnection,
    hash: &TokenHash,
    new: &NewAuthCode<'_>,
) -> DbResult<()> {
    sqlx::query("DELETE FROM app_auth_codes WHERE expires_at < now() - interval '1 day'")
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO app_auth_codes (code_hash, client_id, account_id, redirect_uri, code_challenge,
                                     expires_at, scopes, approved_by)
         VALUES ($1, $2, $3, $4, $5, now() + $6, $7, $8)",
    )
    .bind(&hash[..])
    .bind(new.client_id)
    .bind(new.account_id)
    .bind(new.redirect_uri)
    .bind(new.code_challenge)
    .bind(new.ttl)
    .bind(new.scopes)
    .bind(new.approved_by)
    .execute(conn)
    .await?;
    Ok(())
}

/// Whose code it is, used or not: the account to lock (`sessions::lock_account`) before
/// [`lock_code`], the order in which signing an account out everywhere takes the two.
pub async fn account_of_code(conn: &mut PgConnection, hash: &TokenHash) -> DbResult<Option<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT account_id FROM app_auth_codes WHERE code_hash = $1")
            .bind(&hash[..])
            .fetch_optional(conn)
            .await?,
    )
}

/// Locks and returns a code for the exchange, used or not; the caller decides. Run it inside a
/// transaction, so two exchanges of one code can't both pass, and after locking its account
/// ([`account_of_code`]).
pub async fn lock_code(conn: &mut PgConnection, hash: &TokenHash) -> DbResult<Option<AuthCode>> {
    Ok(sqlx::query_as(&format!(
        "SELECT client_id, account_id, redirect_uri, code_challenge, scopes, expires_at, used_at,
                session_id, {APPROVER_LIVE}
         FROM app_auth_codes WHERE code_hash = $1 FOR UPDATE"
    ))
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// Hands the sign-ins a website session allowed, and the app hasn't picked up yet, on to the one
/// that takes its place in the same browser: nobody signed out. Nothing for a session that is
/// signed out already.
pub async fn pass_on_approvals(
    conn: &mut PgConnection,
    from: &TokenHash,
    account_id: Uuid,
    to: Uuid,
) -> DbResult<()> {
    for sql in [
        "UPDATE app_auth_codes SET approved_by = $3 WHERE account_id = $2 AND used_at IS NULL
            AND approved_by = (SELECT id FROM sessions WHERE id_hash = $1 AND account_id = $2
                                  AND expires_at > now())",
        "UPDATE app_device_grants SET approved_by = $3 WHERE account_id = $2 AND status = 'approved'
            AND approved_by = (SELECT id FROM sessions WHERE id_hash = $1 AND account_id = $2
                                  AND expires_at > now())",
    ] {
        sqlx::query(sql)
            .bind(&from[..])
            .bind(account_id)
            .bind(to)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Marks a code used, noting the session it gave (if any).
pub async fn use_code(
    conn: &mut PgConnection,
    hash: &TokenHash,
    session_id: Option<Uuid>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE app_auth_codes SET used_at = coalesce(used_at, now()), session_id = $2
         WHERE code_hash = $1",
    )
    .bind(&hash[..])
    .bind(session_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A new app session for `client_id`: the access token lives `access_ttl`, the refresh token
/// `refresh_ttl` (the session row's `expires_at`). It may use all of the client's scopes.
pub async fn create_session(
    conn: &mut PgConnection,
    access_hash: &TokenHash,
    account_id: Uuid,
    client_id: &str,
    access_ttl: Duration,
    refresh_ttl: Duration,
    user_agent: Option<&str>,
) -> DbResult<Session> {
    create_session_scoped(
        conn,
        access_hash,
        account_id,
        client_id,
        access_ttl,
        refresh_ttl,
        user_agent,
        None,
    )
    .await
}

/// [`create_session`], keeping the scopes the person allowed when they were fewer than all of the
/// client's (ADR 0083: a device sign-in may ask for fewer). `None`: all of them.
// One row's columns; a struct would only rename them.
#[allow(clippy::too_many_arguments)]
pub async fn create_session_scoped(
    conn: &mut PgConnection,
    access_hash: &TokenHash,
    account_id: Uuid,
    client_id: &str,
    access_ttl: Duration,
    refresh_ttl: Duration,
    user_agent: Option<&str>,
    scopes: Option<&[String]>,
) -> DbResult<Session> {
    let user_agent: Option<String> = user_agent
        .map(str::trim)
        .filter(|ua| !ua.is_empty())
        .map(|ua| ua.chars().take(USER_AGENT_MAX).collect());
    Ok(sqlx::query_as(&format!(
        "INSERT INTO sessions (id_hash, account_id, kind, expires_at, id, user_agent, app_client_id,
                               access_expires_at, app_scopes)
         VALUES ($1, $2, $3, now() + $4, $5, $6, $7, now() + $8, $9)
         RETURNING {SESSION}"
    ))
    .bind(&access_hash[..])
    .bind(account_id)
    .bind(SessionKind::App)
    .bind(refresh_ttl)
    .bind(crate::ids::new_id())
    .bind(user_agent)
    .bind(client_id)
    .bind(access_ttl)
    .bind(scopes)
    .fetch_one(conn)
    .await?)
}

/// Stores a refresh token for a session.
pub async fn create_refresh(
    conn: &mut PgConnection,
    hash: &TokenHash,
    session_id: Uuid,
) -> DbResult<()> {
    sqlx::query("INSERT INTO app_refresh_tokens (token_hash, session_id) VALUES ($1, $2)")
        .bind(&hash[..])
        .bind(session_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// A refresh token, as stored.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct RefreshToken {
    pub session_id: Uuid,
    pub used_at: Option<DateTime<Utc>>,
    /// The session's client.
    pub client_id: Option<String>,
}

/// Locks and returns a refresh token with its session's client. Run it inside a transaction. The
/// session is locked before the token: signing it out takes the two in that order.
pub async fn lock_refresh(
    conn: &mut PgConnection,
    hash: &TokenHash,
) -> DbResult<Option<RefreshToken>> {
    let Some(session) = session_of_refresh(&mut *conn, hash).await? else {
        return Ok(None);
    };
    sqlx::query("SELECT 1 FROM sessions WHERE id = $1 FOR UPDATE")
        .bind(session)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_as(
        "SELECT r.session_id, r.used_at, s.app_client_id AS client_id
         FROM app_refresh_tokens r JOIN sessions s ON s.id = r.session_id
         WHERE r.token_hash = $1 FOR UPDATE OF r",
    )
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// Marks a refresh token used, and forgets the session's tokens used more than `keep_used` ago.
pub async fn use_refresh(
    conn: &mut PgConnection,
    hash: &TokenHash,
    session_id: Uuid,
    keep_used: Duration,
) -> DbResult<()> {
    sqlx::query("UPDATE app_refresh_tokens SET used_at = now() WHERE token_hash = $1")
        .bind(&hash[..])
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "DELETE FROM app_refresh_tokens
         WHERE session_id = $1 AND used_at IS NOT NULL AND used_at < now() - $2",
    )
    .bind(session_id)
    .bind(keep_used)
    .execute(conn)
    .await?;
    Ok(())
}

/// Gives a live app session a new access token and slides its refresh window. `None` when the
/// session has ended (refresh window over) or its account is deleted or blocked.
pub async fn rotate_session(
    conn: &mut PgConnection,
    session_id: Uuid,
    access_hash: &TokenHash,
    access_ttl: Duration,
    refresh_ttl: Duration,
) -> DbResult<Option<Session>> {
    Ok(sqlx::query_as(
        "UPDATE sessions s
         SET id_hash = $2, access_expires_at = now() + $3, expires_at = now() + $4,
             last_seen_at = now()
         FROM accounts a
         WHERE s.id = $1 AND s.app_client_id IS NOT NULL AND s.expires_at > now()
           AND a.id = s.account_id AND a.deleted_at IS NULL
           AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         RETURNING s.id_hash, s.account_id, s.kind, s.created_at, s.expires_at, s.last_seen_at,
                   s.id, s.user_agent, s.app_client_id, s.access_expires_at",
    )
    .bind(session_id)
    .bind(&access_hash[..])
    .bind(access_ttl)
    .bind(refresh_ttl)
    .fetch_optional(conn)
    .await?)
}

/// Signs a session out by its public ID (its refresh tokens work no more). True if it was signed in.
pub async fn delete_session(conn: &mut PgConnection, session_id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(&format!(
        "UPDATE sessions SET expires_at = {ENDED} WHERE id = $1 AND expires_at > now()"
    ))
    .bind(session_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The session a refresh token belongs to, used or not.
pub async fn session_of_refresh(
    conn: &mut PgConnection,
    hash: &TokenHash,
) -> DbResult<Option<Uuid>> {
    Ok(
        sqlx::query_scalar("SELECT session_id FROM app_refresh_tokens WHERE token_hash = $1")
            .bind(&hash[..])
            .fetch_optional(conn)
            .await?,
    )
}

/// The app sign-in session an access token belongs to, expired access or not.
pub async fn session_of_access(
    conn: &mut PgConnection,
    hash: &TokenHash,
) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM sessions WHERE id_hash = $1 AND app_client_id IS NOT NULL",
    )
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// The app a session belongs to, by the session's public ID.
pub async fn client_of_session(
    conn: &mut PgConnection,
    session_id: Uuid,
) -> DbResult<Option<String>> {
    Ok(
        sqlx::query_scalar::<_, Option<String>>("SELECT app_client_id FROM sessions WHERE id = $1")
            .bind(session_id)
            .fetch_optional(conn)
            .await?
            .flatten(),
    )
}

// Device sign-in (RFC 8628, ADR 0083)

/// What a device grant is waiting for, or how it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceStatus {
    /// Nobody has answered on /activate yet.
    Pending,
    Approved,
    Denied,
    /// Traded for tokens (or, after a deny, reported once).
    Used,
}

impl DeviceStatus {
    fn parse(raw: &str) -> Self {
        match raw {
            "approved" => Self::Approved,
            "denied" => Self::Denied,
            "used" => Self::Used,
            _ => Self::Pending,
        }
    }
}

/// A device grant, as stored. The codes themselves are never kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceGrant {
    pub client_id: String,
    pub scopes: Vec<String>,
    pub status: DeviceStatus,
    /// Who answered on /activate.
    pub account_id: Option<Uuid>,
    pub interval_secs: i32,
    pub polled_at: Option<DateTime<Utc>>,
    pub expires_at: DateTime<Utc>,
    /// The session the grant was traded for, once it was.
    pub session_id: Option<Uuid>,
    /// The website session that answered is still signed in.
    pub approver_live: bool,
}

#[derive(FromRow)]
struct DeviceRow {
    client_id: String,
    scopes: Vec<String>,
    status: String,
    account_id: Option<Uuid>,
    interval_secs: i32,
    polled_at: Option<DateTime<Utc>>,
    expires_at: DateTime<Utc>,
    session_id: Option<Uuid>,
    approver_live: bool,
}

impl From<DeviceRow> for DeviceGrant {
    fn from(r: DeviceRow) -> Self {
        Self {
            client_id: r.client_id,
            scopes: r.scopes,
            status: DeviceStatus::parse(&r.status),
            account_id: r.account_id,
            interval_secs: r.interval_secs,
            polled_at: r.polled_at,
            expires_at: r.expires_at,
            session_id: r.session_id,
            approver_live: r.approver_live,
        }
    }
}

const DEVICE: &str = "client_id, scopes, status, account_id, interval_secs, polled_at, expires_at,
                      session_id";

#[derive(Clone, Copy, Debug)]
pub struct NewDeviceGrant<'a> {
    pub client_id: &'a str,
    pub scopes: &'a [String],
    pub interval_secs: i32,
    pub ttl: Duration,
}

/// Stores a device grant. False when the user code is taken by another grant (made again with a
/// new one). Grants that expired over a day ago are cleared on the way, so the table stays small
/// without a job; until then a late poll still hears `expired_token`.
pub async fn create_device_grant(
    conn: &mut PgConnection,
    device_hash: &TokenHash,
    user_code_hash: &TokenHash,
    new: &NewDeviceGrant<'_>,
) -> DbResult<bool> {
    sqlx::query("DELETE FROM app_device_grants WHERE expires_at < now() - interval '1 day'")
        .execute(&mut *conn)
        .await?;
    let done = sqlx::query(
        "INSERT INTO app_device_grants (device_hash, user_code_hash, client_id, scopes,
                                        interval_secs, expires_at)
         VALUES ($1, $2, $3, $4, $5, now() + $6)
         ON CONFLICT (user_code_hash) DO NOTHING",
    )
    .bind(&device_hash[..])
    .bind(&user_code_hash[..])
    .bind(new.client_id)
    .bind(new.scopes)
    .bind(new.interval_secs)
    .bind(new.ttl)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Who answered a grant, once someone has: the account to lock (`sessions::lock_account`) before
/// [`lock_device_grant`], the order in which signing an account out everywhere takes the two.
pub async fn account_of_grant(
    conn: &mut PgConnection,
    device_hash: &TokenHash,
) -> DbResult<Option<Uuid>> {
    Ok(sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT account_id FROM app_device_grants WHERE device_hash = $1",
    )
    .bind(&device_hash[..])
    .fetch_optional(conn)
    .await?
    .flatten())
}

/// Locks and returns a grant by its device code, for a poll. Run it inside a transaction, after
/// locking the account that answered it ([`account_of_grant`]).
pub async fn lock_device_grant(
    conn: &mut PgConnection,
    device_hash: &TokenHash,
) -> DbResult<Option<DeviceGrant>> {
    let row: Option<DeviceRow> = sqlx::query_as(&format!(
        "SELECT {DEVICE}, {APPROVER_LIVE} FROM app_device_grants WHERE device_hash = $1 FOR UPDATE"
    ))
    .bind(&device_hash[..])
    .fetch_optional(conn)
    .await?;
    Ok(row.map(Into::into))
}

/// Notes a poll, with the interval the device must keep from now on.
pub async fn poll_device_grant(
    conn: &mut PgConnection,
    device_hash: &TokenHash,
    interval_secs: i32,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE app_device_grants SET polled_at = now(), interval_secs = $2 WHERE device_hash = $1",
    )
    .bind(&device_hash[..])
    .bind(interval_secs)
    .execute(conn)
    .await?;
    Ok(())
}

/// Marks a grant used, noting the session it gave (if any).
pub async fn use_device_grant(
    conn: &mut PgConnection,
    device_hash: &TokenHash,
    session_id: Option<Uuid>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE app_device_grants SET status = 'used', polled_at = now(), session_id = $2
         WHERE device_hash = $1",
    )
    .bind(&device_hash[..])
    .bind(session_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A pending, unexpired grant by its user code, locked for an answer when `lock` (run that inside
/// a transaction). Used, answered and expired grants are not found: they all read the same.
pub async fn pending_by_user_code(
    conn: &mut PgConnection,
    user_code_hash: &TokenHash,
    lock: bool,
) -> DbResult<Option<DeviceGrant>> {
    let row: Option<DeviceRow> = sqlx::query_as(&format!(
        "SELECT {DEVICE}, {APPROVER_LIVE} FROM app_device_grants
         WHERE user_code_hash = $1 AND status = 'pending' AND expires_at > now(){}",
        if lock { " FOR UPDATE" } else { "" }
    ))
    .bind(&user_code_hash[..])
    .fetch_optional(conn)
    .await?;
    Ok(row.map(Into::into))
}

/// Records the answer to a pending grant, the website session it came from (`session_id`, as
/// `sessions::lock_live` gives it) and the scopes allowed with it. False when it was no longer pending.
pub async fn answer_device_grant(
    conn: &mut PgConnection,
    user_code_hash: &TokenHash,
    account_id: Uuid,
    session_id: Uuid,
    scopes: &[String],
    allow: bool,
) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE app_device_grants SET status = $3, account_id = $2, scopes = $4, approved_by = $5
         WHERE user_code_hash = $1 AND status = 'pending' AND expires_at > now()",
    )
    .bind(&user_code_hash[..])
    .bind(account_id)
    .bind(if allow { "approved" } else { "denied" })
    .bind(scopes)
    .bind(session_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Wrong user codes the account entered within `window`.
pub async fn code_misses(
    conn: &mut PgConnection,
    account_id: Uuid,
    window: Duration,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM app_device_code_misses WHERE account_id = $1 AND at > now() - $2",
    )
    .bind(account_id)
    .bind(window)
    .fetch_one(conn)
    .await?)
}

/// Counts a wrong user code, forgetting the account's misses older than `window`.
pub async fn add_code_miss(
    conn: &mut PgConnection,
    account_id: Uuid,
    window: Duration,
) -> DbResult<()> {
    sqlx::query("DELETE FROM app_device_code_misses WHERE account_id = $1 AND at <= now() - $2")
        .bind(account_id)
        .bind(window)
        .execute(&mut *conn)
        .await?;
    sqlx::query("INSERT INTO app_device_code_misses (account_id) VALUES ($1)")
        .bind(account_id)
        .execute(conn)
        .await?;
    Ok(())
}
