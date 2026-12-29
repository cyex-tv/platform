//! Site and app sessions (ADR 0009). The token itself never reaches the database; callers pass its
//! sha256.

use chrono::{DateTime, Duration, Utc};
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef};
use sqlx::{Connection, Decode, Encode, FromRow, PgConnection, Postgres, Type};
use uuid::Uuid;

use crate::error::DbResult;

/// The sha256 of a session token.
pub type TokenHash = [u8; 32];

/// What signing a session out sets its `expires_at` to. The row stays for [`delete_expired`]: an
/// app's session can have thousands of used refresh tokens, and they would go with it. The moment
/// it was made is past for whoever knows the session, also for a transaction that began before the
/// sign-out and waited for it (its `now()` is the earlier one), and the table asks for a later one.
pub(crate) const ENDED: &str = "created_at + interval '1 microsecond'";

/// Sessions and refresh tokens one statement of [`delete_expired`] takes at most.
const EXPIRED_SESSIONS: i64 = 1_000;
const EXPIRED_TOKENS: i64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionKind {
    /// The cyex.tv cookie.
    Site,
    /// A Bearer token for the deck or another app.
    App,
    /// A personal Bearer token the person minted on the website (ADR 0028), for using the API as
    /// themselves. One per account, 3 days, never slid, ended whenever the account signs a
    /// session out (ADR 0029).
    Console,
}

impl SessionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::App => "app",
            Self::Console => "console",
        }
    }
}

impl Type<Postgres> for SessionKind {
    fn type_info() -> PgTypeInfo {
        <&str as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <&str as Type<Postgres>>::compatible(ty)
    }
}

impl Encode<'_, Postgres> for SessionKind {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <&str as Encode<Postgres>>::encode(self.as_str(), buf)
    }
}

