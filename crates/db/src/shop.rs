//! The cosmetics shop (ADR 0016): items, orders, payment webhook events, and the entitlements an
//! order makes. See the migration `20261201000001_shop.sql`. The api checks permissions and
//! input, and runs a checkout's or a fulfilment's statements in one transaction.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use cyex_tv_shared::model::CosmeticKind;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::error::{DbError, DbResult};
use crate::ids::new_id;

/// The entitlement table and its cosmetic column for a kind. Constants only, never input.
pub(crate) fn entitlement_table(kind: CosmeticKind) -> (&'static str, &'static str) {
    match kind {
        CosmeticKind::Badge => ("badge_entitlements", "badge_id"),
        CosmeticKind::Paint => ("paint_entitlements", "paint_id"),
    }
}

// Items

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct ItemRow {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub price_cents: i32,
    pub currency: String,
    /// The Polar product, a UUID.
    pub polar_product_id: Option<String>,
    pub active_from: Option<DateTime<Utc>>,
    pub active_to: Option<DateTime<Utc>>,
    pub stock_limit: Option<i32>,
    pub visible: bool,
    pub sort_order: i32,
    /// Days of the subscriber plan it gives with its cosmetics (ADR 0117).
    pub subscription_days: Option<i32>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl ItemRow {
    /// Visible, not deleted, and inside its sale window at `now`.
    pub fn on_sale(&self, now: DateTime<Utc>) -> bool {
        self.visible
            && self.deleted_at.is_none()
            && self.active_from.is_none_or(|t| t <= now)
            && self.active_to.is_none_or(|t| t > now)
    }
}

/// An item's fields, checked by the api.
#[derive(Clone, Debug)]
pub struct ItemFields<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub price_cents: i32,
    pub currency: &'a str,
    pub polar_product_id: Option<&'a str>,
    pub active_from: Option<DateTime<Utc>>,
    pub active_to: Option<DateTime<Utc>>,
    pub stock_limit: Option<i32>,
    pub visible: bool,
    pub sort_order: Option<i32>,
    pub subscription_days: Option<i32>,
}

const ITEM: &str = "id, name, description, price_cents, currency, polar_product_id, \
                    active_from, active_to, stock_limit, visible, sort_order, subscription_days, created_by, created_at, \
                    updated_at, deleted_at";

/// The cosmetics in an item or a code batch, in the order given.
pub type Bundle = [(CosmeticKind, Uuid)];

async fn set_bundle(
    conn: &mut PgConnection,
    table: &str,
    owner_column: &str,
    owner: Uuid,
    bundle: &Bundle,
) -> DbResult<()> {
    sqlx::query(&format!("DELETE FROM {table} WHERE {owner_column} = $1"))
        .bind(owner)
        .execute(&mut *conn)
        .await?;
    for (kind, id) in bundle {
        let (badge, paint) = match kind {
            CosmeticKind::Badge => (Some(*id), None),
            CosmeticKind::Paint => (None, Some(*id)),
        };
        sqlx::query(&format!(
            "INSERT INTO {table} ({owner_column}, badge_id, paint_id) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING"
        ))
        .bind(owner)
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

pub(crate) async fn bundles(
    conn: &mut PgConnection,
    table: &str,
    owner_column: &str,
    owners: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<(CosmeticKind, Uuid)>>> {
    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(&format!(
        "SELECT {owner_column}, badge_id, paint_id FROM {table}
         WHERE {owner_column} = ANY($1)
         ORDER BY {owner_column}, pos"
    ))
    .bind(owners)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<Uuid, Vec<(CosmeticKind, Uuid)>> = HashMap::new();
    for (owner, badge, paint) in rows {
        let entry = match (badge, paint) {
            (Some(b), _) => (CosmeticKind::Badge, b),
            (None, Some(p)) => (CosmeticKind::Paint, p),
            (None, None) => continue,
        };
        out.entry(owner).or_default().push(entry);
    }
    Ok(out)
}

/// Makes an item with its cosmetics. `NotFound` when a cosmetic doesn't exist.
pub async fn create_item(
    conn: &mut PgConnection,
    fields: &ItemFields<'_>,
    bundle: &Bundle,
    created_by: Option<Uuid>,
) -> DbResult<ItemRow> {
    let row: ItemRow = sqlx::query_as(&format!(
        "INSERT INTO shop_items (id, name, description, price_cents, currency,
                                 polar_product_id, active_from, active_to, stock_limit, visible,
                                 sort_order, created_by, subscription_days)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                 COALESCE($11, (SELECT LEAST(COALESCE(max(sort_order), -1)::bigint + 1, 2147483647)::int
                                  FROM shop_items WHERE deleted_at IS NULL)),
                 $12, $13)
         RETURNING {ITEM}"
    ))
    .bind(new_id())
    .bind(fields.name)
    .bind(fields.description)
    .bind(fields.price_cents)
    .bind(fields.currency)
    .bind(fields.polar_product_id)
    .bind(fields.active_from)
    .bind(fields.active_to)
    .bind(fields.stock_limit)
    .bind(fields.visible)
    .bind(fields.sort_order)
    .bind(created_by)
    .bind(fields.subscription_days)
    .fetch_one(&mut *conn)
    .await?;
    set_bundle(conn, "shop_item_cosmetics", "item_id", row.id, bundle).await?;
    Ok(row)
}

/// Replaces every field and the cosmetics of an item that isn't deleted.
pub async fn replace_item(
    conn: &mut PgConnection,
    id: Uuid,
    fields: &ItemFields<'_>,
    bundle: &Bundle,
) -> DbResult<ItemRow> {
    let row: ItemRow = sqlx::query_as(&format!(
        "UPDATE shop_items SET name = $2, description = $3, price_cents = $4, currency = $5,
                polar_product_id = $6, active_from = $7, active_to = $8, stock_limit = $9,
                visible = $10, sort_order = COALESCE($11, sort_order), subscription_days = $12, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL
         RETURNING {ITEM}"
    ))
    .bind(id)
    .bind(fields.name)
    .bind(fields.description)
    .bind(fields.price_cents)
    .bind(fields.currency)
    .bind(fields.polar_product_id)
    .bind(fields.active_from)
    .bind(fields.active_to)
    .bind(fields.stock_limit)
    .bind(fields.visible)
    .bind(fields.sort_order)
    .bind(fields.subscription_days)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(DbError::NotFound)?;
    set_bundle(conn, "shop_item_cosmetics", "item_id", id, bundle).await?;
    Ok(row)
}

/// Puts the items that aren't deleted in the order of `ids`; the ones it doesn't name keep their
/// order, after them. Names of deleted or unknown items are passed over. Returns the order before
/// and after. Locks the items by ID, as checkouts do.
pub async fn arrange_items(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> DbResult<(Vec<Uuid>, Vec<Uuid>)> {
    let mut rows: Vec<(Uuid, i32)> = sqlx::query_as(
        "SELECT id, sort_order FROM shop_items WHERE deleted_at IS NULL ORDER BY id FOR UPDATE",
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.sort_by_key(|&(id, at)| (at, id));
    let before: Vec<Uuid> = rows.iter().map(|&(id, _)| id).collect();
    let place: HashMap<Uuid, usize> = ids.iter().enumerate().map(|(n, &id)| (id, n)).collect();
    // A stable sort: what isn't named stays as it was, at the end.
    let mut after = before.clone();
    after.sort_by_key(|id| place.get(id).copied().unwrap_or(usize::MAX));
    sqlx::query(
        "UPDATE shop_items i SET sort_order = (o.n - 1)::int, updated_at = now()
           FROM unnest($1::uuid[]) WITH ORDINALITY AS o(id, n)
          WHERE i.id = o.id AND i.sort_order <> (o.n - 1)::int",
    )
    .bind(&after)
    .execute(conn)
    .await?;
    Ok((before, after))
}

/// Marks an item deleted. False when there was none (or it was deleted already).
pub async fn delete_item(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE shop_items SET deleted_at = now(), visible = false, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// An item, deleted or not.
pub async fn get_item(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<ItemRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {ITEM} FROM shop_items WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Locks an item's row for a checkout, so two checkouts can't both take the last copy.
pub async fn lock_item(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<ItemRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ITEM} FROM shop_items WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Which items are listed: not deleted, and on sale at `$1` unless that is null.
pub(crate) const LISTED: &str = "deleted_at IS NULL
           AND ($1::timestamptz IS NULL OR (visible
                AND (active_from IS NULL OR active_from <= $1)
                AND (active_to IS NULL OR active_to > $1)))";

/// Items that aren't deleted, by sort order: every one, or only those on sale at `now`.
pub async fn items(
    conn: &mut PgConnection,
    on_sale_at: Option<DateTime<Utc>>,
) -> DbResult<Vec<ItemRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ITEM} FROM shop_items WHERE {LISTED} ORDER BY sort_order, id"
    ))
    .bind(on_sale_at)
    .fetch_all(conn)
    .await?)
}

