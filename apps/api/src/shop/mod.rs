//! The cosmetics shop (ADR 0016, 0049, 0104): items staff sell, checkouts through cyex.tv's own
//! Stripe or Polar account (`CYEX_TV_PAYMENT_PROVIDER`), fulfilment from the provider's signed webhook
//! only, refunds (to the provider the order was paid through), and orders.
//!
//! - `shop.manage`: create, change and delete items.
//! - `shop.orders`: see every order.
//! - `shop.refund`: refund a one-time order.
//! - Anyone signed in buys for themselves or as a gift (recipient by Twitch or Kick login). An
//!   account that owns every cosmetic in an item can only gift it.
//!
//! A purchase makes entitlements with source `purchase` and the order's ID, and records every
//! cosmetic the order covers (also those owned already) in `shop_order_entitlements`. A refund or
//! chargeback takes back what nothing else covers: no other paid order, no redeemed code, no
//! staff grant (and a selection of it is cleared, which publishes `user.cosmetics_updated`).
//! Staff writes, fulfilments, refunds and payments that give nothing are audited; recipients are
//! notified of what they get and lose.

use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::cosmetics as cdb;
use cyex_tv_db::shop::{self as db, ItemFields, ItemRow, OrderFilter, OrderRow};
use cyex_tv_db::{DbError, DbResult, accounts, ids, reads, subscriptions};
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    Badge, Checkout, CosmeticKind, Order, OrderLine, OrderLineStatus, OrderPage, OrderStatus,
    Paint, Recipient, ShopItem, ShopItemInput,
};
use cyex_tv_shared::{permissions, text};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, holds, holds_any, not_found, parse_id, require_any};
use crate::cosmetics::summary;
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::merchant::{Merchant, MerchantError};
use crate::state::AppState;
use crate::views::time;

mod cart;
mod layout;
mod polar;
mod polar_gift;
mod polar_sub;
mod settings;
mod stripe;

pub use cart::{cart_gift_check, merged as cart_lines_of, refund_order_line, start_cart_checkout};
pub use layout::{layout as shop_layout, save as save_shop_layout};
pub use polar::webhook as polar_webhook;
pub use settings::{
    set_banner as set_shop_banner, set_paused as set_shop_paused, settings as shop_settings,
    status as shop_status,
};
pub use stripe::webhook as stripe_webhook;

/// Unpaid checkouts of one limited item a buyer may have open at once, each holding a copy.
const MAX_UNPAID_COPIES: i64 = 5;

fn too_many_unpaid() -> ApiError {
    conflict(
        "too_many_unpaid",
        "You have several unpaid checkouts of this limited item. Pay one, or wait an hour.",
    )
}
pub const NAME_MAX: usize = 64;
pub const DESCRIPTION_MAX: usize = 500;
pub const PRICE_MAX: u32 = 100_000;
pub const STOCK_MAX: u32 = 1_000_000;
pub const BUNDLE_MAX: usize = 10;
pub const REASON_MAX: usize = 500;

// Errors

/// Staff shop and code writes share the cosmetics writes limit (300 an hour per account).
pub(crate) fn staff_rate_limited(state: &AppState, caller: &Caller) -> ApiResult<()> {
    limited(state, AccountLimit::Cosmetics, caller)
}

/// One use of the per-account `limit`, at what the caller's roles allow. Checkouts, code tries and
/// staff writes have one count per account: they reach a payment provider, guess codes or give
/// things away. Reads count apart for apps and tokens, so they can't use up the person's own.
pub(crate) fn limited(state: &AppState, limit: AccountLimit, caller: &Caller) -> ApiResult<()> {
    let key = match limit {
        AccountLimit::HeavyReads => caller.quota_key(),
        _ => ids::to_text(caller.account_id),
    };
    state
        .limits
        .take(limit, &key, Some(caller.account_id))
        .map_err(|wait| {
            crate::errors::rate_limited_in("Too many attempts. Try again in a while.", wait)
        })
}

pub(crate) fn checkout_unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "checkout_unavailable",
        "Purchases aren't available yet.",
    )
}

/// Staff don't give themselves money back; somebody else decides about what they bought. The owner may.
pub(crate) fn not_ones_own(caller: &Caller, buyer: Option<Uuid>) -> ApiResult<()> {
    if buyer == Some(caller.account_id) && !caller.owner {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can't refund your own purchase. Someone else has to do it.",
        ));
    }
    Ok(())
}

pub(crate) fn provider_error(err: &impl std::fmt::Display) -> ApiError {
    tracing::error!(error = %err, "payment provider call failed");
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "payment_provider_error",
        "Unexpected response from the payment provider. Try again in a moment.",
    )
}

// Checks on input (pure, unit-tested below)

pub fn item_name(raw: &str) -> ApiResult<String> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > NAME_MAX || text::has_unsafe(name, false) {
        return Err(bad("bad_name", "Names must be 1 to 64 characters."));
    }
    Ok(name.to_owned())
}

pub fn description(raw: Option<&str>) -> ApiResult<String> {
    let d = raw.unwrap_or("").trim();
    if d.chars().count() > DESCRIPTION_MAX || text::has_unsafe(d, true) {
        return Err(bad(
            "bad_description",
            "Descriptions can be up to 500 characters.",
        ));
    }
    Ok(d.to_owned())
}

pub fn currency(raw: Option<&str>) -> ApiResult<String> {
    let c = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("EUR");
    if c.len() != 3 || !c.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(bad(
            "bad_currency",
            "Currency must be a 3-letter code, such as EUR.",
        ));
    }
    Ok(c.to_ascii_uppercase())
}

/// A Polar product ID: a lowercase UUID.
pub fn polar_product_id(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(p) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let ok = p.len() == 36
        && p.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        });
    if !ok {
        return Err(bad(
            "bad_polar_product_id",
            "Polar product IDs are lowercase UUIDs, like 3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b90.",
        ));
    }
    Ok(Some(p.to_owned()))
}

pub fn timestamp(raw: Option<&str>) -> ApiResult<Option<DateTime<Utc>>> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            DateTime::parse_from_rfc3339(s)
                .map(|t| t.with_timezone(&Utc))
                .map_err(|_| {
                    bad(
                        "bad_time",
                        "Timestamps must be in RFC 3339 format, such as 2026-12-01T00:00:00Z.",
                    )
                })
        })
        .transpose()
}

/// Badge and paint IDs: each parsed, each once, at least one and at most 10 in all.
pub fn bundle(
    badges: &[String],
    paints: &[String],
    allow_empty: bool,
) -> ApiResult<Vec<(CosmeticKind, Uuid)>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (kind, list) in [(CosmeticKind::Badge, badges), (CosmeticKind::Paint, paints)] {
        for raw in list {
            let id = ids::from_text(raw.trim()).ok_or_else(|| {
                bad(
                    "bad_cosmetics",
                    "One of the badges or paints doesn't exist.",
                )
            })?;
            if seen.insert((kind, id)) {
                out.push((kind, id));
            }
        }
    }
    if (out.is_empty() && !allow_empty) || out.len() > BUNDLE_MAX {
        return Err(bad(
            "bad_cosmetics",
            "An item must include 1 to 10 badges or paints.",
        ));
    }
    Ok(out)
}

/// An item's input, checked: everything but whether its cosmetics exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedItem {
    pub name: String,
    pub description: String,
    pub price_cents: i32,
    pub currency: String,
    pub polar_product_id: Option<String>,
    pub active_from: Option<DateTime<Utc>>,
    pub active_to: Option<DateTime<Utc>>,
    pub stock_limit: Option<i32>,
    pub visible: bool,
    pub sort_order: Option<i32>,
    pub subscription_days: Option<i32>,
    pub bundle: Vec<(CosmeticKind, Uuid)>,
}

/// The most subscription days an item gives: as many as staff give at once.
const DAYS_MAX: u32 = crate::subscription::GRANT_DAYS_MAX.unsigned_abs();

/// Whether saving `to` over `from` decides what subscription days cost: their number, or the price
/// of an item that has some. That is a right of its own, `subscriptions.grant`: with `shop.manage`
/// alone, a day could be sold for a cent.
fn prices_days(from: Option<&ItemRow>, to: &CheckedItem) -> bool {
    to.subscription_days.is_some()
        && from.is_none_or(|from| {
            from.subscription_days != to.subscription_days
                || from.price_cents != to.price_cents
                || from.currency != to.currency
                || from.polar_product_id != to.polar_product_id
        })
}

pub fn item_input(input: &ShopItemInput) -> ApiResult<CheckedItem> {
    let name = item_name(&input.name)?;
    let description = description(input.description.as_deref())?;
    if input.price_cents > PRICE_MAX {
        return Err(bad(
            "bad_price",
            "Price must be between 0 and 100.000 cents.",
        ));
    }
    let active_from = timestamp(input.active_from.as_deref())?;
    let active_to = timestamp(input.active_to.as_deref())?;
    if let (Some(from), Some(to)) = (active_from, active_to)
        && to <= from
    {
        return Err(bad(
            "bad_time",
            "Sale end time must be after the start time.",
        ));
    }
    let stock_limit = match input.stock_limit {
        None => None,
        Some(n) if (1..=STOCK_MAX).contains(&n) => Some(i32::try_from(n).unwrap_or(i32::MAX)),
        Some(_) => {
            return Err(bad(
                "bad_stock",
                "Stock must be 1 to 1.000.000, or empty for unlimited.",
            ));
        }
    };
    let subscription_days = match input.subscription_days {
        None => None,
        Some(n) if (1..=DAYS_MAX).contains(&n) => i32::try_from(n).ok(),
        Some(_) => {
            return Err(bad(
                "bad_days",
                "Subscription days must be 1 to 3.650, or empty for none.",
            ));
        }
    };
    Ok(CheckedItem {
        name,
        description,
        price_cents: i32::try_from(input.price_cents).unwrap_or(i32::MAX),
        currency: currency(input.currency.as_deref())?,
        polar_product_id: polar_product_id(input.polar_product_id.as_deref())?,
        active_from,
        active_to,
        stock_limit,
        visible: input.visible.unwrap_or(false),
        sort_order: input.sort_order,
        subscription_days,
        bundle: bundle(&input.badge_ids, &input.paint_ids, false)?,
    })
}

pub fn refund_reason(raw: &str) -> ApiResult<String> {
    let r = raw.trim();
    let len = r.chars().count();
    if len == 0 || len > REASON_MAX || text::has_unsafe(r, true) {
        return Err(bad(
            "bad_reason",
            "Enter a reason between 1 and 500 characters.",
        ));
    }
    Ok(r.to_owned())
}

/// Page and size, clamped.
pub fn paging(page: Option<u32>, per_page: Option<u32>) -> (i64, i64) {
    let p = crate::paging::Paged::Orders.paging(page, per_page);
    (p.limit, p.offset)
}

/// Every cosmetic of `bundle` exists (`bad_cosmetics` otherwise).
pub(crate) async fn check_exist(
    conn: &mut PgConnection,
    bundle: &[(CosmeticKind, Uuid)],
) -> ApiResult<()> {
    let of = |k: CosmeticKind| -> Vec<Uuid> {
        bundle
            .iter()
            .filter(|(kind, _)| *kind == k)
            .map(|(_, id)| *id)
            .collect()
    };
    let (badges, paints) = (of(CosmeticKind::Badge), of(CosmeticKind::Paint));
    let found_b = cdb::badges(conn, Some(&badges))
        .await
        .map_err(db_error)?
        .len();
    let found_p = cdb::paints(conn, Some(&paints))
        .await
        .map_err(db_error)?
        .len();
    if found_b != badges.len() || found_p != paints.len() {
        return Err(bad(
            "bad_cosmetics",
            "One of the badges or paints doesn't exist.",
        ));
    }
    Ok(())
}

// Views

pub(crate) struct Cosmetics {
    badges: HashMap<Uuid, Badge>,
    paints: HashMap<Uuid, Paint>,
}

