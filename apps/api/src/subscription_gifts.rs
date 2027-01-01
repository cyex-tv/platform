//! Gifted subscriptions (ADR 0053): a month or a year of the subscriber plan bought for someone
//! else through a one-time Polar checkout. Starting one is [`start_gift`]; the days are given
//! by Polar's signed webhook only (`shop::polar_gift`), never here.
//!
//! Who gets the gift, whether the buyer stays anonymous and which product it is are written to
//! our own row when the checkout is made, bound to Polar's checkout ID. Nothing the client or
//! the webhook's metadata says later can change them.
//!
//! An anonymous buyer is never shown to the recipient: not in `myReceivedGifts`, the
//! notification, or the recipient's data export. Staff see the buyer (`accountSubscriptionGifts`)
//! and the audit trail keeps it.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::subscription_gifts::{self as db, GiftRow, Kind, Party};
use cyex_tv_db::{accounts, ids, subscriptions};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    GiftKind, GiftParty, GiftStatus, Platform, ReceivedGift, ReceivedGiftState, SentGift,
    StaffGift, SubscriptionCheckout,
};
use cyex_tv_shared::permissions;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::catalog::{db_error, require_any};
use crate::errors::{self, Audit, bad, conflict, record_audit, sqlx_error};
use crate::limits::AccountLimit;
use crate::merchant::Merchant;
use crate::shop::{
    REFUND_RETRY_MINUTES, limited, provider_error, refund_error_of, refund_reason,
    refund_unavailable, refused, staff_rate_limited,
};
use crate::state::AppState;
use crate::views::time;

/// How far ahead a recipient's subscribed time may reach with a gift: ten years from now.
pub const MAX_QUEUED_DAYS: i64 = 3650;
/// `myReceivedGifts` and `mySentGifts`: the default and the most one read returns.
pub const DEFAULT_LIMIT: i32 = 20;
pub const MAX_LIMIT: i32 = 50;
/// Gifts staff see per account.
pub const STAFF_SHOWN: i64 = 100;

pub fn kind_of(kind: GiftKind) -> Kind {
    match kind {
        GiftKind::Month => Kind::Month,
        GiftKind::Year => Kind::Year,
    }
}

pub fn kind_view(raw: &str) -> GiftKind {
    match Kind::from_db(raw) {
        Kind::Month => GiftKind::Month,
        Kind::Year => GiftKind::Year,
    }
}

pub fn status_view(raw: &str) -> GiftStatus {
    match raw {
        db::PAID => GiftStatus::Paid,
        db::REFUNDED => GiftStatus::Refunded,
        db::EXPIRED => GiftStatus::Expired,
        db::MISMATCH => GiftStatus::Mismatch,
        db::UNDELIVERABLE => GiftStatus::Undeliverable,
        _ => GiftStatus::Pending,
    }
}

fn unavailable() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "gift_unavailable",
        "Gifting isn't available right now.",
    )
}

/// The one answer for a recipient that can't get a gift: unknown, deleted or blocked alike,
/// so the answer never tells which.
pub fn recipient_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "recipient_not_found",
        "No cyex.tv account found to send that gift to.",
    )
}

/// Whether a gift of `days` would take time queued until `queued_until` past
/// [`MAX_QUEUED_DAYS`] from `now`.
pub fn over_cap(queued_until: Option<DateTime<Utc>>, days: i32, now: DateTime<Utc>) -> bool {
    let from = queued_until.filter(|t| *t > now).unwrap_or(now);
    from + chrono::Duration::days(i64::from(days)) > now + chrono::Duration::days(MAX_QUEUED_DAYS)
}

/// `myReceivedGifts` / `mySentGifts` limits: 1 to 50, 20 when left out.
pub fn limit_of(raw: Option<i32>) -> ApiResult<i64> {
    match raw.unwrap_or(DEFAULT_LIMIT) {
        n @ 1..=MAX_LIMIT => Ok(i64::from(n)),
        _ => Err(bad("bad_limit", "limit must be 1 to 50.")),
    }
}

