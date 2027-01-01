//! The shop cart (ADR 0073): several items paid at once, each for yourself or as a gift for
//! another account (ADR 0074).
//!
//! Carts are sold through Polar or Stripe (ADR 0104). Stripe takes the total with the checkout.
//! Polar sells one product per checkout, so a cart's checkout makes a one-off private Polar
//! product priced at the cart's total (in the cart's currency), and a checkout of it tagged with
//! our order. The order is one `shop_orders` row (`is_cart`) with a line per item
//! (`shop_order_lines`), each at its price and with its cosmetics as they were at checkout.
//! The provider's payment gives every line once (the same checks as a one-item order: our checkout,
//! our product, the order's currency, at least its total); a line that can't give anything is
//! marked `unfulfilled` for staff to refund (one that had sold out is refunded by itself). Each
//! line goes to its own recipient: the buyer, or the account it is a gift for (told like a
//! one-item gift). Staff refund a whole cart (`refundOrder`) or one line (`refundOrderLine`, a
//! refund of that line's price; only its cosmetics are taken back, from its recipient only).
//! The worker archives the one-off product once the order is past checkout.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use chrono::Utc;
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics as cdb;
use cyex_tv_db::shop::{self as db, CART_MAX, CartItem, ItemRow, LineRow, OrderRow};
use cyex_tv_db::{DbError, accounts, ids, reads};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{CartGiftCheck, CartLine, Checkout, CosmeticKind, Order, Platform};
use cyex_tv_shared::permissions;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::{
    MAX_UNPAID_COPIES, Paid, REFUND_RETRY_MINUTES, Reuse, SOLD_OUT_REFUND, STARTING_SECS, Viewer,
    cancel_transaction, checkout_of, checkout_unavailable, existing, finish_checkout,
    keep_provider_order, limited, notify_cosmetics, one_order, order_checkout, order_json,
    refund_error_of, refund_reason, refund_unavailable, refused, refused_for_now, settings,
    staff_rate_limited, tell_sold_out, too_many_unpaid,
};
use crate::account::{shown_login, still_has_login};
use crate::catalog::{db_error, not_found, parse_id, require_any};
use crate::cosmetics::summary;
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::merchant::{self, Merchant};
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
            recipient_platform: None,
            recipient_login: None,
        })
        .chain(lines.iter().cloned())
        .collect()
}