/// The cosmetics of each item.
pub async fn item_bundles(
    conn: &mut PgConnection,
    items: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<(CosmeticKind, Uuid)>>> {
    bundles(conn, "shop_item_cosmetics", "item_id", items).await
}

/// How long a pending checkout holds a copy of a limited item.
pub const HOLD_MINUTES: i64 = 60;

/// Why a paid order or cart line gave nothing: its payment came after its hold ran out, and the
/// item's last copy had gone to someone else. It takes no copy.
pub const SOLD_OUT: &str = "sold_out";

/// Copies taken per item: paid orders (and ones with a refund in flight), and pending ones from
/// the last hour. A cart order counts once per line that isn't refunded (ADR 0073). What gave
/// nothing because the item had [`SOLD_OUT`] takes none.
pub async fn taken(conn: &mut PgConnection, items: &[Uuid]) -> DbResult<HashMap<Uuid, i64>> {
    taken_beside(conn, items, None).await
}

/// [`taken`], without what the order `beside` takes, or a newer checkout of its buyer holds for the
/// same person: the one that replaced it.
async fn taken_beside(
    conn: &mut PgConnection,
    items: &[Uuid],
    beside: Option<Uuid>,
) -> DbResult<HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "WITH mine AS (
             SELECT b.account_id, b.item_id, b.recipient_id FROM shop_orders b
              WHERE b.id = $3 AND NOT b.is_cart
             UNION ALL
             SELECT b.account_id, l.item_id, l.recipient_id
               FROM shop_orders b JOIN shop_order_lines l ON l.order_id = b.id
              WHERE b.id = $3 AND b.is_cart)
         SELECT item_id, count(*) FROM (
             SELECT o.item_id, o.recipient_id, o.account_id, o.status FROM shop_orders o
              WHERE o.item_id = ANY($1) AND NOT o.is_cart AND o.id IS DISTINCT FROM $3
                AND o.unfulfilled_reason IS DISTINCT FROM 'sold_out'
                AND (o.status IN ('paid', 'refund_requested')
                     OR (o.status = 'pending' AND o.created_at > now() - make_interval(mins => $2::int)))
             UNION ALL
             SELECT l.item_id, l.recipient_id, o.account_id, o.status
               FROM shop_order_lines l JOIN shop_orders o ON o.id = l.order_id
              WHERE l.item_id = ANY($1) AND l.status <> 'refunded' AND o.id IS DISTINCT FROM $3
                AND l.unfulfilled_reason IS DISTINCT FROM 'sold_out'
                AND (o.status IN ('paid', 'refund_requested')
                     OR (o.status = 'pending' AND o.created_at > now() - make_interval(mins => $2::int)))
         ) t
         WHERE NOT (t.status = 'pending' AND EXISTS (
                        SELECT 1 FROM mine m
                         WHERE m.account_id = t.account_id AND m.item_id = t.item_id
                           AND m.recipient_id IS NOT DISTINCT FROM t.recipient_id))
         GROUP BY item_id",
    )
    .bind(items)
    .bind(HOLD_MINUTES as i32)
    .bind(beside)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Locks the limited items the order of a provider's transaction sells, by ID: before the order
/// itself, as checkouts do, so [`copies_left`] can count them.
pub async fn lock_stock_of(conn: &mut PgConnection, transaction_id: &str) -> DbResult<()> {
    sqlx::query(
        "SELECT id FROM shop_items
          WHERE stock_limit IS NOT NULL
            AND id IN (SELECT o.item_id FROM shop_orders o
                        WHERE o.provider_transaction_id = $1 AND NOT o.is_cart
                       UNION ALL
                       SELECT l.item_id FROM shop_order_lines l
                         JOIN shop_orders o ON o.id = l.order_id
                        WHERE o.provider_transaction_id = $1)
          ORDER BY id FOR UPDATE",
    )
    .bind(transaction_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// How many copies of each limited item of `items` a payment of `order` may still take. Empty
/// when the order's own hold ran at the time of the payment, `at`: its copies were kept for it,
/// however late the provider tells us. Without a time the clock counts. Call under the items'
/// locks ([`lock_stock_of`]).
pub async fn copies_left(
    conn: &mut PgConnection,
    order: Uuid,
    items: &[Uuid],
    at: Option<DateTime<Utc>>,
) -> DbResult<HashMap<Uuid, i64>> {
    let held: bool = sqlx::query_scalar(
        "SELECT status = 'pending' AND created_at >
                    least(clock_timestamp(), $3) - make_interval(mins => $2::int)
           FROM shop_orders WHERE id = $1",
    )
    .bind(order)
    .bind(HOLD_MINUTES as i32)
    .bind(at)
    .fetch_one(&mut *conn)
    .await?;
    if held {
        return Ok(HashMap::new());
    }
    let limits: Vec<(Uuid, i32)> = sqlx::query_as(
        "SELECT id, stock_limit FROM shop_items WHERE id = ANY($1) AND stock_limit IS NOT NULL",
    )
    .bind(items)
    .fetch_all(&mut *conn)
    .await?;
    if limits.is_empty() {
        return Ok(HashMap::new());
    }
    let taken = taken_beside(conn, items, Some(order)).await?;
    Ok(limits
        .into_iter()
        .map(|(id, limit)| (id, i64::from(limit) - taken.get(&id).copied().unwrap_or(0)))
        .collect())
}

/// Copies of one item that one buyer's unpaid checkouts hold now, the lines of a cart included.
pub async fn held_by(conn: &mut PgConnection, buyer: Uuid, item: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM shop_orders
                  WHERE account_id = $1 AND item_id = $2 AND NOT is_cart AND status = 'pending'
                    AND created_at > now() - make_interval(mins => $3::int))
              + (SELECT count(*) FROM shop_order_lines l JOIN shop_orders o ON o.id = l.order_id
                  WHERE o.account_id = $1 AND l.item_id = $2 AND l.status <> 'refunded'
                    AND o.status = 'pending'
                    AND o.created_at > now() - make_interval(mins => $3::int))",
    )
    .bind(buyer)
    .bind(item)
    .bind(HOLD_MINUTES as i32)
    .fetch_one(conn)
    .await?)
}