/// `startGiftCheckout`, on the website only: a one-time checkout for a month or a year for
/// `recipient_id`. Checks, in this order: gifting is set up (`gift_unavailable`); the checkout
/// rate limit; the ID reads as one (else `recipient_not_found`); it isn't the caller
/// (`self_gift`); the login `shown` for them, when one was sent, is still theirs
/// (`recipient_not_found`, or `unavailable` when the platform can't be asked); the recipient is a
/// live account, not deleted or blocked (`recipient_not_found`, the same answer for each); their queued time with the caller's own gifts to them still open
/// stays within ten years (`gift_limit_reached`). An open checkout for the same recipient, kind
/// and anonymity is handed out again; more than three open ones are refused
/// (`too_many_open_gifts`); else the provider makes the checkout (no connection held) and our row,
/// saved under the buyer's lock after the checks again, binds the recipient, anonymity and product
/// to its ID.
pub async fn start_gift(
    state: &AppState,
    caller: &Caller,
    recipient_id: &str,
    shown: Option<(Platform, &str)>,
    kind: GiftKind,
    anonymous: bool,
) -> ApiResult<SubscriptionCheckout> {
    crate::subscription::website_only(caller)?;
    let kind = kind_of(kind);
    let merchant = Merchant::selling(state).ok_or_else(unavailable)?;
    let product = merchant
        .gift_product(kind)
        .ok_or_else(unavailable)?
        .to_owned();
    limited(state, AccountLimit::Checkout, caller)?;
    let recipient = ids::from_text(recipient_id.trim()).ok_or_else(recipient_not_found)?;
    if recipient == caller.account_id {
        return Err(bad(
            "self_gift",
            "You can't gift yourself. Subscribe instead.",
        ));
    }
    // Before a connection is taken: the platform may be asked.
    if let Some((platform, login)) = shown
        && !crate::account::still_has_login(state, recipient, platform, login).await?
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "recipient_not_found",
            "That login isn't theirs any more. Search for them again and pick them.",
        ));
    }
    let mut conn = errors::conn(state).await?;
    let live = accounts::get(&mut conn, recipient)
        .await
        .map_err(db_error)?
        .is_some_and(|a| a.deleted_at.is_none() && a.blocked_at.is_none());
    if !live {
        return Err(recipient_not_found());
    }
    // The same gift's open checkout adds nothing: handed out again before the cap is counted.
    if let Some(open) = reusable(&mut conn, caller, recipient, kind, anonymous, &product).await? {
        return Ok(open);
    }
    check_cap(&mut conn, caller.account_id, recipient, kind).await?;
    if db::open_count(&mut conn, caller.account_id)
        .await
        .map_err(db_error)?
        >= db::MAX_OPEN
    {
        return Err(too_many_open());
    }
    // No connection is held while the provider makes the checkout.
    drop(conn);

    let gift_id = ids::new_id();
    let origin = state.auth.config().site_origin();
    let success = format!("{origin}/me/subscription?gift={{CHECKOUT_ID}}");
    let checkout = merchant
        .gift_checkout(
            &product,
            &ids::to_text(gift_id),
            &ids::to_text(caller.account_id),
            &origin,
            &success,
        )
        .await
        .map_err(|e| provider_error(&e))?;
    let Some(url) = checkout.url else {
        return Err(provider_error(&"no usable checkout link"));
    };

    // Saved under the buyer's lock, with the checks again: another start may have finished
    // while the provider answered. A checkout that isn't saved is never handed out (a payment of it
    // would be audited as `shop.gift_order_unknown` for staff to refund).
    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    db::lock_buyer(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?;
    if let Some(open) = reusable(&mut tx, caller, recipient, kind, anonymous, &product).await? {
        return Ok(open);
    }
    if db::open_count(&mut tx, caller.account_id)
        .await
        .map_err(db_error)?
        >= db::MAX_OPEN
    {
        return Err(too_many_open());
    }
    check_cap(&mut tx, caller.account_id, recipient, kind).await?;
    let saved = db::insert(
        &mut tx,
        db::NewGift {
            id: gift_id,
            provider: merchant.as_str(),
            buyer: caller.account_id,
            recipient,
            kind,
            anonymous,
            product_id: &product,
            checkout_id: &checkout.id,
            checkout_url: Some(&url),
            checkout_expires_at: checkout.expires_at,
            currency: checkout.currency.as_deref(),
        },
    )
    .await;
    let saved = match saved {
        Ok(row) => row,
        Err(e) => {
            tracing::error!(error = %e, checkout = %checkout.id, "gift checkout not saved");
            return Err(checkout_failed());
        }
    };
    tx.commit().await.map_err(|e| {
        tracing::error!(error = %e, checkout = %checkout.id, "gift checkout not saved");
        checkout_failed()
    })?;
    Ok(SubscriptionCheckout {
        transaction_id: saved.checkout_id,
        checkout_url: url,
        provider: saved.provider,
        gift_id: Some(ids::to_text(saved.id)),
    })
}

