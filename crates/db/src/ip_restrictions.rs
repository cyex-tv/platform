//! Restrictions on an IP address (ADR 0097): no new accounts, no uploads, or no signed-in use.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::DbResult;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    NewAccounts,
    Uploads,
    SignIn,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NewAccounts => "new_accounts",
            Self::Uploads => "uploads",
            Self::SignIn => "sign_in",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "new_accounts" => Some(Self::NewAccounts),
            "uploads" => Some(Self::Uploads),
            "sign_in" => Some(Self::SignIn),
            _ => None,
        }
    }
}

/// What holds at an address now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub new_accounts: bool,
    pub uploads: bool,
    pub sign_in: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct IpRestriction {
    pub id: Uuid,
    pub network: String,
    pub kind: String,
    pub reason: String,
    pub ends_at: Option<DateTime<Utc>>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub lifted_at: Option<DateTime<Utc>>,
    pub lifted_by: Option<Uuid>,
}

const ROW: &str =
    "id, network, kind, reason, ends_at, created_by, created_at, lifted_at, lifted_by";

/// What holds at `network` now.
pub async fn holds(conn: &mut PgConnection, network: &str) -> DbResult<Holds> {
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT kind FROM ip_restrictions
          WHERE network = $1 AND lifted_at IS NULL AND (ends_at IS NULL OR ends_at > now())",
    )
    .bind(network)
    .fetch_all(conn)
    .await?;
    let mut out = Holds::default();
    for kind in kinds.iter().filter_map(|k| Kind::parse(k)) {
        match kind {
            Kind::NewAccounts => out.new_accounts = true,
            Kind::Uploads => out.uploads = true,
            Kind::SignIn => out.sign_in = true,
        }
    }
    Ok(out)
}

/// Places one; the one of the same kind that was there is marked lifted. Run it in a transaction.
pub async fn place(
    conn: &mut PgConnection,
    network: &str,
    kind: Kind,
    reason: &str,
    ends_at: Option<DateTime<Utc>>,
    by: Uuid,
) -> DbResult<IpRestriction> {
    // One at a time per address and kind, so two at once can't meet at the unique index.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ip:' || $1 || ':' || $2, 0))")
        .bind(network)
        .bind(kind.as_str())
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE ip_restrictions SET lifted_at = least(now(), coalesce(ends_at, now())), lifted_by = $3
          WHERE network = $1 AND kind = $2 AND lifted_at IS NULL",
    )
    .bind(network)
    .bind(kind.as_str())
    .bind(by)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_as(&format!(
        "INSERT INTO ip_restrictions (id, network, kind, reason, ends_at, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {ROW}"
    ))
    .bind(crate::ids::new_id())
    .bind(network)
    .bind(kind.as_str())
    .bind(reason)
    .bind(ends_at)
    .bind(by)
    .fetch_one(conn)
    .await?)
}

/// Lifts a running one. `None` when it is unknown or over already.
pub async fn lift(conn: &mut PgConnection, id: Uuid, by: Uuid) -> DbResult<Option<IpRestriction>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE ip_restrictions SET lifted_at = now(), lifted_by = $2
          WHERE id = $1 AND lifted_at IS NULL AND (ends_at IS NULL OR ends_at > now())
          RETURNING {ROW}"
    ))
    .bind(id)
    .bind(by)
    .fetch_optional(conn)
    .await?)
}

/// Every running one, the newest first.
pub async fn running(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<IpRestriction>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM ip_restrictions
          WHERE lifted_at IS NULL AND (ends_at IS NULL OR ends_at > now())
          ORDER BY created_at DESC, id DESC LIMIT $1"
    ))
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The running ones of these addresses.
pub async fn running_at(
    conn: &mut PgConnection,
    networks: &[String],
) -> DbResult<Vec<IpRestriction>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM ip_restrictions
          WHERE network = ANY($1) AND lifted_at IS NULL AND (ends_at IS NULL OR ends_at > now())
          ORDER BY created_at DESC, id DESC"
    ))
    .bind(networks)
    .fetch_all(conn)
    .await?)
}

/// Deletes the ones over for as long as addresses are kept (`seen::KEEP_DAYS`).
pub async fn delete_old(conn: &mut PgConnection) -> DbResult<u64> {
    Ok(sqlx::query(
        "DELETE FROM ip_restrictions
          WHERE least(lifted_at, ends_at) < now() - make_interval(days => $1)",
    )
    .bind(i32::try_from(crate::seen::KEEP_DAYS).unwrap_or(90))
    .execute(conn)
    .await?
    .rows_affected())
}