impl Cosmetics {
    /// Every badge and paint the bundles name, built once.
    pub(crate) async fn load<'a>(
        state: &AppState,
        conn: &mut PgConnection,
        bundles: impl Iterator<Item = &'a (CosmeticKind, Uuid)>,
    ) -> ApiResult<Self> {
        let (mut b, mut p) = (Vec::new(), Vec::new());
        for (kind, id) in bundles {
            match kind {
                CosmeticKind::Badge => b.push(*id),
                CosmeticKind::Paint => p.push(*id),
            }
        }
        let (badges, paints) =
            crate::cosmetics::build(conn, &state.cdn_url, Some(&b), Some(&p)).await?;
        let key = |id: &str| ids::from_text(id).unwrap_or_default();
        Ok(Self {
            badges: badges.into_iter().map(|x| (key(&x.id), x)).collect(),
            paints: paints.into_iter().map(|x| (key(&x.id), x)).collect(),
        })
    }

    pub(crate) fn of(&self, bundle: &[(CosmeticKind, Uuid)]) -> (Vec<Badge>, Vec<Paint>) {
        let mut badges = Vec::new();
        let mut paints = Vec::new();
        for (kind, id) in bundle {
            match kind {
                CosmeticKind::Badge => badges.extend(self.badges.get(id).cloned()),
                CosmeticKind::Paint => paints.extend(self.paints.get(id).cloned()),
            }
        }
        (badges, paints)
    }
}

fn opt_time(t: Option<DateTime<Utc>>) -> Option<String> {
    t.map(time)
}

/// Items as the API shows them, for `viewer` (whose `owned` flags they get). Checkout price IDs
/// only for `manager` (a holder of `shop.manage`).
async fn item_views(
    state: &AppState,
    conn: &mut PgConnection,
    rows: &[ItemRow],
    viewer: Option<Uuid>,
    manager: bool,
) -> ApiResult<Vec<ShopItem>> {
    let item_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let bundles = db::item_bundles(conn, &item_ids).await.map_err(db_error)?;
    let taken = db::taken(conn, &item_ids).await.map_err(db_error)?;
    let cosmetics = Cosmetics::load(state, conn, bundles.values().flatten()).await?;
    let mut owned: HashSet<(CosmeticKind, Uuid)> = HashSet::new();
    // "All cosmetics" owns the whole catalogue, so every item with something in it is owned.
    let mut everything = false;
    if let Some(account) = viewer {
        everything = cdb::all_cosmetics(conn, account)
            .await
            .map_err(db_error)?
            .is_some();
        for kind in [CosmeticKind::Badge, CosmeticKind::Paint] {
            for id in cdb::owned_rows(conn, kind, account)
                .await
                .map_err(db_error)?
            {
                owned.insert((kind, id));
            }
        }
    }
    let now = Utc::now();
    let empty = Vec::new();
    Ok(rows
        .iter()
        .map(|row| {
            let bundle = bundles.get(&row.id).unwrap_or(&empty);
            let (badges, paints) = cosmetics.of(bundle);
            let stock_left = row.stock_limit.map(|limit| {
                let left = i64::from(limit) - taken.get(&row.id).copied().unwrap_or(0);
                u32::try_from(left.max(0)).unwrap_or(0)
            });
            ShopItem {
                id: ids::to_text(row.id),
                name: row.name.clone(),
                description: row.description.clone(),
                price_cents: u32::try_from(row.price_cents).unwrap_or(0),
                currency: row.currency.clone(),
                polar_product_id: row.polar_product_id.clone().filter(|_| manager),
                available: row.on_sale(now) && !bundle.is_empty() && stock_left != Some(0),
                owned: viewer.is_some()
                    && !bundle.is_empty()
                    && (everything || bundle.iter().all(|c| owned.contains(c))),
                badges,
                paints,
                subscription_days: row.subscription_days.and_then(|n| u32::try_from(n).ok()),
                active_from: opt_time(row.active_from),
                active_to: opt_time(row.active_to),
                stock_limit: row.stock_limit.and_then(|n| u32::try_from(n).ok()),
                stock_left,
                visible: row.visible,
                sort_order: row.sort_order,
                deleted: row.deleted_at.is_some(),
                created_at: time(row.created_at),
                updated_at: time(row.updated_at),
            }
        })
        .collect())
}

async fn one_item(
    state: &AppState,
    conn: &mut PgConnection,
    row: &ItemRow,
    viewer: Option<Uuid>,
    manager: bool,
) -> ApiResult<ShopItem> {
    item_views(state, conn, std::slice::from_ref(row), viewer, manager)
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

/// Who is looking at an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// A holder of `shop.orders`: everything, staff notes included.
    Staff,
    /// A holder of `billing.view` alone: the money, without the staff notes.
    Billing,
    /// A signed-in account: the buyer sees what they paid; a gift's recipient sees no money
    /// fields and no transaction ID.
    Account(Uuid),
}

impl Viewer {
    fn staff(self) -> bool {
        self == Self::Staff
    }

    /// Only the recipient of this order, not its buyer (nor staff).
    fn recipient_only(self, order: &OrderRow) -> bool {
        match self {
            Self::Staff | Self::Billing => false,
            Self::Account(a) => order.account_id != Some(a),
        }
    }
}

/// Orders as the API shows them. Refund reasons are staff notes: only staff (holders of
/// `shop.orders`) see them. A gift's recipient doesn't see what the buyer paid: `amountCents` is
/// 0 and the paid total, its currency and the transaction ID are null. The recipient of gift
/// lines of someone else's cart (ADR 0074) sees the order as a gift to them, with only their
/// lines.
async fn order_views(
    conn: &mut PgConnection,
    rows: &[OrderRow],
    viewer: Viewer,
) -> ApiResult<Vec<Order>> {
    let staff = viewer.staff();
    let carts: Vec<Uuid> = rows.iter().filter(|r| r.is_cart).map(|r| r.id).collect();
    let mut lines = if carts.is_empty() {
        HashMap::new()
    } else {
        db::lines_of(conn, &carts).await.map_err(db_error)?
    };
    let people: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| r.account_id.into_iter().chain(r.recipient_id))
        .chain(lines.values().flatten().filter_map(|l| l.recipient_id))
        .collect();
    let summaries = reads::summaries(conn, &people).await.map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|r| {
            let money = !viewer.recipient_only(r);
            let mut rows = lines.remove(&r.id).unwrap_or_default();
            // Someone else's cart: only the gifts to the viewer.
            let mut gifted = None;
            if let Viewer::Account(me) = viewer
                && r.is_cart
                && !money
            {
                rows.retain(|l| l.shown_to(me));
                gifted = Some(me);
            }
            let (item_id, item_name) = match (gifted, rows.first()) {
                (Some(_), Some(first)) => {
                    let names: Vec<&str> = rows.iter().map(|l| l.item_name.as_str()).collect();
                    (first.item_id, cart::cart_name(&names))
                }
                _ => (r.item_id, r.item_name.clone()),
            };
            let lines = rows
                .iter()
                .map(|l| line_view(l, money, staff, &summaries))
                .collect();
            Order {
                id: ids::to_text(r.id),
                buyer: r.account_id.map(|a| summary(&summaries, a)),
                recipient: gifted.or(r.recipient_id).map(|a| summary(&summaries, a)),
                gift: r.is_gift || gifted.is_some(),
                item_id: ids::to_text(item_id),
                item_name,
                status: order_status(&r.status),
                amount_cents: if money {
                    u32::try_from(r.amount_cents).unwrap_or(0)
                } else {
                    0
                },
                currency: r.currency.clone(),
                paid_total_cents: r
                    .paid_total_cents
                    .and_then(|v| u64::try_from(v).ok())
                    .filter(|_| money),
                paid_currency: r.paid_currency.clone().filter(|_| money),
                provider: r.provider.clone(),
                provider_transaction_id: r.provider_transaction_id.clone().filter(|_| money),
                refund_reason: r.refund_reason.clone().filter(|_| staff),
                created_at: time(r.created_at),
                paid_at: opt_time(r.paid_at),
                refunded_at: opt_time(r.refunded_at),
                failed_at: opt_time(r.failed_at),
                refund_rejected_at: opt_time(r.refund_rejected_at).filter(|_| staff),
                cart: r.is_cart,
                lines,
                sold_out: r.unfulfilled_reason.as_deref() == Some(db::SOLD_OUT),
            }
        })
        .collect())
}

/// A line's status as the API shows it: a refund being sent is still granted (or unfulfilled).
pub fn line_status(line: &db::LineRow) -> OrderLineStatus {
    match line.status.as_str() {
        "granted" => OrderLineStatus::Granted,
        "unfulfilled" => OrderLineStatus::Unfulfilled,
        "refunded" => OrderLineStatus::Refunded,
        "refund_requested" if line.unfulfilled_reason.is_some() => OrderLineStatus::Unfulfilled,
        "refund_requested" => OrderLineStatus::Granted,
        _ => OrderLineStatus::Pending,
    }
}

fn line_view(
    line: &db::LineRow,
    money: bool,
    staff: bool,
    summaries: &HashMap<Uuid, reads::Summary>,
) -> OrderLine {
    OrderLine {
        recipient: line.recipient_id.map(|a| summary(summaries, a)),
        gift: line.is_gift,
        id: ids::to_text(line.id),
        item_id: ids::to_text(line.item_id),
        item_name: line.item_name.clone(),
        amount_cents: if money {
            u32::try_from(line.amount_cents).unwrap_or(0)
        } else {
            0
        },
        status: line_status(line),
        unfulfilled_reason: line.unfulfilled_reason.clone().filter(|_| staff),
        refund_reason: line.refund_reason.clone().filter(|_| staff),
        refunded_at: opt_time(line.refunded_at),
    }
}

/// An order's status as the API shows it: a refund being sent to the provider is still paid.
pub fn order_status(raw: &str) -> OrderStatus {
    match raw {
        "refund_requested" => OrderStatus::Paid,
        other => OrderStatus::parse(other).unwrap_or(OrderStatus::Pending),
    }
}

async fn one_order(conn: &mut PgConnection, row: &OrderRow, viewer: Viewer) -> ApiResult<Order> {
    order_views(conn, std::slice::from_ref(row), viewer)
        .await?
        .pop()
        .ok_or_else(ApiError::internal)
}

fn order_json(order: &OrderRow) -> Value {
    json!({
        "status": order.status,
        "item_id": ids::to_text(order.item_id),
        "account_id": order.account_id.map(ids::to_text),
        "recipient_id": order.recipient_id.map(ids::to_text),
        "provider_transaction_id": order.provider_transaction_id,
    })
}

// Public reads

/// Items on sale now; with `all`, every item that isn't deleted (needs `shop.manage`).
pub async fn items(
    state: &AppState,
    caller: Option<&Caller>,
    all: bool,
) -> ApiResult<Vec<ShopItem>> {
    let mut conn = errors::conn(state).await?;
    if all {
        require_item_staff(&mut conn, caller).await?;
    }
    let manager = all || is_manager(&mut conn, caller).await?;
    let rows = db::items(&mut conn, (!all).then(Utc::now))
        .await
        .map_err(db_error)?;
    item_views(
        state,
        &mut conn,
        &rows,
        caller.map(|c| c.account_id),
        manager,
    )
    .await
}

/// Who sees every shop item as staff: `shop.manage`, `shop.items_view`, and the finer write
/// permissions, which pass the read check of their own area.
const ITEM_STAFF: &[&str] = &[
    permissions::SHOP_MANAGE,
    permissions::SHOP_ITEMS_VIEW,
    permissions::SHOP_ITEMS_EDIT,
    permissions::SHOP_ITEMS_DELETE,
    permissions::SHOP_ITEMS_ARRANGE,
];

/// Refuses everyone who may not see hidden and scheduled items.
async fn require_item_staff(conn: &mut PgConnection, caller: Option<&Caller>) -> ApiResult<()> {
    let caller = caller.ok_or_else(|| {
        ApiError::new(
            StatusCode::UNAUTHORIZED,
            "signed_out",
            "Sign in to use this.",
        )
    })?;
    require_any(conn, caller, ITEM_STAFF).await
}

async fn is_manager(conn: &mut PgConnection, caller: Option<&Caller>) -> ApiResult<bool> {
    match caller {
        Some(c) => holds_any(conn, c, ITEM_STAFF).await,
        None => Ok(false),
    }
}

/// One item: on sale for everyone, any (deleted ones too) for `shop.manage`.
pub async fn item(
    state: &AppState,
    caller: Option<&Caller>,
    id: &str,
) -> ApiResult<Option<ShopItem>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = errors::conn(state).await?;
    let Some(row) = db::get_item(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let manager = is_manager(&mut conn, caller).await?;
    if !row.on_sale(Utc::now()) && !manager {
        return Ok(None);
    }
    one_item(
        state,
        &mut conn,
        &row,
        caller.map(|c| c.account_id),
        manager,
    )
    .await
    .map(Some)
}

// Staff: items