impl<'r> Decode<'r, Postgres> for SessionKind {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        match <&str as Decode<Postgres>>::decode(value)? {
            "site" => Ok(Self::Site),
            "app" => Ok(Self::App),
            "console" => Ok(Self::Console),
            other => Err(format!("unknown session kind: {other}").into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Session {
    pub id_hash: Vec<u8>,
    pub account_id: Uuid,
    pub kind: SessionKind,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    /// The public handle (`mySessions`, `revokeSession`). Never the token or its hash.
    pub id: Uuid,
    pub user_agent: Option<String>,
    /// The app client that signed in through `/v1/auth/app` (ADR 0021); `None` otherwise.
    pub app_client_id: Option<String>,
    /// When the access token of an app sign-in (ADR 0021) dies; a refresh gives a new one.
    /// `expires_at` is then when the refresh token stops working. `None` for other sessions.
    pub access_expires_at: Option<DateTime<Utc>>,
}

pub(crate) const SESSION: &str = "id_hash, account_id, kind, created_at, expires_at, last_seen_at, id, user_agent,      app_client_id, access_expires_at";

/// The longest user agent kept.
pub const USER_AGENT_MAX: usize = 512;

/// Makes a session. Only `SessionKind::Site` works here: an `app` session must name its client
/// (`app_auth`, ADR 0021), and the database refuses one without (`sessions_app_has_client`); a
/// `console` session comes from [`replace_console`].
pub async fn create(
    conn: &mut PgConnection,
    hash: &TokenHash,
    account_id: Uuid,
    kind: SessionKind,
    ttl: Duration,
) -> DbResult<Session> {
    create_with(conn, hash, account_id, kind, ttl, None).await
}

/// [`create`], noting the user agent that signed in (cut to [`USER_AGENT_MAX`] characters).
pub async fn create_with(
    conn: &mut PgConnection,
    hash: &TokenHash,
    account_id: Uuid,
    kind: SessionKind,
    ttl: Duration,
    user_agent: Option<&str>,
) -> DbResult<Session> {
    let user_agent: Option<String> = user_agent
        .map(str::trim)
        .filter(|ua| !ua.is_empty())
        .map(|ua| ua.chars().take(USER_AGENT_MAX).collect());
    let made: Session = sqlx::query_as(&format!(
        "INSERT INTO sessions (id_hash, account_id, kind, expires_at, id, user_agent)
         VALUES ($1, $2, $3, now() + $4, $5, $6)
         RETURNING {SESSION}"
    ))
    .bind(&hash[..])
    .bind(account_id)
    .bind(kind)
    .bind(ttl)
    .bind(crate::ids::new_id())
    .bind(user_agent)
    .fetch_one(&mut *conn)
    .await?;
    let _ = mark_return(conn, account_id).await;
    Ok(made)
}

/// A new console token's session (ADR 0028) for the account, signing out the one it had (live or
/// expired). Run it in a transaction: the delete and the insert go together, and the unique index
/// `sessions_one_console` refuses a second one made at the same moment. Returns the new session
/// and the public ID of the one it replaced, if any.
pub async fn replace_console(
    conn: &mut PgConnection,
    hash: &TokenHash,
    account_id: Uuid,
    ttl: Duration,
    user_agent: Option<&str>,
) -> DbResult<(Session, Option<Uuid>)> {
    let old: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
        "DELETE FROM sessions WHERE account_id = $1 AND kind = 'console' RETURNING id, expires_at",
    )
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    let session = create_with(
        conn,
        hash,
        account_id,
        SessionKind::Console,
        ttl,
        user_agent,
    )
    .await?;
    // An expired one was signed out already; only a live one counts as replaced.
    let replaced = old.and_then(|(id, expires)| (expires > Utc::now()).then_some(id));
    Ok((session, replaced))
}

/// Ends the account's console token (ADR 0029: it rotates whenever the person signs a session
/// out, one or all). The next one is made on request; the ended one never works again, since
/// every request looks its session up. Returns how many ended (0 or 1).
pub async fn end_console(conn: &mut PgConnection, account_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query(
        "DELETE FROM sessions
          WHERE account_id = $1 AND kind = 'console' AND expires_at > now()",
    )
    .bind(account_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// [`end_console`] for the account a session (by its public ID) belongs to, as an app signing
/// itself out (RFC 7009) knows only its session.
pub async fn end_console_of_session(conn: &mut PgConnection, session_id: Uuid) -> DbResult<u64> {
    let done = sqlx::query(
        "DELETE FROM sessions WHERE kind = 'console'
           AND account_id = (SELECT account_id FROM sessions WHERE id = $1)",
    )
    .bind(session_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// An account's live sessions, the most recently used first.
pub async fn list_for_account(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Vec<Session>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {SESSION} FROM sessions
         WHERE account_id = $1 AND expires_at > now()
         ORDER BY last_seen_at DESC, created_at DESC"
    ))
    .bind(account_id)
    .fetch_all(conn)
    .await?)
}

/// Signs out one of the account's sessions by its public ID. False when the account has no such
/// session: another account's ID signs nobody out.
pub async fn delete_by_id(conn: &mut PgConnection, account_id: Uuid, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(&format!(
        "UPDATE sessions SET expires_at = {ENDED}
         WHERE account_id = $1 AND id = $2 AND expires_at > now()"
    ))
    .bind(account_id)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Notes since when the account has the login this website session came in with
/// (`identities.linked_at`): what the session may disconnect ([`login_linked_at`]).
pub async fn note_login(
    conn: &mut PgConnection,
    id: Uuid,
    linked_at: DateTime<Utc>,
) -> DbResult<()> {
    sqlx::query("UPDATE sessions SET login_linked_at = $2 WHERE id = $1")
        .bind(id)
        .bind(linked_at)
        .execute(conn)
        .await?;
    Ok(())
}

/// Since when the account has the login a website session came in with. `None` for a session from
/// before this was noted.
pub async fn login_linked_at(
    conn: &mut PgConnection,
    hash: &TokenHash,
) -> DbResult<Option<DateTime<Utc>>> {
    Ok(
        sqlx::query_scalar("SELECT login_linked_at FROM sessions WHERE id_hash = $1")
            .bind(&hash[..])
            .fetch_optional(conn)
            .await?
            .flatten(),
    )
}

/// The session for a token, if it hasn't expired and its account isn't deleted or blocked.
pub async fn find_active(conn: &mut PgConnection, hash: &TokenHash) -> DbResult<Option<Session>> {
    Ok(sqlx::query_as(
        "SELECT s.id_hash, s.account_id, s.kind, s.created_at, s.expires_at, s.last_seen_at,
                s.id, s.user_agent, s.app_client_id, s.access_expires_at
         FROM sessions s
         JOIN accounts a ON a.id = s.account_id
         WHERE s.id_hash = $1 AND s.expires_at > now()
           AND (s.access_expires_at IS NULL OR s.access_expires_at > now())
           AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())",
    )
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// A site session of an account whose deletion is pending and can still be restored (ADR 0019).
/// `find_active` never returns these: such a session can only look at and undo the deletion.
pub async fn find_restorable(
    conn: &mut PgConnection,
    hash: &TokenHash,
) -> DbResult<Option<Session>> {
    Ok(sqlx::query_as(
        "SELECT s.id_hash, s.account_id, s.kind, s.created_at, s.expires_at, s.last_seen_at,
                s.id, s.user_agent, s.app_client_id, s.access_expires_at
         FROM sessions s
         JOIN accounts a ON a.id = s.account_id
         WHERE s.id_hash = $1 AND s.expires_at > now() AND s.kind = 'site'
           AND a.erase_after > now() AND (a.blocked_at IS NULL OR a.blocked_until <= now())",
    )
    .bind(&hash[..])
    .fetch_optional(conn)
    .await?)
}

/// Marks the session as used and slides its expiry to `now + ttl` (never shortens it). Callers
/// decide how often to call it, so a busy client doesn't write on every request. An app sign-in's
/// session (ADR 0021) keeps its expiry: only a refresh moves it. So does a console token
/// (ADR 0028): it ends when it was made to.
pub async fn touch(
    conn: &mut PgConnection,
    hash: &TokenHash,
    ttl: Duration,
) -> DbResult<Option<Session>> {
    let touched: Option<Session> = sqlx::query_as(&format!(
        "UPDATE sessions
         SET last_seen_at = now(),
             expires_at = CASE WHEN access_expires_at IS NULL AND kind <> 'console'
                               THEN greatest(expires_at, now() + $2) ELSE expires_at END
         WHERE id_hash = $1 AND expires_at > now()
         RETURNING {SESSION}"
    ))
    .bind(&hash[..])
    .bind(ttl)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(session) = &touched {
        // Best effort: a statistic never fails a request.
        let _ = mark_return(conn, session.account_id).await;
    }
    Ok(touched)
}

/// Notes the first time an account is seen on a later Berlin day than the one it was made on
/// (`accounts.first_return_at`, for the new-user funnel of ADR 0072). Written once; the
/// callers are the session touch (at most hourly per session) and a sign-in, never a request.
pub async fn mark_return(conn: &mut PgConnection, account_id: Uuid) -> DbResult<()> {
    let today = crate::stats::berlin_day(chrono::Utc::now());
    sqlx::query(
        "UPDATE accounts SET first_return_at = now()
         WHERE id = $1 AND first_return_at IS NULL AND created_at < $2",
    )
    .bind(account_id)
    .bind(crate::stats::berlin_day_start(today))
    .execute(conn)
    .await?;
    Ok(())
}

/// Signs one session out. True if it was signed in.
pub async fn delete(conn: &mut PgConnection, hash: &TokenHash) -> DbResult<bool> {
    let done = sqlx::query(&format!(
        "UPDATE sessions SET expires_at = {ENDED} WHERE id_hash = $1 AND expires_at > now()"
    ))
    .bind(&hash[..])
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Locks the account's row until the transaction ends, and says whether the account may sign in:
/// not deleted, not blocked. Whatever makes a sign-in takes it before anything else, and so does
/// [`delete_for_account`]: a sign-in is either there when the account is signed out everywhere, or
/// it starts afterwards and finds the session it rests on gone ([`lock_live`]).
pub async fn lock_account(conn: &mut PgConnection, account_id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(deleted_at IS NULL AND (blocked_at IS NULL OR blocked_until <= now()), false)
         FROM accounts WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(account_id)
    .fetch_optional(conn)
    .await?
    .unwrap_or(false))
}

/// The caller's session looked up again, with its account locked ([`lock_account`]): its public ID
/// while it is signed in, `None` once it isn't. A request can take a while between the first look
/// and this one. The session can't be signed out until the transaction ends.
pub async fn lock_live(
    conn: &mut PgConnection,
    account_id: Uuid,
    hash: &TokenHash,
) -> DbResult<Option<Uuid>> {
    if !lock_account(&mut *conn, account_id).await? {
        return Ok(None);
    }
    Ok(sqlx::query_scalar(
        "SELECT id FROM sessions
         WHERE id_hash = $1 AND account_id = $2 AND expires_at > now()
         FOR SHARE",
    )
    .bind(&hash[..])
    .bind(account_id)
    .fetch_optional(conn)
    .await?)
}

/// Signs an account out everywhere, except the session `keep` if given (rotation on a privilege
/// change keeps the caller's own new session). How many sessions ended.
pub async fn delete_for_account(
    conn: &mut PgConnection,
    account_id: Uuid,
    keep: Option<&TokenHash>,
) -> DbResult<u64> {
    let mut tx = conn.begin().await?;
    lock_account(&mut tx, account_id).await?;
    // App sign-ins allowed but not picked up yet would make a new session afterwards.
    sqlx::query("DELETE FROM app_auth_codes WHERE account_id = $1 AND used_at IS NULL")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM app_device_grants WHERE account_id = $1 AND status = 'approved'")
        .bind(account_id)
        .execute(&mut *tx)
        .await?;
    let done = sqlx::query(&format!(
        "UPDATE sessions SET expires_at = {ENDED}
         WHERE account_id = $1 AND expires_at > now() AND ($2::bytea IS NULL OR id_hash <> $2)"
    ))
    .bind(account_id)
    .bind(keep.map(|h| &h[..]))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done.rows_affected())
}

/// Removes the sessions that expired or were signed out, in batches: run it outside a transaction,
/// so that each statement stands on its own and stays short however many there are. A session goes
/// once its refresh tokens are gone. How many sessions went. Run on a schedule.
pub async fn delete_expired(conn: &mut PgConnection) -> DbResult<u64> {
    let mut gone = 0;
    loop {
        let sessions = sqlx::query(
            "DELETE FROM sessions WHERE id IN (
                 SELECT s.id FROM sessions s
                  WHERE s.expires_at <= now()
                    AND NOT EXISTS (SELECT 1 FROM app_refresh_tokens r WHERE r.session_id = s.id)
                  LIMIT $1)",
        )
        .bind(EXPIRED_SESSIONS)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        gone += sessions;
        let tokens = sqlx::query(
            "DELETE FROM app_refresh_tokens WHERE token_hash IN (
                 SELECT r.token_hash FROM sessions s
                   JOIN app_refresh_tokens r ON r.session_id = s.id
                  WHERE s.expires_at <= now()
                  LIMIT $1)",
        )
        .bind(EXPIRED_TOKENS)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if tokens == 0 && sessions < EXPIRED_SESSIONS.unsigned_abs() {
            return Ok(gone);
        }
    }
}