/// Copies of an item sold: paid orders, and ones with a refund in flight, and the lines of paid
/// carts that aren't refunded; not what gave nothing because the item had [`SOLD_OUT`].
pub async fn sold(conn: &mut PgConnection, item: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM shop_orders
                  WHERE item_id = $1 AND NOT is_cart AND status IN ('paid', 'refund_requested')
                    AND unfulfilled_reason IS DISTINCT FROM 'sold_out')
              + (SELECT count(*) FROM shop_order_lines l JOIN shop_orders o ON o.id = l.order_id
                  WHERE l.item_id = $1 AND l.status <> 'refunded'
                    AND l.unfulfilled_reason IS DISTINCT FROM 'sold_out'
                    AND o.status IN ('paid', 'refund_requested'))",
    )
    .bind(item)
    .fetch_one(conn)
    .await?)
}

// Entitlements made by the shop and by codes

/// Gives `account` the cosmetic from an order or a code. False when they owned it already.
///
/// An existing entitlement is locked first, so a refund taking it back at the same time either
/// finishes first (and this grants it again) or waits for this order to be paid (and then sees
/// it covering the cosmetic).
#[allow(clippy::too_many_arguments)]
pub async fn grant_from(
    conn: &mut PgConnection,
    kind: CosmeticKind,
    account: Uuid,
    cosmetic: Uuid,
    source: &str,
    reason: &str,
    order_id: Option<Uuid>,
    code_id: Option<Uuid>,
) -> DbResult<bool> {
    let (table, column) = entitlement_table(kind);
    let owned: Option<String> = sqlx::query_scalar(&format!(
        "SELECT source FROM {table} WHERE account_id = $1 AND {column} = $2 FOR UPDATE"
    ))
    .bind(account)
    .bind(cosmetic)
    .fetch_optional(&mut *conn)
    .await?;
    match owned.as_deref() {
        // Held only through a subscriber reward (ADR 0050): it takes this source, so it is no
        // longer locked without a subscription. A refund puts it back (`take_back`).
        Some("subscriber") => {
            sqlx::query(&format!(
                "UPDATE {table} SET source = $3, reason = $4, order_id = $5, code_id = $6,
                        granted_at = now()
                  WHERE account_id = $1 AND {column} = $2"
            ))
            .bind(account)
            .bind(cosmetic)
            .bind(source)
            .bind(reason)
            .bind(order_id)
            .bind(code_id)
            .execute(&mut *conn)
            .await?;
            return Ok(true);
        }
        Some(_) => return Ok(false),
        None => {}
    }
    // A run can give the same cosmetic between the check above and this insert: the purchase
    // or the code still takes it over (ADR 0050), so it isn't left locked as `subscriber`.
    let done = sqlx::query(&format!(
        "INSERT INTO {table} (account_id, {column}, source, reason, order_id, code_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (account_id, {column}) DO UPDATE
            SET source = EXCLUDED.source, reason = EXCLUDED.reason,
                order_id = EXCLUDED.order_id, code_id = EXCLUDED.code_id, granted_at = now()
          WHERE {table}.source = 'subscriber'"
    ))
    .bind(account)
    .bind(cosmetic)
    .bind(source)
    .bind(reason)
    .bind(order_id)
    .bind(code_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Records that `order` covers a cosmetic of `account`, whether it made the entitlement or found
/// it owned already.
pub async fn link_order(
    conn: &mut PgConnection,
    order: Uuid,
    account: Uuid,
    kind: CosmeticKind,
    cosmetic: Uuid,
) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO shop_order_entitlements (order_id, account_id, kind, cosmetic_id)
         VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
    )
    .bind(order)
    .bind(account)
    .bind(kind.as_str())
    .bind(cosmetic)
    .execute(conn)
    .await?;
    Ok(())
}

/// Takes back what an order covers, and returns what was taken. A cosmetic stays when its
/// entitlement didn't come from a purchase (a staff grant, an event, a code), and when something
/// else gives it too: the entitlement is then that source's ([`crate::cosmetics::take_back`]).
/// Selections of what was taken are cleared. Entitlements are locked in a fixed order (badges,
/// then paints, by ID).
pub async fn revoke_order(
    conn: &mut PgConnection,
    order: Uuid,
) -> DbResult<Vec<(CosmeticKind, Uuid, Uuid)>> {
    revoke_links(conn, order, None).await
}

/// [`revoke_order`] for one line of a cart (ADR 0073): only the cosmetics of `line` that no other
/// line of the same order for the same recipient still covers (one not refunded), taken back from
/// that line's recipient only (ADR 0074), and the order stops covering them for that recipient.
pub async fn revoke_line(
    conn: &mut PgConnection,
    order: Uuid,
    line: &LineRow,
) -> DbResult<Vec<(CosmeticKind, Uuid, Uuid)>> {
    let Some(recipient) = line.recipient_id else {
        return Ok(Vec::new());
    };
    let others: Vec<(Vec<Uuid>, Vec<Uuid>)> = sqlx::query_as(
        "SELECT badge_ids, paint_ids FROM shop_order_lines
          WHERE order_id = $1 AND id <> $2 AND recipient_id = $3
            AND status NOT IN ('refunded', 'refund_requested')",
    )
    .bind(order)
    .bind(line.id)
    .bind(recipient)
    .fetch_all(&mut *conn)
    .await?;
    let still: std::collections::HashSet<(CosmeticKind, Uuid)> = others
        .iter()
        .flat_map(|(b, p)| {
            b.iter()
                .map(|id| (CosmeticKind::Badge, *id))
                .chain(p.iter().map(|id| (CosmeticKind::Paint, *id)))
        })
        .collect();
    let only: Vec<(CosmeticKind, Uuid)> = line
        .bundle()
        .into_iter()
        .filter(|c| !still.contains(c))
        .collect();
    if only.is_empty() {
        return Ok(Vec::new());
    }
    let out = revoke_links(conn, order, Some((recipient, &only))).await?;
    for (kind, cosmetic) in &only {
        sqlx::query(
            "DELETE FROM shop_order_entitlements
              WHERE order_id = $1 AND account_id = $2 AND kind = $3 AND cosmetic_id = $4",
        )
        .bind(order)
        .bind(recipient)
        .bind(kind.as_str())
        .bind(cosmetic)
        .execute(&mut *conn)
        .await?;
    }
    Ok(out)
}