/// The gifts of a cart that came with the login their page showed, each person and login once.
fn shown_logins<'a>(
    lines: &'a [CartLine],
    wanted: &[Wanted],
    buyer: Uuid,
) -> Vec<(Uuid, Platform, &'a str)> {
    let mut out: Vec<(Uuid, Platform, &str)> = Vec::new();
    for (line, to) in lines.iter().zip(wanted) {
        let shown = shown_login(line.recipient_platform, line.recipient_login.as_deref());
        if let Some((platform, login)) = shown.filter(|_| to.gift(buyer)) {
            let one = (to.recipient, platform, login);
            if !out.contains(&one) {
                out.push(one);
            }
        }
    }
    out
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
/// prices, with these cosmetics and subscription days, through `provider`.
fn same_cart(open: &OrderRow, lines: &[LineRow], items: &[Sale], provider: &str) -> bool {
    open.provider == provider
        && lines.len() == items.len()
        && lines.iter().zip(items).all(|(line, (item, bundle, to))| {
            let a: HashSet<_> = line.bundle().into_iter().collect();
            let b: HashSet<_> = bundle.iter().copied().collect();
            line.item_id == item.id
                && line.recipient_id == Some(*to)
                && line.amount_cents == item.price_cents
                && line.subscription_days == item.subscription_days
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
    provider: &str,
) -> Reuse {
    let age = now - open.created_at;
    if open.provider_transaction_id.is_none() {
        return if age < chrono::Duration::seconds(STARTING_SECS) {
            Reuse::Busy
        } else {
            Reuse::Replace
        };
    }
    if same_cart(open, lines, items, provider) && age < chrono::Duration::minutes(db::HOLD_MINUTES)
    {
        Reuse::Again
    } else {
        Reuse::Replace
    }
}

/// Starts paying for a cart (Polar or Stripe): items for the caller and gifts for other accounts.
/// Every gift's recipient has to be able to get a gift (a live account, as for a one-item gift), and
/// one sent with the login their page showed must still have it.
/// Every item is read again under its lock: on sale, with cosmetics, in stock (each line holds a
/// copy), all in one currency. Per recipient, nothing they own already (the "all cosmetics" flag
/// owns everything), and each item adds something no earlier item of the cart gives them. Prices
/// come from the items, never from the client. Makes a pending cart order with its lines, then a
/// checkout of the total. Asking again for the same cart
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
    let mut conn = errors::conn(state).await?;
    settings::ensure_open(&mut conn).await?;
    let merchant = Merchant::selling(state).ok_or_else(checkout_unavailable)?;

    let shown = shown_logins(lines, &wanted, buyer);
    if !shown.is_empty() {
        // Asks the platform when our login is old, so no connection is held here.
        drop(conn);
        for (account, platform, login) in shown {
            if !still_has_login(state, account, platform, login).await? {
                return Err(ApiError::new(
                    StatusCode::NOT_FOUND,
                    "recipient_not_found",
                    format!(
                        "\u{201c}{login}\u{201d} isn't the login of the person you picked any more. \
                         Remove the gifts for them and pick them again."
                    ),
                ));
            }
        }
        conn = errors::conn(state).await?;
    }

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

    if items
        .iter()
        .any(|(item, _, to)| *to == buyer && item.subscription_days.is_some())
    {
        super::not_ones_own_days(&mut tx, caller, buyer).await?;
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

    let mut replaced = None;
    if let Some(open) = db::lock_pending_cart(&mut tx, buyer)
        .await
        .map_err(db_error)?
    {
        let lines = db::order_lines(&mut tx, open.id).await.map_err(db_error)?;
        match cart_reuse(&open, &lines, &items, now, merchant.as_str()) {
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
                replaced = Some(open);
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
    // After the replaced cart is out of the way: its days don't count any more.
    for to in &recipients {
        let days: i32 = items
            .iter()
            .filter(|(_, _, t)| t == to)
            .filter_map(|(item, _, _)| item.subscription_days)
            .sum();
        if days > 0 {
            super::room_for_days(&mut tx, buyer, *to, days).await?;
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
        merchant.as_str(),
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
                "replaced": replaced.is_some(),
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;

    // No connection is held while the provider answers.
    drop(conn);
    // The replaced checkout can't be paid any more, where the provider can close it.
    if let Some(old) = replaced {
        cancel_transaction(state, &old).await?;
    }

    let description = names_of.join(", ");
    let made = order_checkout(state, &merchant, &order, None, &description, buyer).await;
    finish_checkout(state, &order, made).await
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
/// `shop.order_line_unfulfilled` for staff to refund). After the order's hold ran out, the lines
/// take the copies still left of a limited item in their order; the refunds of those without one
/// are requested, and returned to send. Runs once per order: a paid order takes no payment again.
pub(super) async fn settle_cart(
    conn: &mut PgConnection,
    order: OrderRow,
    paid: Paid,
) -> ApiResult<Option<Uuid>> {
    let lines = db::order_lines(conn, order.id).await.map_err(db_error)?;
    let mut sold_items: Vec<Uuid> = lines.iter().map(|l| l.item_id).collect();
    sold_items.sort();
    sold_items.dedup();
    let mut left = db::copies_left(conn, order.id, &sold_items, paid.at)
        .await
        .map_err(db_error)?;
    // Never to a deleted account; each recipient is read once.
    let mut people: Vec<Uuid> = lines.iter().filter_map(|l| l.recipient_id).collect();
    people.sort();
    people.dedup();
    if lines.iter().any(|l| l.subscription_days.is_some()) {
        // Giving days locks the account: here in one order, so two carts for the same people can't
        // wait for each other.
        accounts::lock_all(conn, &people).await.map_err(db_error)?;
    }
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
        let mut days = None;
        let recipient = line.recipient_id.filter(|r| live.get(r) == Some(&true));
        let sold_out = left.get_mut(&line.item_id).is_some_and(|copies| {
            *copies -= 1;
            *copies < 0
        });
        let why = match recipient {
            _ if sold_out => Some(db::SOLD_OUT),
            None if line.recipient_id.is_none() => Some("recipient_gone"),
            None => Some("recipient_deleted"),
            Some(_) if bundle.is_empty() && line.subscription_days.is_none() => Some("item_empty"),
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
                if let Some(n) = line.subscription_days {
                    days = super::give_days(conn, &order, line.id, r, &line.item_name, n).await?;
                }
                if granted.is_empty() {
                    // Its days were given all the same.
                    days.is_none().then_some("owned_already")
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
            "subscription": days,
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
    let mut to_refund = false;
    for (line, why) in unfulfilled {
        tracing::warn!(order = %ids::to_text(order.id), line = %ids::to_text(line.id), why, "a cart line gave nothing");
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
        if why == db::SOLD_OUT {
            ask_refund(conn, None, &row, line, SOLD_OUT_REFUND, false).await?;
            tell_sold_out(conn, &row, &line.item_name).await?;
            to_refund = true;
        }
    }
    // Within its hold a payment is always taken, even when staff lowered the limit meanwhile.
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
    Ok(to_refund.then_some(order.id))
}

/// What refunding `line` gives back, in the amounts the provider refunds in. A refund asked for
/// before keeps its amount, so every try asks for the same. A new one gets what its price and those
/// of the refunds before it come to together, less what those gave: all lines together are exactly
/// what was paid.
fn refund_amount(order: &OrderRow, lines: &[LineRow], line: &LineRow) -> i64 {
    if let Some(asked) = line.refund_amount_cents {
        return asked;
    }
    let mut asked = 0;
    let mut price = i64::from(line.amount_cents);
    let mut unknown = 0;
    for other in others(lines, line) {
        if matches!(other.status.as_str(), "refunded" | "refund_requested") {
            price += i64::from(other.amount_cents);
            match other.refund_amount_cents {
                Some(cents) => asked += cents,
                None => unknown += i64::from(other.amount_cents),
            }
        }
    }
    (part(order, price) - part(order, unknown) - asked).max(0)
}

/// `cents` of the order's price, in the amounts its provider refunds in.
fn part(order: &OrderRow, cents: i64) -> i64 {
    let price = i64::from(order.amount_cents);
    let paid = order.paid_total_cents.unwrap_or(price);
    merchant::part(&order.provider, cents, price, paid)
}

fn others<'a>(lines: &'a [LineRow], line: &LineRow) -> impl Iterator<Item = &'a LineRow> {
    let id = line.id;
    lines.iter().filter(move |l| l.id != id)
}

/// Marks a line's refund as asked for, by `actor` or by nobody (it had sold out), with its amount.
/// Returns the line as marked. The order is locked by the caller.
async fn ask_refund(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    order: &OrderRow,
    line: &LineRow,
    why: &str,
    retry: bool,
) -> ApiResult<LineRow> {
    let lines = db::order_lines(conn, order.id).await.map_err(db_error)?;
    let amount = refund_amount(order, &lines, line);
    db::mark_line_refund_requested(conn, line.id, why, amount)
        .await
        .map_err(db_error)?;
    refund_requested(conn, actor, order, line, why, amount, retry).await?;
    db::lock_line(conn, order.id, line.id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// Audits that a line's refund was asked for.
async fn refund_requested(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    order: &OrderRow,
    line: &LineRow,
    why: &str,
    refund_cents: i64,
    retry: bool,
) -> ApiResult<()> {
    record_audit(
        conn,
        actor,
        Audit::new(
            "shop.line_refund_requested",
            "shop_order",
            &ids::to_text(order.id),
        )
        .change(
            Some(order_json(order)),
            Some(json!({
                "line_id": ids::to_text(line.id),
                "item_id": ids::to_text(line.item_id),
                "amount_cents": line.amount_cents,
                "refund_cents": refund_cents,
                "reason": why,
                "retry": retry,
            })),
        ),
    )
    .await
}

/// What became of a line's refund whose answer never reached us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Earlier {
    NotSent,
    Sent,
    /// The provider gave back something this line alone doesn't explain: another line's refund, or
    /// one made by hand.
    Unclear,
}

/// Compares what the provider `refunded` of the order with the lines whose refund went through. What
/// is over is an earlier try of `line`, of another line whose refund is still open or was reported
/// as failed, or was made by hand. Only nothing over says that this line's was never sent, and only
/// an amount that needs it says that it was.
fn earlier_refund(order: &OrderRow, lines: &[LineRow], line: &LineRow, refunded: i64) -> Earlier {
    let mine = refund_amount(order, lines, line);
    let (mut known, mut unknown) = (0, 0);
    let mut doubtful = Vec::new();
    for other in others(lines, line) {
        let price = i64::from(other.amount_cents);
        match (other.status.as_str(), other.refund_amount_cents) {
            ("refunded", Some(cents)) if other.refund_rejected_at.is_none() => known += cents,
            ("refunded", None) if other.refund_rejected_at.is_none() => unknown += price,
            ("refunded" | "refund_requested", asked) => {
                // One from before amounts were kept may have been a cent more than its share.
                let share = part(order, price);
                doubtful.push(asked.map_or([share, share + 1], |cents| [cents, cents]));
            }
            _ => {}
        }
    }
    let over = refunded - known - part(order, unknown);
    if over == 0 {
        return Earlier::NotSent;
    }
    // Every total the doubtful ones can come to.
    let mut sums = HashSet::from([0]);
    for cents in doubtful {
        let more: Vec<i64> = sums
            .iter()
            .flat_map(|s| cents.map(|c| s + c))
            .filter(|s| *s <= over)
            .collect();
        sums.extend(more);
    }
    if sums.contains(&(over - mine)) && !sums.contains(&over) {
        Earlier::Sent
    } else {
        Earlier::Unclear
    }
}

/// What became of the earlier try to refund `line`. Asks the provider with no connection held; when
/// another line changed meanwhile, the answer says nothing.
async fn earlier_try(
    state: &AppState,
    merchant: &Merchant,
    payment: &str,
    order: &OrderRow,
    line: &LineRow,
) -> ApiResult<Earlier> {
    let before = lines_now(state, order.id).await?;
    let refunded = merchant
        .refunded_so_far(payment)
        .await
        .map_err(|err| refund_error_of(&err))?;
    let after = lines_now(state, order.id).await?;
    if before != after {
        return Ok(Earlier::Unclear);
    }
    Ok(earlier_refund(order, &after, line, refunded))
}

async fn lines_now(state: &AppState, order: Uuid) -> ApiResult<Vec<LineRow>> {
    let mut conn = errors::conn(state).await?;
    db::order_lines(&mut conn, order).await.map_err(db_error)
}

/// Refunds one line of a paid cart order (needs `shop.refund`): asks the provider to refund that
/// line's price with its share of the tax, without holding a lock, then takes back only the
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
    super::not_ones_own(caller, order.account_id)?;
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
    if Merchant::named(state, &order.provider).is_none() || order.provider_order_id.is_none() {
        return Err(refund_unavailable(&order.provider));
    }
    // The sweep may be asking for a sold out line's refund right now.
    if stuck
        && line.unfulfilled_reason.as_deref() == Some(db::SOLD_OUT)
        && db::just_touched(&mut tx, id).await.map_err(db_error)?
    {
        return Err(conflict(
            "refund_in_progress",
            "A refund of this item is under way already.",
        ));
    }
    let line = ask_refund(&mut tx, Some(caller.account_id), &order, &line, &why, stuck).await?;
    tx.commit().await.map_err(sqlx_error)?;
    // No connection is held while the provider answers.
    drop(conn);
    let actor = Some(caller.account_id);
    send_line_refund(state, actor, &order, &line, &why, stuck).await?;
    let mut conn = errors::conn(state).await?;
    let row = db::get_order(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    one_order(&mut conn, &row, Viewer::Staff).await
}

/// The lines of a cart that had sold out and whose refund is still open, each with the amount to ask
/// for (one from before amounts were kept gets it now).
pub(super) async fn sold_out_to_refund(
    conn: &mut PgConnection,
    order: &OrderRow,
) -> ApiResult<Vec<LineRow>> {
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock_order(&mut tx, order.id).await.map_err(db_error)?;
    let mut due = Vec::new();
    for line in db::order_lines(&mut tx, order.id).await.map_err(db_error)? {
        if line.status != "refund_requested"
            || line.unfulfilled_reason.as_deref() != Some(db::SOLD_OUT)
        {
            continue;
        }
        due.push(if line.refund_amount_cents.is_some() {
            line
        } else {
            ask_refund(&mut tx, None, order, &line, SOLD_OUT_REFUND, true).await?
        });
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok(due)
}

/// Asks the provider for the refund `line` is marked for and finishes it, or a refusal puts the
/// line back. `again` says that it was asked for before. `actor` is the staff member who asked,
/// `None` for a line that had sold out. Called with no connection held.
pub(super) async fn send_line_refund(
    state: &AppState,
    actor: Option<Uuid>,
    order: &OrderRow,
    line: &LineRow,
    why: &str,
    again: bool,
) -> ApiResult<()> {
    let id = order.id;
    let merchant = Merchant::named(state, &order.provider);
    let (Some(merchant), Some(payment)) = (merchant, order.provider_order_id.as_deref()) else {
        return Err(refund_unavailable(&order.provider));
    };
    let Some(amount) = line.refund_amount_cents else {
        return Err(ApiError::internal());
    };
    // A retry: the first try may have gone through without its answer reaching us, so what the
    // provider gave back already is asked before anything is sent again.
    let sent = if again {
        earlier_try(state, &merchant, payment, order, line).await?
    } else {
        Earlier::NotSent
    };
    let refund = match sent {
        Earlier::Sent => Ok(None),
        Earlier::Unclear => {
            return Err(conflict(
                "refund_unclear",
                "The payment provider shows a refund of another amount for this order. Check the order there first.",
            ));
        }
        Earlier::NotSent => merchant.refund_part(payment, amount).await.map(Some),
    };
    let mut conn = errors::conn(state).await?;
    let refund_id = match refund {
        Ok(refund_id) => refund_id,
        Err(err) => {
            let refused = refused(&err) && !(actor.is_none() && refused_for_now(&err));
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            if refused {
                db::cancel_line_refund_request(&mut tx, line.id)
                    .await
                    .map_err(db_error)?;
            }
            record_audit(
                &mut tx,
                actor,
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
            return Err(refund_error_of(&err));
        }
    };

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let current = db::lock_order(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let now_line = db::lock_line(&mut tx, id, line.id)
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
        let days_back = super::take_days_back(&mut tx, id, line.id).await?;
        db::mark_line_refunded(&mut tx, line.id, Some(why), refund_id.as_deref())
            .await
            .map_err(db_error)?;
        record_audit(
            &mut tx,
            actor,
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
                    "subscription_days_revoked": days_back,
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
            db::mark_refunded(&mut tx, id, Some(why), None)
                .await
                .map_err(db_error)?;
            let via = match actor {
                Some(_) => format!("staff_{}_lines", merchant.as_str()),
                None => "sold_out".to_owned(),
            };
            record_audit(
                &mut tx,
                actor,
                Audit::new("shop.order_refunded", "shop_order", &ids::to_text(id)).change(
                    Some(order_json(&current)),
                    Some(json!({ "status": "refunded", "reason": why, "via": via })),
                ),
            )
            .await?;
        }
    }
    tx.commit().await.map_err(sqlx_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mine(item: &str) -> CartLine {
        CartLine {
            item_id: item.to_owned(),
            recipient_id: None,
            recipient_platform: None,
            recipient_login: None,
        }
    }

    fn gift(item: &str, to: Uuid) -> CartLine {
        CartLine {
            recipient_id: Some(ids::to_text(to)),
            ..mine(item)
        }
    }

    #[test]
    fn a_shown_login_is_checked_once_and_only_for_gifts() {
        let buyer = ids::new_id();
        let (a, b) = (ids::new_id(), ids::new_id());
        let (one, two) = (ids::to_text(ids::new_id()), ids::to_text(ids::new_id()));
        let shown = |line: CartLine, platform, login: &str| CartLine {
            recipient_platform: platform,
            recipient_login: Some(login.to_owned()),
            ..line
        };
        let lines = [
            shown(mine(&one), Some(Platform::Twitch), "me"),
            shown(gift(&one, a), Some(Platform::Twitch), "ann"),
            shown(gift(&two, a), Some(Platform::Twitch), " ann "),
            // Without one, or with half of it, the ID counts as it did.
            gift(&one, b),
            shown(gift(&two, b), None, "ben"),
            shown(
                gift(&ids::to_text(ids::new_id()), b),
                Some(Platform::Kick),
                " ",
            ),
        ];
        let wanted = cart_lines(&lines, buyer).unwrap();
        assert_eq!(
            shown_logins(&lines, &wanted, buyer),
            vec![(a, Platform::Twitch, "ann")]
        );
    }

    fn lines_of(n: usize) -> Vec<CartLine> {
        (0..n).map(|_| mine(&ids::to_text(ids::new_id()))).collect()
    }

    /// Three lines at 4,99, paid 17,81 with tax at Stripe.
    fn paid_cart() -> (OrderRow, Vec<LineRow>) {
        let mut order = crate::shop::tests::order_row();
        order.provider = "stripe".into();
        order.is_cart = true;
        order.amount_cents = 1497;
        order.paid_total_cents = Some(1781);
        let line = |position| LineRow {
            id: ids::new_id(),
            order_id: order.id,
            position,
            item_id: ids::new_id(),
            item_name: "Starter".into(),
            amount_cents: 499,
            badge_ids: vec![],
            paint_ids: vec![],
            status: "granted".into(),
            unfulfilled_reason: None,
            refund_reason: None,
            refund_requested_at: None,
            refunded_at: None,
            provider_refund_id: None,
            refund_rejected_at: None,
            refund_amount_cents: None,
            recipient_id: None,
            is_gift: false,
            subscription_days: None,
        };
        let lines = vec![line(0), line(1), line(2)];
        (order, lines)
    }

    fn ask(order: &OrderRow, lines: &mut [LineRow], n: usize) -> i64 {
        let amount = refund_amount(order, lines, &lines[n]);
        lines[n].status = "refund_requested".into();
        lines[n].refund_amount_cents = Some(amount);
        amount
    }

    fn earlier(order: &OrderRow, lines: &[LineRow], n: usize, refunded: i64) -> Earlier {
        earlier_refund(order, lines, &lines[n], refunded)
    }

    #[test]
    fn a_line_keeps_the_amount_it_was_first_asked_for() {
        let (order, mut lines) = paid_cart();
        let a = ask(&order, &mut lines, 0);
        let b = ask(&order, &mut lines, 1);
        assert_eq!((a, b), (593, 594));
        lines[1].status = "refunded".into();
        assert_eq!(refund_amount(&order, &lines, &lines[0]), 593);
        // The last one gets what is left, whatever the order they went in.
        assert_eq!(a + b + ask(&order, &mut lines, 2), 1781);

        // A refusal frees its amount for a later try.
        let (order, mut lines) = paid_cart();
        ask(&order, &mut lines, 0);
        let b = ask(&order, &mut lines, 1);
        lines[0].status = "granted".into();
        lines[0].refund_amount_cents = None;
        let c = ask(&order, &mut lines, 2);
        assert_eq!(b + c + ask(&order, &mut lines, 0), 1781);

        // Refunds from before amounts were kept count with their share.
        let (order, mut lines) = paid_cart();
        lines[0].status = "refunded".into();
        lines[1].status = "refunded".into();
        assert_eq!(ask(&order, &mut lines, 2), 1781 - 1187);

        // Polar refunds prices and adds the tax itself.
        let (mut order, mut lines) = paid_cart();
        order.provider = "polar".into();
        assert_eq!(ask(&order, &mut lines, 0), 499);
        assert_eq!(ask(&order, &mut lines, 1), 499);
    }

    #[test]
    fn a_retried_line_refund_is_never_sent_twice() {
        let (order, mut lines) = paid_cart();
        ask(&order, &mut lines, 0);
        assert_eq!(earlier(&order, &lines, 0, 0), Earlier::NotSent);
        assert_eq!(earlier(&order, &lines, 0, 593), Earlier::Sent);
        // Less or more than it costs: made by hand, staff look first.
        assert_eq!(earlier(&order, &lines, 0, 592), Earlier::Unclear);
        assert_eq!(earlier(&order, &lines, 0, 1000), Earlier::Unclear);

        // Another line refunded in between.
        ask(&order, &mut lines, 1);
        lines[1].status = "refunded".into();
        assert_eq!(earlier(&order, &lines, 0, 594), Earlier::NotSent);
        assert_eq!(earlier(&order, &lines, 0, 1187), Earlier::Sent);
        // That one was reported as failed: whether its money counts isn't known.
        lines[1].refund_rejected_at = Some(Utc::now());
        assert_eq!(earlier(&order, &lines, 0, 0), Earlier::NotSent);
        assert_eq!(earlier(&order, &lines, 0, 594), Earlier::Unclear);
    }

    #[test]
    fn another_open_refund_leaves_a_retry_unclear() {
        let (order, mut lines) = paid_cart();
        ask(&order, &mut lines, 0);
        ask(&order, &mut lines, 1);
        // Neither went through, or both did.
        assert_eq!(earlier(&order, &lines, 0, 0), Earlier::NotSent);
        assert_eq!(earlier(&order, &lines, 0, 1187), Earlier::Sent);
        // One did: only the one whose amount it is was sent, and nothing is sent for the other.
        assert_eq!(earlier(&order, &lines, 1, 594), Earlier::Sent);
        assert_eq!(earlier(&order, &lines, 0, 594), Earlier::Unclear);
        // The same amount twice: it could be either.
        let (mut order, mut lines) = paid_cart();
        order.provider = "polar".into();
        ask(&order, &mut lines, 0);
        ask(&order, &mut lines, 1);
        assert_eq!(earlier(&order, &lines, 0, 499), Earlier::Unclear);
        // One from before amounts were kept may be a cent off.
        let (order, mut lines) = paid_cart();
        ask(&order, &mut lines, 0);
        lines[0].refund_amount_cents = Some(594);
        lines[1].status = "refund_requested".into();
        assert_eq!(earlier(&order, &lines, 0, 594), Earlier::Unclear);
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
            recipient_id: Some("  ".to_owned()),
            ..mine(&item)
        };
        assert_eq!(cart_lines(&[blank], buyer).unwrap()[0].recipient, buyer);
        let bad = CartLine {
            recipient_id: Some("nobody".to_owned()),
            ..mine(&item)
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