fn too_many_open() -> ApiError {
    conflict(
        "too_many_open_gifts",
        "You have three gift checkouts open. Finish or wait for one of them first.",
    )
}

/// `gift_limit_reached` when the recipient's queued time, the buyer's gifts to them still open
/// for payment and this one would reach past [`MAX_QUEUED_DAYS`]. Other buyers' unpaid checkouts
/// don't count: anyone can open those.
async fn check_cap(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    kind: Kind,
) -> ApiResult<()> {
    if past_cap(conn, buyer, recipient, kind.days()).await? {
        return Err(conflict(
            "gift_limit_reached",
            "They have ten years of subscription queued already. A gift can't add more.",
        ));
    }
    Ok(())
}

/// Whether `days` more would take the recipient's queued time past [`MAX_QUEUED_DAYS`], with what
/// the buyer has open for them: gifts, and shop items with subscription days (ADR 0117).
pub(crate) async fn past_cap(
    conn: &mut PgConnection,
    buyer: Uuid,
    recipient: Uuid,
    days: i32,
) -> ApiResult<bool> {
    let queued = subscriptions::ends_at(conn, recipient)
        .await
        .map_err(db_error)?;
    let gifts = db::pending_days_for(conn, buyer, recipient)
        .await
        .map_err(db_error)?;
    let items = cyex_tv_db::shop::pending_days_for(conn, buyer, recipient)
        .await
        .map_err(db_error)?;
    // Past the cap either way, and far from what a date can hold.
    let most = i64::from(i32::MAX / 1000);
    let days = (gifts + items + i64::from(days)).min(most);
    Ok(over_cap(
        queued,
        i32::try_from(days).unwrap_or(i32::MAX / 1000),
        Utc::now(),
    ))
}

/// The buyer's open checkout for the same gift, handed out again.
async fn reusable(
    conn: &mut PgConnection,
    caller: &Caller,
    recipient: Uuid,
    kind: Kind,
    anonymous: bool,
    product: &str,
) -> ApiResult<Option<SubscriptionCheckout>> {
    let open = db::reusable(conn, caller.account_id, recipient, kind, anonymous, product)
        .await
        .map_err(db_error)?;
    Ok(open.and_then(|g| {
        g.checkout_url.map(|url| SubscriptionCheckout {
            transaction_id: g.checkout_id,
            checkout_url: url,
            provider: g.provider,
            gift_id: Some(ids::to_text(g.id)),
        })
    }))
}
fn checkout_failed() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "checkout_failed",
        "Couldn't start checkout. You weren't charged. Try again in a moment.",
    )
}

fn party_view(p: &Party) -> GiftParty {
    GiftParty {
        id: ids::to_text(p.account_id),
        display_name: p.display_name.clone(),
        login: p.login.clone(),
        platform: p.platform,
        avatar: p.avatar.clone(),
    }
}

