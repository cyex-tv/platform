//! Chat cosmetics (ADR 0015): images, badges, paints, entitlements and selections. See the
//! migration `20261121000001_cosmetics.sql`. The api checks permissions and input; the database
//! keeps a selection to owned cosmetics (foreign keys into the entitlement tables).

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use serde_json::Value;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult, unique_violation};
use crate::ids::new_id;

// Images

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Image {
    pub id: Uuid,
    /// `badge` or `paint`.
    pub kind: String,
    pub sha256: Vec<u8>,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    pub frame_count: i32,
    pub animated: bool,
    /// The original's key (never public).
    pub storage_key: String,
    pub variants: Value,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct NewImage<'a> {
    pub kind: CosmeticKind,
    pub sha256: &'a [u8; 32],
    pub mime: &'a str,
    pub width: i32,
    pub height: i32,
    pub frame_count: i32,
    pub animated: bool,
    pub storage_key: &'a str,
    pub created_by: Option<Uuid>,
}

const IMAGE: &str = "id, kind, sha256, mime, width, height, frame_count, animated, storage_key, \
                     variants, created_by, created_at";

/// Stores an image, or returns the one of the same kind with the same bytes. True when new.
pub async fn insert_image(conn: &mut PgConnection, new: &NewImage<'_>) -> DbResult<(Image, bool)> {
    let inserted: Option<Image> = sqlx::query_as(&format!(
        "INSERT INTO cosmetic_images
             (id, kind, sha256, mime, width, height, frame_count, animated, storage_key, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (kind, sha256) DO NOTHING
         RETURNING {IMAGE}"
    ))
    .bind(new_id())
    .bind(new.kind.as_str())
    .bind(&new.sha256[..])
    .bind(new.mime)
    .bind(new.width)
    .bind(new.height)
    .bind(new.frame_count)
    .bind(new.animated)
    .bind(new.storage_key)
    .bind(new.created_by)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(image) = inserted {
        return Ok((image, true));
    }
    let image = sqlx::query_as(&format!(
        "SELECT {IMAGE} FROM cosmetic_images WHERE kind = $1 AND sha256 = $2"
    ))
    .bind(new.kind.as_str())
    .bind(&new.sha256[..])
    .fetch_one(conn)
    .await?;
    Ok((image, false))
}

pub async fn get_image(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Image>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {IMAGE} FROM cosmetic_images WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

pub async fn images(conn: &mut PgConnection, ids: &[Uuid]) -> DbResult<Vec<Image>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {IMAGE} FROM cosmetic_images WHERE id = ANY($1)"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// Locks a picture for a change to its files. `None` when it is gone.
pub async fn lock_image(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Image>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {IMAGE} FROM cosmetic_images WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The IDs of up to `limit` pictures that have files, newest first, older than `before` (IDs
/// are ULIDs). For the one-off jobs that walk every picture.
pub async fn image_ids_with_variants_before(
    conn: &mut PgConnection,
    before: Option<Uuid>,
    limit: i64,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM cosmetic_images
         WHERE ($1::uuid IS NULL OR id < $1) AND variants <> '[]'::jsonb
         ORDER BY id DESC LIMIT $2",
    )
    .bind(before)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Records the files the worker made.
pub async fn set_image_variants(
    conn: &mut PgConnection,
    id: Uuid,
    variants: &Value,
) -> DbResult<bool> {
    let done = sqlx::query("UPDATE cosmetic_images SET variants = $2 WHERE id = $1")
        .bind(id)
        .bind(variants)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

fn name_conflict(err: sqlx::Error) -> DbError {
    match unique_violation(&err) {
        Some("badges_name" | "paints_name") => DbError::CosmeticNameTaken,
        _ => err.into(),
    }
}

// Badges

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Badge {
    pub id: Uuid,
    pub name: String,
    pub tooltip: String,
    pub image_id: Uuid,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Only a subscriber shows it (ADR 0047).
    pub requires_subscription: bool,
}

const BADGE: &str =
    "id, name, tooltip, image_id, created_by, created_at, updated_at, requires_subscription";

pub async fn create_badge(
    conn: &mut PgConnection,
    name: &str,
    tooltip: &str,
    image_id: Uuid,
    created_by: Option<Uuid>,
) -> DbResult<Badge> {
    sqlx::query_as(&format!(
        "INSERT INTO badges (id, name, tooltip, image_id, created_by)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING {BADGE}"
    ))
    .bind(new_id())
    .bind(name)
    .bind(tooltip)
    .bind(image_id)
    .bind(created_by)
    .fetch_one(conn)
    .await
    .map_err(name_conflict)
}

/// Changes the fields given.
pub async fn update_badge(
    conn: &mut PgConnection,
    id: Uuid,
    name: Option<&str>,
    tooltip: Option<&str>,
    image_id: Option<Uuid>,
) -> DbResult<Badge> {
    sqlx::query_as(&format!(
        "UPDATE badges SET name = coalesce($2, name), tooltip = coalesce($3, tooltip),
                           image_id = coalesce($4, image_id), updated_at = now()
         WHERE id = $1
         RETURNING {BADGE}"
    ))
    .bind(id)
    .bind(name)
    .bind(tooltip)
    .bind(image_id)
    .fetch_optional(conn)
    .await
    .map_err(name_conflict)?
    .ok_or(DbError::NotFound)
}

/// What the website calls badges (ADR 0109), only those with such a name: badge and name.
pub async fn badge_site_names(conn: &mut PgConnection) -> DbResult<Vec<(Uuid, String)>> {
    Ok(
        sqlx::query_as("SELECT badge_id, name FROM badge_site_names ORDER BY badge_id")
            .fetch_all(conn)
            .await?,
    )
}

/// Sets what the website calls a badge, or drops it (`None`). The name before.
pub async fn set_badge_site_name(
    conn: &mut PgConnection,
    badge: Uuid,
    name: Option<&str>,
) -> DbResult<Option<String>> {
    let before = sqlx::query_scalar("SELECT name FROM badge_site_names WHERE badge_id = $1")
        .bind(badge)
        .fetch_optional(&mut *conn)
        .await?;
    match name {
        Some(name) => {
            sqlx::query(
                "INSERT INTO badge_site_names (badge_id, name) VALUES ($1, $2)
                 ON CONFLICT (badge_id) DO UPDATE SET name = excluded.name",
            )
            .bind(badge)
            .bind(name)
            .execute(conn)
            .await?
        }
        None => {
            sqlx::query("DELETE FROM badge_site_names WHERE badge_id = $1")
                .bind(badge)
                .execute(conn)
                .await?
        }
    };
    Ok(before)
}

/// Deletes a badge. Its entitlements go with it, and every selection of it is cleared.
pub async fn delete_badge(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query("DELETE FROM badges WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn get_badge(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Badge>> {
    Ok(
        sqlx::query_as(&format!("SELECT {BADGE} FROM badges WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Every badge, oldest first (or only `ids` when given).
pub async fn badges(conn: &mut PgConnection, ids: Option<&[Uuid]>) -> DbResult<Vec<Badge>> {
    // No IDs asked for is nothing; `None` is every badge.
    if ids.is_some_and(<[Uuid]>::is_empty) {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "SELECT {BADGE} FROM badges WHERE $1::uuid[] IS NULL OR id = ANY($1) ORDER BY id"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

// Paints

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct Paint {
    pub id: Uuid,
    pub name: String,
    /// `linear_gradient`, `radial_gradient` or `image`.
    pub kind: String,
    pub angle: i32,
    pub repeat: bool,
    /// `circle` or `ellipse`.
    pub shape: String,
    pub color: Option<String>,
    pub stops: Value,
    pub shadows: Value,
    pub image_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Only a subscriber shows it (ADR 0047).
    pub requires_subscription: bool,
}

/// A paint's fields, checked by the api.
#[derive(Clone, Debug)]
pub struct PaintFields<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub angle: i32,
    pub repeat: bool,
    pub shape: &'a str,
    pub color: Option<&'a str>,
    pub stops: &'a Value,
    pub shadows: &'a Value,
    pub image_id: Option<Uuid>,
}

const PAINT: &str = "id, name, kind, angle, repeat, shape, color, stops, shadows, image_id, \
                     created_by, created_at, updated_at, requires_subscription";

pub async fn create_paint(
    conn: &mut PgConnection,
    fields: &PaintFields<'_>,
    created_by: Option<Uuid>,
) -> DbResult<Paint> {
    sqlx::query_as(&format!(
        "INSERT INTO paints (id, name, kind, angle, repeat, shape, color, stops, shadows, image_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         RETURNING {PAINT}"
    ))
    .bind(new_id())
    .bind(fields.name)
    .bind(fields.kind)
    .bind(fields.angle)
    .bind(fields.repeat)
    .bind(fields.shape)
    .bind(fields.color)
    .bind(fields.stops)
    .bind(fields.shadows)
    .bind(fields.image_id)
    .bind(created_by)
    .fetch_one(conn)
    .await
    .map_err(name_conflict)
}

/// Replaces every field of a paint.
pub async fn replace_paint(
    conn: &mut PgConnection,
    id: Uuid,
    fields: &PaintFields<'_>,
) -> DbResult<Paint> {
    sqlx::query_as(&format!(
        "UPDATE paints SET name = $2, kind = $3, angle = $4, repeat = $5, shape = $6, color = $7,
                           stops = $8, shadows = $9, image_id = $10, updated_at = now()
         WHERE id = $1
         RETURNING {PAINT}"
    ))
    .bind(id)
    .bind(fields.name)
    .bind(fields.kind)
    .bind(fields.angle)
    .bind(fields.repeat)
    .bind(fields.shape)
    .bind(fields.color)
    .bind(fields.stops)
    .bind(fields.shadows)
    .bind(fields.image_id)
    .fetch_optional(conn)
    .await
    .map_err(name_conflict)?
    .ok_or(DbError::NotFound)
}

/// Deletes a paint, its entitlements, and every selection of it.
pub async fn delete_paint(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query("DELETE FROM paints WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn get_paint(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<Paint>> {
    Ok(
        sqlx::query_as(&format!("SELECT {PAINT} FROM paints WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Every paint, oldest first (or only `ids` when given).
pub async fn paints(conn: &mut PgConnection, ids: Option<&[Uuid]>) -> DbResult<Vec<Paint>> {
    // No IDs asked for is nothing; `None` is every paint.
    if ids.is_some_and(<[Uuid]>::is_empty) {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "SELECT {PAINT} FROM paints WHERE $1::uuid[] IS NULL OR id = ANY($1) ORDER BY id"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

// Released: held, worn or for sale

/// Every cosmetic of `kind`, by ID.
pub async fn all_ids(conn: &mut PgConnection, kind: CosmeticKind) -> DbResult<Vec<Uuid>> {
    let parent = parent(kind);
    Ok(
        sqlx::query_scalar(&format!("SELECT id FROM {parent} ORDER BY id"))
            .fetch_all(conn)
            .await?,
    )
}

/// Whether there is a cosmetic of `kind` with this ID.
pub async fn exists(conn: &mut PgConnection, kind: CosmeticKind, id: Uuid) -> DbResult<bool> {
    let parent = parent(kind);
    Ok(sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM {parent} WHERE id = $1)"
    ))
    .bind(id)
    .fetch_one(conn)
    .await?)
}

/// The cosmetics of `kind` that are released: held by at least one account, worn by one (an account
/// with All cosmetics holds nothing, yet what it wears shows in chat, so chat clients must know
/// it), or in a shop item on sale at `now` (visible, not deleted, inside its window). The catalog
/// lists the rest too (ADR 0089); this decides when `cosmetic.released` goes out.
pub async fn released_ids(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    now: DateTime<Utc>,
) -> DbResult<Vec<Uuid>> {
    let (table, column) = table(kind);
    let parent = match kind {
        CosmeticKind::Badge => "badges",
        CosmeticKind::Paint => "paints",
    };
    Ok(sqlx::query_scalar(&format!(
        "SELECT c.id FROM {parent} c
         WHERE EXISTS (SELECT 1 FROM {table} e WHERE e.{column} = c.id)
            OR EXISTS (SELECT 1 FROM cosmetic_selections w
                       JOIN accounts a ON a.id = w.account_id AND a.deleted_at IS NULL
                       WHERE w.{column} = c.id)
            OR EXISTS (SELECT 1 FROM shop_item_cosmetics s
                       JOIN shop_items i ON i.id = s.item_id
                       WHERE s.{column} = c.id AND i.deleted_at IS NULL AND i.visible
                         AND (i.active_from IS NULL OR i.active_from <= $1)
                         AND (i.active_to IS NULL OR i.active_to > $1))
         ORDER BY c.id"
    ))
    .bind(now)
    .fetch_all(conn)
    .await?)
}

/// Whether one cosmetic is released (see `released_ids`).
pub async fn is_released(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    id: Uuid,
    now: DateTime<Utc>,
) -> DbResult<bool> {
    Ok(released_ids(conn, kind, now).await?.contains(&id))
}

/// How many accounts hold the cosmetic.
pub async fn holders(conn: &mut PgConnection, kind: CosmeticKind, id: Uuid) -> DbResult<i64> {
    let (table, column) = table(kind);
    Ok(
        sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE {column} = $1"))
            .bind(id)
            .fetch_one(conn)
            .await?,
    )
}

/// Marks the cosmetic as announced; true only the first time (`announced_at` was unset), so a
/// release is announced once ever, however often it is held or put on sale again.
pub async fn mark_announced(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    id: Uuid,
) -> DbResult<bool> {
    let parent = parent(kind);
    Ok(sqlx::query(&format!(
        "UPDATE {parent} SET announced_at = now() WHERE id = $1 AND announced_at IS NULL"
    ))
    .bind(id)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// `cosmetic.released` on the `cosmetics` topic, the first time only (see [`mark_announced`]):
/// with its `name`, and the catalog's `cosmetic` object when the caller has it. True when sent.
pub async fn announce_first(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    id: Uuid,
    name: &str,
    cosmetic: Option<Value>,
) -> DbResult<bool> {
    if !mark_announced(conn, kind, id).await? {
        return Ok(false);
    }
    let mut payload = serde_json::json!({
        "cosmetic_kind": kind.as_str(),
        "cosmetic_id": crate::ids::to_text(id),
        "name": name,
    });
    if let Some(c) = cosmetic {
        payload["cosmetic"] = c;
    }
    crate::outbox::publish(
        conn,
        &crate::outbox::NewEvent {
            event_type: cyex_tv_shared::model::EventType::CosmeticReleased,
            topics: vec![crate::outbox::COSMETICS_TOPIC.to_owned()],
            set_id: None,
            payload,
        },
    )
    .await?;
    Ok(true)
}

/// Per cosmetic of `ids`: how many live accounts own it, and how many show it now (a locked
/// pick shows as none, see [`shown_sql`]). An account with "all cosmetics" owns every one, and
/// counts once where it also holds the cosmetic as a row. Cosmetics with neither are left out.
pub async fn counts(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    ids: &[Uuid],
) -> DbResult<Vec<(Uuid, i64, i64)>> {
    let (table, column) = table(kind);
    let parent = parent(kind);
    let shown = shown_sql(kind);
    Ok(sqlx::query_as(&format!(
        "WITH owned AS (
             SELECT c.id, (SELECT count(*) FROM {table} e
                             JOIN accounts a ON a.id = e.account_id AND a.deleted_at IS NULL
                                            AND a.all_cosmetics_at IS NULL
                            WHERE e.{column} = c.id) + every.n AS n
             FROM {parent} c
             CROSS JOIN (SELECT count(*) AS n FROM accounts
                          WHERE all_cosmetics_at IS NOT NULL AND deleted_at IS NULL) every
             WHERE c.id = ANY($1)),
         showing AS (
             SELECT shown AS id, count(*) AS n FROM (
                 SELECT {shown} AS shown FROM cosmetic_selections s
                 JOIN accounts a ON a.id = s.account_id AND a.deleted_at IS NULL
                 WHERE s.{column} = ANY($1)) picks
             WHERE shown IS NOT NULL GROUP BY shown)
         SELECT coalesce(o.id, w.id), coalesce(o.n, 0), coalesce(w.n, 0)
         FROM owned o FULL JOIN showing w ON w.id = o.id
         WHERE coalesce(o.n, 0) > 0 OR coalesce(w.n, 0) > 0
         ORDER BY 1"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

// Entitlements

/// The entitlement table and its cosmetic column for a kind. Constants only, never input.
fn table(kind: CosmeticKind) -> (&'static str, &'static str) {
    match kind {
        CosmeticKind::Badge => ("badge_entitlements", "badge_id"),
        CosmeticKind::Paint => ("paint_entitlements", "paint_id"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct EntitlementRow {
    pub account_id: Uuid,
    pub cosmetic_id: Uuid,
    pub source: String,
    pub reason: Option<String>,
    pub granted_by: Option<Uuid>,
    pub granted_at: DateTime<Utc>,
}

/// Gives `account` the cosmetic. False when they had it already (nothing changes then). One held
/// only through a subscriber reward (source `subscriber`, ADR 0050) takes the new source: it is
/// no longer locked without a subscription, and that counts as given (true).
pub async fn grant(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
    source: &str,
    reason: Option<&str>,
    granted_by: Option<Uuid>,
) -> DbResult<bool> {
    let (table, column) = table(kind);
    let done = sqlx::query(&format!(
        "INSERT INTO {table} (account_id, {column}, source, reason, granted_by)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (account_id, {column}) DO UPDATE
            SET source = EXCLUDED.source, reason = EXCLUDED.reason,
                granted_by = EXCLUDED.granted_by, granted_at = now()
          WHERE {table}.source = 'subscriber' AND EXCLUDED.source <> 'subscriber'"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(source)
    .bind(reason)
    .bind(granted_by)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Why a cosmetic is taken back: what gave it, and so no longer counts as giving it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Losing {
    /// This order was refunded.
    Order(Uuid),
    /// A gift goal isn't reached any more (its record says so already).
    GiftGoal,
    /// Everything this event gave is taken back: its set, and what its gift goals gave.
    Event(Uuid),
    /// Staff take the cosmetic away. Its source goes; only one further on in the order grant,
    /// event, gift goal, code, purchase, subscriber reward takes over, so revoking what is left
    /// always comes to an end.
    Staff,
}

/// An entitlement [`take_back`] took from its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenBack {
    /// As it was.
    pub row: EntitlementRow,
    /// The source that gives it now; `None` when nothing else does and it is gone.
    pub now: Option<String>,
}

impl TakenBack {
    /// The account can't use it as before: it is gone, or left to a subscriber reward, which
    /// needs a running subscription (ADR 0050).
    pub fn lost(&self) -> bool {
        self.now
            .as_deref()
            .is_none_or(|source| source == "subscriber")
    }
}

/// Takes back what `losing` gave the account. When something else gives it the cosmetic too (a
/// paid order, a code it redeemed, a gift goal it reached, the event of a set it holds, or the
/// record of a subscriber reward, in this order) the entitlement becomes that source's; else it
/// is deleted and a selection of it cleared. `None` when the account holds nothing of `losing`.
pub async fn take_back(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
    losing: Losing,
) -> DbResult<Option<TakenBack>> {
    let (table, column) = table(kind);
    // Locked before what else gives it is read: an order paid at the same time is seen.
    let row: Option<EntitlementRow> = sqlx::query_as(&format!(
        "SELECT account_id, {column} AS cosmetic_id, source, reason, granted_by, granted_at
           FROM {table}
          WHERE account_id = $1 AND {column} = $2 AND ($3::uuid IS NULL OR event_id = $3)
            FOR UPDATE"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(match losing {
        Losing::Event(event) => Some(event),
        _ => None,
    })
    .fetch_optional(&mut *conn)
    .await?;
    let gave = |source: &str| match losing {
        Losing::Order(_) => source == "purchase",
        Losing::GiftGoal => source == "gift_goal",
        Losing::Event(_) | Losing::Staff => true,
    };
    let Some(row) = row.filter(|r| gave(&r.source)) else {
        return Ok(None);
    };
    let now = hand_over(conn, kind, account, cosmetic, losing, &row.source).await?;
    if now.is_none() {
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE account_id = $1 AND {column} = $2"
        ))
        .bind(account)
        .bind(cosmetic)
        .execute(&mut *conn)
        .await?;
        clear_selection_if_unowned(conn, kind, account, cosmetic).await?;
    }
    Ok(Some(TakenBack { row, now }))
}

/// Gives a (locked) entitlement to whatever else gives the account the cosmetic, and returns
/// that source; `None` when nothing does (see [`take_back`]).
async fn hand_over(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
    losing: Losing,
    from: &str,
) -> DbResult<Option<String>> {
    type Other = (
        String,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        Option<String>,
    );
    let (table, column) = table(kind);
    let sources: &[&str] = match (losing, from) {
        (Losing::Staff, "event") => &["purchase", "code", "gift_goal", "subscriber"],
        (Losing::Staff, "gift_goal") => &["purchase", "code", "subscriber"],
        (Losing::Staff, "code") => &["purchase", "subscriber"],
        (Losing::Staff, "purchase") => &["subscriber"],
        (Losing::Staff, "subscriber") => &[],
        _ => &["purchase", "code", "gift_goal", "event", "subscriber"],
    };
    let (order, event) = match losing {
        Losing::Order(order) => (Some(order), None),
        Losing::Event(event) => (None, Some(event)),
        Losing::GiftGoal | Losing::Staff => (None, None),
    };
    let other: Option<Other> = sqlx::query_as(&format!(
        "SELECT source, order_id, code_id, event_id, reason FROM (
             SELECT 1 AS place, l.order_id::text AS tie, 'purchase' AS source, l.order_id,
                    NULL::uuid AS code_id, NULL::uuid AS event_id, NULL::text AS reason
               FROM shop_order_entitlements l JOIN shop_orders o ON o.id = l.order_id
              WHERE l.account_id = $1 AND l.kind = $3 AND l.cosmetic_id = $2
                AND o.status IN ('paid', 'refund_requested') AND o.id IS DISTINCT FROM $5
             UNION ALL
             SELECT 2, r.redeemed_at::text, 'code', NULL, r.code_id, NULL, 'Code from ' || b.name
               FROM code_redemptions r
               JOIN redeem_codes c ON c.id = r.code_id
               JOIN code_batches b ON b.id = c.batch_id
              WHERE r.account_id = $1 AND r.status = 'done'
                AND (EXISTS (SELECT 1 FROM code_batch_cosmetics bc
                              WHERE bc.batch_id = b.id AND bc.{column} = $2)
                     OR EXISTS (SELECT 1 FROM shop_item_cosmetics ic
                                 WHERE ic.item_id = b.item_id AND ic.{column} = $2))
             UNION ALL
             SELECT 3, g.id::text, 'gift_goal', NULL, NULL, g.event_id,
                    'Gift goal: ' || g.gifts_needed || ' months gifted'
               FROM event_gift_goal_grants r
               JOIN event_gift_goals g ON g.id = r.goal_id
               JOIN event_gift_goal_items i ON i.goal_id = g.id
              WHERE r.account_id = $1 AND r.revoked_at IS NULL AND i.{column} = $2
                AND g.event_id IS DISTINCT FROM $6
             UNION ALL
             SELECT 4, h.granted_at::text, 'event', NULL, NULL, e.id, 'Event: ' || e.title
               FROM event_set_holders h
               JOIN events e ON e.set_id = h.set_id
               JOIN event_cosmetics ec ON ec.event_id = e.id
              WHERE h.account_id = $1 AND h.revoked_at IS NULL AND ec.{column} = $2
                AND e.id IS DISTINCT FROM $6
             UNION ALL
             SELECT 5, '', 'subscriber', NULL, NULL, NULL, 'Subscriber reward'
               FROM subscriber_reward_grants WHERE account_id = $1 AND {column} = $2
         ) other
         WHERE source = ANY($4) ORDER BY place, tie LIMIT 1"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(kind.as_str())
    .bind(sources)
    .bind(order)
    .bind(event)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((source, order_id, code_id, event_id, reason)) = other else {
        return Ok(None);
    };
    let reason = reason.or_else(|| order_id.map(|o| format!("Order {}", crate::ids::to_text(o))));
    sqlx::query(&format!(
        "UPDATE {table} SET source = $3, order_id = $4, code_id = $5, event_id = $6,
                reason = $7, granted_by = NULL
          WHERE account_id = $1 AND {column} = $2"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(&source)
    .bind(order_id)
    .bind(code_id)
    .bind(event_id)
    .bind(reason)
    .execute(conn)
    .await?;
    Ok(Some(source))
}

/// Clears the account's selection of a cosmetic it no longer owns (call after taking a row away).
/// Still owned through "all cosmetics" keeps it.
pub async fn clear_selection_if_unowned(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
) -> DbResult<()> {
    let (_, column) = table(kind);
    sqlx::query(&format!(
        "UPDATE cosmetic_selections SET {column} = NULL, updated_at = now()
         WHERE account_id = $1 AND {column} = $2
           AND NOT EXISTS (SELECT 1 FROM accounts a WHERE a.id = $1 AND a.all_cosmetics_at IS NOT NULL)"
    ))
    .bind(account)
    .bind(cosmetic)
    .execute(conn)
    .await?;
    Ok(())
}

/// The cosmetics of a kind an account owns, from every source: held rows (oldest grant first),
/// then, with "all cosmetics" on, the rest of the catalogue.
pub async fn owned(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
) -> DbResult<Vec<Uuid>> {
    let (table, column) = table(kind);
    let parent = parent(kind);
    Ok(sqlx::query_scalar(&format!(
        "SELECT c.id FROM {parent} c
         LEFT JOIN {table} e ON e.{column} = c.id AND e.account_id = $1
         WHERE e.{column} IS NOT NULL
            OR EXISTS (SELECT 1 FROM accounts a WHERE a.id = $1 AND a.all_cosmetics_at IS NOT NULL)
         ORDER BY e.granted_at NULLS LAST, c.id"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// The cosmetics of a kind an account holds as rows (a grant, a purchase, a code, an event),
/// leaving out what "all cosmetics" adds.
pub async fn owned_rows(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
) -> DbResult<Vec<Uuid>> {
    let (table, column) = table(kind);
    Ok(sqlx::query_scalar(&format!(
        "SELECT {column} FROM {table} WHERE account_id = $1 ORDER BY granted_at, {column}"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// Whether the account owns the cosmetic through any source.
pub async fn owns(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
) -> DbResult<bool> {
    let (table, column) = table(kind);
    let parent = parent(kind);
    Ok(sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM {parent} c WHERE c.id = $2
            AND (EXISTS (SELECT 1 FROM {table} WHERE account_id = $1 AND {column} = $2)
                 OR EXISTS (SELECT 1 FROM accounts a WHERE a.id = $1 AND a.all_cosmetics_at IS NOT NULL)))"
    ))
    .bind(account)
    .bind(cosmetic)
    .fetch_one(conn)
    .await?)
}

fn parent(kind: CosmeticKind) -> &'static str {
    match kind {
        CosmeticKind::Badge => "badges",
        CosmeticKind::Paint => "paints",
    }
}

/// An account's "all cosmetics" flag: when it was set and by whom, `None` when it is off.
pub async fn all_cosmetics(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<(DateTime<Utc>, Option<Uuid>)>> {
    let row: Option<(Option<DateTime<Utc>>, Option<Uuid>)> =
        sqlx::query_as("SELECT all_cosmetics_at, all_cosmetics_by FROM accounts WHERE id = $1")
            .bind(account)
            .fetch_optional(conn)
            .await?;
    Ok(row.and_then(|(at, by)| at.map(|at| (at, by))))
}

/// Turns "all cosmetics" on or off. False when it already was so. Turning it off clears a
/// selection of anything the account doesn't also hold as a row: equipped items it loses are
/// unequipped (the badge or paint shows as none), everything else stays.
pub async fn set_all_cosmetics(
    conn: &mut PgConnection,
    account: Uuid,
    on: bool,
    by: Uuid,
) -> DbResult<bool> {
    let done = if on {
        sqlx::query(
            "UPDATE accounts SET all_cosmetics_at = now(), all_cosmetics_by = $2
             WHERE id = $1 AND all_cosmetics_at IS NULL",
        )
        .bind(account)
        .bind(by)
        .execute(&mut *conn)
        .await?
    } else {
        sqlx::query(
            "UPDATE accounts SET all_cosmetics_at = NULL, all_cosmetics_by = NULL
             WHERE id = $1 AND all_cosmetics_at IS NOT NULL",
        )
        .bind(account)
        .execute(&mut *conn)
        .await?
    };
    if done.rows_affected() == 0 {
        return Ok(false);
    }
    if !on {
        sqlx::query(
            "UPDATE cosmetic_selections s SET
                 badge_id = CASE WHEN EXISTS (SELECT 1 FROM badge_entitlements e
                                              WHERE e.account_id = s.account_id AND e.badge_id = s.badge_id)
                                 THEN s.badge_id END,
                 paint_id = CASE WHEN EXISTS (SELECT 1 FROM paint_entitlements e
                                              WHERE e.account_id = s.account_id AND e.paint_id = s.paint_id)
                                 THEN s.paint_id END,
                 updated_at = now()
             WHERE s.account_id = $1",
        )
        .bind(account)
        .execute(conn)
        .await?;
    }
    Ok(true)
}

/// The accounts with "all cosmetics" on, newest first, at most `limit`.
pub async fn all_cosmetics_accounts(
    conn: &mut PgConnection,
    limit: i64,
) -> DbResult<Vec<(Uuid, DateTime<Utc>, Option<Uuid>)>> {
    Ok(sqlx::query_as(
        "SELECT id, all_cosmetics_at, all_cosmetics_by FROM accounts
         WHERE all_cosmetics_at IS NOT NULL AND deleted_at IS NULL
         ORDER BY all_cosmetics_at DESC, id LIMIT $1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Entitlements of a kind, newest first, narrowed to an account and/or a cosmetic, with the total.
pub async fn entitlements(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Option<Uuid>,
    cosmetic: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<EntitlementRow>, i64)> {
    let (table, column) = table(kind);
    let filter =
        format!("($1::uuid IS NULL OR account_id = $1) AND ($2::uuid IS NULL OR {column} = $2)");
    let rows = sqlx::query_as(&format!(
        "SELECT account_id, {column} AS cosmetic_id, source, reason, granted_by, granted_at
         FROM {table} WHERE {filter}
         ORDER BY granted_at DESC, account_id
         LIMIT $3 OFFSET $4"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE {filter}"))
        .bind(account)
        .bind(cosmetic)
        .fetch_one(conn)
        .await?;
    Ok((rows, total))
}

// Selections

/// What an account shows: (badge, paint).
pub async fn selection(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<(Option<Uuid>, Option<Uuid>)> {
    Ok(
        sqlx::query_as("SELECT badge_id, paint_id FROM cosmetic_selections WHERE account_id = $1")
            .bind(account)
            .fetch_optional(conn)
            .await?
            .unwrap_or((None, None)),
    )
}

/// Whether `account` can't show or pick the cosmetic `id` of a kind now, as SQL (both are SQL
/// expressions). Two reasons: a subscriber-only one (ADR 0047) while the account isn't a
/// subscriber, and one held only through a subscriber reward (ADR 0050, source `subscriber`)
/// while the account has no running subscription. "All cosmetics" lifts every lock: such an
/// account shows anything, with or without a subscription. Worked out on every read from the
/// periods, so a lapse or a new period shows at once.
fn locked_sql(kind: CosmeticKind, account: &str, id: &str) -> String {
    let (table, column) = table(kind);
    let parent = parent(kind);
    format!(
        "(NOT EXISTS (SELECT 1 FROM accounts la
                       WHERE la.id = {account} AND la.all_cosmetics_at IS NOT NULL)
          AND ((coalesce((SELECT c.requires_subscription FROM {parent} c WHERE c.id = {id}), false)
                AND NOT account_is_subscriber({account}))
               OR (EXISTS (SELECT 1 FROM {table} le
                            WHERE le.account_id = {account} AND le.{column} = {id}
                              AND le.source = 'subscriber')
                   AND NOT account_has_subscription({account}))))"
    )
}

/// What an account's selection shows (ADR 0047, 0050): a locked pick (see [`locked_sql`])
/// shows as none. The stored pick and the ownership stay; it shows again once they subscribe.
fn shown_sql(kind: CosmeticKind) -> String {
    let column = table(kind).1;
    let locked = locked_sql(kind, "s.account_id", &format!("s.{column}"));
    format!("CASE WHEN s.{column} IS NOT NULL AND ({locked}) THEN NULL ELSE s.{column} END")
}

/// Whether the account can't show or pick this cosmetic now (see [`locked_sql`]).
pub async fn locked(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    id: Uuid,
) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar(&format!("SELECT {}", locked_sql(kind, "$1", "$2")))
            .bind(account)
            .bind(id)
            .fetch_one(conn)
            .await?,
    )
}

/// Of the cosmetics of a kind an account owns, the locked ones (see [`locked_sql`]).
pub async fn locked_ids(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
) -> DbResult<Vec<Uuid>> {
    let owned = owned(&mut *conn, kind, account).await?;
    if owned.is_empty() {
        return Ok(owned);
    }
    Ok(sqlx::query_scalar(&format!(
        "SELECT o.id FROM unnest($2::uuid[]) AS o(id) WHERE {} ORDER BY o.id",
        locked_sql(kind, "$1", "o.id")
    ))
    .bind(account)
    .bind(&owned)
    .fetch_all(conn)
    .await?)
}

/// The cosmetics of a kind an account holds through a subscriber reward (source `subscriber`).
pub async fn reward_ids(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
) -> DbResult<Vec<Uuid>> {
    let (table, column) = table(kind);
    Ok(sqlx::query_scalar(&format!(
        "SELECT {column} FROM {table} WHERE account_id = $1 AND source = 'subscriber'
          ORDER BY granted_at, {column}"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// What an account shows now: its selection, less a subscriber-only pick it can't show.
pub async fn shown_selection(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<(Option<Uuid>, Option<Uuid>)> {
    Ok(sqlx::query_as(&format!(
        "SELECT {}, {} FROM cosmetic_selections s WHERE s.account_id = $1",
        shown_sql(CosmeticKind::Badge),
        shown_sql(CosmeticKind::Paint)
    ))
    .bind(account)
    .fetch_optional(conn)
    .await?
    .unwrap_or((None, None)))
}

/// Whether an account can show a name font now (ADR 0094), as SQL: it counts as a subscriber, or
/// has "all cosmetics".
fn fonts_sql(account: &str) -> String {
    format!(
        "(account_is_subscriber({account})
          OR EXISTS (SELECT 1 FROM accounts fa
                      WHERE fa.id = {account} AND fa.all_cosmetics_at IS NOT NULL))"
    )
}

/// The font an account's name shows in: the pick while it can show one, else none.
fn shown_font_sql() -> String {
    format!(
        "CASE WHEN s.font_id IS NOT NULL AND {} THEN s.font_id END",
        fonts_sql("s.account_id")
    )
}

/// Whether an account can pick and show a name font now.
pub async fn can_use_fonts(conn: &mut PgConnection, account: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar(&format!("SELECT {}", fonts_sql("$1::uuid")))
            .bind(account)
            .fetch_one(conn)
            .await?,
    )
}

/// An account's name font: (picked, shown now).
pub async fn font(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<(Option<String>, Option<String>)> {
    Ok(sqlx::query_as(&format!(
        "SELECT s.font_id, {} FROM cosmetic_selections s WHERE s.account_id = $1",
        shown_font_sql()
    ))
    .bind(account)
    .fetch_optional(conn)
    .await?
    .unwrap_or((None, None)))
}

/// Sets the font an account's name shows in. Whether it may is the caller's check.
pub async fn set_font(conn: &mut PgConnection, account: Uuid, font: Option<&str>) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO cosmetic_selections (account_id, font_id) VALUES ($1, $2)
         ON CONFLICT (account_id) DO UPDATE SET font_id = EXCLUDED.font_id, updated_at = now()",
    )
    .bind(account)
    .bind(font)
    .execute(conn)
    .await?;
    Ok(())
}

/// Whether a badge or paint is subscriber-only. False when it doesn't exist.
pub async fn requires_subscription(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    id: Uuid,
) -> DbResult<bool> {
    let parent = parent(kind);
    Ok(sqlx::query_scalar::<_, bool>(&format!(
        "SELECT requires_subscription FROM {parent} WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .unwrap_or(false))
}

/// Makes a badge or paint subscriber-only, or not. `None` when it doesn't exist, else whether it
/// changed.
pub async fn set_requires_subscription(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    id: Uuid,
    required: bool,
) -> DbResult<Option<bool>> {
    let parent = parent(kind);
    let before: Option<bool> = sqlx::query_scalar(&format!(
        "SELECT requires_subscription FROM {parent} WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(before) = before else {
        return Ok(None);
    };
    if before == required {
        return Ok(Some(false));
    }
    sqlx::query(&format!(
        "UPDATE {parent} SET requires_subscription = $2, updated_at = now() WHERE id = $1"
    ))
    .bind(id)
    .bind(required)
    .execute(conn)
    .await?;
    Ok(Some(true))
}

/// Sets what an account shows. Both must be owned (`NotOwned` otherwise).
pub async fn select(
    conn: &mut PgConnection,
    account: Uuid,
    badge: Option<Uuid>,
    paint: Option<Uuid>,
) -> DbResult<()> {
    for (kind, id) in [(CosmeticKind::Badge, badge), (CosmeticKind::Paint, paint)] {
        let Some(id) = id else { continue };
        // Locked, so that taking it back at the same time waits, then clears this pick too.
        let (table, column) = table(kind);
        sqlx::query(&format!(
            "SELECT 1 FROM {table} WHERE account_id = $1 AND {column} = $2 FOR SHARE"
        ))
        .bind(account)
        .bind(id)
        .execute(&mut *conn)
        .await?;
        if !owns(&mut *conn, kind, account, id).await? {
            return Err(DbError::NotOwned);
        }
    }
    sqlx::query(
        "INSERT INTO cosmetic_selections (account_id, badge_id, paint_id)
         VALUES ($1, $2, $3)
         ON CONFLICT (account_id) DO UPDATE
             SET badge_id = EXCLUDED.badge_id, paint_id = EXCLUDED.paint_id, updated_at = now()",
    )
    .bind(account)
    .bind(badge)
    .bind(paint)
    .execute(conn)
    .await
    .map_err(|err| match err.as_database_error() {
        Some(db) if db.is_foreign_key_violation() => DbError::NotOwned,
        _ => err.into(),
    })?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct UserSelection {
    pub platform_user_id: String,
    pub badge_id: Option<Uuid>,
    pub paint_id: Option<Uuid>,
    pub font_id: Option<String>,
}

/// What one account shows: (account, badge, paint, name font).
pub type AccountSelection = (Uuid, Option<Uuid>, Option<Uuid>, Option<String>);

/// What live accounts (not deleted, not blocked) show, for those showing something.
pub async fn selections_for_accounts(
    conn: &mut PgConnection,
    account_ids: &[Uuid],
) -> DbResult<Vec<AccountSelection>> {
    Ok(sqlx::query_as(&format!(
        "SELECT account_id, badge_id, paint_id, font_id FROM (
             SELECT s.account_id, {badge} AS badge_id, {paint} AS paint_id, {font} AS font_id
             FROM cosmetic_selections s
             JOIN accounts a ON a.id = s.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
             WHERE s.account_id = ANY($1) AND (s.badge_id IS NOT NULL OR s.paint_id IS NOT NULL OR s.font_id IS NOT NULL)
         ) shown
         WHERE badge_id IS NOT NULL OR paint_id IS NOT NULL OR font_id IS NOT NULL
         ORDER BY account_id",
        badge = shown_sql(CosmeticKind::Badge),
        paint = shown_sql(CosmeticKind::Paint),
        font = shown_font_sql()
    ))
    .bind(account_ids)
    .fetch_all(conn)
    .await?)
}

/// What the given chatters show, for those showing anything. Blocked and deleted accounts show
/// nothing.
pub async fn selections_for_users(
    conn: &mut PgConnection,
    platform: Platform,
    platform_user_ids: &[String],
) -> DbResult<Vec<UserSelection>> {
    Ok(sqlx::query_as(&format!(
        "SELECT platform_user_id, badge_id, paint_id, font_id FROM (
             SELECT i.platform_user_id, {badge} AS badge_id, {paint} AS paint_id, {font} AS font_id
             FROM identities i
             JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL AND (a.blocked_at IS NULL OR a.blocked_until <= now())
             JOIN cosmetic_selections s ON s.account_id = i.account_id
             WHERE i.platform = $1
               AND i.platform_user_id = ANY($2)
               AND (s.badge_id IS NOT NULL OR s.paint_id IS NOT NULL OR s.font_id IS NOT NULL)
         ) shown
         WHERE badge_id IS NOT NULL OR paint_id IS NOT NULL OR font_id IS NOT NULL
         ORDER BY platform_user_id",
        badge = shown_sql(CosmeticKind::Badge),
        paint = shown_sql(CosmeticKind::Paint),
        font = shown_font_sql()
    ))
    .bind(platform)
    .bind(platform_user_ids)
    .fetch_all(conn)
    .await?)
}

/// The media limits an image was uploaded under (`media_limits`), if any were recorded.
pub async fn image_limits(
    conn: &mut PgConnection,
    id: Uuid,
) -> DbResult<Option<serde_json::Value>> {
    Ok(sqlx::query_scalar::<_, Option<serde_json::Value>>(
        "SELECT media_limits FROM cosmetic_images WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .flatten())
}

/// Records the media limits an image is made under.
pub async fn set_image_limits(
    conn: &mut PgConnection,
    id: Uuid,
    limits: &serde_json::Value,
) -> DbResult<()> {
    sqlx::query("UPDATE cosmetic_images SET media_limits = $2 WHERE id = $1")
        .bind(id)
        .bind(limits)
        .execute(conn)
        .await?;
    Ok(())
}

/// The paint generator history an account keeps in the admin paint studio, or none yet.
pub async fn studio_history(conn: &mut PgConnection, account_id: Uuid) -> DbResult<Option<Value>> {
    Ok(
        sqlx::query_scalar("SELECT entries FROM paint_studio_history WHERE account_id = $1")
            .bind(account_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Replaces an account's paint generator history (a JSON array, checked by the API).
pub async fn set_studio_history(
    conn: &mut PgConnection,
    account_id: Uuid,
    entries: &Value,
) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO paint_studio_history (account_id, entries, updated_at) VALUES ($1, $2, now())
         ON CONFLICT (account_id) DO UPDATE SET entries = EXCLUDED.entries, updated_at = now()",
    )
    .bind(account_id)
    .bind(entries)
    .execute(conn)
    .await?;
    Ok(())
}