async fn item_write(
    state: &AppState,
    caller: &Caller,
    id: Option<Uuid>,
    input: &ShopItemInput,
) -> ApiResult<ShopItem> {
    let checked = item_input(input)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::SHOP_MANAGE, permissions::SHOP_ITEMS_EDIT],
    )
    .await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    check_exist(&mut tx, &checked.bundle).await?;
    let old = match id {
        // Locked: the check below is of the days and price this replaces.
        Some(id) => Some(
            db::lock_item(&mut tx, id)
                .await
                .map_err(db_error)?
                .filter(|r| r.deleted_at.is_none())
                .ok_or_else(not_found)?,
        ),
        None => None,
    };
    if prices_days(old.as_ref(), &checked) {
        require_any(&mut tx, caller, &[permissions::SUBSCRIPTIONS_GRANT]).await?;
    }
    let before = match &old {
        Some(row) => Some(one_item(state, &mut tx, row, None, true).await?),
        None => None,
    };
    let fields = ItemFields {
        name: &checked.name,
        description: &checked.description,
        price_cents: checked.price_cents,
        currency: &checked.currency,
        polar_product_id: checked.polar_product_id.as_deref(),
        active_from: checked.active_from,
        active_to: checked.active_to,
        stock_limit: checked.stock_limit,
        visible: checked.visible,
        sort_order: checked.sort_order,
        subscription_days: checked.subscription_days,
    };
    let row = match id {
        Some(id) => db::replace_item(&mut tx, id, &fields, &checked.bundle).await,
        None => db::create_item(&mut tx, &fields, &checked.bundle, Some(caller.account_id)).await,
    }
    .map_err(|err| match err {
        DbError::NotFound if id.is_none() => bad(
            "bad_cosmetics",
            "One of the badges or paints doesn't exist.",
        ),
        other => db_error(other),
    })?;
    let item = one_item(state, &mut tx, &row, None, true).await?;
    // Putting a cosmetic on sale releases it: chat clients are told (only when it is on sale now).
    for (kind, cosmetic) in &checked.bundle {
        crate::cosmetics::announce_release(&mut tx, &state.cdn_url, *kind, *cosmetic, false)
            .await?;
    }
    let to_json = |v: &ShopItem| serde_json::to_value(v).unwrap_or(Value::Null);
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new(
            if before.is_some() {
                "shop_item.updated"
            } else {
                "shop_item.created"
            },
            "shop_item",
            &ids::to_text(row.id),
        )
        .change(before.as_ref().map(to_json), Some(to_json(&item))),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(item)
}

pub async fn create_item(
    state: &AppState,
    caller: &Caller,
    input: &ShopItemInput,
) -> ApiResult<ShopItem> {
    item_write(state, caller, None, input).await
}

/// Replaces every field of an item. Orders already made keep their price and name.
pub async fn update_item(
    state: &AppState,
    caller: &Caller,
    id: &str,
    input: &ShopItemInput,
) -> ApiResult<ShopItem> {
    let id = parse_id(id)?;
    item_write(state, caller, Some(id), input).await
}

/// Deletes an item: it is never listed or sold again. Its orders and code batches stay.
pub async fn delete_item(state: &AppState, caller: &Caller, id: &str) -> ApiResult<bool> {
    let id = parse_id(id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::SHOP_MANAGE, permissions::SHOP_ITEMS_DELETE],
    )
    .await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    if !db::delete_item(&mut tx, id).await.map_err(db_error)? {
        return Ok(false);
    }
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop_item.deleted", "shop_item", &ids::to_text(id)).change(None, None),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}

/// The most items one call can put in order.
const ARRANGE_MAX: usize = 1000;

/// The items named, in that order: known IDs, each once.
fn arrangement(ids: &[String]) -> ApiResult<Vec<Uuid>> {
    let wrong = || {
        bad(
            "bad_order",
            "Send each item once, at most 1,000 of them, in the order they should have.",
        )
    };
    if ids.is_empty() || ids.len() > ARRANGE_MAX {
        return Err(wrong());
    }
    let mut seen = HashSet::new();
    ids.iter()
        .map(|raw| {
            ids::from_text(raw.trim())
                .filter(|id| seen.insert(*id))
                .ok_or_else(wrong)
        })
        .collect()
}

/// Puts the shop's items in an order: the first leads the shop, and the shelves follow it. Items
/// left out (made by someone else meanwhile) go after the rest. Returns every item, in order.
pub async fn arrange_items(
    state: &AppState,
    caller: &Caller,
    ids: &[String],
) -> ApiResult<Vec<ShopItem>> {
    let wanted = arrangement(ids)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[permissions::SHOP_MANAGE, permissions::SHOP_ITEMS_ARRANGE],
    )
    .await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let (before, after) = db::arrange_items(&mut tx, &wanted)
        .await
        .map_err(db_error)?;
    if before != after {
        let text = |ids: &[Uuid]| json!(ids.iter().map(|&id| ids::to_text(id)).collect::<Vec<_>>());
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new("shop_items.arranged", "shop", "items")
                .change(Some(text(&before)), Some(text(&after))),
        )
        .await?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    drop(conn);
    items(state, Some(caller), true).await
}

// Checkout

/// The account a gift goes to: a live account with this login on that platform.
async fn recipient_of(state: &AppState, who: &Recipient) -> ApiResult<Uuid> {
    let login = who.login.trim().trim_start_matches('@');
    let missing = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "recipient_not_found",
            "No cyex.tv account found with that login.",
        )
    };
    if login.is_empty() || login.len() > 64 {
        return Err(missing());
    }
    // Asks the platform when our login is old, so no connection is held here.
    let account = crate::account::by_login(state, who.platform, login)
        .await?
        .ok_or_else(missing)?;
    let mut conn = errors::conn(state).await?;
    let live = accounts::get(&mut conn, account)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if !live {
        return Err(missing());
    }
    Ok(account)
}

fn item_unavailable() -> ApiError {
    conflict(
        "item_unavailable",
        "This item isn't available for purchase.",
    )
}

/// Whether the item, as read under its lock, can be bought at `now`: on sale, with cosmetics.
/// Gives what to sell it as: the
/// item's own Polar product when it has one (items from before ADR 0076). `None` through Polar:
/// the checkout makes a one-off product for the order. Always `None` through Stripe, whose
/// checkouts name the price themselves (ADR 0104).
pub fn sellable(
    item: &ItemRow,
    bundle: &[(CosmeticKind, Uuid)],
    now: DateTime<Utc>,
    provider: PaymentProvider,
) -> ApiResult<Option<String>> {
    if !item.on_sale(now) || bundle.is_empty() {
        return Err(item_unavailable());
    }
    match provider {
        PaymentProvider::Polar => Ok(item.polar_product_id.clone()),
        PaymentProvider::Stripe => Ok(None),
    }
}

/// How long a checkout that hasn't got the provider's checkout yet is left to finish.
pub const STARTING_SECS: i64 = 120;

/// What to do with the buyer's pending order for the same item and recipient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reuse {
    /// Its transaction is still open: hand it out again.
    Again,
    /// Another request is making its transaction right now.
    Busy,
    /// Fail it (`replaced`) and start a new one: its hold ran out, or the price changed.
    Replace,
}

/// Whether two bundles hold the same cosmetics, in any order.
fn same_bundle(a: &[(CosmeticKind, Uuid)], b: &[(CosmeticKind, Uuid)]) -> bool {
    let a: HashSet<_> = a.iter().collect();
    let b: HashSet<_> = b.iter().collect();
    a == b
}

/// `bundle` is the item's cosmetics now, read under its lock. An order that sells other
/// cosmetics or another number of subscription days (or was made before orders kept theirs) is
/// replaced, like one with another price.
pub fn reuse_of(
    open: &OrderRow,
    item: &ItemRow,
    bundle: &[(CosmeticKind, Uuid)],
    now: DateTime<Utc>,
    provider: PaymentProvider,
) -> Reuse {
    let age = now - open.created_at;
    if open.provider_transaction_id.is_none() {
        return if age < chrono::Duration::seconds(STARTING_SECS) {
            Reuse::Busy
        } else {
            Reuse::Replace
        };
    }
    // An order made through another provider is replaced, so the buyer gets the chosen one.
    // A one-off Polar product (ADR 0076) stays right while the item still has none of its own.
    let same_price = open.provider == provider.as_str()
        && match provider {
            PaymentProvider::Polar if open.polar_product_one_off => item.polar_product_id.is_none(),
            PaymentProvider::Polar => open.polar_product_id == item.polar_product_id,
            // The price and currency below are all a Stripe checkout is made of.
            PaymentProvider::Stripe => true,
        }
        && open.amount_cents == item.price_cents
        && open.currency == item.currency;
    let same_cosmetics = open.bundle().is_some_and(|b| same_bundle(&b, bundle));
    let same_days = open.subscription_days == item.subscription_days;
    if same_price
        && same_cosmetics
        && same_days
        && age < chrono::Duration::minutes(db::HOLD_MINUTES)
    {
        Reuse::Again
    } else {
        Reuse::Replace
    }
}

async fn checkout_of(
    state: &AppState,
    conn: &mut PgConnection,
    order: &OrderRow,
) -> ApiResult<Checkout> {
    let merchant = Merchant::named(state, &order.provider).ok_or_else(checkout_unavailable)?;
    Ok(Checkout {
        order: one_order(
            conn,
            order,
            Viewer::Account(order.account_id.unwrap_or_default()),
        )
        .await?,
        transaction_id: order
            .provider_transaction_id
            .clone()
            .ok_or_else(ApiError::internal)?,
        checkout_url: order.checkout_url.clone(),
        environment: merchant.environment().to_owned(),
        provider: order.provider.clone(),
    })
}

/// A checkout that didn't get going: the order is failed, and the audit row says why (with
/// the provider's checkout ID when it made one, so staff can find the payment).
async fn checkout_failed(
    conn: &mut PgConnection,
    order: &OrderRow,
    reason: &str,
    transaction_id: Option<&str>,
    error: &str,
) -> ApiResult<()> {
    db::mark_failed(conn, order.id, reason)
        .await
        .map_err(db_error)?;
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.checkout_failed",
            "shop_order",
            &ids::to_text(order.id),
        )
        .change(
            Some(order_json(order)),
            Some(json!({
                "status": "failed",
                "reason": reason,
                "provider_transaction_id": transaction_id,
                "error": error,
            })),
        ),
    )
    .await
}

/// Nobody who may give subscription days away (`subscriptions.grant`), except the owner, buys an
/// item with days for themselves: they also decide what a day costs. What their account holds
/// counts, however they are signed in. A gift to someone else is fine.
pub(super) async fn not_ones_own_days(
    conn: &mut PgConnection,
    caller: &Caller,
    recipient: Uuid,
) -> ApiResult<()> {
    if recipient != caller.account_id || caller.owner {
        return Ok(());
    }
    let held = cyex_tv_db::roles::permissions_of(conn, caller.account_id)
        .await
        .map_err(db_error)?;
    if crate::catalog::has(&held, permissions::SUBSCRIPTIONS_GRANT) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "own_account",
            "You can give subscription days away, so you can't buy an item with days for yourself.",
        ));
    }
    Ok(())
}

/// Refuses `days` more for `recipient` when they would have more than ten years queued, like a
/// gifted subscription (ADR 0053): free days put the next charge off, so there has to be an end.
pub(super) async fn room_for_days(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    days: i32,
) -> ApiResult<()> {
    if crate::subscription_gifts::past_cap(conn, buyer, recipient, days).await? {
        return Err(conflict(
            "subscription_limit_reached",
            if buyer == recipient {
                "You would have more than ten years of subscription queued. This item adds more days."
            } else {
                "They would have more than ten years of subscription queued. This item adds more days."
            },
        ));
    }
    Ok(())
}