/// `myReceivedGifts`: gifts that gave you time, newest first. An anonymous gift's buyer is
/// never looked up, let alone returned.
pub async fn received(
    state: &AppState,
    caller: &Caller,
    limit: Option<i32>,
) -> ApiResult<Vec<ReceivedGift>> {
    let limit = limit_of(limit)?;
    let mut conn = errors::conn(state).await?;
    let rows = db::received_with_periods(&mut conn, caller.account_id, limit)
        .await
        .map_err(db_error)?;
    let named: Vec<Uuid> = rows
        .iter()
        .filter(|r| !r.gift.anonymous)
        .filter_map(|r| r.gift.buyer_id)
        .collect();
    let parties = db::parties(&mut conn, &named).await.map_err(db_error)?;
    let now = Utc::now();
    Ok(rows
        .into_iter()
        .map(|r| {
            let g = &r.gift;
            let state = if g.status == db::REFUNDED || r.revoked_at.is_some() {
                ReceivedGiftState::Refunded
            } else if r.starts_at > now {
                ReceivedGiftState::Queued
            } else if r.ends_at > now {
                ReceivedGiftState::Running
            } else {
                ReceivedGiftState::Ended
            };
            let from = if g.anonymous {
                None
            } else {
                g.buyer_id.and_then(|b| parties.get(&b)).map(party_view)
            };
            ReceivedGift {
                id: ids::to_text(g.id),
                kind: kind_view(&g.kind),
                from,
                anonymous: g.anonymous,
                starts_at: Some(time(r.starts_at)),
                ends_at: Some(time(r.ends_at)),
                state,
            }
        })
        .collect())
}
/// `mySentGifts`: gifts you bought, newest first, pending ones too.
pub async fn sent(
    state: &AppState,
    caller: &Caller,
    limit: Option<i32>,
) -> ApiResult<Vec<SentGift>> {
    let limit = limit_of(limit)?;
    let mut conn = errors::conn(state).await?;
    let rows = db::sent(&mut conn, caller.account_id, limit)
        .await
        .map_err(db_error)?;
    let recipients: Vec<Uuid> = rows.iter().filter_map(|g| g.recipient_id).collect();
    let parties = db::parties(&mut conn, &recipients)
        .await
        .map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|g| SentGift {
            id: ids::to_text(g.id),
            kind: kind_view(&g.kind),
            recipient: g.recipient_id.and_then(|r| parties.get(&r)).map(party_view),
            anonymous: g.anonymous,
            status: status_view(&g.status),
            created_at: time(g.created_at),
            paid_at: g.paid_at.map(time),
            checkout_id: g.checkout_id.clone(),
        })
        .collect())
}

fn staff_view(g: &GiftRow, parties: &std::collections::HashMap<Uuid, Party>) -> StaffGift {
    StaffGift {
        id: ids::to_text(g.id),
        kind: kind_view(&g.kind),
        buyer: g.buyer_id.and_then(|b| parties.get(&b)).map(party_view),
        recipient: g.recipient_id.and_then(|r| parties.get(&r)).map(party_view),
        anonymous: g.anonymous,
        status: status_view(&g.status),
        amount_cents: g.amount_cents,
        currency: g.currency.clone(),
        provider: g.provider.clone(),
        polar_order_id: g.polar_order_id.clone(),
        checkout_id: g.checkout_id.clone(),
        created_at: time(g.created_at),
        paid_at: g.paid_at.map(time),
        refund_requested_at: g.refund_requested_at.map(time),
        refunded_at: g.refunded_at.map(time),
    }
}

async fn staff_views(conn: &mut PgConnection, rows: &[GiftRow]) -> ApiResult<Vec<StaffGift>> {
    let people: Vec<Uuid> = rows
        .iter()
        .flat_map(|g| [g.buyer_id, g.recipient_id])
        .flatten()
        .collect();
    let parties = db::parties(conn, &people).await.map_err(db_error)?;
    Ok(rows.iter().map(|g| staff_view(g, &parties)).collect())
}

