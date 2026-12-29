//! Events and their event sets (ADR 0044). An event is a staff campaign; its event set is an
//! emote set of kind `event` with no owner, which every holder shows in chat. Holders are rows in
//! `event_set_holders`, never set ownership: code that reads "no owner" must not take an event
//! set for the global set.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, unique_violation};
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct EventRow {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub banner_image_id: Option<Uuid>,
    pub set_id: Uuid,
    /// `draft`, `live` or `ended`.
    pub state: String,
    pub claim_from: Option<DateTime<Utc>>,
    pub claim_until: Option<DateTime<Utc>>,
    pub claim_role_id: Option<Uuid>,
    /// The claim was set up with a role: once that role is deleted (`claim_role_id` is `None`)
    /// nobody can claim until staff pick another or drop the condition.
    pub claim_needs_role: bool,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl EventRow {
    /// Claim is possible at `now`: the event is live and `now` is inside the window. An event
    /// with neither end of the window set has no claim, nor one whose claim role was deleted.
    pub fn claim_open(&self, now: DateTime<Utc>) -> bool {
        self.state == "live"
            && (!self.claim_needs_role || self.claim_role_id.is_some())
            && (self.claim_from.is_some() || self.claim_until.is_some())
            && self.claim_from.is_none_or(|t| t <= now)
            && self.claim_until.is_none_or(|t| now < t)
    }
}

const EVENT: &str = "id, slug, title, description, banner_image_id, set_id, state, claim_from, \
                     claim_until, claim_role_id, claim_needs_role, created_by, created_at, \
                     updated_at";

#[derive(Clone, Debug)]
pub struct NewEvent<'a> {
    pub slug: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub banner_image_id: Option<Uuid>,
    pub claim_from: Option<DateTime<Utc>>,
    pub claim_until: Option<DateTime<Utc>>,
    pub claim_role_id: Option<Uuid>,
    pub capacity: i32,
    pub created_by: Option<Uuid>,
}

fn slug_conflict(err: sqlx::Error) -> DbError {
    match unique_violation(&err) {
        Some("events_slug_key") => DbError::SlugTaken,
        _ => match err.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound,
            _ => err.into(),
        },
    }
}

/// Makes a draft event with an empty event set named after it, and its cosmetics.
pub async fn create(
    conn: &mut PgConnection,
    new: &NewEvent<'_>,
    cosmetics: &[(CosmeticKind, Uuid)],
) -> DbResult<EventRow> {
    let mut tx = conn.begin().await?;
    let set_id = new_id();
    let set_name: String = new.title.chars().take(100).collect();
    sqlx::query(
        "INSERT INTO emote_sets (id, name, kind, capacity, visibility)
         VALUES ($1, $2, 'event', $3, 'listed')",
    )
    .bind(set_id)
    .bind(&set_name)
    .bind(new.capacity)
    .execute(&mut *tx)
    .await?;
    let id = new_id();
    let row: EventRow = sqlx::query_as(&format!(
        "INSERT INTO events (id, slug, title, description, banner_image_id, set_id, claim_from,
                             claim_until, claim_role_id, claim_needs_role, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9::uuid IS NOT NULL, $10)
         RETURNING {EVENT}"
    ))
    .bind(id)
    .bind(new.slug)
    .bind(new.title)
    .bind(new.description)
    .bind(new.banner_image_id)
    .bind(set_id)
    .bind(new.claim_from)
    .bind(new.claim_until)
    .bind(new.claim_role_id)
    .bind(new.created_by)
    .fetch_one(&mut *tx)
    .await
    .map_err(slug_conflict)?;
    set_cosmetics(&mut tx, id, cosmetics).await?;
    tx.commit().await?;
    Ok(row)
}

