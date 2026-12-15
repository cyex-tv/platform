//! The shop cart (ADR 0073): several items bought for yourself and paid at once.
//!
//! Polar sells one product per checkout, so a cart's checkout makes a one-off private Polar
//! product priced at the cart's total (in the cart's currency), and a checkout of it tagged with
//! our order. The order is one `shop_orders` row (`is_cart`) with a line per item
//! (`shop_order_lines`), each at its price and with its cosmetics as they were at checkout.
//! Polar's `order.paid` gives every line once (the same checks as a one-item order: our checkout,
//! our product, the order's currency, at least its total); a line that can't give anything is
//! marked `unfulfilled` for staff to refund. Staff refund a whole cart (`refundOrder`) or one
//! line (`refundOrderLine`, a Polar refund of that line's price; only its cosmetics are taken
//! back). The worker archives the one-off product once the order is past checkout.

use std::collections::HashSet;

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics as cdb;
use cyex_tv_db::shop::{self as db, CART_MAX, CartItem, ItemRow, LineRow, OrderRow};
use cyex_tv_db::{DbError, accounts, ids};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{Checkout, CosmeticKind, Order};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::{
    Paid, REFUND_RETRY_MINUTES, Reuse, STARTING_SECS, Viewer, checkout_of, checkout_unavailable,
    existing, finish_checkout, keep_provider_order, limited, notify_cosmetics, one_order,
    order_json, polar_checkout, polar_refund_error, polar_refused, refund_reason,
    staff_rate_limited,
};
use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::state::AppState;