/// `accountSubscriptionGifts` (staff): every gift an account bought or got, any status, with
/// the buyer whether anonymous or not. Needs `billing.view`, `subscriptions.manage` or
/// `shop.orders`.
pub async fn account_gifts(
    state: &AppState,
    caller: &Caller,
    account_id: &str,
) -> ApiResult<Vec<StaffGift>> {
    let account = crate::errors::parse_id(account_id)?;
    let mut conn = errors::conn(state).await?;
    require_any(
        &mut conn,
        caller,
        &[
            permissions::BILLING_VIEW,
            permissions::SUBSCRIPTIONS_MANAGE,
            permissions::SHOP_ORDERS,
        ],
    )
    .await?;
    let rows = db::of_account(&mut conn, account, STAFF_SHOWN)
        .await
        .map_err(db_error)?;
    staff_views(&mut conn, &rows).await
}

fn no_gift() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "no_gift",
        "There is no paid gift with that ID to refund.",
    )
}

/// Where a refund's audit rows go: the gift.
fn audit_target(g: &GiftRow) -> String {
    ids::to_text(g.id)
}

/// `refundSubscriptionGift` (needs `subscriptions.refund`): asks the provider that took it to refund a paid gift in
/// full (the staff reason stays here). Nothing else changes here: Polar's
/// `order.refunded` takes the gifted days back (`shop::polar_gift`).
///
/// The same pattern as `refundSubscriptionPayment`: the gift's row is locked while it is checked
/// and marked as requested, and that is committed before Polar is called. A second call
/// meanwhile answers `refund_in_progress`. When Polar refuses (a 4xx other than 408 and 429),
/// the mark is taken back; when it doesn't answer (a timeout, 408, 429, a 5xx) the refund may
/// have gone through, so the mark stays and the request may be tried again after
/// [`REFUND_RETRY_MINUTES`].
pub async fn refund_gift(
    state: &AppState,
    caller: &Caller,
    gift_id: &str,
    reason: &str,
) -> ApiResult<StaffGift> {
    let why = refund_reason(reason)?;
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, &[permissions::SUBSCRIPTIONS_REFUND]).await?;
    staff_rate_limited(state, caller)?;
    let id = ids::from_text(gift_id.trim()).ok_or_else(no_gift)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let gift = db::lock(&mut tx, id)
        .await
        .map_err(db_error)?
        .ok_or_else(no_gift)?;
    crate::shop::not_ones_own(caller, gift.buyer_id)?;
    if gift.status == db::REFUNDED || gift.refunded_at.is_some() {
        return Err(conflict(
            "already_refunded",
            "This gift has already been refunded.",
        ));
    }
    // Only a payment Polar took can be refunded: a pending or expired gift has none.
    let (Some(order), Some(amount)) = (gift.polar_order_id.clone(), gift.amount_cents) else {
        return Err(no_gift());
    };
    let stuck = gift.polar_refund_id.is_none()
        && gift
            .refund_requested_at
            .is_some_and(|t| Utc::now() - t >= chrono::Duration::minutes(REFUND_RETRY_MINUTES));
    if gift.refund_requested_at.is_some() && !stuck {
        return Err(conflict(
            "refund_in_progress",
            "A refund of this gift is under way already.",
        ));
    }
    let Some(merchant) = Merchant::named(state, &gift.provider) else {
        return Err(refund_unavailable(&gift.provider));
    };
    db::mark_refund_requested(&mut tx, id)
        .await
        .map_err(db_error)?;
    let target = audit_target(&gift);
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop.gift_refund_requested", "subscription_gift", &target).change(
            None,
            Some(json!({
                "polar_order_id": order,
                "amount_cents": amount,
                "currency": gift.currency,
                "status": gift.status,
                "reason": why,
                "retry": stuck,
            })),
        ),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    // No connection is held while the provider answers.
    drop(conn);

    let asked = merchant.refund(&order, amount).await;

    let mut conn = errors::conn(state).await?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let refund_id = match asked {
        Ok(refund_id) => refund_id,
        Err(err) => {
            let shown = refund_error_of(&err);
            // Only a refusal makes the gift refundable again; an unknown outcome keeps
            // the mark, so it isn't sent twice, and the webhook settles it.
            let refused = refused(&err);
            if refused {
                db::clear_refund_request(&mut tx, id)
                    .await
                    .map_err(db_error)?;
            }
            record_audit(
                &mut tx,
                Some(caller.account_id),
                Audit::new("shop.gift_refund_failed", "subscription_gift", &target).change(
                    None,
                    Some(json!({
                        "polar_order_id": order,
                        "error": err.to_string(),
                        "outcome": if refused { "refused" } else { "unknown" },
                    })),
                ),
            )
            .await?;
            tx.commit().await.map_err(sqlx_error)?;
            return Err(shown);
        }
    };
    let row = db::set_refund_id(&mut tx, id, &refund_id)
        .await
        .map_err(db_error)?;
    let row = match row {
        Some(row) => row,
        // It failed in the meantime: shown as it is, to be tried again.
        None => db::lock(&mut tx, id)
            .await
            .map_err(db_error)?
            .ok_or_else(no_gift)?,
    };
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop.gift_refund", "subscription_gift", &target).change(
            None,
            Some(json!({
                "polar_order_id": order,
                "polar_refund_id": refund_id,
                "outcome": "requested",
            })),
        ),
    )
    .await?;
    let view = staff_views(&mut tx, std::slice::from_ref(&row))
        .await?
        .pop()
        .ok_or_else(no_gift)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(view)
}