/// Replaces an event's badges and paints.
pub async fn set_cosmetics(
    conn: &mut PgConnection,
    event: Uuid,
    cosmetics: &[(CosmeticKind, Uuid)],
) -> DbResult<()> {
    sqlx::query("DELETE FROM event_cosmetics WHERE event_id = $1")
        .bind(event)
        .execute(&mut *conn)
        .await?;
    for (kind, id) in cosmetics {
        let (badge, paint) = match kind {
            CosmeticKind::Badge => (Some(*id), None),
            CosmeticKind::Paint => (None, Some(*id)),
        };
        sqlx::query(
            "INSERT INTO event_cosmetics (event_id, badge_id, paint_id) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(event)
        .bind(badge)
        .bind(paint)
        .execute(&mut *conn)
        .await
        .map_err(|err| match err.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound,
            _ => err.into(),
        })?;
    }
    Ok(())
}

/// The badges and paints of each event, badges first.
pub async fn cosmetics_of(
    conn: &mut PgConnection,
    events: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<(CosmeticKind, Uuid)>>> {
    crate::shop::bundles(conn, "event_cosmetics", "event_id", events).await
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<EventRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {EVENT} FROM events WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

pub async fn by_slug(conn: &mut PgConnection, slug: &str) -> DbResult<Option<EventRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {EVENT} FROM events WHERE slug = $1"))
            .bind(slug)
            .fetch_optional(conn)
            .await?,
    )
}

/// The event of an event set.
pub async fn by_set(conn: &mut PgConnection, set_id: Uuid) -> DbResult<Option<EventRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {EVENT} FROM events WHERE set_id = $1"))
            .bind(set_id)
            .fetch_optional(conn)
            .await?,
    )
}

pub async fn get_many(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<EventRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {EVENT} FROM events WHERE id = ANY($1)"))
            .bind(ids)
            .fetch_all(conn)
            .await?,
    )
}

/// Events newest first, of one state or all, at most `limit`.
pub async fn list(
    conn: &mut PgConnection,
    state: Option<&str>,
    limit: i64,
) -> DbResult<Vec<EventRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EVENT} FROM events WHERE ($1::text IS NULL OR state = $1)
         ORDER BY id DESC LIMIT $2"
    ))
    .bind(state)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// What `update` changes; `None` leaves a field, `Some(None)` clears an optional one.
#[derive(Clone, Debug, Default)]
pub struct EventPatch<'a> {
    pub slug: Option<&'a str>,
    pub title: Option<&'a str>,
    pub description: Option<&'a str>,
    pub banner_image_id: Option<Option<Uuid>>,
    pub claim_from: Option<Option<DateTime<Utc>>>,
    pub claim_until: Option<Option<DateTime<Utc>>>,
    pub claim_role_id: Option<Option<Uuid>>,
    pub state: Option<&'a str>,
}