/// The item IDs of a cart, checked: 1 to [`CART_MAX`], each once, in the order given.
pub fn cart_ids(raw: &[String]) -> ApiResult<Vec<Uuid>> {
    if raw.is_empty() {
        return Err(bad("cart_empty", "Your cart is empty."));
    }
    if raw.len() > CART_MAX {
        return Err(bad(
            "cart_too_large",
            format!("A cart holds at most {CART_MAX} items."),
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(raw.len());
    for id in raw {
        let id = parse_id(id.trim())?;
        if !seen.insert(id) {
            return Err(bad(
                "cart_duplicate",
                "An item is in the cart more than once.",
            ));
        }
        out.push(id);
    }
    Ok(out)
}

/// What a cart order is called in lists: its first item, and how many more.
pub fn cart_name(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first, rest @ ..] => format!("{first} + {} more", rest.len()),
    }
}

/// What a cart's Polar product is called: our order, shortly.
fn product_name(order: Uuid) -> String {
    let text = ids::to_text(order);
    let short: String = text
        .chars()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("cyex.tv order {short}")
}

fn named(code: &'static str, item: &ItemRow, what: &str) -> ApiError {
    conflict(code, &format!("\u{201c}{}\u{201d} {what}", item.name))
}

/// Whether the buyer's pending cart sells exactly these items, at these prices, with these
/// cosmetics, through Polar.
fn same_cart(
    open: &OrderRow,
    lines: &[LineRow],
    items: &[(ItemRow, Vec<(CosmeticKind, Uuid)>)],
) -> bool {
    open.provider == PaymentProvider::Polar.as_str()
        && lines.len() == items.len()
        && lines.iter().zip(items).all(|(line, (item, bundle))| {
            let a: HashSet<_> = line.bundle().into_iter().collect();
            let b: HashSet<_> = bundle.iter().copied().collect();
            line.item_id == item.id && line.amount_cents == item.price_cents && a == b
        })
}

/// What to do with the buyer's pending cart: hand it out again while it holds and sells the same,
/// wait while another request is starting it, else replace it.
pub fn cart_reuse(
    open: &OrderRow,
    lines: &[LineRow],
    items: &[(ItemRow, Vec<(CosmeticKind, Uuid)>)],
    now: chrono::DateTime<Utc>,
) -> Reuse {
    let age = now - open.created_at;
    if open.provider_transaction_id.is_none() {
        return if age < chrono::Duration::seconds(STARTING_SECS) {
            Reuse::Busy
        } else {
            Reuse::Replace
        };
    }
    if same_cart(open, lines, items) && age < chrono::Duration::minutes(db::HOLD_MINUTES) {
        Reuse::Again
    } else {
        Reuse::Replace
    }
}

/// Starts paying for a cart of items for the caller (Polar only). Every item is read again under
/// its lock: on sale, with cosmetics, in stock, not owned (the "all cosmetics" flag owns
/// everything), adding something no earlier item of the cart gives, all in one currency. Prices
/// come from the items, never from the client. Makes a pending cart order with its lines, then a
/// one-off Polar product for the total and a checkout of it. Asking again for the same cart
/// within the hold hands out the same checkout; another cart replaces the pending one.
pub async fn start_cart_checkout(
    state: &AppState,
    caller: &Caller,
    item_ids: &[String],
) -> ApiResult<Checkout> {
    let wanted = cart_ids(item_ids)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let polar = state.polar.clone().filter(|p| p.checkout_ready());
    let Some(polar) = polar.filter(|_| state.payment_provider == PaymentProvider::Polar) else {
        return Err(checkout_unavailable());
    };
    let buyer = caller.account_id;
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;

    // Locked in ID order, so two carts sharing items can't deadlock.
    let mut sorted = wanted.clone();
    sorted.sort();
    let mut locked = std::collections::HashMap::new();
    for id in &sorted {
        let item = db::lock_item(&mut tx, *id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                conflict("item_unavailable", "An item in your cart no longer exists.")
            })?;
        locked.insert(*id, item);
    }
    let mut bundles = db::item_bundles(&mut tx, &sorted).await.map_err(db_error)?;
    let now = Utc::now();
    let mut items: Vec<(ItemRow, Vec<(CosmeticKind, Uuid)>)> = Vec::with_capacity(wanted.len());
    for id in &wanted {
        let item = locked.remove(id).ok_or_else(ApiError::internal)?;
        let bundle = bundles.remove(id).unwrap_or_default();
        if !item.on_sale(now) || bundle.is_empty() {
            return Err(named(
                "item_unavailable",
                &item,
                "isn't available any more.",
            ));
        }
        items.push((item, bundle));
    }
    let currency = items[0].0.currency.clone();
    if items.iter().any(|(i, _)| i.currency != currency) {
        return Err(bad(
            "cart_mixed_currency",
            "Items in another currency can't be paid together. Check them out separately.",
        ));
    }

    // Owned: the same rule as the items' `owned` flag, and each item has to add something the
    // items before it in the cart don't.
    if cdb::all_cosmetics(&mut tx, buyer)
        .await
        .map_err(db_error)?
        .is_some()
    {
        return Err(conflict(
            "already_owned",
            "You already own every cosmetic in the shop.",
        ));
    }
    let mut have: HashSet<(CosmeticKind, Uuid)> = HashSet::new();
    for (_, bundle) in &items {
        have.extend(
            db::owned_of(&mut tx, buyer, bundle)
                .await
                .map_err(db_error)?,
        );
    }
    for (item, bundle) in &items {
        if bundle.iter().all(|c| have.contains(c)) {
            return Err(named(
                "already_owned",
                item,
                "is yours already. Remove it from your cart.",
            ));
        }
        have.extend(bundle.iter().copied());
    }

    let mut replaced = false;
    if let Some(open) = db::lock_pending_cart(&mut tx, buyer)
        .await
        .map_err(db_error)?
    {
        let lines = db::order_lines(&mut tx, open.id).await.map_err(db_error)?;
        match cart_reuse(&open, &lines, &items, now) {
            Reuse::Again => {
                let out = checkout_of(state, &mut tx, &open).await?;
                tx.commit().await.map_err(sqlx_error)?;
                return Ok(out);
            }
            Reuse::Busy => return Err(db_error(DbError::PendingOrder)),
            Reuse::Replace => {
                db::mark_failed(&mut tx, open.id, db::failed::REPLACED)
                    .await
                    .map_err(db_error)?;
                record_audit(
                    &mut tx,
                    Some(buyer),
                    Audit::new("shop.order_replaced", "shop_order", &ids::to_text(open.id)).change(
                        Some(order_json(&open)),
                        Some(json!({ "status": "failed", "reason": db::failed::REPLACED })),
                    ),
                )
                .await?;
                replaced = true;
            }
        }
    }
    // Stock, after the replaced cart let go of what it held.
    let limited_ids: Vec<Uuid> = items
        .iter()
        .filter(|(i, _)| i.stock_limit.is_some())
        .map(|(i, _)| i.id)
        .collect();
    if !limited_ids.is_empty() {
        let taken = db::taken(&mut tx, &limited_ids).await.map_err(db_error)?;
        for (item, _) in &items {
            if let Some(limit) = item.stock_limit
                && taken.get(&item.id).copied().unwrap_or(0) >= i64::from(limit)
            {
                return Err(named("sold_out", item, "is sold out."));
            }
        }
    }
    let names: Vec<&str> = items.iter().map(|(i, _)| i.name.as_str()).collect();
    let cart: Vec<CartItem<'_>> = items
        .iter()
        .map(|(item, bundle)| CartItem { item, bundle })
        .collect();
    let order = db::create_cart_order(
        &mut tx,
        buyer,
        &cart,
        &currency,
        &cart_name(&names),
        PaymentProvider::Polar.as_str(),
    )
    .await
    .map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(buyer),
        Audit::new("shop.cart_started", "shop_order", &ids::to_text(order.id)).change(
            None,
            Some(json!({
                "items": items.iter().map(|(i, _)| ids::to_text(i.id)).collect::<Vec<_>>(),
                "amount_cents": order.amount_cents,
                "currency": order.currency,
                "replaced": replaced,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    // Polar, without holding any lock: the one-off product for the total, then its checkout.
    let order_text = ids::to_text(order.id);
    let description = names.join(", ");
    let made = match polar
        .create_cart_product(
            &product_name(order.id),
            &description,
            i64::from(order.amount_cents),
            &order.currency,
            &order_text,
        )
        .await
    {
        Ok(product) => {
            db::set_cart_product(&mut conn, order.id, &product)
                .await
                .map_err(db_error)?;
            let mut with_product = order.clone();
            with_product.polar_product_id = Some(product.clone());
            polar_checkout(state, &polar, &product, &with_product, buyer).await
        }
        Err(e) => Err(format!("polar product: {e}")),
    };
    finish_checkout(state, conn, &order, made).await
}

/// `order.paid` for a cart (found and checked like a one-item order): every line gives what it
/// sold that still exists and the buyer doesn't own (`granted`), or nothing (`unfulfilled`, with
/// why, audited `shop.order_line_unfulfilled` for staff to refund). Runs once per order: a paid
/// order takes no payment again.
pub(super) async fn settle_cart(
    conn: &mut PgConnection,
    order: OrderRow,
    paid: Paid,
) -> ApiResult<()> {
    let lines = db::order_lines(conn, order.id).await.map_err(db_error)?;
    let recipient = match order.recipient_id {
        Some(r) => accounts::get(conn, r)
            .await
            .map_err(db_error)?
            .filter(|a| a.deleted_at.is_none())
            .map(|a| a.id),
        None => None,
    };
    let reason = format!("Order {}", ids::to_text(order.id));
    let mut outcome = Vec::new();
    let mut unfulfilled = Vec::new();
    for line in lines.iter().filter(|l| l.status == "pending") {
        let bundle = existing(conn, &line.bundle()).await?;
        let mut granted = Vec::new();
        let why = match recipient {
            None if order.recipient_id.is_none() => Some("recipient_gone"),
            None => Some("recipient_deleted"),
            Some(_) if bundle.is_empty() => Some("item_empty"),
            Some(r) => {
                for (kind, cosmetic) in &bundle {
                    db::link_order(conn, order.id, r, *kind, *cosmetic)
                        .await
                        .map_err(db_error)?;
                    if db::grant_from(
                        conn,
                        *kind,
                        r,
                        *cosmetic,
                        "purchase",
                        &reason,
                        Some(order.id),
                        None,
                    )
                    .await
                    .map_err(db_error)?
                    {
                        granted.push((*kind, *cosmetic));
                    }
                }
                if granted.is_empty() {
                    Some("owned_already")
                } else {
                    notify_cosmetics(
                        conn,
                        r,
                        "cosmetic.granted",
                        &granted,
                        "purchase",
                        &format!("Bought {}", line.item_name),
                        Some(order.id),
                    )
                    .await?;
                    None
                }
            }
        };
        db::settle_line(conn, line.id, why)
            .await
            .map_err(db_error)?;
        if let Some(why) = why {
            unfulfilled.push((line, why));
        }
        outcome.push(json!({
            "line_id": ids::to_text(line.id),
            "item_id": ids::to_text(line.item_id),
            "unfulfilled": why,
            "granted": granted
                .iter()
                .map(|(k, c)| json!({ "kind": k.as_str(), "cosmetic_id": ids::to_text(*c) }))
                .collect::<Vec<_>>(),
        }));
    }
    let row = db::mark_paid(conn, order.id, paid.total, paid.currency.as_deref())
        .await
        .map_err(db_error)?;
    keep_provider_order(conn, &row, &paid).await?;
    record_audit(
        conn,
        None,
        Audit::new("shop.order_paid", "shop_order", &ids::to_text(order.id)).change(
            Some(order_json(&order)),
            Some(json!({
                "status": row.status,
                "paid_total_cents": paid.total,
                "paid_currency": paid.currency,
                "lines": outcome,
            })),
        ),
    )
    .await?;
    for (line, why) in unfulfilled {
        tracing::warn!(order = %ids::to_text(order.id), line = %ids::to_text(line.id), why, "a cart line gave nothing; staff refund it");
        record_audit(
            conn,
            None,
            Audit::new(
                "shop.order_line_unfulfilled",
                "shop_order",
                &ids::to_text(order.id),
            )
            .change(
                None,
                Some(json!({
                    "line_id": ids::to_text(line.id),
                    "item_id": ids::to_text(line.item_id),
                    "amount_cents": line.amount_cents,
                    "reason": why,
                    "provider_transaction_id": paid.reference,
                })),
            ),
        )
        .await?;
    }
    // A payment after its hold ran out is still taken, even when that sells one too many.
    for line in &lines {
        if let Some(item) = db::get_item(conn, line.item_id).await.map_err(db_error)?
            && let Some(limit) = item.stock_limit
        {
            let sold = db::sold(conn, item.id).await.map_err(db_error)?;
            if sold > i64::from(limit) {
                record_audit(
                    conn,
                    None,
                    Audit::new("shop.order_oversold", "shop_order", &ids::to_text(order.id))
                        .change(
                            None,
                            Some(json!({
                                "item_id": ids::to_text(item.id),
                                "stock_limit": limit,
                                "sold": sold,
                            })),
                        ),
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// Refunds one line of a paid cart order (needs `shop.refund`): asks Polar to refund that line's
/// price (before tax; Polar adds its tax share), without holding a lock, then takes back only the
/// cosmetics of that line no other line of the order (nor another order, code or grant) covers.
/// When every line is refunded, so is the order.
pub async fn refund_order_line(
    state: &AppState,
    caller: &Caller,
    order_id: &str,
    line_id: &str,
    reason: &str,
) -> ApiResult<Order> {
    let id = parse_id(order_id)?;
    let line_id = parse_id(line_id)?;
    let why = refund_reason(reason)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::SHOP_REFUND]).await?;
    staff_rate_limited(state, caller)?;

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let order = db::lock_order(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if !order.is_cart {
        return Err(not_found());
    }
    match order.status.as_str() {
        "paid" => {}
        "refund_requested" => {
            return Err(conflict(
                "refund_in_progress",
                "A refund of this order is under way already.",
            ));
        }
        "refunded" => {
            return Err(conflict(
                "already_refunded",
                "This order was refunded already.",
            ));
        }
        _ => {
            return Err(conflict(
                "not_refundable",
                "Only paid orders can be refunded.",
            ));
        }
    }
    let line = db::lock_line(&mut tx, id, line_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let stuck = line
        .refund_requested_at
        .is_some_and(|t| Utc::now() - t >= chrono::Duration::minutes(REFUND_RETRY_MINUTES));
    match line.status.as_str() {
        "granted" | "unfulfilled" => {}
        "refund_requested" if stuck => {}
        "refund_requested" => {
            return Err(conflict(
                "refund_in_progress",
                "A refund of this item is under way already.",
            ));
        }
        "refunded" => {
            return Err(conflict(
                "already_refunded",
                "This item was refunded already.",
            ));
        }
        _ => {
            return Err(conflict(
                "not_refundable",
                "Only paid items can be refunded.",
            ));
        }
    }
    let polar = state.polar.clone().filter(|p| p.checkout_ready());
    let (Some(polar), Some(polar_order)) = (polar, order.provider_order_id.clone()) else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "refund_unavailable",
            "Polar refunds aren't available right now. Nothing was changed.",
        ));
    };
    db::mark_line_refund_requested(&mut tx, line.id, &why)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(
            "shop.line_refund_requested",
            "shop_order",
            &ids::to_text(id),
        )
        .change(
            Some(order_json(&order)),
            Some(json!({
                "line_id": ids::to_text(line.id),
                "item_id": ids::to_text(line.item_id),
                "amount_cents": line.amount_cents,
                "reason": why,
                "retry": stuck,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    let refund = polar
        .refund(
            &polar_order,
            i64::from(line.amount_cents),
            "customer_request",
            &why,
        )
        .await;
    let refund_id = match refund {
        Ok(refund_id) => refund_id,
        Err(err) => {
            let refused = polar_refused(&err);
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            if refused {
                db::cancel_line_refund_request(&mut tx, line.id)
                    .await
                    .map_err(db_error)?;
            }
            record_audit(
                &mut tx,
                Some(caller.account_id),
                Audit::new("shop.line_refund_failed", "shop_order", &ids::to_text(id)).change(
                    None,
                    Some(json!({
                        "line_id": ids::to_text(line.id),
                        "error": err.to_string(),
                        "outcome": if refused { "refused" } else { "unknown" },
                    })),
                ),
            )
            .await?;
            tx.commit().await.map_err(sqlx_error)?;
            return Err(polar_refund_error(&err));
        }
    };

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let current = db::lock_order(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let now_line = db::lock_line(&mut tx, id, line_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if now_line.status == "refund_requested" && current.status != "refunded" {
        let recipient = current.recipient_id;
        let before = match recipient {
            Some(r) => Some(cdb::selection(&mut tx, r).await.map_err(db_error)?),
            None => None,
        };
        let revoked = db::revoke_line(&mut tx, id, &now_line)
            .await
            .map_err(db_error)?;
        if let (Some(r), Some(before)) = (recipient, before) {
            let after = cdb::selection(&mut tx, r).await.map_err(db_error)?;
            if after != before {
                crate::cosmetics::publish_selection(&mut tx, r).await?;
            }
        }
        db::mark_line_refunded(&mut tx, line.id, Some(&why), Some(&refund_id))
            .await
            .map_err(db_error)?;
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("shop.line_refunded", "shop_order", &ids::to_text(id)).change(
                Some(order_json(&current)),
                Some(json!({
                    "line_id": ids::to_text(line.id),
                    "item_id": ids::to_text(line.item_id),
                    "reason": why,
                    "provider_refund_id": refund_id,
                    "revoked": revoked
                        .iter()
                        .map(|(k, _, c)| json!({ "kind": k.as_str(), "cosmetic_id": ids::to_text(*c) }))
                        .collect::<Vec<_>>(),
                })),
            ),
        )
        .await?;
        let mut by_account: std::collections::HashMap<Uuid, Vec<(CosmeticKind, Uuid)>> =
            std::collections::HashMap::new();
        for (k, a, c) in revoked {
            by_account.entry(a).or_default().push((k, c));
        }
        for (account, list) in by_account {
            notify_cosmetics(
                &mut tx,
                account,
                "cosmetic.revoked",
                &list,
                "purchase",
                "Order refunded",
                Some(id),
            )
            .await?;
        }
        // The last line refunded: the order is too.
        let lines = db::order_lines(&mut tx, id).await.map_err(db_error)?;
        if lines.iter().all(|l| l.status == "refunded") {
            db::mark_refunded(&mut tx, id, Some(&why), None)
                .await
                .map_err(db_error)?;
            record_audit(
                &mut tx,
                Some(caller.account_id),
                Audit::new("shop.order_refunded", "shop_order", &ids::to_text(id)).change(
                    Some(order_json(&current)),
                    Some(
                        json!({ "status": "refunded", "reason": why, "via": "staff_polar_lines" }),
                    ),
                ),
            )
            .await?;
        }
    }
    let row = db::get_order(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let out = one_order(&mut tx, &row, Viewer::Staff).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids_of(n: usize) -> Vec<String> {
        (0..n).map(|_| ids::to_text(ids::new_id())).collect()
    }

    #[test]
    fn carts_are_checked() {
        assert_eq!(cart_ids(&[]).unwrap_err().code, "cart_empty");
        assert_eq!(
            cart_ids(&ids_of(CART_MAX + 1)).unwrap_err().code,
            "cart_too_large"
        );
        assert_eq!(cart_ids(&ids_of(CART_MAX)).unwrap().len(), CART_MAX);
        let one = ids_of(1).remove(0);
        assert_eq!(
            cart_ids(&[one.clone(), one.clone()]).unwrap_err().code,
            "cart_duplicate"
        );
        // The order given is kept.
        let two = ids_of(2);
        let parsed = cart_ids(&two).unwrap();
        assert_eq!(ids::to_text(parsed[0]), two[0]);
        assert_eq!(ids::to_text(parsed[1]), two[1]);
    }

    #[test]
    fn cart_names() {
        assert_eq!(cart_name(&["Gold"]), "Gold");
        assert_eq!(cart_name(&["Gold", "Silver", "Rose"]), "Gold + 2 more");
        assert!(product_name(ids::new_id()).starts_with("cyex.tv order "));
    }
}