/// The account's gifts for its data export: those it bought in full, and those it got as the
/// recipient sees them (an anonymous one without its buyer; nothing the buyer paid).
pub async fn export(conn: &mut PgConnection, account: Uuid) -> ApiResult<Value> {
    let sent: Vec<Value> = db::sent(conn, account, i64::MAX)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|g| {
            json!({
                "id": ids::to_text(g.id),
                "kind": g.kind,
                "recipient_id": g.recipient_id.map(ids::to_text),
                "anonymous": g.anonymous,
                "status": g.status,
                "amount_cents": g.amount_cents,
                "currency": g.currency,
                "polar_order_id": g.polar_order_id,
                "created_at": time(g.created_at),
                "paid_at": g.paid_at.map(time),
                "refunded_at": g.refunded_at.map(time),
            })
        })
        .collect();
    let received: Vec<Value> = db::received(conn, account, i64::MAX)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|g| {
            let from_id: Option<String> = if g.anonymous {
                None
            } else {
                g.buyer_id.map(|id| ids::to_text(id).to_string())
            };
            json!({
                "id": ids::to_text(g.id),
                "kind": g.kind,
                "from_id": from_id,
                "anonymous": g.anonymous,
                "status": g.status,
                "paid_at": g.paid_at.map(time),
                "refunded_at": g.refunded_at.map(time),
            })
        })
        .collect();
    Ok(json!({ "sent": sent, "received": received }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_time_is_capped_at_ten_years() {
        let now = Utc::now();
        assert!(!over_cap(None, 365, now));
        assert!(!over_cap(Some(now - chrono::Duration::days(5)), 365, now));
        let edge = now + chrono::Duration::days(MAX_QUEUED_DAYS - 30);
        assert!(!over_cap(Some(edge), 30, now));
        assert!(over_cap(Some(edge), 365, now));
        assert!(over_cap(Some(edge + chrono::Duration::seconds(1)), 30, now));
    }

    #[test]
    fn limits_are_one_to_fifty() {
        assert_eq!(limit_of(None).unwrap(), 20);
        assert_eq!(limit_of(Some(1)).unwrap(), 1);
        assert_eq!(limit_of(Some(50)).unwrap(), 50);
        for bad in [0, -1, 51, i32::MAX] {
            assert_eq!(limit_of(Some(bad)).unwrap_err().code, "bad_limit");
        }
    }

    #[test]
    fn kinds_count_and_give() {
        assert_eq!(kind_of(GiftKind::Year).months(), 12);
        assert_eq!(kind_of(GiftKind::Year).days(), 365);
        assert_eq!(kind_of(GiftKind::Month).months(), 1);
        assert_eq!(kind_of(GiftKind::Month).days(), 30);
        assert_eq!(kind_view("year"), GiftKind::Year);
        assert_eq!(status_view("undeliverable"), GiftStatus::Undeliverable);
        assert_eq!(status_view("anything"), GiftStatus::Pending);
    }
}
