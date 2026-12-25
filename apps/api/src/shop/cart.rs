//! The shop cart (ADR 0073): several items paid at once, each for yourself or as a gift for
//! another account (ADR 0074).
//!
//! Polar sells one product per checkout, so a cart's checkout makes a one-off private Polar
//! product priced at the cart's total (in the cart's currency), and a checkout of it tagged with
//! our order. The order is one `shop_orders` row (`is_cart`) with a line per item
//! (`shop_order_lines`), each at its price and with its cosmetics as they were at checkout.
//! Polar's `order.paid` gives every line once (the same checks as a one-item order: our checkout,
//! our product, the order's currency, at least its total); a line that can't give anything is
//! marked `unfulfilled` for staff to refund. Each line goes to its own recipient: the buyer, or
//! the account it is a gift for (told like a one-item gift). Staff refund a whole cart
//! (`refundOrder`) or one line (`refundOrderLine`, a Polar refund of that line's price; only its
//! cosmetics are taken back, from its recipient only). The worker archives the one-off product
//! once the order is past checkout.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics as cdb;
use cyex_tv_db::shop::{self as db, CART_MAX, CartItem, ItemRow, LineRow, OrderRow};
use cyex_tv_db::{DbError, accounts, ids, reads};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{CartGiftCheck, CartLine, Checkout, CosmeticKind, Order};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::{
    MAX_UNPAID_COPIES, Paid, REFUND_RETRY_MINUTES, Reuse, STARTING_SECS, Viewer, checkout_of,
    checkout_unavailable, existing, finish_checkout, keep_provider_order, limited,
    notify_cosmetics, one_off_product, one_order, order_json, polar_checkout, polar_refund_error,
    polar_refused, refund_reason, settings, staff_rate_limited, too_many_unpaid,
};
use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::cosmetics::summary;
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::state::AppState;

/// One line of a cart, checked: the item and who gets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub item: Uuid,
    /// The buyer, or the account it is a gift for.
    pub recipient: Uuid,
}

impl Wanted {
    pub fn gift(self, buyer: Uuid) -> bool {
        self.recipient != buyer
    }
}

fn no_recipient() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "recipient_not_found",
        "No cyex.tv account can get that gift.",
    )
}

/// The lines of a cart, checked: 1 to [`CART_MAX`], in the order given; a line without a
/// recipient is the buyer's, a gift names another account (never the buyer: `self_gift`); the
/// same item at most once per recipient.
pub fn cart_lines(raw: &[CartLine], buyer: Uuid) -> ApiResult<Vec<Wanted>> {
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
    for line in raw {
        let item = parse_id(line.item_id.trim())?;
        let recipient = match line.recipient_id.as_deref().map(str::trim) {
            None | Some("") => buyer,
            Some(id) => {
                let id = ids::from_text(id).ok_or_else(no_recipient)?;
                if id == buyer {
                    return Err(bad(
                        "self_gift",
                        "You can't gift yourself. Put it in your cart for yourself instead.",
                    ));
                }
                id
            }
        };
        if !seen.insert((item, recipient)) {
            return Err(bad(
                "cart_duplicate",
                "An item is in the cart more than once for the same person.",
            ));
        }
        out.push(Wanted { item, recipient });
    }
    Ok(out)
}

/// The old `itemIds` argument as lines for the buyer, then `lines`.
pub fn merged(item_ids: &[String], lines: &[CartLine]) -> Vec<CartLine> {
    item_ids
        .iter()
        .map(|id| CartLine {
            item_id: id.clone(),
            recipient_id: None,
        })
        .chain(lines.iter().cloned())
        .collect()
}

/// Whether `account` can be given a gift: a live account (not deleted, not blocked), the same
/// rule as a one-item gift.
async fn can_receive(conn: &mut PgConnection, account: Uuid) -> ApiResult<bool> {
    Ok(accounts::get(conn, account)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none()))
}

/// What a cart order is called in lists: its first item, and how many more.
pub fn cart_name(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first, rest @ ..] => format!("{first} + {} more", rest.len()),
    }
}