/// Takes back what `order` covers: everything, or only the cosmetics in `only` of that account.
async fn revoke_links(
    conn: &mut PgConnection,
    order: Uuid,
    only: Option<(Uuid, &[(CosmeticKind, Uuid)])>,
) -> DbResult<Vec<(CosmeticKind, Uuid, Uuid)>> {
    let mut links: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT account_id, kind, cosmetic_id FROM shop_order_entitlements
          WHERE order_id = $1 ORDER BY kind, cosmetic_id, account_id",
    )
    .bind(order)
    .fetch_all(&mut *conn)
    .await?;
    if let Some((account, only)) = only {
        links.retain(|(a, kind, cosmetic)| {
            *a == account
                && only
                    .iter()
                    .any(|(k, c)| k.as_str() == kind.as_str() && c == cosmetic)
        });
    }
    let mut out = Vec::new();
    for (account, kind, cosmetic) in links {
        let kind = if kind == "badge" {
            CosmeticKind::Badge
        } else {
            CosmeticKind::Paint
        };
        let losing = crate::cosmetics::Losing::Order(order);
        if crate::cosmetics::take_back(conn, kind, account, cosmetic, losing)
            .await?
            .is_some_and(|taken| taken.now.is_none())
        {
            out.push((kind, account, cosmetic));
        }
    }
    Ok(out)
}

/// Of `bundle`, the cosmetics `account` owns.
pub async fn owned_of(
    conn: &mut PgConnection,
    account: Uuid,
    bundle: &Bundle,
) -> DbResult<Vec<(CosmeticKind, Uuid)>> {
    let mut out = Vec::new();
    for kind in [CosmeticKind::Badge, CosmeticKind::Paint] {
        let ids: Vec<Uuid> = bundle
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, id)| *id)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let (table, column) = entitlement_table(kind);
        let owned: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT {column} FROM {table} WHERE account_id = $1 AND {column} = ANY($2)"
        ))
        .bind(account)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
        out.extend(owned.into_iter().map(|id| (kind, id)));
    }
    Ok(out)
}

// Orders

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub account_id: Option<Uuid>,
    pub recipient_id: Option<Uuid>,
    pub item_id: Uuid,
    pub item_name: String,
    /// `pending`, `paid`, `refund_requested`, `refunded` or `failed`.
    pub status: String,
    pub amount_cents: i32,
    pub currency: String,
    /// `polar`, `stripe`, or `retired` for one that isn't used any more (ADR 0108).
    pub provider: String,
    pub provider_transaction_id: Option<String>,
    /// The item's Polar product when the checkout started.
    pub polar_product_id: Option<String>,
    /// Polar's order ID, once its payment arrived.
    pub provider_order_id: Option<String>,
    /// The currency the provider gave the transaction.
    pub provider_currency: Option<String>,
    pub paid_total_cents: Option<i64>,
    pub paid_currency: Option<String>,
    pub provider_adjustment_id: Option<String>,
    pub refund_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub paid_at: Option<DateTime<Utc>>,
    pub refunded_at: Option<DateTime<Utc>>,
    pub failed_at: Option<DateTime<Utc>>,
    /// The provider's hosted checkout link.
    pub checkout_url: Option<String>,
    /// Why a failed order failed (see [`failed`]).
    pub failed_reason: Option<String>,
    pub refund_requested_at: Option<DateTime<Utc>>,
    /// The provider rejected the refund after the cosmetics were taken back.
    pub refund_rejected_at: Option<DateTime<Utc>>,
    /// The item's badges and paints when the checkout started (`None` on older orders).
    pub badge_ids: Option<Vec<Uuid>>,
    pub paint_ids: Option<Vec<Uuid>>,
    /// Bought for another account, as decided at checkout.
    pub is_gift: bool,
    /// Its checkout can't be paid any more (replaced or expired).
    pub provider_canceled_at: Option<DateTime<Utc>>,
    /// Ending its checkout failed; a late payment is still taken.
    pub cancel_failed_at: Option<DateTime<Utc>>,
    /// A cart order (ADR 0073): what it sells is in its lines.
    pub is_cart: bool,
    /// Its `polar_product_id` was made for this order alone (carts, and one-item orders of items
    /// without a Polar product; ADR 0076): archived once the order is past checkout.
    pub polar_product_one_off: bool,
    /// Why a paid one-item order gave nothing ([`SOLD_OUT`]); a cart has it on its lines.
    pub unfulfilled_reason: Option<String>,
    /// The item's subscription days when the checkout started (ADR 0117); a cart has them on its
    /// lines.
    pub subscription_days: Option<i32>,
}

impl OrderRow {
    /// A completed payment is still taken for it: pending, or failed by us (replaced by a newer
    /// checkout, or expired) rather than cancelled at the provider.
    /// Once its checkout has ended there, a failed order takes nothing.
    pub fn takes_payment(&self) -> bool {
        self.status == "pending"
            || (self.status == "failed"
                && self.provider_canceled_at.is_none()
                && matches!(
                    self.failed_reason.as_deref(),
                    Some(failed::REPLACED | failed::EXPIRED)
                ))
    }

    /// What the order sells, as snapshotted at checkout; `None` for orders made before the
    /// snapshot existed.
    pub fn bundle(&self) -> Option<Vec<(CosmeticKind, Uuid)>> {
        if self.badge_ids.is_none() && self.paint_ids.is_none() {
            return None;
        }
        let badges = self
            .badge_ids
            .iter()
            .flatten()
            .map(|id| (CosmeticKind::Badge, *id));
        let paints = self
            .paint_ids
            .iter()
            .flatten()
            .map(|id| (CosmeticKind::Paint, *id));
        Some(badges.chain(paints).collect())
    }

    /// Paid, or paid and refunded: what a gift's recipient may see of it. Not one that gave
    /// nothing.
    pub fn shown_to_recipient(&self) -> bool {
        self.unfulfilled_reason.is_none()
            && matches!(
                self.status.as_str(),
                "paid" | "refund_requested" | "refunded"
            )
    }
}

/// Splits a bundle into its badge and paint IDs, in order.
pub fn split_bundle(bundle: &Bundle) -> (Vec<Uuid>, Vec<Uuid>) {
    let of = |k: CosmeticKind| -> Vec<Uuid> {
        bundle
            .iter()
            .filter(|(kind, _)| *kind == k)
            .map(|(_, id)| *id)
            .collect()
    };
    (of(CosmeticKind::Badge), of(CosmeticKind::Paint))
}