/// Changes an event. A new title renames its event set too.
pub async fn update(conn: &mut PgConnection, id: Uuid, p: &EventPatch<'_>) -> DbResult<EventRow> {
    let mut tx = conn.begin().await?;
    let row: EventRow = sqlx::query_as(&format!(
        "UPDATE events SET
             slug = coalesce($2, slug),
             title = coalesce($3, title),
             description = coalesce($4, description),
             banner_image_id = CASE WHEN $5 THEN $6 ELSE banner_image_id END,
             claim_from = CASE WHEN $7 THEN $8 ELSE claim_from END,
             claim_until = CASE WHEN $9 THEN $10 ELSE claim_until END,
             claim_role_id = CASE WHEN $11 THEN $12 ELSE claim_role_id END,
             claim_needs_role = CASE WHEN $11 THEN $12::uuid IS NOT NULL ELSE claim_needs_role END,
             state = coalesce($13, state),
             updated_at = now()
         WHERE id = $1
         RETURNING {EVENT}"
    ))
    .bind(id)
    .bind(p.slug)
    .bind(p.title)
    .bind(p.description)
    .bind(p.banner_image_id.is_some())
    .bind(p.banner_image_id.flatten())
    .bind(p.claim_from.is_some())
    .bind(p.claim_from.flatten())
    .bind(p.claim_until.is_some())
    .bind(p.claim_until.flatten())
    .bind(p.claim_role_id.is_some())
    .bind(p.claim_role_id.flatten())
    .bind(p.state)
    .fetch_optional(&mut *tx)
    .await
    .map_err(slug_conflict)?
    .ok_or(DbError::NotFound)?;
    if let Some(title) = p.title {
        let name: String = title.chars().take(100).collect();
        sqlx::query("UPDATE emote_sets SET name = $2, updated_at = now() WHERE id = $1")
            .bind(row.set_id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(row)
}

/// Deletes an event with its event set (the set's delete takes the event row with it).
pub async fn delete(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "DELETE FROM emote_sets WHERE kind = 'event' AND id = (SELECT set_id FROM events WHERE id = $1)",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

// Holders

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Holder {
    pub account_id: Uuid,
    pub set_id: Uuid,
    pub source: String,
    pub source_ref: Option<Uuid>,
    pub reason: Option<String>,
    pub granted_by: Option<Uuid>,
    pub granted_at: DateTime<Utc>,
}

const HOLDER: &str = "account_id, set_id, source, source_ref, reason, granted_by, granted_at";

/// How an account is given an event set.
#[derive(Clone, Copy, Debug)]
pub struct Grant<'a> {
    pub source: &'a str,
    pub source_ref: Option<Uuid>,
    pub reason: Option<&'a str>,
    pub granted_by: Option<Uuid>,
}

/// Gives `account` the event set. False when it held it already (the first grant stays), and when
/// staff took it back: then only a staff grant gives it again.
pub async fn grant(
    conn: &mut PgConnection,
    account: Uuid,
    set_id: Uuid,
    g: Grant<'_>,
) -> DbResult<bool> {
    let done = sqlx::query(
        "INSERT INTO event_set_holders (account_id, set_id, source, source_ref, reason, granted_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (account_id, set_id) DO UPDATE
            SET source = EXCLUDED.source, source_ref = EXCLUDED.source_ref,
                reason = EXCLUDED.reason, granted_by = EXCLUDED.granted_by,
                granted_at = now(), revoked_at = NULL
          WHERE event_set_holders.revoked_at IS NOT NULL
            AND EXCLUDED.source IN ('grant', 'list')",
    )
    .bind(account)
    .bind(set_id)
    .bind(g.source)
    .bind(g.source_ref)
    .bind(g.reason)
    .bind(g.granted_by)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Takes the event set back, and remembers it. The row as it was, if the account held it.
pub async fn revoke(
    conn: &mut PgConnection,
    account: Uuid,
    set_id: Uuid,
) -> DbResult<Option<Holder>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE event_set_holders SET revoked_at = now()
          WHERE account_id = $1 AND set_id = $2 AND revoked_at IS NULL
          RETURNING {HOLDER}"
    ))
    .bind(account)
    .bind(set_id)
    .fetch_optional(conn)
    .await?)
}

pub async fn holds(conn: &mut PgConnection, account: Uuid, set_id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM event_set_holders
                         WHERE account_id = $1 AND set_id = $2 AND revoked_at IS NULL)",
    )
    .bind(account)
    .bind(set_id)
    .fetch_one(conn)
    .await?)
}

/// Whether the account holds the event set or staff took it back.
pub async fn ever_held(conn: &mut PgConnection, account: Uuid, set_id: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM event_set_holders WHERE account_id = $1 AND set_id = $2)",
    )
    .bind(account)
    .bind(set_id)
    .fetch_one(conn)
    .await?)
}