/// Starts buying an item, for the caller or as a gift. Makes a pending order and the provider's
/// checkout (through Polar, for an item without a Polar product of its own, a one-off product for
/// the order first; ADR 0076); the website opens it. The order is paid only when the provider's
/// webhook says so. A buyer has at most one pending order per item and recipient: asking again
/// within the hold hands out the same checkout. Refused (`shop_paused`) while the shop is paused.
pub async fn start_checkout(
    state: &AppState,
    caller: &Caller,
    item_id: &str,
    recipient: Option<&Recipient>,
) -> ApiResult<Checkout> {
    let item_id = parse_id(item_id)?;
    limited(state, AccountLimit::Checkout, caller)?;
    let mut conn = errors::conn(state).await?;
    settings::ensure_open(&mut conn).await?;
    let item = db::get_item(&mut conn, item_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if !item.on_sale(Utc::now()) {
        return Err(item_unavailable());
    }
    let provider = state.payment_provider;
    let merchant = Merchant::selling(state).ok_or_else(checkout_unavailable)?;
    let recipient_id = match recipient {
        Some(who) => {
            drop(conn);
            let account = recipient_of(state, who).await?;
            conn = errors::conn(state).await?;
            account
        }
        None => caller.account_id,
    };

    // Everything that decides the sale is read again under the item's lock: staff may have
    // hidden it, changed its price or its cosmetics since the read above.
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let locked = db::lock_item(&mut tx, item.id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let bundle = db::item_bundles(&mut tx, &[locked.id])
        .await
        .map_err(db_error)?
        .remove(&locked.id)
        .unwrap_or_default();
    let product = sellable(&locked, &bundle, Utc::now(), provider)?;
    if locked.subscription_days.is_some() {
        not_ones_own_days(&mut tx, caller, recipient_id).await?;
    }
    // "All cosmetics" owns the whole catalogue (the same rule as the item's `owned` flag).
    let everything = cdb::all_cosmetics(&mut tx, recipient_id)
        .await
        .map_err(db_error)?
        .is_some();
    let owned = db::owned_of(&mut tx, recipient_id, &bundle)
        .await
        .map_err(db_error)?;
    if everything || owned.len() == bundle.len() {
        return Err(conflict(
            "already_owned",
            if recipient_id == caller.account_id {
                "You already own everything in this item. You can still gift it to someone else."
            } else {
                "That account already owns everything in this item."
            },
        ));
    }
    let mut replaced: Option<OrderRow> = None;
    if let Some(open) = db::lock_pending(&mut tx, caller.account_id, locked.id, recipient_id)
        .await
        .map_err(db_error)?
    {
        match reuse_of(&open, &locked, &bundle, Utc::now(), provider) {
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
                    Some(caller.account_id),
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
    if let Some(limit) = locked.stock_limit {
        let taken = db::taken(&mut tx, &[locked.id])
            .await
            .map_err(db_error)?
            .get(&locked.id)
            .copied()
            .unwrap_or(0);
        if taken >= i64::from(limit) {
            return Err(conflict("sold_out", "This item is sold out."));
        }
        // Gifts to different people are separate orders: one buyer can't hold the whole stock.
        let held = db::held_by(&mut tx, caller.account_id, locked.id)
            .await
            .map_err(db_error)?;
        if held >= MAX_UNPAID_COPIES {
            return Err(too_many_unpaid());
        }
    }
    if let Some(days) = locked.subscription_days {
        room_for_days(&mut tx, caller.account_id, recipient_id, days).await?;
    }
    let order = db::create_order_with(
        &mut tx,
        caller.account_id,
        recipient_id,
        &locked,
        &bundle,
        provider.as_str(),
    )
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;

    // No connection is held while the provider answers.
    drop(conn);

    // The replaced checkout can't be paid any more, where the provider can close it.
    if let Some(old) = replaced {
        cancel_transaction(state, &old).await?;
    }

    let made = order_checkout(
        state,
        &merchant,
        &order,
        product,
        &order.item_name,
        caller.account_id,
    )
    .await;
    finish_checkout(state, &order, made).await
}

/// The checkout `order` is paid through. Stripe takes the name and price with the checkout; Polar
/// needs a product, `product` or a one-off one described as `description`. Called with no
/// connection held.
pub(crate) async fn order_checkout(
    state: &AppState,
    merchant: &Merchant,
    order: &OrderRow,
    product: Option<String>,
    description: &str,
    buyer: Uuid,
) -> Result<Transaction, String> {
    match merchant {
        Merchant::Polar(polar) => {
            let product = match product {
                Some(product) => product,
                None => one_off_product(state, polar, order, description).await?,
            };
            polar_checkout(state, polar, &product, order, buyer).await
        }
        Merchant::Stripe(stripe) => stripe_checkout(state, stripe, order, buyer).await,
    }
}

/// A Stripe checkout for `order`, priced at its amount in its currency (tax on top).
async fn stripe_checkout(
    state: &AppState,
    stripe: &crate::stripe::Stripe,
    order: &OrderRow,
    buyer: Uuid,
) -> Result<Transaction, String> {
    let page = format!("{}/shop", state.auth.config().site_origin());
    let made = stripe
        .create_checkout(
            crate::stripe::Sale::Inline {
                name: &order.item_name,
                amount_cents: i64::from(order.amount_cents),
                currency: &order.currency,
            },
            &ids::to_text(buyer),
            &[("cyex_tv_order_id", &ids::to_text(order.id))],
            &format!("{page}?checkout={{CHECKOUT_ID}}"),
            &page,
        )
        .await
        .map_err(|e| e.to_string())?;
    if made.url.is_none() {
        return Err("no usable checkout link".to_owned());
    }
    Ok(Transaction {
        id: made.id,
        url: made.url,
        currency: made.currency,
    })
}

/// What a one-off Polar product is called: our order, shortly.
pub(crate) fn product_name(order: Uuid) -> String {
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

/// Makes the one-off private Polar product `order` is paid as (ADR 0073, 0076): priced at the
/// order's amount in its currency, described as `description`, tagged with the order, and stored
/// on it, so the webhook checks the payment against it and the worker archives it once the order
/// is past checkout. Holds no connection while Polar answers.
async fn one_off_product(
    state: &AppState,
    polar: &crate::polar::Polar,
    order: &OrderRow,
    description: &str,
) -> Result<String, String> {
    let product = polar
        .create_cart_product(
            &product_name(order.id),
            description,
            i64::from(order.amount_cents),
            &order.currency,
            &ids::to_text(order.id),
        )
        .await
        .map_err(|e| format!("polar product: {e}"))?;
    let saving = |e: DbError| format!("saving the polar product: {e}");
    let mut conn = state.db.acquire().await.map_err(|e| saving(e.into()))?;
    db::set_one_off_product(&mut conn, order.id, &product)
        .await
        .map_err(saving)?;
    Ok(product)
}

/// A Polar checkout for `product`, tagged with `order`. A checkout without a usable link, or
/// priced in another currency or below the order's price, is an error: its payment could never
/// match the order.
async fn polar_checkout(
    state: &AppState,
    polar: &crate::polar::Polar,
    product: &str,
    order: &OrderRow,
    buyer: Uuid,
) -> Result<Transaction, String> {
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/shop?checkout={{CHECKOUT_ID}}");
    let account = ids::to_text(buyer);
    let order_text = ids::to_text(order.id);
    match polar
        .create_checkout(product, &order_text, &account, &origin, &success)
        .await
    {
        // The overlay and the hosted page both need the link.
        Ok(c) if c.url.is_none() => Err("no usable checkout link".to_owned()),
        Ok(c)
            if c.currency
                .as_deref()
                .is_some_and(|cur| !cur.eq_ignore_ascii_case(&order.currency))
                || c.total_amount
                    .is_some_and(|t| t < i64::from(order.amount_cents)) =>
        {
            Err(format!(
                "polar checkout is {} {}, the order {} {}",
                c.total_amount.unwrap_or_default(),
                c.currency.as_deref().unwrap_or("?"),
                order.amount_cents,
                order.currency
            ))
        }
        Ok(c) => Ok(Transaction {
            id: c.id,
            url: c.url,
            currency: c.currency,
        }),
        Err(e) => Err(e.to_string()),
    }
}

/// Stores the provider's checkout on an order, on a connection of its own.
async fn save_transaction(state: &AppState, order: Uuid, t: &Transaction) -> DbResult<OrderRow> {
    let mut conn = state.db.acquire().await?;
    db::set_transaction(
        &mut conn,
        order,
        &t.id,
        t.currency.as_deref(),
        t.url.as_deref(),
    )
    .await
}

/// Stores the provider's checkout on `order` (trying twice), or fails the order and says why.
/// Called with no connection held.
pub(crate) async fn finish_checkout(
    state: &AppState,
    order: &OrderRow,
    made: Result<Transaction, String>,
) -> ApiResult<Checkout> {
    let order_text = ids::to_text(order.id);
    let transaction = match made {
        Ok(t) => t,
        Err(err) => {
            let mut conn = errors::conn(state).await?;
            checkout_failed(&mut conn, order, db::failed::PROVIDER_ERROR, None, &err).await?;
            return Err(provider_error(&err));
        }
    };
    let saved = match save_transaction(state, order.id, &transaction).await {
        Ok(row) => Ok(row),
        Err(first) => {
            tracing::warn!(error = %first, txn = %transaction.id, "saving the provider's checkout failed; trying again");
            save_transaction(state, order.id, &transaction).await
        }
    };
    let order = match saved {
        Ok(row) => row,
        Err(err) => {
            // The provider has a checkout we couldn't tie to the order. It is never fulfilled
            // automatically; the audit row (and this log line) name it for staff.
            tracing::error!(error = %err, txn = %transaction.id, order = %order_text, "the provider's checkout wasn't saved on its order");
            let mut conn = errors::conn(state).await?;
            checkout_failed(
                &mut conn,
                order,
                db::failed::TRANSACTION_NOT_SAVED,
                Some(&transaction.id),
                &err.to_string(),
            )
            .await?;
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "checkout_failed",
                "Couldn't start checkout. You weren't charged. Try again in a moment.",
            ));
        }
    };
    let mut conn = errors::conn(state).await?;
    if order.provider == "stripe" {
        // Its copy is held, and the page handed out again, only for so long: later it would sell at an
        // old price, or take money for the last copy someone else has.
        let wait = chrono::Duration::minutes(db::HOLD_MINUTES + CLOSE_MARGIN_MINUTES);
        cyex_tv_db::polar_subscriptions::queue_close_checkout(&mut conn, &transaction.id, wait)
            .await
            .map_err(db_error)?;
    }
    checkout_of(state, &mut conn, &order).await
}

/// How long after its hold an order's Stripe checkout is closed: one handed out again in the hold's
/// last minute can still be finished.
const CLOSE_MARGIN_MINUTES: i64 = 15;

/// A checkout the provider made, in the terms both share.
pub(crate) struct Transaction {
    id: String,
    url: Option<String>,
    currency: Option<String>,
}

/// Ends the Stripe checkout of a replaced order, so its old checkout can't be paid. When the provider says no (it was paid meanwhile, or is down), the
/// order is flagged and audited (`shop.transaction_cancel_failed`), and a late payment is still
/// taken. Polar has no cancel call: its order is closed locally only, its checkout expires by
/// itself after a day, and a payment before that is still taken (the order isn't marked
/// cancelled). Called with no connection held.
pub async fn cancel_transaction(state: &AppState, order: &OrderRow) -> ApiResult<()> {
    let Some(txn) = order.provider_transaction_id.as_deref() else {
        return Ok(());
    };
    let canceled = match order.provider.as_str() {
        "stripe" => match Merchant::named(state, "stripe") {
            Some(Merchant::Stripe(stripe)) => {
                stripe.expire_checkout(txn).await.map_err(|e| e.to_string())
            }
            _ => return Ok(()),
        },
        _ => return Ok(()),
    };
    let mut conn = errors::conn(state).await?;
    match canceled {
        Ok(()) => {
            db::mark_canceled(&mut conn, order.id)
                .await
                .map_err(db_error)?;
        }
        Err(err) => {
            tracing::warn!(error = %err, %txn, order = %ids::to_text(order.id), "cancelling an old checkout failed; a late payment is still taken");
            if db::mark_cancel_failed(&mut conn, order.id)
                .await
                .map_err(db_error)?
            {
                record_audit(
                    &mut conn,
                    None,
                    Audit::new(
                        "shop.transaction_cancel_failed",
                        "shop_order",
                        &ids::to_text(order.id),
                    )
                    .change(
                        Some(order_json(order)),
                        Some(json!({
                            "provider_transaction_id": txn,
                            "reason": db::failed::REPLACED,
                            "error": err,
                        })),
                    ),
                )
                .await?;
            }
        }
    }
    Ok(())
}

// Orders

/// Orders the caller bought, and gifts they got once paid, newest first.
pub async fn my_orders(
    state: &AppState,
    caller: &Caller,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<OrderPage> {
    let (limit, offset) = paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    let filter = OrderFilter {
        party: Some(caller.account_id),
        ..OrderFilter::default()
    };
    let (rows, total) = db::orders(&mut conn, &filter, limit, offset)
        .await
        .map_err(db_error)?;
    Ok(OrderPage {
        items: order_views(&mut conn, &rows, Viewer::Account(caller.account_id)).await?,
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// One order, for its buyer, its recipient (once paid), or `shop.orders`. Poll it after a
/// checkout.
pub async fn order(state: &AppState, caller: &Caller, id: &str) -> ApiResult<Option<Order>> {
    let Some(id) = ids::from_text(id.trim()) else {
        return Ok(None);
    };
    let mut conn = errors::conn(state).await?;
    let Some(row) = db::get_order(&mut conn, id).await.map_err(db_error)? else {
        return Ok(None);
    };
    let gifted = row.is_cart
        && row.shown_to_recipient()
        && db::order_lines(&mut conn, row.id)
            .await
            .map_err(db_error)?
            .iter()
            .any(|l| l.shown_to(caller.account_id));
    let party = row.account_id == Some(caller.account_id)
        || (row.recipient_id == Some(caller.account_id) && row.shown_to_recipient())
        || gifted;
    let staff = holds(&mut conn, caller, permissions::SHOP_ORDERS).await?;
    if !party && !staff {
        return Ok(None);
    }
    let viewer = if staff {
        Viewer::Staff
    } else {
        Viewer::Account(caller.account_id)
    };
    one_order(&mut conn, &row, viewer).await.map(Some)
}

/// Every order, newest first, narrowed by status, account (bought or received) and item. Needs
/// `shop.orders`; `billing.view` reads one account's, without the staff notes.
#[allow(clippy::too_many_arguments)]
pub async fn orders(
    state: &AppState,
    caller: &Caller,
    status: Option<OrderStatus>,
    account_id: Option<&str>,
    item_id: Option<&str>,
    page: Option<u32>,
    per_page: Option<u32>,
) -> ApiResult<OrderPage> {
    let filter_id = |raw: Option<&str>| {
        raw.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(parse_id)
            .transpose()
    };
    let account = filter_id(account_id)?;
    let item = filter_id(item_id)?;
    let (limit, offset) = paging(page, per_page);
    let mut conn = errors::conn(state).await?;
    // `billing.view` reads one account's orders (the staff account page); every order needs
    // `shop.orders` (refunds are `shop.refund`).
    let billing = account.is_some() && holds(&mut conn, caller, permissions::BILLING_VIEW).await?;
    let viewer = if billing && !holds(&mut conn, caller, permissions::SHOP_ORDERS).await? {
        Viewer::Billing
    } else {
        require_any(&mut conn, caller, &[permissions::SHOP_ORDERS]).await?;
        Viewer::Staff
    };
    let filter = OrderFilter {
        account,
        status: status.map(OrderStatus::as_str),
        item,
        party: None,
    };
    let (rows, total) = db::orders(&mut conn, &filter, limit, offset)
        .await
        .map_err(db_error)?;
    Ok(OrderPage {
        items: order_views(&mut conn, &rows, viewer).await?,
        total: u64::try_from(total).unwrap_or(0),
    })
}

/// Tells `account` about cosmetics it got (`cosmetic.granted`) or lost (`cosmetic.revoked`),
/// one notification each, with the payload `grantCosmetic` and `revokeCosmetic` use plus
/// `source` (`purchase` or `code`) and, for orders, `order_id`.
pub(crate) async fn notify_cosmetics(
    conn: &mut PgConnection,
    account: Uuid,
    kind: &str,
    cosmetics: &[(CosmeticKind, Uuid)],
    source: &str,
    reason: &str,
    order: Option<Uuid>,
) -> ApiResult<()> {
    for (k, id) in cosmetics {
        let name = crate::cosmetics::cosmetic_display_name(conn, *k, *id).await?;
        let mut payload = json!({
            "kind": k.as_str(),
            "cosmetic_id": ids::to_text(*id),
            "name": name,
            "reason": reason,
            "source": source,
        });
        if let Some(order) = order {
            payload["order_id"] = json!(ids::to_text(order));
        }
        crate::account::notify(conn, account, kind, &payload).await?;
    }
    Ok(())
}

/// Takes back what an order covers (what nothing else covers) and marks it refunded. A
/// selection of a taken-back cosmetic is cleared and published, and the recipient is told.
async fn reverse(
    conn: &mut PgConnection,
    order: &OrderRow,
    actor: Option<Uuid>,
    reason: Option<&str>,
    adjustment_id: Option<&str>,
    via: &str,
) -> ApiResult<OrderRow> {
    // Everyone the order gave something: its recipient, and a cart's gift recipients (ADR 0074).
    let mut recipients: Vec<Uuid> = order.recipient_id.into_iter().collect();
    if order.is_cart {
        recipients.extend(
            db::order_lines(conn, order.id)
                .await
                .map_err(db_error)?
                .iter()
                .filter_map(|l| l.recipient_id),
        );
    }
    recipients.sort();
    recipients.dedup();
    let mut before = Vec::with_capacity(recipients.len());
    for r in &recipients {
        before.push(cdb::selection(conn, *r).await.map_err(db_error)?);
    }
    // In one order, so two refunds of carts for the same people can't wait for each other.
    accounts::lock_all(conn, &recipients)
        .await
        .map_err(db_error)?;
    let revoked = db::revoke_order(conn, order.id).await.map_err(db_error)?;
    let mut sales = vec![order.id];
    if order.is_cart {
        sales = db::order_lines(conn, order.id)
            .await
            .map_err(db_error)?
            .iter()
            .map(|l| l.id)
            .collect();
    }
    let mut days_back = Vec::new();
    for sale in sales {
        days_back.extend(take_days_back(conn, order.id, sale).await?);
    }
    for (r, before) in recipients.iter().zip(before) {
        let after = cdb::selection(conn, *r).await.map_err(db_error)?;
        if after != before {
            crate::cosmetics::publish_selection(conn, *r).await?;
        }
    }
    let row = db::mark_refunded(conn, order.id, reason, adjustment_id)
        .await
        .map_err(db_error)?;
    if order.is_cart {
        db::mark_lines_refunded(conn, order.id)
            .await
            .map_err(db_error)?;
    }
    record_audit(
        conn,
        actor,
        Audit::new("shop.order_refunded", "shop_order", &ids::to_text(order.id)).change(
            Some(order_json(order)),
            Some(json!({
                "status": "refunded",
                "reason": reason,
                "via": via,
                "provider_adjustment_id": adjustment_id,
                "revoked": revoked
                    .iter()
                    .map(|(k, _, c)| json!({ "kind": k.as_str(), "cosmetic_id": ids::to_text(*c) }))
                    .collect::<Vec<_>>(),
                "subscription_days_revoked": days_back,
            })),
        ),
    )
    .await?;
    // The staff reason is a staff note; the recipient only hears that the order was refunded.
    let mut by_account: HashMap<Uuid, Vec<(CosmeticKind, Uuid)>> = HashMap::new();
    for (k, a, c) in revoked {
        by_account.entry(a).or_default().push((k, c));
    }
    let told = "Order refunded";
    for (account, list) in by_account {
        notify_cosmetics(
            conn,
            account,
            "cosmetic.revoked",
            &list,
            "purchase",
            told,
            Some(order.id),
        )
        .await?;
    }
    Ok(row)
}

/// Whether a provider's answer to a refund was a refusal, so nothing was refunded: a 4xx other
/// than 408 and 429, or a refund the provider reports as failed (Polar's 200 with status
/// `failed`). Anything else (a timeout, a dropped connection, 408, 429, a 5xx, an answer that
/// couldn't be read) leaves it unknown: the refund may still go through.
pub(crate) fn refund_refused(status: u16) -> bool {
    status == 200 || ((400..500).contains(&status) && !matches!(status, 408 | 429))
}

/// [`refund_refused`] for a Polar or Stripe error. Not configured: nothing was sent.
pub(crate) fn refused(err: &MerchantError) -> bool {
    err.not_configured()
        || err
            .answer()
            .is_some_and(|(status, _)| refund_refused(status))
}

/// A refusal that says nothing about the payment: the provider isn't set up, or its key is wrong or
/// may not refund. A refund nobody asked for by hand is sent again until that is put right.
pub(crate) fn refused_for_now(err: &MerchantError) -> bool {
    err.not_configured()
        || err
            .answer()
            .is_some_and(|(status, _)| matches!(status, 401 | 403))
}

/// A refund whose outcome the provider didn't tell: the request stays marked, so it isn't sent
/// again before [`REFUND_RETRY_MINUTES`] (the provider's webhook settles it meanwhile).
fn refund_unknown(provider: &str) -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "refund_failed",
        format!(
            "{provider} didn't answer. The refund may still go through; try again in 10 minutes if the payment isn't marked refunded."
        ),
    )
}

/// The refund can't be asked for: the provider that took the payment isn't set up.
pub(crate) fn refund_unavailable(provider: &str) -> ApiError {
    let message = match provider {
        "polar" => "Polar refunds aren't available right now. Nothing was changed.",
        "stripe" => "Stripe refunds aren't available right now. Nothing was changed.",
        // It won't come back (ADR 0108), so waiting doesn't help.
        _ => {
            "The provider that took this payment isn't connected any more. Refund it in its own dashboard. Nothing was changed."
        }
    };
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "refund_unavailable",
        message,
    )
}

/// What staff are told about a failed Polar or Stripe refund. Both answer a payment that was
/// refunded already with an error naming it.
pub(crate) fn refund_error_of(err: &MerchantError) -> ApiError {
    let name = err.label();
    tracing::error!(error = %err, provider = name, "refund failed");
    if !refused(err) {
        return refund_unknown(name);
    }
    if err.refunded_already() {
        return conflict(
            "already_refunded",
            &format!(
                "{name} reports this payment has already been refunded. Nothing was changed; {name}'s webhook will update the order."
            ),
        );
    }
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "refund_failed",
        format!("{name} rejected the refund. Nothing was changed."),
    )
}

/// A staff refund left as requested this long (the api stopped between asking the provider and
/// finishing) may be tried again. The provider answers a duplicate as refunded already.
pub const REFUND_RETRY_MINUTES: i64 = 10;

/// Refunds a paid order (needs `shop.refund`). The refund is recorded as requested first, then
/// the provider is asked for a full refund (when the order has a payment there)
/// without holding the order's lock, then the cosmetics are taken back. When the provider says no, the
/// order is paid again.
pub async fn refund_order(
    state: &AppState,
    caller: &Caller,
    id: &str,
    reason: &str,
) -> ApiResult<Order> {
    let id = parse_id(id)?;
    let why = refund_reason(reason)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::SHOP_REFUND]).await?;
    staff_rate_limited(state, caller)?;

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let order = db::lock_order(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    not_ones_own(caller, order.account_id)?;
    let stuck = order
        .refund_requested_at
        .is_some_and(|t| Utc::now() - t >= chrono::Duration::minutes(REFUND_RETRY_MINUTES));
    match order.status.as_str() {
        "paid" => {}
        "refund_requested" if stuck => {}
        "refund_requested" => {
            return Err(conflict(
                "refund_in_progress",
                "A refund of this order is under way already.",
            ));
        }
        _ => {
            return Err(conflict(
                "not_refundable",
                "Only paid orders can be refunded.",
            ));
        }
    }
    // A cart with a line refund under way waits for it (ADR 0073).
    if order.is_cart
        && db::order_lines(&mut tx, order.id)
            .await
            .map_err(db_error)?
            .iter()
            .any(|l| l.status == "refund_requested")
    {
        return Err(conflict(
            "refund_in_progress",
            "A refund of an item in this order is under way already.",
        ));
    }
    // Never take the cosmetics back without refunding the payment, through the provider the
    // order was paid through (not the one new checkouts use).
    let ready = Merchant::named(state, &order.provider).is_some();
    if !ready && order.provider_transaction_id.is_some() {
        return Err(refund_unavailable(&order.provider));
    }
    // The refund names its payment and the amount paid.
    if order.provider_transaction_id.is_some()
        && (order.provider_order_id.is_none() || order.paid_total_cents.is_none())
    {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "refund_unavailable",
            "This payment can't be refunded from here yet. Nothing was changed.",
        ));
    }
    db::mark_refund_requested(&mut tx, id, &why)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop.refund_requested", "shop_order", &ids::to_text(id)).change(
            Some(order_json(&order)),
            Some(json!({ "status": "refund_requested", "reason": why, "retry": stuck })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    // No connection is held while the provider answers.
    drop(conn);
    let row = send_refund(state, Some(caller.account_id), &order, &why).await?;
    let mut conn = errors::conn(state).await?;
    one_order(&mut conn, &row, Viewer::Staff).await
}

/// Asks the provider for the full refund `order` is marked for and finishes it: what the order
/// gave is taken back, or a refusal makes it paid again. `actor` is the staff member who asked,
/// `None` for a payment that found its item sold out. Called with no connection held.
async fn send_refund(
    state: &AppState,
    actor: Option<Uuid>,
    order: &OrderRow,
    why: &str,
) -> ApiResult<OrderRow> {
    let id = order.id;
    // On an error: what went wrong, what staff are told, and whether the provider refused (else
    // the outcome is unknown and the request stays marked).
    let refunded: Result<Option<String>, (String, ApiError, bool)> =
        if order.provider_transaction_id.is_none() {
            Ok(None)
        } else {
            let merchant = Merchant::named(state, &order.provider);
            match (merchant, &order.provider_order_id, order.paid_total_cents) {
                (Some(merchant), Some(payment), Some(cents)) => {
                    match merchant.refund(payment, cents).await {
                        // Nobody asked by hand: an earlier try got through, unheard.
                        Err(e) if actor.is_none() && e.refunded_already() => Ok(None),
                        sent => sent.map(Some).map_err(|e| {
                            let kept = actor.is_none() && refused_for_now(&e);
                            (e.to_string(), refund_error_of(&e), refused(&e) && !kept)
                        }),
                    }
                }
                _ => Err((
                    format!("{} isn't set up", order.provider),
                    refund_unavailable(&order.provider),
                    actor.is_some(),
                )),
            }
        };
    let mut conn = errors::conn(state).await?;
    let adjustment = match refunded {
        Ok(adjustment) => adjustment,
        Err((error, shown, refused)) => {
            let mut tx = conn.begin().await.map_err(sqlx_error)?;
            // Only a refusal makes the order refundable again; an unknown outcome stays
            // requested (retried after REFUND_RETRY_MINUTES, settled by the webhook).
            if refused
                && let Some(now) = db::lock_order(&mut tx, id).await.map_err(db_error)?
                && now.status == "refund_requested"
            {
                db::cancel_refund_request(&mut tx, id)
                    .await
                    .map_err(db_error)?;
            }
            let outcome = if refused { "refused" } else { "unknown" };
            record_audit(
                &mut tx,
                actor,
                Audit::new("shop.refund_failed", "shop_order", &ids::to_text(id))
                    .change(None, Some(json!({ "error": error, "outcome": outcome }))),
            )
            .await?;
            tx.commit().await.map_err(sqlx_error)?;
            return Err(shown);
        }
    };
    let via = match (actor, &adjustment, order.provider.as_str()) {
        (None, _, _) => "sold_out",
        (Some(_), None, _) => "staff_local",
        (_, _, "stripe") => "staff_stripe",
        _ => "staff_polar",
    };

    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let current = db::lock_order(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    let row = if current.status == "refund_requested" {
        reverse(
            &mut tx,
            &current,
            actor,
            Some(why),
            adjustment.as_deref(),
            via,
        )
        .await?
    } else {
        // The provider's webhook finished it while the provider was being asked.
        match adjustment.as_deref() {
            Some(a) if current.provider_adjustment_id.is_none() => {
                db::set_adjustment(&mut tx, id, a).await.map_err(db_error)?
            }
            _ => current,
        }
    };
    tx.commit().await.map_err(sqlx_error)?;
    Ok(row)
}

/// What staff see as the reason of a refund nobody asked for: the item had sold out.
const SOLD_OUT_REFUND: &str = "Sold out before the payment arrived";

/// Tells a buyer that an item they paid for had sold out and that its price goes back.
async fn tell_sold_out(conn: &mut PgConnection, order: &OrderRow, item: &str) -> ApiResult<()> {
    let Some(buyer) = order.account_id else {
        return Ok(());
    };
    crate::account::notify(
        conn,
        buyer,
        "order.sold_out",
        &json!({ "order_id": ids::to_text(order.id), "name": item }),
    )
    .await
}

/// The payment of a one-item order whose copy went to someone else after its hold ran out: paid
/// with nothing given, and its refund is marked as requested. Returns the order, to refund once
/// the webhook's transaction is committed ([`refund_sold_out`]).
async fn paid_sold_out(conn: &mut PgConnection, order: &OrderRow, paid: &Paid) -> ApiResult<Uuid> {
    let row = db::mark_paid(conn, order.id, paid.total, paid.currency.as_deref())
        .await
        .map_err(db_error)?;
    keep_provider_order(conn, &row, paid).await?;
    db::mark_sold_out(conn, row.id).await.map_err(db_error)?;
    paid_unfulfilled(conn, &row, &paid.reference, "paid", db::SOLD_OUT).await?;
    db::mark_refund_requested(conn, row.id, SOLD_OUT_REFUND)
        .await
        .map_err(db_error)?;
    record_audit(
        conn,
        None,
        Audit::new("shop.refund_requested", "shop_order", &ids::to_text(row.id)).change(
            Some(order_json(&row)),
            Some(json!({ "status": "refund_requested", "reason": SOLD_OUT_REFUND })),
        ),
    )
    .await?;
    tell_sold_out(conn, &row, &row.item_name).await?;
    Ok(row.id)
}

/// Sends the refund a committed webhook left due, as a staff refund is sent. It runs in a task of
/// its own, so a provider that stops waiting for the webhook's answer doesn't end it halfway. One
/// that doesn't get through is sent again ([`refund_due`]).
async fn refund_sold_out(state: &AppState, due: Option<Uuid>) {
    let Some(order) = due else { return };
    let state = state.clone();
    let sent = tokio::spawn(async move { send_sold_out(&state, order, false).await }).await;
    if !matches!(sent, Ok(Ok(()))) {
        tracing::error!(order = %ids::to_text(order), ?sent, "refunding a sold out item failed; it is tried again");
    }
}

/// Sends the refunds of sold out items again that didn't get through with their payment: the
/// provider was away, or the api stopped. Run every minute.
pub async fn refund_due(state: &AppState) -> ApiResult<()> {
    let mut conn = errors::conn(state).await?;
    let due = db::claim_sold_out_refunds(&mut conn, 20)
        .await
        .map_err(db_error)?;
    drop(conn);
    for order in due {
        if let Err(err) = send_sold_out(state, order, true).await {
            tracing::error!(order = %ids::to_text(order), error = %err.message, "refunding a sold out item failed; it is tried again");
        }
    }
    Ok(())
}

/// Sends what `id` still owes its buyer: the whole order, or the lines of a cart that had sold
/// out. `again`: an earlier try may have got through without its answer reaching us.
async fn send_sold_out(state: &AppState, id: Uuid, again: bool) -> ApiResult<()> {
    let mut conn = errors::conn(state).await?;
    let order = db::get_order(&mut conn, id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)?;
    if !order.is_cart {
        drop(conn);
        if order.status != "refund_requested" {
            return Ok(());
        }
        return send_refund(state, None, &order, SOLD_OUT_REFUND)
            .await
            .map(drop);
    }
    let lines = cart::sold_out_to_refund(&mut conn, &order).await?;
    drop(conn);
    let mut out = Ok(());
    for line in &lines {
        let sent = cart::send_line_refund(state, None, &order, line, SOLD_OUT_REFUND, again).await;
        out = out.and(sent);
    }
    out
}

// Payments the providers' webhooks report

/// A payment that gave nothing, for staff to look at (and usually refund): the audit row
/// `shop.order_paid_unfulfilled` with the transaction, the order's status and why.
async fn paid_unfulfilled(
    conn: &mut PgConnection,
    order: &OrderRow,
    transaction: &Value,
    status: &str,
    reason: &str,
) -> ApiResult<()> {
    tracing::warn!(order = %ids::to_text(order.id), reason, "payment gave nothing; check it by hand");
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.order_paid_unfulfilled",
            "shop_order",
            &ids::to_text(order.id),
        )
        .change(
            Some(order_json(order)),
            Some(json!({
                "provider_transaction_id": transaction,
                "status": status,
                "reason": reason,
            })),
        ),
    )
    .await
}