/// Why a failed order failed.
pub mod failed {
    /// Its checkout ended unpaid at the provider.
    pub const CANCELED: &str = "canceled";
    /// The provider didn't make the checkout.
    pub const PROVIDER_ERROR: &str = "provider_error";
    /// The provider made the checkout, and saving its ID failed (the audit row holds it).
    pub const TRANSACTION_NOT_SAVED: &str = "transaction_not_saved";
    /// A newer checkout of the same buyer, item and recipient took its place.
    pub const REPLACED: &str = "replaced";
    /// Not paid within 24 hours.
    pub const EXPIRED: &str = "expired";
}

const ORDER: &str = "id, account_id, recipient_id, item_id, item_name, status, amount_cents, \
                     currency, provider, provider_transaction_id, polar_product_id, \
                     provider_order_id, provider_currency, paid_total_cents, \
                     paid_currency, provider_adjustment_id, refund_reason, created_at, \
                     updated_at, paid_at, refunded_at, failed_at, checkout_url, failed_reason, \
                     refund_requested_at, refund_rejected_at, badge_ids, paint_ids, is_gift, \
                     provider_canceled_at, cancel_failed_at, is_cart, \
                     polar_product_one_off, unfulfilled_reason, subscription_days";

/// A pending order for `item`, at its current price and with its current cosmetics (`bundle`,
/// read under the item's lock). `PendingOrder` when the buyer has a pending order for it (for the
/// same recipient) already.
pub async fn create_order(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    item: &ItemRow,
    bundle: &Bundle,
) -> DbResult<OrderRow> {
    create_order_with(conn, buyer, recipient, item, bundle, "polar").await
}

/// [`create_order`] for the payment provider (`polar` or `stripe`) the checkout goes to.
pub async fn create_order_with(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    item: &ItemRow,
    bundle: &Bundle,
    provider: &str,
) -> DbResult<OrderRow> {
    let (badges, paints) = split_bundle(bundle);
    sqlx::query_as(&format!(
        "INSERT INTO shop_orders (id, account_id, recipient_id, item_id, item_name, amount_cents, currency,
                                  badge_ids, paint_ids, is_gift,
                                  provider, polar_product_id, subscription_days)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $2 <> $3, $10, $11, $12)
         RETURNING {ORDER}"
    ))
    .bind(new_id())
    .bind(buyer)
    .bind(recipient)
    .bind(item.id)
    .bind(&item.name)
    .bind(item.price_cents)
    .bind(&item.currency)
    .bind(&badges)
    .bind(&paints)
    .bind(provider)
    .bind(&item.polar_product_id)
    .bind(item.subscription_days)
    .fetch_one(conn)
    .await
    .map_err(|err| match err.as_database_error() {
        Some(db) if db.is_unique_violation() => DbError::PendingOrder,
        _ => err.into(),
    })
}

/// The buyer's pending order for an item and recipient, locked.
pub async fn lock_pending(
    conn: &mut PgConnection,
    buyer: Uuid,
    item: Uuid,
    recipient: Uuid,
) -> DbResult<Option<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders
          WHERE account_id = $1 AND item_id = $2 AND recipient_id = $3 AND status = 'pending'
            AND NOT is_cart
          FOR UPDATE"
    ))
    .bind(buyer)
    .bind(item)
    .bind(recipient)
    .fetch_optional(conn)
    .await?)
}

pub async fn set_transaction(
    conn: &mut PgConnection,
    id: Uuid,
    transaction_id: &str,
    currency: Option<&str>,
    checkout_url: Option<&str>,
) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET provider_transaction_id = $2, provider_currency = $3,
                checkout_url = $4, updated_at = now()
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(transaction_id)
    .bind(currency)
    .bind(checkout_url)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

pub async fn get_order(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<OrderRow>> {
    Ok(
        sqlx::query_as(&format!("SELECT {ORDER} FROM shop_orders WHERE id = $1"))
            .bind(id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Locks an order for a status change.
pub async fn lock_order(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Locks the order of a provider's transaction (its checkout there).
pub async fn lock_order_by_transaction(
    conn: &mut PgConnection,
    transaction_id: &str,
) -> DbResult<Option<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders WHERE provider_transaction_id = $1 FOR UPDATE"
    ))
    .bind(transaction_id)
    .fetch_optional(conn)
    .await?)
}

/// Locks the Polar order a payment or refund names.
pub async fn lock_order_by_provider_order(
    conn: &mut PgConnection,
    provider_order_id: &str,
) -> DbResult<Option<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders WHERE provider_order_id = $1 FOR UPDATE"
    ))
    .bind(provider_order_id)
    .fetch_optional(conn)
    .await?)
}

/// Keeps Polar's order ID on the order its payment fulfilled.
pub async fn set_provider_order(
    conn: &mut PgConnection,
    id: Uuid,
    provider_order_id: &str,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_orders SET provider_order_id = $2, updated_at = now()
          WHERE id = $1 AND provider_order_id IS NULL",
    )
    .bind(id)
    .bind(provider_order_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn mark_paid(
    conn: &mut PgConnection,
    id: Uuid,
    paid_total_cents: Option<i64>,
    paid_currency: Option<&str>,
) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'paid', paid_at = now(), updated_at = now(),
                paid_total_cents = $2, paid_currency = $3
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(paid_total_cents)
    .bind(paid_currency)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// A paid one-item order gave nothing: its item had [`SOLD_OUT`].
pub async fn mark_sold_out(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_orders SET unfulfilled_reason = 'sold_out', updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// A refund is under way: the provider is asked next, outside the order's lock.
pub async fn mark_refund_requested(
    conn: &mut PgConnection,
    id: Uuid,
    reason: &str,
) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'refund_requested', refund_requested_at = now(),
                refund_reason = $2, updated_at = now()
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(reason)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// The provider didn't take a requested refund: the order is paid again.
pub async fn cancel_refund_request(conn: &mut PgConnection, id: Uuid) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'paid', refund_requested_at = NULL, refund_reason = NULL,
                updated_at = now()
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// The provider rejected the refund of an order whose cosmetics were taken back already.
pub async fn mark_refund_rejected(
    conn: &mut PgConnection,
    id: Uuid,
    adjustment_id: Option<&str>,
) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET refund_rejected_at = now(),
                provider_adjustment_id = coalesce($2, provider_adjustment_id), updated_at = now()
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(adjustment_id)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// Stores the adjustment of a refund the provider took, on an order its webhook refunded already.
pub async fn set_adjustment(
    conn: &mut PgConnection,
    id: Uuid,
    adjustment_id: &str,
) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET provider_adjustment_id = $2, updated_at = now()
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(adjustment_id)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

pub async fn mark_refunded(
    conn: &mut PgConnection,
    id: Uuid,
    reason: Option<&str>,
    adjustment_id: Option<&str>,
) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'refunded', refunded_at = now(), updated_at = now(),
                refund_reason = $2, provider_adjustment_id = coalesce($3, provider_adjustment_id)
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(reason)
    .bind(adjustment_id)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// Fails an order, saying why (see [`failed`]).
pub async fn mark_failed(conn: &mut PgConnection, id: Uuid, reason: &str) -> DbResult<OrderRow> {
    sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'failed', failed_at = now(), failed_reason = $2,
                updated_at = now()
         WHERE id = $1 RETURNING {ORDER}"
    ))
    .bind(id)
    .bind(reason)
    .fetch_optional(conn)
    .await?
    .ok_or(DbError::NotFound)
}