/// How many live accounts hold each set. Sets nobody holds are missing.
pub async fn holder_counts(
    conn: &mut PgConnection,
    set_ids: &[Uuid],
) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT h.set_id, count(*) FROM event_set_holders h
         JOIN accounts a ON a.id = h.account_id AND a.deleted_at IS NULL
         WHERE h.set_id = ANY($1) AND h.revoked_at IS NULL GROUP BY h.set_id",
    )
    .bind(set_ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// One page of a set's holders, newest first, narrowed by a login or display name, and the total.
pub async fn holders_page(
    conn: &mut PgConnection,
    set_id: Uuid,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<Holder>, i64)> {
    let search = search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase().replace(['%', '_', '\\'], "")));
    let filter = "h.set_id = $1 AND h.revoked_at IS NULL
        AND ($2::text IS NULL OR EXISTS (
            SELECT 1 FROM identities i WHERE i.account_id = h.account_id
              AND (lower(i.login) LIKE $2 OR lower(i.display_name) LIKE $2)))";
    let rows = sqlx::query_as(&format!(
        "SELECT h.account_id, h.set_id, h.source, h.source_ref, h.reason, h.granted_by, h.granted_at
         FROM event_set_holders h WHERE {filter}
         ORDER BY h.granted_at DESC, h.account_id LIMIT $3 OFFSET $4"
    ))
    .bind(set_id)
    .bind(search.as_deref())
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM event_set_holders h WHERE {filter}"
    ))
    .bind(set_id)
    .bind(search.as_deref())
    .fetch_one(conn)
    .await?;
    Ok((rows, total))
}