/// A time in a provider's event.
fn time_in(value: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// What a provider says was paid, in the terms both share.
struct Paid {
    /// The provider's transaction (or checkout) ID, for the audit rows.
    reference: Value,
    /// Tax included, in the lowest unit.
    total: Option<i64>,
    currency: Option<String>,
    /// Polar's order ID, kept for refunds.
    provider_order_id: Option<String>,
    /// When it was paid, as the provider says.
    at: Option<DateTime<Utc>>,
    /// What the audit row of a mismatch shows besides the reason.
    detail: Value,
}

/// A payment for `order` (found, and checked against it as `check`): gives the cosmetics once,
/// whichever provider took it. A payment that comes after the order's hold ran out gets a copy
/// of a limited item only while one is left; else the refund to send is returned. The limited
/// items are locked already ([`db::lock_stock_of`]).
async fn settle(
    conn: &mut PgConnection,
    order: OrderRow,
    check: Result<(), &'static str>,
    paid: Paid,
) -> ApiResult<Option<Uuid>> {
    if !order.takes_payment() {
        // Paid before (a replay under a new event) needs nothing. A payment for an order that
        // was never paid and can't take it (cancelled at the provider, or failed before its checkout
        // opened) gives nothing: staff refund it.
        if order.paid_at.is_none() {
            let why = format!(
                "order_{}{}",
                order.status,
                order
                    .failed_reason
                    .as_deref()
                    .map(|r| format!("_{r}"))
                    .unwrap_or_default()
            );
            paid_unfulfilled(conn, &order, &paid.reference, &order.status, &why).await?;
        }
        return Ok(None);
    }
    if let Err(why) = check {
        tracing::warn!(order = %ids::to_text(order.id), why, "payment doesn't match its order; not fulfilled");
        let mut after = paid.detail.clone();
        after["why"] = json!(why);
        after["transaction"] = paid.reference.clone();
        record_audit(
            conn,
            None,
            Audit::new("shop.order_mismatch", "shop_order", &ids::to_text(order.id))
                .change(Some(order_json(&order)), Some(after)),
        )
        .await?;
        return Ok(None);
    }
    if order.is_cart {
        return cart::settle_cart(conn, order, paid).await;
    }
    let left = db::copies_left(conn, order.id, &[order.item_id], paid.at)
        .await
        .map_err(db_error)?;
    if left.get(&order.item_id).is_some_and(|n| *n <= 0) {
        return paid_sold_out(conn, &order, &paid).await.map(Some);
    }
    // What was sold at checkout; orders from before the snapshot get the item's cosmetics now.
    let sold_bundle = match order.bundle() {
        Some(b) => b,
        None => db::item_bundles(conn, &[order.item_id])
            .await
            .map_err(db_error)?
            .remove(&order.item_id)
            .unwrap_or_default(),
    };
    // Staff may have deleted a cosmetic since; what is left is granted.
    let bundle = existing(conn, &sold_bundle).await?;
    if bundle.is_empty() && order.subscription_days.is_none() {
        let row = db::mark_paid(conn, order.id, paid.total, paid.currency.as_deref())
            .await
            .map_err(db_error)?;
        keep_provider_order(conn, &row, &paid).await?;
        paid_unfulfilled(conn, &row, &paid.reference, "paid", "item_empty").await?;
        return Ok(None);
    }
    if order.subscription_days.is_some() {
        // Before anything of theirs is touched: giving days locks the account.
        accounts::lock_all(conn, order.recipient_id.as_slice())
            .await
            .map_err(db_error)?;
    }
    // Never to a deleted account.
    let recipient = match order.recipient_id {
        Some(r) => accounts::get(conn, r)
            .await
            .map_err(db_error)?
            .filter(|a| a.deleted_at.is_none())
            .map(|a| a.id),
        None => None,
    };
    let mut granted = Vec::new();
    if let Some(recipient) = recipient {
        let reason = format!("Order {}", ids::to_text(order.id));
        for (kind, cosmetic) in &bundle {
            db::link_order(conn, order.id, recipient, *kind, *cosmetic)
                .await
                .map_err(db_error)?;
            if db::grant_from(
                conn,
                *kind,
                recipient,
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
    }
    let mut days = None;
    if let Some((recipient, n)) = recipient.zip(order.subscription_days) {
        days = give_days(conn, &order, order.id, recipient, &order.item_name, n).await?;
    }
    let total = paid.total;
    let currency = paid.currency.as_deref();
    let row = db::mark_paid(conn, order.id, total, currency)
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
                "paid_total_cents": total,
                "paid_currency": currency,
                "granted": granted
                    .iter()
                    .map(|(k, c)| json!({ "kind": k.as_str(), "cosmetic_id": ids::to_text(*c) }))
                    .collect::<Vec<_>>(),
                "subscription": days,
            })),
        ),
    )
    .await?;
    match recipient {
        None => {
            let why = if order.recipient_id.is_none() {
                "recipient_gone"
            } else {
                "recipient_deleted"
            };
            paid_unfulfilled(conn, &row, &paid.reference, "paid", why).await?;
        }
        Some(_) if granted.is_empty() && days.is_none() => {
            // Everything was owned already, say through two checkouts paid at the same time.
            record_audit(
                conn,
                None,
                Audit::new(
                    "shop.order_paid_no_grant",
                    "shop_order",
                    &ids::to_text(order.id),
                )
                .change(
                    None,
                    Some(json!({
                        "provider_transaction_id": paid.reference,
                        "reason": "owned_already",
                    })),
                ),
            )
            .await?;
        }
        Some(recipient) => {
            let told = if order.account_id == Some(recipient) {
                format!("Bought {}", order.item_name)
            } else {
                format!("A gift: {}", order.item_name)
            };
            notify_cosmetics(
                conn,
                recipient,
                "cosmetic.granted",
                &granted,
                "purchase",
                &told,
                Some(order.id),
            )
            .await?;
        }
    }
    // Within its hold a payment is always taken, even when staff lowered the limit meanwhile.
    if let Some(item) = db::get_item(conn, order.item_id).await.map_err(db_error)?
        && let Some(limit) = item.stock_limit
    {
        let sold = db::sold(conn, item.id).await.map_err(db_error)?;
        if sold > i64::from(limit) {
            record_audit(
                conn,
                None,
                Audit::new("shop.order_oversold", "shop_order", &ids::to_text(order.id)).change(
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
    Ok(None)
}

/// Gives `recipient` the subscription days a sale sold, whatever else of it they have already: they
/// were paid for. `sale` is the one-item order or the cart line; each gives them once (ADR 0117).
/// They come after all the time the recipient has, and the next charge of a subscription that
/// renews waits for them. Answers what the audit row shows.
pub(super) async fn give_days(
    conn: &mut PgConnection,
    order: &OrderRow,
    sale: Uuid,
    recipient: Uuid,
    item: &str,
    days: i32,
) -> ApiResult<Option<Value>> {
    let Some(period) = subscriptions::grant_sale(conn, recipient, sale, days)
        .await
        .map_err(db_error)?
    else {
        tracing::error!(order = %ids::to_text(order.id), "a sale's days existed before its payment");
        return Ok(None);
    };
    // Checkouts paid at the same time can reach past the ten years each was checked against. The
    // buyer paid, so the days are given; staff are told.
    if period.ends_at
        > Utc::now() + chrono::Duration::days(crate::subscription_gifts::MAX_QUEUED_DAYS)
    {
        record_audit(
            conn,
            None,
            Audit::new(
                "shop.order_days_over_cap",
                "shop_order",
                &ids::to_text(order.id),
            )
            .change(
                None,
                Some(json!({
                    "recipient_id": ids::to_text(recipient),
                    "ends_at": time(period.ends_at),
                })),
            ),
        )
        .await?;
    }
    // The launched subscriber rewards the recipient qualifies for, at once (ADR 0050).
    let rewards = crate::subscriber_rewards::give_now(conn, recipient).await?;
    crate::account::notify(
        conn,
        recipient,
        "subscription.days_added",
        &json!({
            "order_id": ids::to_text(order.id),
            "name": item,
            "days": days,
            "gift": order.account_id != Some(recipient),
            "ends_at": time(period.ends_at),
        }),
    )
    .await?;
    Ok(Some(json!({
        "days": days,
        "starts_at": time(period.starts_at),
        "ends_at": time(period.ends_at),
        "subscriber_rewards": rewards,
    })))
}

/// The days of a period that weren't used yet, a begun one counted whole.
fn days_left(period: &subscriptions::SubscriptionRow, now: DateTime<Utc>) -> i64 {
    let end = period.billing_ends_at.unwrap_or(period.ends_at);
    let left = (end - period.starts_at.max(now)).num_seconds();
    (left.max(0) + 86_399) / 86_400
}

/// Takes back the days a refunded sale gave: what is left of them, and later time moves up
/// (`subscriptions::revoke_period`). Only that sale's: days from anywhere else stay. The rewards
/// they earned go too, and a charge they put off comes back, never without notice
/// (`charge_dates`). Nothing when it gave none or they were taken back before.
pub(super) async fn take_days_back(
    conn: &mut PgConnection,
    order: Uuid,
    sale: Uuid,
) -> ApiResult<Option<Value>> {
    let Some(period) = subscriptions::end_sale(conn, sale)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    let rewards = crate::subscriber_rewards::take_back_unearned(conn, period.account_id).await?;
    let days = days_left(&period, Utc::now());
    crate::account::notify(
        conn,
        period.account_id,
        "subscription.days_removed",
        &json!({ "order_id": ids::to_text(order), "days": days }),
    )
    .await?;
    Ok(Some(json!({
        "recipient_id": ids::to_text(period.account_id),
        "days": days,
        "subscriber_rewards_taken_back": rewards,
    })))
}

async fn keep_provider_order(
    conn: &mut PgConnection,
    row: &OrderRow,
    paid: &Paid,
) -> ApiResult<()> {
    if let Some(id) = &paid.provider_order_id {
        db::set_provider_order(conn, row.id, id)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

/// Of `bundle`, the cosmetics that still exist, in order.
async fn existing(
    conn: &mut PgConnection,
    bundle: &[(CosmeticKind, Uuid)],
) -> ApiResult<Vec<(CosmeticKind, Uuid)>> {
    let (badges, paints) = db::split_bundle(bundle);
    let found_b: HashSet<Uuid> = cdb::badges(conn, Some(&badges))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|b| b.id)
        .collect();
    let found_p: HashSet<Uuid> = cdb::paints(conn, Some(&paints))
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|p| p.id)
        .collect();
    Ok(bundle
        .iter()
        .filter(|(k, id)| match k {
            CosmeticKind::Badge => found_b.contains(id),
            CosmeticKind::Paint => found_p.contains(id),
        })
        .copied()
        .collect())
}

/// A refund or chargeback a provider reports for an order, in the terms both share.
struct Adjustment<'a> {
    /// The provider's adjustment or refund ID.
    id: Option<&'a str>,
    /// `refund` or `chargeback`, for the audit rows.
    action: &'a str,
    /// The provider refused it.
    rejected: bool,
    /// It covers the whole payment.
    full: bool,
    totals: &'a Value,
    /// Where it came from (`reverse`'s `via`).
    via: &'a str,
    /// The reason kept on the order when staff didn't ask for it.
    label: String,
}

/// What an [`Adjustment`] does to `order` (locked): a rejection flags it, a full refund takes the
/// cosmetics back, a partial one is audited only.
async fn apply_adjustment(
    conn: &mut PgConnection,
    order: &OrderRow,
    a: &Adjustment<'_>,
) -> ApiResult<()> {
    if a.rejected {
        let flagged = matches!(order.status.as_str(), "refunded" | "refund_requested");
        if flagged {
            db::mark_refund_rejected(conn, order.id, a.id)
                .await
                .map_err(db_error)?;
        }
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.refund_rejected",
                "shop_order",
                &ids::to_text(order.id),
            )
            .change(
                Some(order_json(order)),
                Some(json!({
                    "provider_adjustment_id": a.id,
                    "action": a.action,
                    "flagged": flagged,
                })),
            ),
        )
        .await;
    }
    match order.status.as_str() {
        "paid" | "refund_requested" => {}
        // Pending, or replaced/expired with a transaction that wasn't cancelled: its payment
        // may still land, so the provider sends this again later.
        _ if order.takes_payment() => {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "order_not_ready",
                "This order isn't paid yet. Retry the adjustment later.",
            ));
        }
        _ => return Ok(()),
    }
    if !a.full {
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.order_partial_refund",
                "shop_order",
                &ids::to_text(order.id),
            )
            .change(
                Some(order_json(order)),
                Some(json!({ "provider_adjustment_id": a.id, "totals": a.totals })),
            ),
        )
        .await;
    }
    // A staff refund under way keeps its reason.
    let reason = match (order.status.as_str(), order.refund_reason.clone()) {
        ("refund_requested", Some(r)) => r,
        _ => a.label.clone(),
    };
    reverse(conn, order, None, Some(&reason), a.id, a.via).await?;
    Ok(())
}

