//! Polar's events for gifted subscriptions (ADR 0053). A gift is found only by the checkout ID
//! stored when its checkout was made (or, for a refund, by the Polar order that paid it); the
//! recipient, anonymity and product come from that row. The webhook's metadata is a hint for
//! staff in the audit trail and is never read as any of them.
//!
//! Every event is handled once (`polar:<webhook-id>`), a gift grants once (one period per gift,
//! one Polar order per gift), and an order refunded before its payment arrived grants nothing.

use cyex_tv_db::subscription_gifts::{self as db, GiftRow, Paid};
use cyex_tv_db::{accounts, ids, polar_subscriptions, reads, subscriptions};
use cyex_tv_shared::error::ApiResult;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use super::polar_sub;
use crate::catalog::db_error;
use crate::errors::{Audit, record_audit};
use crate::views::time;

/// Notifications about received gifts one account gets in a day; the days are still given.
pub const MAX_NOTICES_PER_DAY: i64 = 10;

/// The gift whose checkout this is, locked.
pub async fn lock_by_checkout(
    conn: &mut PgConnection,
    checkout: &str,
) -> ApiResult<Option<GiftRow>> {
    db::lock_by_checkout(conn, checkout).await.map_err(db_error)
}

fn ordered_product(data: &Value) -> Option<&str> {
    data["product_id"]
        .as_str()
        .or_else(|| data["product"]["id"].as_str())
}

/// An upper-case three-letter currency, or nothing.
fn currency_of(data: &Value) -> Option<String> {
    data["currency"]
        .as_str()
        .map(str::to_ascii_uppercase)
        .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()))
}

/// Whether a paid order is what the gift's checkout was made for: a one-time order of the
/// gift's own product (the one stored with the row, not whatever is configured now), in the
/// checkout's currency, for more than nothing (discounts are off at checkout).
pub fn matches_gift(gift: &GiftRow, data: &Value) -> Result<(), &'static str> {
    if polar_sub::subscription_id(data).is_some() {
        return Err("a subscription order");
    }
    if ordered_product(data) != Some(gift.product_id.as_str()) {
        return Err("another product");
    }
    let paid = currency_of(data).ok_or("no currency")?;
    if gift.currency.as_deref().is_some_and(|c| c != paid) {
        return Err("another currency");
    }
    match data["total_amount"].as_i64() {
        Some(total) if total > 0 => Ok(()),
        Some(_) => Err("nothing paid"),
        None => Err("no amount"),
    }
}

/// Whether an order with no gift row looks like one of ours: a configured gift product, or
/// tagged as a gift (unsigned metadata: only ever a reason to tell staff).
pub fn looks_like_gift(data: &Value, gift_products: &[&str]) -> bool {
    ordered_product(data).is_some_and(|p| gift_products.contains(&p))
        || data["metadata"]["cyex_tv_kind"].as_str() == Some("gift")
}

/// Not settled by any order yet: pending, or expired at Polar before its payment arrived (a
/// payment Polar took is still delivered).
fn unsettled(gift: &GiftRow) -> bool {
    gift.polar_order_id.is_none() && matches!(gift.status.as_str(), db::PENDING | db::EXPIRED)
}

fn target(gift: &GiftRow) -> String {
    ids::to_text(gift.id)
}

fn paid_of<'a>(order_id: &'a str, data: &Value, currency: Option<&'a str>) -> Paid<'a> {
    Paid {
        polar_order_id: order_id,
        amount_cents: data["total_amount"].as_i64().filter(|a| *a >= 0),
        currency,
    }
}