fn named(code: &'static str, item: &ItemRow, what: &str) -> ApiError {
    conflict(code, &format!("\u{201c}{}\u{201d} {what}", item.name))
}

/// One line of a cart as read under the item locks: the item, its cosmetics, who gets it.
pub type Sale = (ItemRow, Vec<(CosmeticKind, Uuid)>, Uuid);

/// Whether the buyer's pending cart sells exactly these items to these recipients, at these
/// prices, with these cosmetics, through Polar.
fn same_cart(open: &OrderRow, lines: &[LineRow], items: &[Sale]) -> bool {
    open.provider == PaymentProvider::Polar.as_str()
        && lines.len() == items.len()
        && lines.iter().zip(items).all(|(line, (item, bundle, to))| {
            let a: HashSet<_> = line.bundle().into_iter().collect();
            let b: HashSet<_> = bundle.iter().copied().collect();
            line.item_id == item.id
                && line.recipient_id == Some(*to)
                && line.amount_cents == item.price_cents
                && a == b
        })
}

/// What to do with the buyer's pending cart: hand it out again while it holds and sells the same,
/// wait while another request is starting it, else replace it.
pub fn cart_reuse(
    open: &OrderRow,
    lines: &[LineRow],
    items: &[Sale],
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

/// Starts paying for a cart (Polar only): items for the caller and gifts for other accounts.
/// Every gift's recipient has to be able to get a gift (a live account, as for a one-item gift).
/// Every item is read again under its lock: on sale, with cosmetics, in stock (each line holds a
/// copy), all in one currency. Per recipient, nothing they own already (the "all cosmetics" flag
/// owns everything), and each item adds something no earlier item of the cart gives them. Prices
/// come from the items, never from the client. Makes a pending cart order with its lines, then a
/// one-off Polar product for the total and a checkout of it. Asking again for the same cart
/// within the hold hands out the same checkout; another cart replaces the pending one. Refused
/// (`shop_paused`) while the shop is paused.
pub async fn start_cart_checkout(
    state: &AppState,
    caller: &Caller,
    lines: &[CartLine],
) -> ApiResult<Checkout> {
    let buyer = caller.account_id;
    let wanted = cart_lines(lines, buyer)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let polar = state.polar.clone().filter(|p| p.checkout_ready());
    let mut conn = errors::conn(state).await?;
    settings::ensure_open(&mut conn).await?;
    let Some(polar) = polar.filter(|_| state.payment_provider == PaymentProvider::Polar) else {
        return Err(checkout_unavailable());
    };

    // Gift recipients: live accounts, named in the refusals below.
    let mut people: Vec<Uuid> = wanted
        .iter()
        .filter(|w| w.gift(buyer))
        .map(|w| w.recipient)
        .collect();
    people.sort();
    people.dedup();
    for to in &people {
        if !can_receive(&mut conn, *to).await? {
            return Err(no_recipient());
        }
    }
    let summaries = reads::summaries(&mut conn, &people)
        .await
        .map_err(db_error)?;
    let names: HashMap<Uuid, String> = people
        .iter()
        .map(|a| (*a, summary(&summaries, *a).display_name))
        .collect();

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    // Locked in ID order, so two carts sharing items can't deadlock.
    let mut sorted: Vec<Uuid> = wanted.iter().map(|w| w.item).collect();
    sorted.sort();
    sorted.dedup();
    let mut locked = HashMap::new();
    for id in &sorted {
        let item = db::lock_item(&mut tx, *id)
            .await
            .map_err(db_error)?
            .ok_or_else(|| {
                conflict("item_unavailable", "An item in your cart no longer exists.")
            })?;
        locked.insert(*id, item);
    }
    let bundles = db::item_bundles(&mut tx, &sorted).await.map_err(db_error)?;
    let now = Utc::now();
    let mut items: Vec<Sale> = Vec::with_capacity(wanted.len());
    for w in &wanted {
        let item = locked
            .get(&w.item)
            .cloned()
            .ok_or_else(ApiError::internal)?;
        let bundle = bundles.get(&w.item).cloned().unwrap_or_default();
        if !item.on_sale(now) || bundle.is_empty() {
            return Err(named(
                "item_unavailable",
                &item,
                "isn't available any more.",
            ));
        }
        items.push((item, bundle, w.recipient));
    }
    let currency = items[0].0.currency.clone();
    if items.iter().any(|(i, _, _)| i.currency != currency) {
        return Err(bad(
            "cart_mixed_currency",
            "Items in another currency can't be paid together. Check them out separately.",
        ));
    }

    // Owned, per recipient: the same rule as the items' `owned` flag, and each item has to add
    // something the items before it in the cart don't give that recipient.
    let mut recipients: Vec<Uuid> = items.iter().map(|(_, _, to)| *to).collect();
    recipients.sort();
    recipients.dedup();
    let mut have: HashMap<Uuid, HashSet<(CosmeticKind, Uuid)>> = HashMap::new();
    for to in &recipients {
        if cdb::all_cosmetics(&mut tx, *to)
            .await
            .map_err(db_error)?
            .is_some()
        {
            return Err(if *to == buyer {
                conflict(
                    "already_owned",
                    "You already own every cosmetic in the shop.",
                )
            } else {
                conflict(
                    "already_owned",
                    &format!(
                        "{} owns every cosmetic in the shop already. Remove the gifts for them.",
                        names.get(to).map_or("That account", String::as_str)
                    ),
                )
            });
        }
        let set = have.entry(*to).or_default();
        for (_, bundle, _) in items.iter().filter(|(_, _, t)| t == to) {
            set.extend(db::owned_of(&mut tx, *to, bundle).await.map_err(db_error)?);
        }
    }
    for (item, bundle, to) in &items {
        let set = have.entry(*to).or_default();
        if bundle.iter().all(|c| set.contains(c)) {
            return Err(if *to == buyer {
                named(
                    "already_owned",
                    item,
                    "is yours already. Remove it from your cart.",
                )
            } else {
                named(
                    "already_owned",
                    item,
                    &format!(
                        "is already owned by {}. Remove that gift from your cart.",
                        names
                            .get(to)
                            .map_or("the person you're gifting it to", String::as_str)
                    ),
                )
            });
        }
        set.extend(bundle.iter().copied());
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
    // Stock, after the replaced cart let go of what it held: each line takes a copy.
    let limited_ids: Vec<Uuid> = sorted
        .iter()
        .filter(|id| locked.get(id).is_some_and(|i| i.stock_limit.is_some()))
        .copied()
        .collect();
    if !limited_ids.is_empty() {
        let taken = db::taken(&mut tx, &limited_ids).await.map_err(db_error)?;
        for id in &limited_ids {
            let item = &locked[id];
            let here = i64::try_from(wanted.iter().filter(|w| w.item == *id).count()).unwrap_or(0);
            if let Some(limit) = item.stock_limit
                && taken.get(id).copied().unwrap_or(0) + here > i64::from(limit)
            {
                return Err(named("sold_out", item, "is sold out."));
            }
            // As a single checkout: one buyer can't hold the whole stock unpaid.
            let held = db::held_by(&mut tx, caller.account_id, *id)
                .await
                .map_err(db_error)?;
            if held + here > MAX_UNPAID_COPIES {
                return Err(too_many_unpaid());
            }
        }
    }
    let names_of: Vec<&str> = items.iter().map(|(i, _, _)| i.name.as_str()).collect();
    let cart: Vec<CartItem<'_>> = items
        .iter()
        .map(|(item, bundle, to)| CartItem {
            item,
            bundle,
            recipient: *to,
        })
        .collect();
    let order = db::create_cart_order(
        &mut tx,
        buyer,
        &cart,
        &currency,
        &cart_name(&names_of),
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
                "items": items.iter().map(|(i, _, _)| ids::to_text(i.id)).collect::<Vec<_>>(),
                "recipients": items
                    .iter()
                    .map(|(_, _, to)| ids::to_text(*to))
                    .collect::<Vec<_>>(),
                "amount_cents": order.amount_cents,
                "currency": order.currency,
                "replaced": replaced,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    // Polar, without holding any lock: the one-off product for the total, then its checkout.
    let description = names_of.join(", ");
    let made = match one_off_product(&mut conn, &polar, &order, &description).await {
        Ok(product) => {
            let mut with_product = order.clone();
            with_product.polar_product_id = Some(product.clone());
            polar_checkout(state, &polar, &product, &with_product, buyer).await
        }
        Err(e) => Err(e),
    };
    finish_checkout(state, conn, &order, made).await
}

/// Where the gift lines of a cart stand before checkout, for the cart to flag what it can't pay
/// for: whether each recipient can get a gift (a live account, not the caller) and whether they
/// own the item already (every cosmetic of it, or "all cosmetics"). Lines for the caller are left
/// out (the shop list's `owned` says those). At most [`CART_MAX`] lines.
pub async fn cart_gift_check(
    state: &AppState,
    caller: &Caller,
    lines: &[CartLine],
) -> ApiResult<Vec<CartGiftCheck>> {
    if lines.len() > CART_MAX {
        return Err(bad(
            "cart_too_large",
            format!("A cart holds at most {CART_MAX} items."),
        ));
    }
    limited(state, AccountLimit::HeavyReads, caller)?;
    let mut gifts = Vec::new();
    for line in lines {
        let Some(to) = line
            .recipient_id
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        let item = parse_id(line.item_id.trim())?;
        gifts.push((item, to.to_owned(), ids::from_text(to)));
    }
    let mut conn = errors::conn(state).await?;
    let mut people: Vec<Uuid> = gifts.iter().filter_map(|(_, _, id)| *id).collect();
    people.sort();
    people.dedup();
    let mut live: HashMap<Uuid, (bool, bool)> = HashMap::new();
    for to in &people {
        let ok = *to != caller.account_id && can_receive(&mut conn, *to).await?;
        let all = ok
            && cdb::all_cosmetics(&mut conn, *to)
                .await
                .map_err(db_error)?
                .is_some();
        live.insert(*to, (ok, all));
    }
    let shown: Vec<Uuid> = people
        .iter()
        .filter(|p| live.get(p).is_some_and(|(ok, _)| *ok))
        .copied()
        .collect();
    let summaries = reads::summaries(&mut conn, &shown)
        .await
        .map_err(db_error)?;
    let mut items: Vec<Uuid> = gifts.iter().map(|(i, _, _)| *i).collect();
    items.sort();
    items.dedup();
    let bundles = db::item_bundles(&mut conn, &items)
        .await
        .map_err(db_error)?;
    let mut out = Vec::with_capacity(gifts.len());
    for (item, raw, id) in gifts {
        let (ok, all) = id
            .and_then(|i| live.get(&i).copied())
            .unwrap_or((false, false));
        let owned = match id {
            Some(to) if ok && !all => {
                let bundle = bundles.get(&item).cloned().unwrap_or_default();
                !bundle.is_empty()
                    && db::owned_of(&mut conn, to, &bundle)
                        .await
                        .map_err(db_error)?
                        .len()
                        == bundle.len()
            }
            _ => all,
        };
        out.push(CartGiftCheck {
            item_id: ids::to_text(item),
            recipient_id: raw,
            recipient: id.filter(|_| ok).map(|i| summary(&summaries, i)),
            can_receive: ok,
            owned,
        });
    }
    Ok(out)
}

/// `order.paid` for a cart (found and checked like a one-item order): every line gives its
/// recipient what it sold that still exists and they don't own (`granted`; the recipient is told,
/// a gift as "A gift: <item>" like a one-item gift), or nothing (`unfulfilled`, with why, audited
/// `shop.order_line_unfulfilled` for staff to refund). Runs once per order: a paid order takes no
/// payment again.
pub(super) async fn settle_cart(
    conn: &mut PgConnection,
    order: OrderRow,
    paid: Paid,
) -> ApiResult<()> {
    let lines = db::order_lines(conn, order.id).await.map_err(db_error)?;
    // Never to a deleted account; each recipient is read once.
    let mut people: Vec<Uuid> = lines.iter().filter_map(|l| l.recipient_id).collect();
    people.sort();
    people.dedup();
    let mut live: HashMap<Uuid, bool> = HashMap::new();
    for to in people {
        let ok = accounts::get(conn, to)
            .await
            .map_err(db_error)?
            .is_some_and(|a| a.deleted_at.is_none());
        live.insert(to, ok);
    }
    let reason = format!("Order {}", ids::to_text(order.id));
    let mut outcome = Vec::new();
    let mut unfulfilled = Vec::new();
    for line in lines.iter().filter(|l| l.status == "pending") {
        let bundle = existing(conn, &line.bundle()).await?;
        let mut granted = Vec::new();
        let recipient = line.recipient_id.filter(|r| live.get(r) == Some(&true));
        let why = match recipient {
            None if line.recipient_id.is_none() => Some("recipient_gone"),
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
                    let told = if order.account_id == Some(r) {
                        format!("Bought {}", line.item_name)
                    } else {
                        format!("A gift: {}", line.item_name)
                    };
                    notify_cosmetics(
                        conn,
                        r,
                        "cosmetic.granted",
                        &granted,
                        "purchase",
                        &told,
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
            "recipient_id": line.recipient_id.map(ids::to_text),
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
                    "recipient_id": line.recipient_id.map(ids::to_text),
                    "amount_cents": line.amount_cents,
                    "reason": why,
                    "provider_transaction_id": paid.reference,
                })),
            ),
        )
        .await?;
    }
    // A payment after its hold ran out is still taken, even when that sells one too many.
    let mut sold_items: Vec<Uuid> = lines.iter().map(|l| l.item_id).collect();
    sold_items.sort();
    sold_items.dedup();
    for item_id in sold_items {
        if let Some(item) = db::get_item(conn, item_id).await.map_err(db_error)?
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

/// What became of a line's refund whose answer never reached us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Earlier {
    NotSent,
    Sent,
    /// Polar gave back more than this line costs: another line's refund, or one made by hand.
    Unclear,
}

/// Compares what Polar `refunded` of the order with what we `known`-ingly refunded of it: the
/// rest is an earlier try of a line costing `line`, when it is that much.
fn earlier_refund(refunded: i64, known: i64, line: i64) -> Earlier {
    match refunded - known {
        extra if extra < line => Earlier::NotSent,
        extra if extra == line => Earlier::Sent,
        _ => Earlier::Unclear,
    }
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
    // What the lines refunded so far gave back: anything above it at Polar is this line's.
    let known: i64 = db::order_lines(&mut tx, id)
        .await
        .map_err(db_error)?
        .iter()
        .filter(|l| l.status == "refunded")
        .map(|l| i64::from(l.amount_cents))
        .sum();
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

    // A retry: the first try may have gone through without its answer reaching us, so what Polar
    // gave back already is asked before anything is sent again.
    let sent = if stuck {
        match polar.refunded_so_far(&polar_order).await {
            Ok(refunded) => earlier_refund(refunded, known, i64::from(line.amount_cents)),
            Err(err) => return Err(polar_refund_error(&err)),
        }
    } else {
        Earlier::NotSent
    };
    let refund = match sent {
        Earlier::Sent => Ok(None),
        Earlier::Unclear => {
            return Err(conflict(
                "refund_unclear",
                "Polar shows a refund of another amount for this order. Check the order in Polar first.",
            ));
        }
        Earlier::NotSent => polar
            .refund(
                &polar_order,
                i64::from(line.amount_cents),
                "customer_request",
                &why,
            )
            .await
            .map(Some),
    };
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
        // Only the line's recipient loses anything (ADR 0074).
        let recipient = now_line.recipient_id;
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
        db::mark_line_refunded(&mut tx, line.id, Some(&why), refund_id.as_deref())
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
                    "recipient_id": now_line.recipient_id.map(ids::to_text),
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

    fn mine(item: &str) -> CartLine {
        CartLine {
            item_id: item.to_owned(),
            recipient_id: None,
        }
    }

    fn gift(item: &str, to: Uuid) -> CartLine {
        CartLine {
            item_id: item.to_owned(),
            recipient_id: Some(ids::to_text(to)),
        }
    }

    fn lines_of(n: usize) -> Vec<CartLine> {
        (0..n).map(|_| mine(&ids::to_text(ids::new_id()))).collect()
    }

    #[test]
    fn a_retried_line_refund_is_never_sent_twice() {
        // Nothing beyond the lines refunded before: the first try never reached Polar.
        assert_eq!(earlier_refund(0, 0, 499), Earlier::NotSent);
        assert_eq!(earlier_refund(300, 300, 499), Earlier::NotSent);
        // It did: the line is settled, not refunded again.
        assert_eq!(earlier_refund(499, 0, 499), Earlier::Sent);
        assert_eq!(earlier_refund(799, 300, 499), Earlier::Sent);
        // Another line's try, or a refund made by hand: staff look first.
        assert_eq!(earlier_refund(1281, 0, 499), Earlier::Unclear);
    }

    #[test]
    fn carts_are_checked() {
        let buyer = ids::new_id();
        assert_eq!(cart_lines(&[], buyer).unwrap_err().code, "cart_empty");
        assert_eq!(
            cart_lines(&lines_of(CART_MAX + 1), buyer).unwrap_err().code,
            "cart_too_large"
        );
        assert_eq!(
            cart_lines(&lines_of(CART_MAX), buyer).unwrap().len(),
            CART_MAX
        );
        let one = ids::to_text(ids::new_id());
        assert_eq!(
            cart_lines(&[mine(&one), mine(&one)], buyer)
                .unwrap_err()
                .code,
            "cart_duplicate"
        );
        // The order given is kept.
        let two = lines_of(2);
        let parsed = cart_lines(&two, buyer).unwrap();
        assert_eq!(ids::to_text(parsed[0].item), two[0].item_id);
        assert_eq!(ids::to_text(parsed[1].item), two[1].item_id);
        assert!(
            parsed
                .iter()
                .all(|w| w.recipient == buyer && !w.gift(buyer))
        );
    }

    #[test]
    fn gift_lines_are_checked() {
        let buyer = ids::new_id();
        let (a, b) = (ids::new_id(), ids::new_id());
        let item = ids::to_text(ids::new_id());
        // The same item for yourself and for two other people: three lines.
        let parsed = cart_lines(&[mine(&item), gift(&item, a), gift(&item, b)], buyer).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[1].recipient, a);
        assert!(parsed[1].gift(buyer) && parsed[2].gift(buyer));
        // Never twice for the same person.
        assert_eq!(
            cart_lines(&[gift(&item, a), gift(&item, a)], buyer)
                .unwrap_err()
                .code,
            "cart_duplicate"
        );
        // A gift naming the buyer is refused; a blank recipient is the buyer's line.
        assert_eq!(
            cart_lines(&[gift(&item, buyer)], buyer).unwrap_err().code,
            "self_gift"
        );
        let blank = CartLine {
            item_id: item.clone(),
            recipient_id: Some("  ".to_owned()),
        };
        assert_eq!(cart_lines(&[blank], buyer).unwrap()[0].recipient, buyer);
        let bad = CartLine {
            item_id: item.clone(),
            recipient_id: Some("nobody".to_owned()),
        };
        assert_eq!(
            cart_lines(&[bad], buyer).unwrap_err().code,
            "recipient_not_found"
        );
        // The old `itemIds` come first, as the buyer's.
        let all = merged(std::slice::from_ref(&item), &[gift(&item, a)]);
        assert_eq!(all, vec![mine(&item), gift(&item, a)]);
    }

    #[test]
    fn cart_names() {
        assert_eq!(cart_name(&["Gold"]), "Gold");
        assert_eq!(cart_name(&["Gold", "Silver", "Rose"]), "Gold + 2 more");
        assert!(super::super::product_name(ids::new_id()).starts_with("cyex.tv order "));
    }
}