// Stays below the code: the error code scan stops at the first test-only item.
#[cfg(test)]
pub(crate) use polar_sub::test_subscription;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polar::PolarError;

    #[test]
    fn a_refund_at_a_provider_that_is_gone_says_so() {
        let gone = refund_unavailable("retired");
        assert_eq!(gone.code, "refund_unavailable");
        assert!(gone.message.contains("dashboard"), "{}", gone.message);
        let away = refund_unavailable("stripe");
        assert!(away.message.contains("right now"), "{}", away.message);
    }

    fn input() -> ShopItemInput {
        ShopItemInput {
            name: "Starter pack".into(),
            description: Some("A badge\nand a paint".into()),
            price_cents: 499,
            currency: None,
            polar_product_id: None,
            badge_ids: vec![ids::to_text(ids::new_id())],
            paint_ids: vec![ids::to_text(ids::new_id())],
            active_from: None,
            active_to: None,
            stock_limit: None,
            visible: Some(true),
            sort_order: None,
            subscription_days: None,
        }
    }

    #[test]
    fn subscription_days_are_checked_and_priced_by_who_may_give_them() {
        let mut i = input();
        for (days, kept) in [(None, None), (Some(1), Some(1)), (Some(3650), Some(3650))] {
            i.subscription_days = days;
            assert_eq!(item_input(&i).unwrap().subscription_days, kept);
        }
        for days in [0, 3651, u32::MAX] {
            i.subscription_days = Some(days);
            assert_eq!(item_input(&i).unwrap_err().code, "bad_days");
        }
        // Days alone aren't an item: there is always something to wear.
        i.subscription_days = Some(30);
        i.badge_ids.clear();
        i.paint_ids.clear();
        assert_eq!(item_input(&i).unwrap_err().code, "bad_cosmetics");

        let mut plain = item_row();
        plain.polar_product_id = None;
        let mut to = item_input(&input()).unwrap();
        // Without days the shop's own permission is enough, for taking them away too.
        assert!(!prices_days(None, &to));
        plain.subscription_days = Some(30);
        assert!(!prices_days(Some(&plain), &to));
        to.subscription_days = Some(30);
        assert!(prices_days(None, &to));
        // The rest of an item with days can be edited, its price can't.
        to.name = "Another name".into();
        to.visible = false;
        assert!(!prices_days(Some(&plain), &to));
        to.price_cents = 1;
        assert!(prices_days(Some(&plain), &to));
        to.price_cents = plain.price_cents;
        to.currency = "JPY".into();
        assert!(prices_days(Some(&plain), &to));
        to.currency = plain.currency.clone();
        to.subscription_days = Some(31);
        assert!(prices_days(Some(&plain), &to));
    }

    #[test]
    fn items_are_checked() {
        let ok = item_input(&input()).unwrap();
        assert_eq!(
            (ok.currency.as_str(), ok.bundle.len(), ok.visible),
            ("EUR", 2, true)
        );
        let mut i = input();
        i.name = "x".repeat(65);
        assert_eq!(item_input(&i).unwrap_err().code, "bad_name");
        let mut i = input();
        i.price_cents = 100_001;
        assert_eq!(item_input(&i).unwrap_err().code, "bad_price");
        let mut i = input();
        i.currency = Some("EURO".into());
        assert_eq!(item_input(&i).unwrap_err().code, "bad_currency");
        let mut i = input();
        i.currency = Some("usd".into());
        assert_eq!(item_input(&i).unwrap().currency, "USD");
        let mut i = input();
        i.active_from = Some("2026-12-02T00:00:00Z".into());
        i.active_to = Some("2026-12-01T00:00:00Z".into());
        assert_eq!(item_input(&i).unwrap_err().code, "bad_time");
        i.active_to = Some("next week".into());
        assert_eq!(item_input(&i).unwrap_err().code, "bad_time");
        let mut i = input();
        i.stock_limit = Some(0);
        assert_eq!(item_input(&i).unwrap_err().code, "bad_stock");
        let mut i = input();
        i.badge_ids.clear();
        i.paint_ids.clear();
        assert_eq!(item_input(&i).unwrap_err().code, "bad_cosmetics");
        i.badge_ids = (0..11).map(|_| ids::to_text(ids::new_id())).collect();
        assert_eq!(item_input(&i).unwrap_err().code, "bad_cosmetics");
        i.badge_ids = vec!["nope".into()];
        assert_eq!(item_input(&i).unwrap_err().code, "bad_cosmetics");
        // The same one twice counts once.
        let id = ids::to_text(ids::new_id());
        i.badge_ids = vec![id.clone(), id];
        assert_eq!(item_input(&i).unwrap().bundle.len(), 1);
        let mut i = input();
        i.description = Some("a\u{202E}b".into());
        assert_eq!(item_input(&i).unwrap_err().code, "bad_description");
    }

    pub(super) fn order_row() -> OrderRow {
        let now = Utc::now();
        OrderRow {
            id: ids::new_id(),
            account_id: None,
            recipient_id: None,
            item_id: ids::new_id(),
            item_name: "x".into(),
            status: "pending".into(),
            amount_cents: 499,
            currency: "EUR".into(),
            provider: "polar".into(),
            provider_transaction_id: Some("txn_1".into()),
            polar_product_id: Some(PRODUCT.into()),
            provider_order_id: None,
            provider_currency: Some("EUR".into()),
            paid_total_cents: None,
            paid_currency: None,
            provider_adjustment_id: None,
            refund_reason: None,
            created_at: now,
            updated_at: now,
            paid_at: None,
            refunded_at: None,
            failed_at: None,
            checkout_url: None,
            failed_reason: None,
            refund_requested_at: None,
            refund_rejected_at: None,
            badge_ids: Some(vec![BADGE]),
            paint_ids: Some(vec![PAINT]),
            is_gift: false,
            provider_canceled_at: None,
            cancel_failed_at: None,
            is_cart: false,
            polar_product_one_off: false,
            unfulfilled_reason: None,
            subscription_days: None,
        }
    }

    const PRODUCT: &str = "3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b90";
    const BADGE: Uuid = Uuid::from_u128(1);
    const PAINT: Uuid = Uuid::from_u128(2);
    const SOLD: [(CosmeticKind, Uuid); 2] =
        [(CosmeticKind::Paint, PAINT), (CosmeticKind::Badge, BADGE)];

    fn item_row() -> ItemRow {
        let now = Utc::now();
        ItemRow {
            id: ids::new_id(),
            name: "x".into(),
            description: String::new(),
            price_cents: 499,
            currency: "EUR".into(),
            polar_product_id: Some(PRODUCT.into()),
            active_from: None,
            active_to: None,
            stock_limit: None,
            visible: true,
            sort_order: 0,
            subscription_days: None,
            created_by: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        }
    }

    #[test]
    fn the_locked_item_decides_the_sale() {
        let now = Utc::now();
        let bundle = [(CosmeticKind::Badge, ids::new_id())];
        assert_eq!(
            sellable(&item_row(), &bundle, now, PaymentProvider::Polar).unwrap(),
            Some(PRODUCT.to_owned())
        );
        // Hidden, deleted, out of its window or emptied after the first read.
        let mut hidden = item_row();
        hidden.visible = false;
        assert_eq!(
            sellable(&hidden, &bundle, now, PaymentProvider::Polar)
                .unwrap_err()
                .code,
            "item_unavailable"
        );
        let mut gone = item_row();
        gone.deleted_at = Some(now);
        assert_eq!(
            sellable(&gone, &bundle, now, PaymentProvider::Polar)
                .unwrap_err()
                .code,
            "item_unavailable"
        );
        let mut over = item_row();
        over.active_to = Some(now);
        assert_eq!(
            sellable(&over, &bundle, now, PaymentProvider::Polar)
                .unwrap_err()
                .code,
            "item_unavailable"
        );
        assert_eq!(
            sellable(&item_row(), &[], now, PaymentProvider::Polar)
                .unwrap_err()
                .code,
            "item_unavailable"
        );
        // The locked row's product is the one used.
        let mut other = item_row();
        other.polar_product_id = Some("00000000-0000-4000-8000-000000000000".into());
        assert_eq!(
            sellable(&other, &bundle, now, PaymentProvider::Polar).unwrap(),
            other.polar_product_id
        );
    }

    #[test]
    fn a_pending_order_is_handed_out_again_only_while_it_holds() {
        let now = Utc::now();
        let item = item_row();
        let open = order_row();
        assert_eq!(
            reuse_of(&open, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Again
        );
        let mut starting = order_row();
        starting.provider_transaction_id = None;
        assert_eq!(
            reuse_of(&starting, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Busy
        );
        starting.created_at = now - chrono::Duration::minutes(5);
        assert_eq!(
            reuse_of(&starting, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        let mut old = order_row();
        old.created_at = now - chrono::Duration::minutes(db::HOLD_MINUTES + 1);
        assert_eq!(
            reuse_of(&old, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        let mut repriced = item_row();
        repriced.price_cents = 599;
        assert_eq!(
            reuse_of(&open, &repriced, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        let mut dollars = item_row();
        dollars.currency = "USD".into();
        assert_eq!(
            reuse_of(&open, &dollars, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
    }

    #[test]
    fn polar_sells_by_product_and_never_reuses_the_other_providers_order() {
        let now = Utc::now();
        let bundle = [(CosmeticKind::Badge, ids::new_id())];
        let item = item_row();
        assert_eq!(
            sellable(&item, &bundle, now, PaymentProvider::Polar).unwrap(),
            Some(PRODUCT.to_owned())
        );
        // Without a product of its own the order gets a one-off product (ADR 0076).
        let mut unlinked = item_row();
        unlinked.polar_product_id = None;
        assert_eq!(
            sellable(&unlinked, &bundle, now, PaymentProvider::Polar).unwrap(),
            None
        );
        let mut one_off = order_row();
        one_off.provider = "polar".into();
        one_off.polar_product_id = Some("c0000000-0000-4000-8000-000000000001".into());
        one_off.polar_product_one_off = true;
        assert_eq!(
            reuse_of(&one_off, &unlinked, &SOLD, now, PaymentProvider::Polar),
            Reuse::Again
        );
        // An item given a product of its own since: a new checkout.
        assert_eq!(
            reuse_of(&one_off, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        let polar = order_row();
        assert_eq!(
            reuse_of(&polar, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Again
        );
        // An order of a provider that isn't used any more is never handed out again.
        let mut retired = order_row();
        retired.provider = "retired".into();
        for provider in [PaymentProvider::Polar, PaymentProvider::Stripe] {
            assert_eq!(
                reuse_of(&retired, &item, &SOLD, now, provider),
                Reuse::Replace
            );
        }
        // Stripe needs neither a price nor a product of its own.
        assert_eq!(
            sellable(&unlinked, &bundle, now, PaymentProvider::Stripe).unwrap(),
            None
        );
        assert_eq!(
            reuse_of(&polar, &item, &SOLD, now, PaymentProvider::Stripe),
            Reuse::Replace
        );
        let mut stripe = order_row();
        stripe.provider = "stripe".into();
        assert_eq!(
            reuse_of(&stripe, &unlinked, &SOLD, now, PaymentProvider::Stripe),
            Reuse::Again
        );
        assert_eq!(
            reuse_of(&stripe, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        let mut other = item_row();
        other.polar_product_id = Some("00000000-0000-4000-8000-000000000000".into());
        assert_eq!(
            reuse_of(&polar, &other, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
    }

    #[test]
    fn polar_product_ids_are_lowercase_uuids() {
        assert_eq!(polar_product_id(None).unwrap(), None);
        assert_eq!(polar_product_id(Some("  ")).unwrap(), None);
        assert_eq!(
            polar_product_id(Some(&format!(" {PRODUCT} ")))
                .unwrap()
                .as_deref(),
            Some(PRODUCT)
        );
        for bad in [
            "pri_01h1vjg3sqjj1y9tvazkdqe5vt",
            "3F2B8E1C-5A47-4D0E-9C1B-7A6D2E4F8B90",
            "3f2b8e1c5a474d0e9c1b7a6d2e4f8b90",
            "3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b9g",
        ] {
            assert_eq!(
                polar_product_id(Some(bad)).unwrap_err().code,
                "bad_polar_product_id"
            );
        }
    }

    #[test]
    fn a_pending_order_is_replaced_when_the_bundle_changed() {
        let now = Utc::now();
        let item = item_row();
        let open = order_row();
        // Fewer, more or other cosmetics than were sold: a new order.
        let fewer = [(CosmeticKind::Badge, BADGE)];
        assert_eq!(
            reuse_of(&open, &item, &fewer, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        let more = [
            (CosmeticKind::Badge, BADGE),
            (CosmeticKind::Paint, PAINT),
            (CosmeticKind::Paint, Uuid::from_u128(3)),
        ];
        assert_eq!(
            reuse_of(&open, &item, &more, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        // An order from before the snapshot is replaced too.
        let mut legacy = order_row();
        legacy.badge_ids = None;
        legacy.paint_ids = None;
        assert_eq!(legacy.bundle(), None);
        assert_eq!(
            reuse_of(&legacy, &item, &SOLD, now, PaymentProvider::Polar),
            Reuse::Replace
        );
        assert_eq!(
            open.bundle(),
            Some(vec![
                (CosmeticKind::Badge, BADGE),
                (CosmeticKind::Paint, PAINT)
            ])
        );
    }

    #[test]
    fn a_cancelled_transaction_takes_no_late_payment() {
        let mut o = order_row();
        o.status = "failed".into();
        o.failed_reason = Some(db::failed::REPLACED.into());
        assert!(o.takes_payment());
        o.cancel_failed_at = Some(Utc::now());
        assert!(o.takes_payment(), "the cancel failed: still taken");
        o.provider_canceled_at = Some(Utc::now());
        assert!(!o.takes_payment());
    }

    #[test]
    fn a_gift_recipient_sees_no_money() {
        let buyer = Uuid::from_u128(10);
        let recipient = Uuid::from_u128(11);
        let mut o = order_row();
        o.account_id = Some(buyer);
        o.recipient_id = Some(recipient);
        assert!(!Viewer::Account(buyer).recipient_only(&o));
        assert!(Viewer::Account(recipient).recipient_only(&o));
        assert!(!Viewer::Staff.recipient_only(&o));
        assert!(!Viewer::Billing.recipient_only(&o));
        for (status, shown) in [
            ("pending", false),
            ("failed", false),
            ("paid", true),
            ("refund_requested", true),
            ("refunded", true),
        ] {
            o.status = status.into();
            assert_eq!(o.shown_to_recipient(), shown, "{status}");
        }
    }

    #[test]
    fn late_payments_are_taken_only_for_orders_we_failed() {
        let mut o = order_row();
        assert!(o.takes_payment());
        o.status = "failed".into();
        for (reason, takes) in [
            (Some(db::failed::REPLACED), true),
            (Some(db::failed::EXPIRED), true),
            (Some(db::failed::CANCELED), false),
            (Some(db::failed::PROVIDER_ERROR), false),
            (Some(db::failed::TRANSACTION_NOT_SAVED), false),
            (None, false),
        ] {
            o.failed_reason = reason.map(str::to_owned);
            assert_eq!(o.takes_payment(), takes, "{reason:?}");
        }
        for status in ["paid", "refund_requested", "refunded"] {
            o.status = status.into();
            assert!(!o.takes_payment(), "{status}");
        }
    }

    #[test]
    fn a_refund_under_way_still_shows_as_paid() {
        assert_eq!(order_status("refund_requested"), OrderStatus::Paid);
        assert_eq!(order_status("refunded"), OrderStatus::Refunded);
    }

    #[test]
    fn paging_is_clamped() {
        assert_eq!(paging(None, None), (50, 0));
        assert_eq!(paging(Some(3), Some(10)), (10, 20));
        assert_eq!(paging(Some(0), Some(1000)), (100, 0));
    }

    #[test]
    fn only_a_refusal_makes_a_refund_safe_to_send_again() {
        for refused in [200, 400, 403, 404, 409, 422] {
            assert!(refund_refused(refused), "{refused}");
        }
        for unknown in [408, 429, 500, 502, 503, 504] {
            assert!(!refund_refused(unknown), "{unknown}");
        }
        assert!(!refused(&PolarError::Shape.into()));
        assert!(refused(&PolarError::NotConfigured.into()));
        let shown = refund_error_of(
            &PolarError::Api {
                status: 503,
                code: "already_refunded".into(),
            }
            .into(),
        );
        assert_eq!(shown.code, "refund_failed");
        assert!(
            shown.message.contains("may still go through"),
            "{}",
            shown.message
        );
    }

    #[test]
    fn refund_reasons() {
        assert!(refund_reason("asked by the buyer").is_ok());
        assert_eq!(refund_reason(" ").unwrap_err().code, "bad_reason");
    }
}