/// Fails pending orders made before `before` (reason `expired`; a late payment is still taken),
/// at most `limit` at a time, and returns them.
pub async fn expire_pending(
    conn: &mut PgConnection,
    before: DateTime<Utc>,
    limit: i64,
) -> DbResult<Vec<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'failed', failed_at = now(), failed_reason = 'expired',
                updated_at = now()
          WHERE id IN (SELECT id FROM shop_orders
                        WHERE status = 'pending' AND created_at < $1
                        ORDER BY id LIMIT $2 FOR UPDATE SKIP LOCKED)
          RETURNING {ORDER}"
    ))
    .bind(before)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The checkout of a replaced or expired order has ended at the provider.
pub async fn mark_canceled(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE shop_orders SET provider_canceled_at = now(), updated_at = now()
          WHERE id = $1 AND status = 'failed' AND provider_canceled_at IS NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Ending the checkout of a replaced or expired order failed: it isn't tried
/// again, and a late payment is still taken.
pub async fn mark_cancel_failed(conn: &mut PgConnection, id: Uuid) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE shop_orders SET cancel_failed_at = now(), updated_at = now()
          WHERE id = $1 AND provider_canceled_at IS NULL AND cancel_failed_at IS NULL",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Claims the paid orders with a refund of something [`SOLD_OUT`] still to send, at most `limit`:
/// ones last tried two minutes ago or more, and later, as they get older, up to an hour ago. The
/// claim counts as a try, so two instances never send the same refund at once.
pub async fn claim_sold_out_refunds(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE shop_orders SET updated_at = now()
          WHERE id IN (
                SELECT o.id FROM shop_orders o
                 WHERE o.id IN (SELECT id FROM shop_orders
                                 WHERE status = 'refund_requested' AND unfulfilled_reason = 'sold_out'
                                UNION
                                SELECT order_id FROM shop_order_lines
                                 WHERE status = 'refund_requested' AND unfulfilled_reason = 'sold_out')
                   AND o.status IN ('paid', 'refund_requested')
                   AND o.updated_at < now() - least(interval '1 hour',
                         greatest(interval '2 minutes', (now() - coalesce(o.paid_at, o.created_at)) / 4))
                 ORDER BY o.id LIMIT $1 FOR UPDATE SKIP LOCKED)
          RETURNING id",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Staff refunds stuck as requested since before `before` (the api stopped between asking
/// the provider and finishing) are paid again, at most `limit` at a time, and returned. A refund it
/// took still lands through its webhook. Refunds of what had [`SOLD_OUT`] are sent again instead
/// ([`claim_sold_out_refunds`]).
pub async fn revert_refund_requests(
    conn: &mut PgConnection,
    before: DateTime<Utc>,
    limit: i64,
) -> DbResult<Vec<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE shop_orders SET status = 'paid', refund_requested_at = NULL,
                refund_reason = NULL, updated_at = now()
          WHERE id IN (SELECT id FROM shop_orders
                        WHERE status = 'refund_requested' AND refund_requested_at < $1
                          AND unfulfilled_reason IS DISTINCT FROM 'sold_out'
                        ORDER BY id LIMIT $2 FOR UPDATE SKIP LOCKED)
          RETURNING {ORDER}"
    ))
    .bind(before)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Narrows `orders`. Empty fields match everything.
#[derive(Clone, Debug, Default)]
pub struct OrderFilter<'a> {
    /// Orders this account bought or received, a cart line included (staff view).
    pub account: Option<Uuid>,
    /// Orders as this account may see them: every order it bought, and gifts to it once paid
    /// (paid, refund in flight, refunded), a cart with a gift line for it included.
    pub party: Option<Uuid>,
    /// `paid` also matches orders with a refund in flight.
    pub status: Option<&'a str>,
    pub item: Option<Uuid>,
}

/// Orders newest first, with the total.
pub async fn orders(
    conn: &mut PgConnection,
    filter: &OrderFilter<'_>,
    limit: i64,
    offset: i64,
) -> DbResult<(Vec<OrderRow>, i64)> {
    let filter_sql = "($1::uuid IS NULL OR account_id = $1 OR recipient_id = $1
                       OR EXISTS (SELECT 1 FROM shop_order_lines l
                                   WHERE l.order_id = shop_orders.id AND l.recipient_id = $1))
                      AND ($2::text IS NULL OR status = $2
                           OR ($2 = 'paid' AND status = 'refund_requested'))
                      AND ($3::uuid IS NULL OR item_id = $3
                           OR EXISTS (SELECT 1 FROM shop_order_lines l
                                       WHERE l.order_id = shop_orders.id AND l.item_id = $3))
                      AND ($4::uuid IS NULL OR account_id = $4
                           OR ((recipient_id = $4
                                OR EXISTS (SELECT 1 FROM shop_order_lines l
                                            WHERE l.order_id = shop_orders.id
                                              AND l.recipient_id = $4 AND l.is_gift
                                              AND l.unfulfilled_reason IS NULL))
                               AND unfulfilled_reason IS NULL
                               AND status IN ('paid', 'refund_requested', 'refunded')))";
    let rows = sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders WHERE {filter_sql} ORDER BY id DESC LIMIT $5 OFFSET $6"
    ))
    .bind(filter.account)
    .bind(filter.status)
    .bind(filter.item)
    .bind(filter.party)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM shop_orders WHERE {filter_sql}"
    ))
    .bind(filter.account)
    .bind(filter.status)
    .bind(filter.item)
    .bind(filter.party)
    .fetch_one(conn)
    .await?;
    Ok((rows, total))
}