/// `order.paid` of a gift's checkout. In order: an order Polar refunded already grants nothing
/// (`shop.gift_paid_after_refund`); a gift settled before is a replay when it is the same
/// order, else a second order of the same checkout (`shop.gift_duplicate_order`, for staff to
/// refund); an order that isn't the gift's product, currency or paid is a `mismatch`
/// (`shop.gift_mismatch`); a recipient whose account is gone makes it `undeliverable`
/// (`shop.gift_undeliverable`). Otherwise the recipient gets the days after any time they have,
/// the launched subscriber rewards they now qualify for, a notification (at most ten a day;
/// the buyer's name only when not anonymous), and the buyer's gift goals are counted again.
pub async fn order_paid(conn: &mut PgConnection, gift: GiftRow, data: &Value) -> ApiResult<()> {
    let Some(order_id) = data["id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
    else {
        return Ok(());
    };
    let currency = currency_of(data);
    let paid = paid_of(order_id, data, currency.as_deref());
    let order = json!({
        "polar_order_id": order_id,
        "checkout_id": gift.checkout_id,
        "product_id": ordered_product(data),
        "currency": data["currency"],
        "total_amount": data["total_amount"],
        // Unsigned: a hint for staff, never what finds the gift.
        "tagged_gift": data["metadata"]["cyex_tv_gift_id"],
    });
    if polar_subscriptions::was_refunded(conn, order_id)
        .await
        .map_err(db_error)?
    {
        if unsettled(&gift) {
            db::settle(conn, gift.id, db::REFUNDED, paid)
                .await
                .map_err(db_error)?;
        }
        tracing::warn!(order = %order_id, "polar gift order paid after its refund; nothing granted");
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.gift_paid_after_refund",
                "subscription_gift",
                &target(&gift),
            )
            .change(None, Some(order)),
        )
        .await;
    }
    if !unsettled(&gift) {
        if gift.polar_order_id.as_deref() == Some(order_id) {
            tracing::info!(order = %order_id, "polar gift order handled before; ignored");
            return Ok(());
        }
        tracing::warn!(order = %order_id, gift = %gift.id, "second polar order for a gift's checkout; nothing granted");
        let mut after = order;
        after["gift_status"] = json!(gift.status);
        after["refund"] = json!("by_staff");
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.gift_duplicate_order",
                "subscription_gift",
                &target(&gift),
            )
            .change(None, Some(after)),
        )
        .await;
    }
    if let Err(why) = matches_gift(&gift, data) {
        tracing::warn!(order = %order_id, why, "polar gift order doesn't match its checkout; nothing granted");
        db::settle(conn, gift.id, db::MISMATCH, paid)
            .await
            .map_err(db_error)?;
        let mut after = order;
        after["reason"] = json!(why);
        after["refund"] = json!("by_staff");
        return record_audit(
            conn,
            None,
            Audit::new("shop.gift_mismatch", "subscription_gift", &target(&gift))
                .change(None, Some(after)),
        )
        .await;
    }
    let recipient = match gift.recipient_id {
        Some(r) if Some(r) != gift.buyer_id => accounts::get(conn, r)
            .await
            .map_err(db_error)?
            .filter(|a| a.deleted_at.is_none())
            .map(|a| a.id),
        _ => None,
    };
    let Some(recipient) = recipient else {
        tracing::warn!(order = %order_id, gift = %gift.id, "gift recipient is gone; nothing granted");
        db::settle(conn, gift.id, db::UNDELIVERABLE, paid)
            .await
            .map_err(db_error)?;
        let mut after = order;
        after["refund"] = json!("by_staff");
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.gift_undeliverable",
                "subscription_gift",
                &target(&gift),
            )
            .change(None, Some(after)),
        )
        .await;
    };
    // A gifted month keeps access 31 days, like a paid one (owner, 2026/12/22).
    let month = db::Kind::from_db(&gift.kind) == db::Kind::Month;
    let period = subscriptions::grant_gift(conn, recipient, gift.id, gift.days, month)
        .await
        .map_err(db_error)?;
    db::settle(conn, gift.id, db::PAID, paid)
        .await
        .map_err(db_error)?;
    let Some(period) = period else {
        // A period of this gift exists already (it can't while the gift was pending; kept
        // safe): nothing more is given.
        tracing::error!(gift = %gift.id, "gift period existed before its payment");
        return Ok(());
    };
    // Several gifts paid at once can reach past the ten years `startGiftCheckout` allows. The
    // buyer paid, so the days are given; staff are told.
    if period.ends_at
        > chrono::Utc::now() + chrono::Duration::days(crate::subscription_gifts::MAX_QUEUED_DAYS)
    {
        tracing::warn!(gift = %gift.id, "gift reaches past the ten-year cap; given anyway");
        record_audit(
            conn,
            None,
            Audit::new("shop.gift_over_cap", "subscription_gift", &target(&gift)).change(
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
    if let Some(buyer) = gift.buyer_id {
        crate::event_gift_goals::recount(conn, buyer).await?;
    }
    notify_received(conn, &gift, recipient, period.ends_at).await?;
    record_audit(
        conn,
        None,
        Audit::new("shop.gift_paid", "subscription_gift", &target(&gift)).change(
            None,
            Some(json!({
                "polar_order_id": order_id,
                "buyer_id": gift.buyer_id.map(ids::to_text),
                "recipient_id": ids::to_text(recipient),
                "anonymous": gift.anonymous,
                "kind": gift.kind,
                "days": gift.days,
                "total_amount": data["total_amount"],
                "currency": data["currency"],
                "starts_at": time(period.starts_at),
                "ends_at": time(period.ends_at),
                "subscriber_rewards": rewards,
            })),
        ),
    )
    .await
}

/// `subscription.gift_received`: what the recipient sees. The buyer is named (`from`) only when
/// the gift isn't anonymous; an anonymous gift's payload carries no trace of them. At most
/// [`MAX_NOTICES_PER_DAY`] a day, so gifts can't be used to flood someone.
async fn notify_received(
    conn: &mut PgConnection,
    gift: &GiftRow,
    recipient: Uuid,
    ends_at: chrono::DateTime<chrono::Utc>,
) -> ApiResult<()> {
    if db::received_notices_today(conn, recipient)
        .await
        .map_err(db_error)?
        >= MAX_NOTICES_PER_DAY
    {
        return Ok(());
    }
    let from = match (gift.anonymous, gift.buyer_id) {
        (false, Some(buyer)) => reads::summaries(conn, &[buyer])
            .await
            .map_err(db_error)?
            .get(&buyer)
            .map(|s| json!({ "id": ids::to_text(buyer), "display_name": s.display_name })),
        _ => None,
    };
    let payload = json!({
        "gift_id": ids::to_text(gift.id),
        "kind": gift.kind,
        "days": gift.days,
        "ends_at": time(ends_at),
        "from": from,
    });
    crate::account::notify(conn, recipient, "subscription.gift_received", &payload).await
}

/// The gift an `order.refunded` names: by the Polar order that paid it, else by its checkout.
pub async fn for_refund(conn: &mut PgConnection, data: &Value) -> ApiResult<Option<GiftRow>> {
    if let Some(order) = data["id"].as_str()
        && let Some(gift) = db::lock_by_order(conn, order).await.map_err(db_error)?
    {
        return Ok(Some(gift));
    }
    match data["checkout_id"].as_str() {
        Some(checkout) => lock_by_checkout(conn, checkout).await,
        None => Ok(None),
    }
}

/// `order.refunded` of a gift. In full: a paid gift's days end at once and later time moves up
/// so no gap is left, the subscriber rewards the recipient no longer earns are taken back, the
/// recipient is told (never who bought it), the buyer's gift goals are counted again
/// (`shop.gift_refunded`). A refund that arrives before the payment was handled
/// is remembered and settles the gift as refunded, so the payment grants nothing when it comes.
/// A partial refund is audited only. A refund of another order of the same checkout leaves the
/// gift alone.
pub async fn order_refunded(conn: &mut PgConnection, gift: GiftRow, data: &Value) -> ApiResult<()> {
    let status = data["status"].as_str().unwrap_or("");
    let Some(order_id) = data["id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
    else {
        return Ok(());
    };
    let detail = json!({
        "polar_order_id": order_id,
        "total_amount": data["total_amount"],
        "refunded_amount": data["refunded_amount"],
        "gift_status": gift.status,
    });
    if status == "partially_refunded" {
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.gift_partial_refund",
                "subscription_gift",
                &target(&gift),
            )
            .change(None, Some(detail)),
        )
        .await;
    }
    if status != "refunded" {
        return Ok(());
    }
    if gift
        .polar_order_id
        .as_deref()
        .is_some_and(|paid| paid != order_id)
    {
        let mut after = detail;
        after["refund"] = json!("another_order");
        return record_audit(
            conn,
            None,
            Audit::new(
                "shop.gift_duplicate_order",
                "subscription_gift",
                &target(&gift),
            )
            .change(None, Some(after)),
        )
        .await;
    }
    match gift.status.as_str() {
        db::REFUNDED => Ok(()),
        _ if unsettled(&gift) => {
            polar_subscriptions::remember_refund(conn, order_id, None)
                .await
                .map_err(db_error)?;
            let currency = currency_of(data);
            db::settle(
                conn,
                gift.id,
                db::REFUNDED,
                paid_of(order_id, data, currency.as_deref()),
            )
            .await
            .map_err(db_error)?;
            record_audit(
                conn,
                None,
                Audit::new(
                    "shop.gift_refunded_unpaid",
                    "subscription_gift",
                    &target(&gift),
                )
                .change(None, Some(detail)),
            )
            .await
        }
        _ => {
            let mut revoked = None;
            if gift.status == db::PAID
                && let Some(period) = subscriptions::of_gift(conn, gift.id)
                    .await
                    .map_err(db_error)?
            {
                revoked = subscriptions::revoke_period(conn, period.id)
                    .await
                    .map_err(db_error)?;
            }
            db::mark_refunded(conn, gift.id).await.map_err(db_error)?;
            if let Some(buyer) = gift.buyer_id {
                crate::event_gift_goals::recount(conn, buyer).await?;
            }
            // The subscriber rewards the gifted time earned and the recipient's own time no
            // longer does go too (ADR 0050, changed 2026/12/04); they come back when earned.
            let mut taken_back = json!([]);
            if let Some(period) = &revoked {
                taken_back =
                    crate::subscriber_rewards::take_back_unearned(conn, period.account_id).await?;
            }
            if revoked.is_some()
                && let Some(recipient) = gift.recipient_id
            {
                crate::account::notify(
                    conn,
                    recipient,
                    "subscription.gift_revoked",
                    &json!({ "gift_id": ids::to_text(gift.id), "kind": gift.kind }),
                )
                .await?;
            }
            let mut after = detail;
            after["period_revoked"] = json!(revoked.is_some());
            after["subscriber_rewards_taken_back"] = taken_back;
            record_audit(
                conn,
                None,
                Audit::new("shop.gift_refunded", "subscription_gift", &target(&gift))
                    .change(None, Some(after)),
            )
            .await
        }
    }
}

/// A full refund of an order that names no gift row but looks like one of ours (a gift product,
/// or tagged): remembered, so a later payment of it can never grant. `false` when it isn't a
/// gift's at all.
pub async fn refunded_unknown(
    conn: &mut PgConnection,
    data: &Value,
    gift_products: &[&str],
) -> ApiResult<bool> {
    if !looks_like_gift(data, gift_products) {
        return Ok(false);
    }
    if data["status"].as_str() != Some("refunded") {
        return Ok(true);
    }
    let Some(order_id) = data["id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
    else {
        return Ok(true);
    };
    if polar_subscriptions::remember_refund(conn, order_id, None)
        .await
        .map_err(db_error)?
    {
        record_audit(
            conn,
            None,
            Audit::new("shop.gift_refunded_unpaid", "polar_order", order_id).change(
                None,
                Some(json!({
                    "polar_order_id": order_id,
                    "checkout_id": data["checkout_id"],
                    "product_id": ordered_product(data),
                })),
            ),
        )
        .await?;
    }
    Ok(true)
}

/// A paid order that names no gift row but looks like a gift's (its checkout was never saved,
/// or isn't ours): money was taken and nothing given, so staff are told
/// (`shop.gift_order_unknown`). Nothing is ever granted from the metadata.
pub async fn unknown_order(conn: &mut PgConnection, data: &Value) -> ApiResult<()> {
    let order_id = data["id"].as_str().unwrap_or_default();
    tracing::warn!(order = %order_id, "polar gift order without a gift of ours; nothing granted");
    record_audit(
        conn,
        None,
        Audit::new(
            "shop.gift_order_unknown",
            "polar_order",
            if order_id.is_empty() {
                "unknown"
            } else {
                order_id
            },
        )
        .change(
            None,
            Some(json!({
                "polar_order_id": data["id"],
                "checkout_id": data["checkout_id"],
                "product_id": ordered_product(data),
                "total_amount": data["total_amount"],
                "currency": data["currency"],
                // Unsigned hints for staff.
                "tagged_gift": data["metadata"]["cyex_tv_gift_id"],
            })),
        ),
    )
    .await
}

/// `checkout.expired` of a gift's checkout: a pending gift can't be paid any more.
pub async fn checkout_expired(conn: &mut PgConnection, gift: &GiftRow) -> ApiResult<()> {
    db::expire(conn, gift.id).await.map_err(db_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    const GIFT: &str = "5b0c3e7a-1d2f-4a6b-9c8d-0e1f2a3b4c5d";

    fn gift(currency: Option<&str>) -> GiftRow {
        let now = Utc::now();
        GiftRow {
            id: Uuid::nil(),
            buyer_id: Some(Uuid::nil()),
            recipient_id: Some(Uuid::max()),
            kind: "month".into(),
            months: 1,
            days: 30,
            anonymous: true,
            product_id: GIFT.into(),
            checkout_id: "checkout_1".into(),
            checkout_url: None,
            checkout_expires_at: None,
            currency: currency.map(str::to_owned),
            status: "pending".into(),
            polar_order_id: None,
            amount_cents: None,
            paid_at: None,
            refund_requested_at: None,
            polar_refund_id: None,
            refunded_at: None,
            created_at: now,
            updated_at: now,
            provider: "polar".into(),
        }
    }

    #[test]
    fn a_gift_order_has_to_be_its_product_currency_and_paid() {
        let paid = |product: &str, currency: &str, total: i64| json!({ "product_id": product, "currency": currency, "total_amount": total });
        let usd = gift(Some("USD"));
        assert_eq!(matches_gift(&usd, &paid(GIFT, "usd", 399)), Ok(()));
        assert_eq!(
            matches_gift(&usd, &paid("another", "usd", 399)),
            Err("another product")
        );
        assert_eq!(
            matches_gift(&usd, &paid(GIFT, "eur", 399)),
            Err("another currency")
        );
        assert_eq!(
            matches_gift(&usd, &paid(GIFT, "usd", 0)),
            Err("nothing paid")
        );
        assert_eq!(
            matches_gift(&usd, &json!({ "product_id": GIFT, "currency": "usd" })),
            Err("no amount")
        );
        assert_eq!(
            matches_gift(&usd, &json!({ "product_id": GIFT, "total_amount": 399 })),
            Err("no currency")
        );
        // A renewing order of the same product never counts as the one-time gift.
        let mut renewing = paid(GIFT, "usd", 399);
        renewing["subscription_id"] = json!("sub_1");
        assert_eq!(matches_gift(&usd, &renewing), Err("a subscription order"));
        // No currency stored with the checkout: any real one.
        assert_eq!(matches_gift(&gift(None), &paid(GIFT, "eur", 399)), Ok(()));
        // The metadata can't make another product the gift's.
        let mut tagged = paid("another", "usd", 399);
        tagged["metadata"] = json!({ "cyex_tv_kind": "gift", "cyex_tv_gift_id": "x" });
        assert_eq!(matches_gift(&usd, &tagged), Err("another product"));
    }

    #[test]
    fn gift_shaped_orders_are_told_apart() {
        assert!(looks_like_gift(&json!({ "product_id": GIFT }), &[GIFT]));
        assert!(looks_like_gift(
            &json!({ "metadata": { "cyex_tv_kind": "gift" } }),
            &[]
        ));
        assert!(!looks_like_gift(&json!({ "product_id": "shop" }), &[GIFT]));
    }
}