/// The event sets an account holds whose event isn't a draft, newest earned first.
pub async fn held_by(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Holder>> {
    Ok(sqlx::query_as(
        "SELECT h.account_id, h.set_id, h.source, h.source_ref, h.reason, h.granted_by, h.granted_at
         FROM event_set_holders h
         JOIN events e ON e.set_id = h.set_id AND e.state <> 'draft'
         WHERE h.account_id = $1 AND h.revoked_at IS NULL
         ORDER BY h.granted_at DESC, h.set_id",
    )
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// Every event set an account holds (drafts too), for its data export.
pub async fn all_held_by(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<Holder>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {HOLDER} FROM event_set_holders WHERE account_id = $1 AND revoked_at IS NULL
         ORDER BY granted_at, set_id"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// The non-empty event sets of chatters whose event isn't a draft, by platform user ID: one row
/// per chatter and set, each chatter's newest earned first. Deleted and blocked accounts are left
/// out.
pub async fn held_by_users(
    conn: &mut PgConnection,
    platform: Platform,
    platform_user_ids: &[String],
) -> DbResult<Vec<(String, Uuid)>> {
    Ok(sqlx::query_as(
        "SELECT i.platform_user_id, h.set_id
         FROM identities i
         JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
         JOIN event_set_holders h ON h.account_id = i.account_id AND h.revoked_at IS NULL
         JOIN events e ON e.set_id = h.set_id AND e.state <> 'draft'
         WHERE i.platform = $1
           AND i.platform_user_id = ANY($2)
           AND EXISTS (SELECT 1 FROM emote_set_members m WHERE m.set_id = h.set_id)
         ORDER BY i.platform_user_id, h.granted_at DESC, h.set_id",
    )
    .bind(platform)
    .bind(platform_user_ids)
    .fetch_all(conn)
    .await?)
}

/// The live accounts for logins or numeric IDs on `platform`: `(as given, lower-cased, account)`.
/// A numeric text is tried as an ID first, then as a login.
pub async fn resolve_users(
    conn: &mut PgConnection,
    platform: Platform,
    users: &[String],
) -> DbResult<HashMap<String, Uuid>> {
    let lowered: Vec<String> = users.iter().map(|u| u.to_lowercase()).collect();
    let rows: Vec<(String, String, Uuid)> = sqlx::query_as(
        "SELECT i.platform_user_id, lower(i.login), i.account_id
         FROM identities i
         JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL
         WHERE i.platform = $1 AND (i.platform_user_id = ANY($2) OR lower(i.login) = ANY($2))
         ORDER BY i.refreshed_at",
    )
    .bind(platform)
    .bind(&lowered)
    .fetch_all(conn)
    .await?;
    let mut by_id = HashMap::new();
    let mut by_login = HashMap::new();
    for (id, login, account) in rows {
        by_id.insert(id, account);
        // Newest refresh last, so it wins (logins can be reused).
        by_login.insert(login, account);
    }
    Ok(lowered
        .into_iter()
        .filter_map(|u| {
            by_id
                .get(&u)
                .or_else(|| by_login.get(&u))
                .map(|a| (u.clone(), *a))
        })
        .collect())
}

/// Whether an account holds a role now. A running subscription counts as holding the role named
/// "Subscriber", as for role limits ([`crate::roles::limit_overrides_of`]).
pub async fn has_role(conn: &mut PgConnection, account: Uuid, role: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM account_roles WHERE account_id = $1 AND role_id = $2)
             OR EXISTS (SELECT 1 FROM roles r WHERE r.id = $2 AND lower(r.name) = 'subscriber'
                           AND account_has_subscription($1))",
    )
    .bind(account)
    .bind(role)
    .fetch_one(conn)
    .await?)
}

/// Gives a badge or paint with source `event`, naming the event. False when it was owned.
pub async fn grant_cosmetic(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
    event: Uuid,
    reason: &str,
    granted_by: Option<Uuid>,
) -> DbResult<bool> {
    let (table, column) = match kind {
        CosmeticKind::Badge => ("badge_entitlements", "badge_id"),
        CosmeticKind::Paint => ("paint_entitlements", "paint_id"),
    };
    let done = sqlx::query(&format!(
        "INSERT INTO {table} (account_id, {column}, source, reason, granted_by, event_id)
         VALUES ($1, $2, 'event', $3, $4, $5)
         ON CONFLICT (account_id, {column}) DO UPDATE
            SET source = 'event', reason = EXCLUDED.reason, granted_by = EXCLUDED.granted_by,
                event_id = EXCLUDED.event_id, granted_at = now()
          WHERE {table}.source = 'subscriber'"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(reason)
    .bind(granted_by)
    .bind(event)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The badges and paints `event` gave these accounts that they still hold (entitlements with
/// the event's ID), those of its gift goals too, badges first, by account.
pub async fn cosmetics_given(
    conn: &mut PgConnection,
    event: Uuid,
    accounts: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<(CosmeticKind, Uuid)>>> {
    let rows: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT account_id, 'badge', badge_id FROM badge_entitlements
          WHERE event_id = $1 AND account_id = ANY($2)
         UNION ALL
         SELECT account_id, 'paint', paint_id FROM paint_entitlements
          WHERE event_id = $1 AND account_id = ANY($2)
         ORDER BY 1, 2, 3",
    )
    .bind(event)
    .bind(accounts)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<Uuid, Vec<(CosmeticKind, Uuid)>> = HashMap::new();
    for (account, kind, id) in rows {
        let kind = if kind == "paint" {
            CosmeticKind::Paint
        } else {
            CosmeticKind::Badge
        };
        out.entry(account).or_default().push((kind, id));
    }
    Ok(out)
}

// Code batches

/// Links a code batch to events whose sets its codes give. `NotFound` for an unknown event.
pub async fn link_batch(conn: &mut PgConnection, batch: Uuid, events: &[Uuid]) -> DbResult<()> {
    for event in events {
        sqlx::query(
            "INSERT INTO code_batch_events (batch_id, event_id) VALUES ($1, $2)
             ON CONFLICT DO NOTHING",
        )
        .bind(batch)
        .bind(event)
        .execute(&mut *conn)
        .await
        .map_err(|err| match err.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => DbError::NotFound,
            _ => err.into(),
        })?;
    }
    Ok(())
}

/// The events each batch gives.
pub async fn batch_events(
    conn: &mut PgConnection,
    batches: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<Uuid>>> {
    let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT batch_id, event_id FROM code_batch_events WHERE batch_id = ANY($1)
         ORDER BY batch_id, event_id",
    )
    .bind(batches)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (b, e) in rows {
        out.entry(b).or_default().push(e);
    }
    Ok(out)
}