/// The buyers with the most orders that pass `status` and `item` (as [`orders`] reads them),
/// most first, then the newest order. Gifts count for the buyer.
pub async fn top_buyers(
    conn: &mut PgConnection,
    status: Option<&str>,
    item: Option<Uuid>,
    limit: i64,
) -> DbResult<Vec<crate::audit::PersonCount>> {
    Ok(sqlx::query_as(
        "SELECT o.account_id, count(*) AS count FROM shop_orders o
         JOIN accounts x ON x.id = o.account_id AND x.deleted_at IS NULL
         WHERE ($1::text IS NULL OR o.status = $1
                OR ($1 = 'paid' AND o.status = 'refund_requested'))
           AND ($2::uuid IS NULL OR o.item_id = $2)
         GROUP BY o.account_id
         ORDER BY count(*) DESC, max(o.created_at) DESC, o.account_id
         LIMIT $3",
    )
    .bind(status)
    .bind(item)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

// Cart orders (ADR 0073)

/// The most items one cart order holds.
pub const CART_MAX: usize = 25;

/// One item of a cart order.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct LineRow {
    pub id: Uuid,
    pub order_id: Uuid,
    pub position: i16,
    pub item_id: Uuid,
    pub item_name: String,
    pub amount_cents: i32,
    pub badge_ids: Vec<Uuid>,
    pub paint_ids: Vec<Uuid>,
    /// `pending`, `granted`, `unfulfilled`, `refund_requested` or `refunded`.
    pub status: String,
    pub unfulfilled_reason: Option<String>,
    pub refund_reason: Option<String>,
    pub refund_requested_at: Option<DateTime<Utc>>,
    pub refunded_at: Option<DateTime<Utc>>,
    pub provider_refund_id: Option<String>,
    pub refund_rejected_at: Option<DateTime<Utc>>,
    /// What was asked back for it, in the amounts the provider refunds in. `None` without a refund,
    /// and for one from before this was kept.
    pub refund_amount_cents: Option<i64>,
    /// Who gets the line's cosmetics (ADR 0074): the buyer, or the account it is a gift for.
    /// `None` only if that account's row were deleted.
    pub recipient_id: Option<Uuid>,
    /// Bought for another account, as decided at checkout.
    pub is_gift: bool,
    /// The item's subscription days when the checkout started (ADR 0117).
    pub subscription_days: Option<i32>,
}

impl LineRow {
    /// Whether `account` got it as a gift, and so may see it. Not one that gave nothing.
    pub fn shown_to(&self, account: Uuid) -> bool {
        self.is_gift && self.recipient_id == Some(account) && self.unfulfilled_reason.is_none()
    }

    /// What the line sells, as snapshotted at checkout.
    pub fn bundle(&self) -> Vec<(CosmeticKind, Uuid)> {
        self.badge_ids
            .iter()
            .map(|id| (CosmeticKind::Badge, *id))
            .chain(self.paint_ids.iter().map(|id| (CosmeticKind::Paint, *id)))
            .collect()
    }
}

const LINE: &str = "id, order_id, position, item_id, item_name, amount_cents, badge_ids, paint_ids, \
                    status, unfulfilled_reason, refund_reason, refund_requested_at, refunded_at, \
                    provider_refund_id, refund_rejected_at, refund_amount_cents, recipient_id, \
                    is_gift, subscription_days";

/// One item of a cart, read under its lock with its cosmetics.
#[derive(Clone, Debug)]
pub struct CartItem<'a> {
    pub item: &'a ItemRow,
    pub bundle: &'a Bundle,
    /// Who gets it: the buyer, or the account it is a gift for (ADR 0074).
    pub recipient: Uuid,
}

/// A pending cart order for `buyer`, through Polar: one line per item and recipient in the order
/// given (a line for another account is a gift), at each item's current price, with the total as
/// the order's amount. The order itself is the buyer's (`recipient_id` is the buyer). `name` is
/// the order's summary (`item_name`). `PendingOrder` when the buyer has a pending cart already.
pub async fn create_cart_order(
    conn: &mut PgConnection,
    buyer: Uuid,
    items: &[CartItem<'_>],
    currency: &str,
    name: &str,
    provider: &str,
) -> DbResult<OrderRow> {
    let first = items.first().ok_or(DbError::NotFound)?;
    let total: i64 = items.iter().map(|c| i64::from(c.item.price_cents)).sum();
    let total = i32::try_from(total).map_err(|_| DbError::NotFound)?;
    let order: OrderRow = sqlx::query_as(&format!(
        "INSERT INTO shop_orders (id, account_id, recipient_id, item_id, item_name, amount_cents,
                                  currency, is_gift, provider, is_cart)
         VALUES ($1, $2, $2, $3, $4, $5, $6, false, $7, true)
         RETURNING {ORDER}"
    ))
    .bind(new_id())
    .bind(buyer)
    .bind(first.item.id)
    .bind(name)
    .bind(total)
    .bind(currency)
    .bind(provider)
    .fetch_one(&mut *conn)
    .await
    .map_err(|err| match err.as_database_error() {
        Some(db) if db.is_unique_violation() => DbError::PendingOrder,
        _ => err.into(),
    })?;
    for (position, c) in items.iter().enumerate() {
        let (badges, paints) = split_bundle(c.bundle);
        sqlx::query(
            "INSERT INTO shop_order_lines (id, order_id, position, item_id, item_name,
                                           amount_cents, badge_ids, paint_ids, recipient_id,
                                           is_gift, subscription_days)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(new_id())
        .bind(order.id)
        .bind(i16::try_from(position).unwrap_or(i16::MAX))
        .bind(c.item.id)
        .bind(&c.item.name)
        .bind(c.item.price_cents)
        .bind(&badges)
        .bind(&paints)
        .bind(c.recipient)
        .bind(c.recipient != buyer)
        .bind(c.item.subscription_days)
        .execute(&mut *conn)
        .await?;
    }
    Ok(order)
}

/// The buyer's pending cart order, locked.
pub async fn lock_pending_cart(conn: &mut PgConnection, buyer: Uuid) -> DbResult<Option<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders
          WHERE account_id = $1 AND is_cart AND status = 'pending' FOR UPDATE"
    ))
    .bind(buyer)
    .fetch_optional(conn)
    .await?)
}

/// The lines of each order, by position.
pub async fn lines_of(
    conn: &mut PgConnection,
    orders: &[Uuid],
) -> DbResult<HashMap<Uuid, Vec<LineRow>>> {
    let rows: Vec<LineRow> = sqlx::query_as(&format!(
        "SELECT {LINE} FROM shop_order_lines WHERE order_id = ANY($1) ORDER BY order_id, position"
    ))
    .bind(orders)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<Uuid, Vec<LineRow>> = HashMap::new();
    for row in rows {
        out.entry(row.order_id).or_default().push(row);
    }
    Ok(out)
}

/// The lines of one order, by position.
pub async fn order_lines(conn: &mut PgConnection, order: Uuid) -> DbResult<Vec<LineRow>> {
    Ok(lines_of(conn, &[order])
        .await?
        .remove(&order)
        .unwrap_or_default())
}

/// A line of `order`, locked.
pub async fn lock_line(
    conn: &mut PgConnection,
    order: Uuid,
    line: Uuid,
) -> DbResult<Option<LineRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {LINE} FROM shop_order_lines WHERE id = $1 AND order_id = $2 FOR UPDATE"
    ))
    .bind(line)
    .bind(order)
    .fetch_optional(conn)
    .await?)
}

/// The one-off Polar product made for this order alone: a cart's total (ADR 0073), or a
/// one-item order of an item without a Polar product (ADR 0076).
pub async fn set_one_off_product(conn: &mut PgConnection, id: Uuid, product: &str) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_orders SET polar_product_id = $2, polar_product_one_off = true, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(product)
    .execute(conn)
    .await?;
    Ok(())
}

