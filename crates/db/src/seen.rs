//! Where accounts are used from, and which accounts that links (ADR 0097).

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;
use crate::sessions::USER_AGENT_MAX;

/// How long an address or a browser is kept after its last use.
pub const KEEP_DAYS: i64 = 90;
/// Rows read for one account's links at most, the strongest first.
const LINK_ROWS: i64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ip,
    Browser,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ip => "ip",
            Self::Browser => "browser",
        }
    }
}

/// Notes that the account was used from `value` now.
pub async fn note(
    conn: &mut PgConnection,
    account_id: Uuid,
    kind: Kind,
    value: &str,
    user_agent: Option<&str>,
) -> DbResult<()> {
    let user_agent: Option<String> = user_agent
        .map(str::trim)
        .filter(|ua| !ua.is_empty())
        .map(|ua| ua.chars().take(USER_AGENT_MAX).collect());
    sqlx::query(
        "INSERT INTO account_seen (account_id, kind, value, user_agent) VALUES ($1, $2, $3, $4)
         ON CONFLICT (account_id, kind, value) DO UPDATE
            SET last_seen_at = now(),
                user_agent = coalesce(EXCLUDED.user_agent, account_seen.user_agent)",
    )
    .bind(account_id)
    .bind(kind.as_str())
    .bind(value)
    .bind(user_agent)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Clone, Debug, FromRow)]
pub struct Address {
    pub address: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    /// Accounts used from it, this one included.
    pub accounts: i64,
}

/// The addresses an account was used from, the latest first.
pub async fn addresses(
    conn: &mut PgConnection,
    account_id: Uuid,
    limit: i64,
) -> DbResult<Vec<Address>> {
    Ok(sqlx::query_as(
        "SELECT m.value AS address, m.first_seen_at, m.last_seen_at,
                (SELECT count(*) FROM account_seen s
                  WHERE s.kind = 'ip' AND s.value = m.value) AS accounts
           FROM (SELECT value, first_seen_at, last_seen_at FROM account_seen
                  WHERE account_id = $1 AND kind = 'ip'
                  ORDER BY last_seen_at DESC, value LIMIT $2) m
          ORDER BY m.last_seen_at DESC, m.value",
    )
    .bind(account_id)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// One thing another account shares with the one asked about.
#[derive(Clone, Debug, FromRow)]
pub struct Shared {
    pub account_id: Uuid,
    /// `ip`, `browser` or `login`.
    pub kind: String,
    /// The address of an `ip` row; empty for the others.
    pub address: Option<String>,
    /// Same address and the same browser and version.
    pub same_device: bool,
    /// Accounts used from the address.
    pub accounts: i64,
    pub last_seen_at: DateTime<Utc>,
}

/// What other accounts share with this one: a browser, a login that was first on the other
/// account, or an address. Accounts already erased are left out.
pub async fn shared(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Vec<Shared>> {
    let mut rows: Vec<Shared> = sqlx::query_as(
        "SELECT x.account_id, 'login' AS kind, NULL::text AS address, false AS same_device,
                0::bigint AS accounts, max(x.at) AS last_seen_at
           FROM (SELECT l.first_account AS account_id, i.linked_at AS at
                   FROM identities i
                   JOIN identity_ledger l ON l.key = identity_ledger_key(i.platform, i.platform_user_id)
                  WHERE i.account_id = $1
                 UNION ALL
                 SELECT i.account_id, i.linked_at
                   FROM identity_ledger l
                   JOIN identities i ON identity_ledger_key(i.platform, i.platform_user_id) = l.key
                  WHERE l.first_account = $1) x
           JOIN accounts a ON a.id = x.account_id
          WHERE x.account_id <> $1 AND (a.deleted_at IS NULL OR a.erase_after IS NOT NULL)
          GROUP BY x.account_id",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    let seen: Vec<Shared> = sqlx::query_as(
        "SELECT r.account_id, r.kind, CASE WHEN r.kind = 'ip' THEN r.value END AS address,
                r.same_device,
                CASE WHEN r.kind = 'ip' THEN (SELECT count(*) FROM account_seen c
                       WHERE c.kind = 'ip' AND c.value = r.value) ELSE 0 END AS accounts,
                r.last_seen_at
           FROM (SELECT s.account_id, s.kind, s.value, s.last_seen_at,
                        coalesce(s.user_agent = m.user_agent, false) AS same_device
                   FROM account_seen m
                   JOIN account_seen s ON s.kind = m.kind AND s.value = m.value
                   JOIN accounts a ON a.id = s.account_id
                  WHERE m.account_id = $1 AND s.account_id <> $1
                    AND (a.deleted_at IS NULL OR a.erase_after IS NOT NULL)
                  ORDER BY s.kind = 'browser' DESC, same_device DESC, s.last_seen_at DESC
                  LIMIT $2) r",
    )
    .bind(account_id)
    .bind(LINK_ROWS)
    .fetch_all(conn)
    .await?;
    rows.extend(seen);
    Ok(rows)
}

/// Another account used from an address, with its most senior role.
#[derive(Clone, Debug, FromRow)]
pub struct Rank {
    pub account_id: Uuid,
    pub highest: Option<i32>,
    /// Named by the owners' list.
    pub owner: bool,
}

/// The most senior role of each account, and whether it is an owner's. Accounts with neither are
/// left out.
pub async fn ranks(
    conn: &mut PgConnection,
    accounts: &[Uuid],
    owner_identities: &[String],
    owner_accounts: &[Uuid],
) -> DbResult<Vec<Rank>> {
    Ok(sqlx::query_as(
        "SELECT * FROM (
             SELECT a.id AS account_id,
                    (SELECT max(r.position) FROM roles r
                       JOIN account_roles ar ON ar.role_id = r.id
                      WHERE ar.account_id = a.id) AS highest,
                    (a.id = ANY($3) OR EXISTS (
                        SELECT 1 FROM identities i WHERE i.account_id = a.id
                           AND (i.platform || ':' || i.platform_user_id) = ANY($2))) AS owner
               FROM accounts a WHERE a.id = ANY($1)) x
          WHERE x.owner OR x.highest IS NOT NULL",
    )
    .bind(accounts)
    .bind(owner_identities)
    .bind(owner_accounts)
    .fetch_all(conn)
    .await?)
}

/// The staff accounts (any assigned role) and owners used from an address.
pub async fn staff_at(
    conn: &mut PgConnection,
    address: &str,
    owner_identities: &[String],
    owner_accounts: &[Uuid],
) -> DbResult<Vec<Rank>> {
    let ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT account_id FROM account_seen WHERE kind = 'ip' AND value = $1")
            .bind(address)
            .fetch_all(&mut *conn)
            .await?;
    ranks(conn, &ids, owner_identities, owner_accounts).await
}

/// Deletes what wasn't seen for [`KEEP_DAYS`].
pub async fn delete_old(conn: &mut PgConnection) -> DbResult<u64> {
    Ok(sqlx::query(
        "DELETE FROM account_seen WHERE last_seen_at < now() - make_interval(days => $1)",
    )
    .bind(i32::try_from(KEEP_DAYS).unwrap_or(90))
    .execute(conn)
    .await?
    .rows_affected())
}