/// Subscription days in the buyer's checkouts for `recipient` that may still be paid: started in
/// the last day, and not replaced or ended. For the ten-year limit (ADR 0117).
pub async fn pending_days_for(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT (coalesce(sum(CASE WHEN o.is_cart THEN 0 ELSE o.subscription_days END)
                          FILTER (WHERE o.recipient_id = $2), 0)
                 + coalesce(sum(l.days), 0))::bigint
           FROM shop_orders o
           LEFT JOIN LATERAL (SELECT sum(subscription_days) AS days FROM shop_order_lines
                               WHERE order_id = o.id AND recipient_id = $2) l ON o.is_cart
          WHERE o.account_id = $1 AND o.status = 'pending'
            AND o.created_at > now() - interval '1 day'",
    )
    .bind(buyer)
    .bind(recipient)
    .fetch_one(conn)
    .await?)
}

/// Settles a line at fulfilment: `granted`, or `unfulfilled` with why.
pub async fn settle_line(
    conn: &mut PgConnection,
    line: Uuid,
    unfulfilled: Option<&str>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_order_lines
            SET status = CASE WHEN $2::text IS NULL THEN 'granted' ELSE 'unfulfilled' END,
                unfulfilled_reason = $2
          WHERE id = $1 AND status = 'pending'",
    )
    .bind(line)
    .bind(unfulfilled)
    .execute(conn)
    .await?;
    Ok(())
}

/// A refund of `amount` for a line is under way: the provider is asked next, outside its lock. The
/// order counts as tried now, so the sweep ([`claim_sold_out_refunds`]) doesn't ask at the same time.
pub async fn mark_line_refund_requested(
    conn: &mut PgConnection,
    line: Uuid,
    reason: &str,
    amount: i64,
) -> DbResult<()> {
    sqlx::query(
        "WITH marked AS (
             UPDATE shop_order_lines
                SET status = 'refund_requested', refund_requested_at = now(), refund_reason = $2,
                    refund_amount_cents = $3
              WHERE id = $1
              RETURNING order_id)
         UPDATE shop_orders SET updated_at = now() WHERE id IN (SELECT order_id FROM marked)",
    )
    .bind(line)
    .bind(reason)
    .bind(amount)
    .execute(conn)
    .await?;
    Ok(())
}

/// Whether the order was changed or claimed by [`claim_sold_out_refunds`] in the last two minutes,
/// the shortest time between two of its tries.
pub async fn just_touched(conn: &mut PgConnection, order: Uuid) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT updated_at > now() - interval '2 minutes' FROM shop_orders WHERE id = $1",
    )
    .bind(order)
    .fetch_optional(conn)
    .await?
    .unwrap_or(false))
}

/// Polar didn't take a requested line refund: the line is as it was (`granted`, or
/// `unfulfilled` when it has a reason).
pub async fn cancel_line_refund_request(conn: &mut PgConnection, line: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_order_lines
            SET status = CASE WHEN unfulfilled_reason IS NULL THEN 'granted' ELSE 'unfulfilled' END,
                refund_requested_at = NULL, refund_reason = NULL, refund_amount_cents = NULL
          WHERE id = $1 AND status = 'refund_requested'",
    )
    .bind(line)
    .execute(conn)
    .await?;
    Ok(())
}

/// A line was refunded (by staff, through Polar's refund `refund_id` when there is one).
pub async fn mark_line_refunded(
    conn: &mut PgConnection,
    line: Uuid,
    reason: Option<&str>,
    refund_id: Option<&str>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_order_lines
            SET status = 'refunded', refunded_at = now(),
                refund_reason = coalesce($2, refund_reason),
                provider_refund_id = coalesce($3, provider_refund_id)
          WHERE id = $1",
    )
    .bind(line)
    .bind(reason)
    .bind(refund_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The whole order was refunded: every line not refunded yet is too.
pub async fn mark_lines_refunded(conn: &mut PgConnection, order: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_order_lines SET status = 'refunded', refunded_at = now()
          WHERE order_id = $1 AND status <> 'refunded'",
    )
    .bind(order)
    .execute(conn)
    .await?;
    Ok(())
}

/// Polar reports a line's refund failed or was canceled after its cosmetics were taken back:
/// flagged for staff. False when no line has that refund.
pub async fn mark_line_refund_rejected(conn: &mut PgConnection, refund_id: &str) -> DbResult<bool> {
    let done = sqlx::query(
        "UPDATE shop_order_lines SET refund_rejected_at = now()
          WHERE provider_refund_id = $1 AND refund_rejected_at IS NULL",
    )
    .bind(refund_id)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Orders past checkout whose one-off Polar product (a cart's, or a one-item order's; ADR 0076)
/// isn't archived yet, oldest first.
pub async fn to_archive(conn: &mut PgConnection, limit: i64) -> DbResult<Vec<OrderRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ORDER} FROM shop_orders
          WHERE (is_cart OR polar_product_one_off) AND polar_product_id IS NOT NULL
            AND polar_product_archived_at IS NULL
            AND status <> 'pending'
          ORDER BY id LIMIT $1"
    ))
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// The order's one-off Polar product was archived (or Polar says it can't be).
pub async fn mark_archived(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE shop_orders SET polar_product_archived_at = now(), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

// Webhook events

/// Records a webhook event as handled. False when it was handled before.
pub async fn record_event(
    conn: &mut PgConnection,
    event_id: &str,
    event_type: &str,
) -> DbResult<bool> {
    let done = sqlx::query(
        "INSERT INTO payment_events (event_id, event_type) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(event_id)
    .bind(event_type)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Forgets handled webhook events received before `before` (the providers stop redelivering long
/// before then).
pub async fn delete_events_before(conn: &mut PgConnection, before: DateTime<Utc>) -> DbResult<u64> {
    let done = sqlx::query("DELETE FROM payment_events WHERE received_at < $1")
        .bind(before)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(visible: bool) -> ItemRow {
        let now = Utc::now();
        ItemRow {
            id: new_id(),
            name: "x".into(),
            description: String::new(),
            price_cents: 100,
            currency: "EUR".into(),
            polar_product_id: None,
            active_from: None,
            active_to: None,
            stock_limit: None,
            visible,
            sort_order: 0,
            subscription_days: None,
            created_by: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        }
    }

    #[test]
    fn sale_windows() {
        let now = Utc::now();
        let hour = chrono::Duration::hours(1);
        assert!(item(true).on_sale(now));
        assert!(!item(false).on_sale(now));
        let mut later = item(true);
        later.active_from = Some(now + hour);
        assert!(!later.on_sale(now));
        let mut over = item(true);
        over.active_to = Some(now);
        assert!(!over.on_sale(now));
        let mut gone = item(true);
        gone.deleted_at = Some(now);
        assert!(!gone.on_sale(now));
    }
}
