//! The renewing subscription sold through Polar (ADR 0049): which Polar subscription belongs to
//! which account, and where it stands there. The paid time itself is in `subscriptions`
//! (periods); this table decides whether it renews.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::charge_dates::Move;
use crate::error::DbResult;
use crate::ids::new_id;

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct PolarSubscriptionRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub checkout_id: String,
    pub polar_subscription_id: Option<String>,
    pub polar_customer_id: Option<String>,
    pub status: String,
    pub current_period_end: Option<DateTime<Utc>>,
    pub cancel_at_period_end: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// The currency Polar gave the checkout; its orders have to be in it. `None` on rows made
    /// before it was stored (not checked then).
    pub currency: Option<String>,
    /// Polar's link for a checkout not paid yet, and until when it can be paid: handed out
    /// again instead of a second checkout.
    pub checkout_url: Option<String>,
    pub checkout_expires_at: Option<DateTime<Utc>>,
    /// Polar's `modified_at` of the newest state stored; older events are ignored.
    pub polar_modified_at: Option<DateTime<Utc>>,
    /// `monthly` or `yearly` (ADR 0053): the checkout's plan, then the latest paid order's.
    pub plan: String,
    /// The Polar product of the checkout, then of the latest paid order; `None` on rows made
    /// before it was stored.
    pub product_id: Option<String>,
    /// The redeem code whose free trial this checkout is (ADR 0055), if it is one.
    pub trial_code_id: Option<Uuid>,
    /// The plan Polar will switch to at the next renewal (same words as `plan`), and when.
    pub pending_plan: Option<String>,
    pub pending_applies_at: Option<DateTime<Utc>>,
    /// The campaign whose free trial this checkout is (ADR 0056), if it is one.
    pub campaign_id: Option<Uuid>,
    /// Whether a free-trial checkout's subscription renews after the trial, as promised when
    /// the checkout was made (ADR 0056). `None` for other checkouts and older rows.
    pub auto_renew: Option<bool>,
    /// The whole days of access a campaign trial's account had running when its checkout was
    /// made (ADR 0085): Polar's trial is that much longer than the campaign's days. `None`
    /// for other checkouts and older rows.
    pub trial_head_days: Option<i32>,
    /// Who takes the payments: `polar` or `stripe` (ADR 0104).
    pub provider: String,
    /// The subscription this checkout takes over (ADR 0105); `None` for other checkouts.
    pub moves_from: Option<Uuid>,
    /// The next charge was put off for free days (ADR 0117): when it was due before, and until
    /// when. Over once `current_period_end` is another date ([`crate::charge_dates`]).
    pub charge_moved_from: Option<DateTime<Utc>>,
    pub charge_moved_to: Option<DateTime<Utc>>,
    /// The move the provider is being asked for ([`Self::intended`]), until we have recorded it.
    pub charge_move_from: Option<DateTime<Utc>>,
    pub charge_move_to: Option<DateTime<Utc>>,
    /// The product of the switch of plan that a move took away at the provider, until it is
    /// planned there again.
    pub charge_switch_to: Option<String>,
}

impl PolarSubscriptionRow {
    /// The move of its charge the provider was asked for without us having recorded that it was
    /// made. It may have been all the same.
    pub fn intended(&self) -> Option<Move> {
        Some(Move {
            to: self.charge_move_to?,
            from: self.charge_move_from,
        })
    }

    /// The last move of its charge, from and to. One that was asked for counts when the charge is
    /// at its date by now: only its answer got lost.
    pub fn charge_moved(&self) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        if let Some(made) = self
            .intended()
            .filter(|m| self.current_period_end.is_some_and(|due| m.reached(due)))
        {
            return made.from.map(|from| (from, made.to));
        }
        self.charge_moved_from.zip(self.charge_moved_to)
    }

    /// When the next charge was due before free days put it off, while they do.
    pub fn put_off_from(&self) -> Option<DateTime<Utc>> {
        let due = self.current_period_end?;
        crate::charge_dates::put_off_from(due, self.charge_moved())
    }
}

const ROW: &str = "id, account_id, checkout_id, polar_subscription_id, polar_customer_id, status,
    current_period_end, cancel_at_period_end, created_at, updated_at, currency,
    checkout_url, checkout_expires_at, polar_modified_at, plan, product_id, trial_code_id,
    pending_plan, pending_applies_at, campaign_id, auto_renew, trial_head_days,
    provider, moves_from, charge_moved_from, charge_moved_to, charge_move_from, charge_move_to,
    charge_switch_to";

/// Statuses of Polar's that mean it may still renew or be paid for. At most one row of an
/// account has one of them (`polar_subscriptions_one_live`).
pub const LIVE: [&str; 5] = ["active", "trialing", "past_due", "unpaid", "incomplete"];

/// Of [`LIVE`], those whose last payment failed: the provider keeps trying to take it, whether or not
/// the subscription is set to end.
pub const PAYMENT_FAILED: [&str; 2] = ["past_due", "unpaid"];

/// Our status for a second subscription of an account that already had a live one: it grants
/// nothing, is revoked at Polar, and staff refund it. Never live, whatever Polar says next.
pub const DUPLICATE: &str = "duplicate";

/// Our status for a subscription another provider's took over (ADR 0105): it is revoked where it
/// was, and the time it paid for stays. Never live, whatever its provider says next.
pub const MOVED: &str = "moved";

/// The time a move to another provider needs ahead of the old one's next renewal (ADR 0105).
/// Stripe wants the first charge at least 2 days away and keeps a checkout open for a day, so the
/// old subscription can't renew while one is.
pub const MOVE_MIN_HOURS: i32 = 72;

/// The accounts that can move to Stripe (ADR 0106), as a query of their IDs (`a.id`), to be
/// narrowed with `AND`: subscription time running, a payment or a card given at Polar (a
/// subscription or trial, a shop order or a gift), and no renewing subscription but one that can
/// move now.
const CAN_MOVE: &str = "SELECT a.id FROM accounts a
     WHERE EXISTS (SELECT 1 FROM account_subscriptions s
                    WHERE s.account_id = a.id AND s.revoked_at IS NULL
                      AND s.starts_at <= now() AND s.ends_at > now())
       AND (EXISTS (SELECT 1 FROM polar_subscriptions p
                     WHERE p.account_id = a.id AND p.provider = 'polar'
                       AND p.polar_subscription_id IS NOT NULL)
            OR EXISTS (SELECT 1 FROM shop_orders o
                        WHERE o.account_id = a.id AND o.provider = 'polar'
                          AND o.status IN ('paid', 'refund_requested', 'refunded'))
            OR EXISTS (SELECT 1 FROM subscription_gifts g
                        WHERE g.buyer_id = a.id AND g.provider = 'polar'
                          AND g.paid_at IS NOT NULL))
       AND NOT EXISTS (SELECT 1 FROM polar_subscriptions l
                        WHERE l.account_id = a.id AND l.polar_subscription_id IS NOT NULL
                          AND l.status = ANY($1)
                          AND NOT (l.provider = 'polar' AND l.status IN ('active', 'trialing')
                                   AND coalesce(l.current_period_end
                                                >= now() + make_interval(hours => $2), false)))";

/// Whether the account is one of [`CAN_MOVE`].
pub async fn can_move(conn: &mut PgConnection, account: Uuid) -> DbResult<bool> {
    Ok(
        sqlx::query_scalar(&format!("SELECT EXISTS ({CAN_MOVE} AND a.id = $3)"))
            .bind(LIVE.as_slice())
            .bind(MOVE_MIN_HOURS)
            .bind(account)
            .fetch_one(conn)
            .await?,
    )
}

/// How many accounts can move now, those that claimed `campaign` already included.
pub async fn can_move_count(conn: &mut PgConnection, campaign: Uuid) -> DbResult<i64> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT count(*) FROM ({CAN_MOVE}
           UNION SELECT account_id FROM campaign_claims
                  WHERE campaign_id = $3 AND claimed_at IS NOT NULL) m"
    ))
    .bind(LIVE.as_slice())
    .bind(MOVE_MIN_HOURS)
    .bind(campaign)
    .fetch_one(conn)
    .await?)
}

/// The worker job that ends a subscription (payload `provider`, `polar` when left out,
/// `polar_subscription_id`, `account_id`, `reason`, and `action`: `revoke`, the default, or `cancel` to stop renewing at
/// the period's end; for an account that was [closed](of_closed_account), one with a failed payment
/// ends at once). Retried until Polar answers; every outcome is audited.
pub const REVOKE_JOB: &str = "polar.subscription_revoke";
/// Tries a revoke job gets, the most a job may have: people were told that nothing more will be
/// charged. With the jobs' backoff (an hour at most) that is almost four days.
pub const REVOKE_ATTEMPTS: i32 = 100;

/// Queues [`REVOKE_JOB`] for one subscription, at the provider its row names.
pub async fn queue_revoke(
    conn: &mut PgConnection,
    account: Uuid,
    polar_subscription_id: &str,
    reason: &str,
    action: &str,
    polar_order_id: Option<&str>,
) -> DbResult<i64> {
    let provider: Option<String> = sqlx::query_scalar(
        "SELECT provider FROM polar_subscriptions WHERE polar_subscription_id = $1",
    )
    .bind(polar_subscription_id)
    .fetch_optional(&mut *conn)
    .await?;
    queue_revoke_at(
        conn,
        provider.as_deref().unwrap_or("polar"),
        account,
        polar_subscription_id,
        reason,
        action,
        polar_order_id,
        chrono::Duration::zero(),
    )
    .await
}

/// [`queue_revoke`] at a named provider, for a subscription whose row may be gone, due only after
/// `wait`.
#[allow(clippy::too_many_arguments)]
pub async fn queue_revoke_at(
    conn: &mut PgConnection,
    provider: &str,
    account: Uuid,
    polar_subscription_id: &str,
    reason: &str,
    action: &str,
    polar_order_id: Option<&str>,
    wait: chrono::Duration,
) -> DbResult<i64> {
    crate::jobs::enqueue_in(
        conn,
        REVOKE_JOB,
        &serde_json::json!({
            "provider": provider,
            "polar_subscription_id": polar_subscription_id,
            "account_id": crate::ids::to_text(account),
            "reason": reason,
            "action": action,
            "polar_order_id": polar_order_id,
        }),
        REVOKE_ATTEMPTS,
        wait,
    )
    .await
}

/// Takes back a queued [`REVOKE_JOB`]: what it asks for is done.
pub async fn unqueue_revoke(conn: &mut PgConnection, job: i64) -> DbResult<()> {
    sqlx::query("DELETE FROM jobs WHERE id = $1 AND kind = $2 AND state = 'queued'")
        .bind(job)
        .bind(REVOKE_JOB)
        .execute(conn)
        .await?;
    Ok(())
}

/// Queues the [`REVOKE_JOB`]s that failed again, an hour after they did, and returns how many:
/// Polar may answer now. One without a subscription ID can never work and stays failed (one of a
/// subscription Polar doesn't know isn't a failure).
pub async fn requeue_failed_revokes(conn: &mut PgConnection) -> DbResult<u64> {
    let done = sqlx::query(
        "UPDATE jobs SET state = 'queued', attempts = 0, max_attempts = $2, run_after = now(),
                         updated_at = now()
          WHERE kind = $1 AND state = 'failed' AND updated_at < now() - interval '1 hour'
            AND coalesce(payload ->> 'polar_subscription_id', '') <> ''",
    )
    .bind(REVOKE_JOB)
    .bind(REVOKE_ATTEMPTS)
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// The account's subscriptions that may still renew at Polar (to revoke when it is erased).
pub async fn live_ids_of_account(conn: &mut PgConnection, account: Uuid) -> DbResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT polar_subscription_id FROM polar_subscriptions
          WHERE account_id = $1 AND polar_subscription_id IS NOT NULL AND status = ANY($2)",
    )
    .bind(account)
    .bind(LIVE.as_slice())
    .fetch_all(conn)
    .await?)
}

/// Stops everything of `account` that may still renew at Polar, at the end of its paid time
/// (the worker tells Polar), and closes the checkouts it left open. For an account that was
/// [closed](of_closed_account): its owner can't sign in to cancel. One with a failed payment ends at once ([`REVOKE_JOB`]). Returns
/// how many; after a lift they can turn renewal on again.
pub async fn stop_renewing(
    conn: &mut PgConnection,
    account: Uuid,
    reason: &str,
) -> DbResult<usize> {
    let live = live_ids_of_account(conn, account).await?;
    for id in &live {
        queue_revoke(conn, account, id, reason, "cancel", None).await?;
    }
    close_open_checkouts(conn, account).await?;
    Ok(live.len())
}

/// The worker job that closes a checkout at Stripe, so it can't be paid any more (payload
/// `checkout_id`). Polar has no such call.
pub const CLOSE_CHECKOUT_JOB: &str = "stripe.checkout_close";
const CLOSE_CHECKOUT_ATTEMPTS: i32 = 40;

/// Queues [`CLOSE_CHECKOUT_JOB`], due after `wait`.
pub async fn queue_close_checkout(
    conn: &mut PgConnection,
    checkout_id: &str,
    wait: chrono::Duration,
) -> DbResult<i64> {
    crate::jobs::enqueue_in(
        conn,
        CLOSE_CHECKOUT_JOB,
        &serde_json::json!({ "checkout_id": checkout_id }),
        CLOSE_CHECKOUT_ATTEMPTS,
        wait,
    )
    .await
}

/// [`queue_close_checkout`] for many checkouts, due at once.
pub async fn queue_close_checkouts(conn: &mut PgConnection, checkouts: &[String]) -> DbResult<u64> {
    let payloads: Vec<serde_json::Value> = checkouts
        .iter()
        .map(|id| serde_json::json!({ "checkout_id": id }))
        .collect();
    crate::jobs::enqueue_all(conn, CLOSE_CHECKOUT_JOB, &payloads, CLOSE_CHECKOUT_ATTEMPTS).await
}

/// Closes a checkout just stored when its account was closed or blocked, for good or for a time,
/// while the provider made it. The account is locked, so one blocked at this moment either is seen
/// here or finds the checkout itself.
pub(crate) async fn close_if_closed(
    conn: &mut PgConnection,
    account: Uuid,
    provider: &str,
    checkout_id: &str,
) -> DbResult<()> {
    let closed: Option<bool> = sqlx::query_scalar(
        "SELECT deleted_at IS NOT NULL
                OR (blocked_at IS NOT NULL AND (blocked_until IS NULL OR blocked_until > now()))
           FROM accounts WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(account)
    .fetch_optional(&mut *conn)
    .await?;
    if provider == "stripe" && closed != Some(false) {
        queue_close_checkout(conn, checkout_id, chrono::Duration::zero()).await?;
    }
    Ok(())
}

/// Closes every checkout at Stripe the account could still pay: a subscription's, its gifts' and
/// its shop orders'. They run out by themselves after a day.
pub async fn close_open_checkouts(conn: &mut PgConnection, account: Uuid) -> DbResult<()> {
    let open: Vec<String> = sqlx::query_scalar(
        "SELECT checkout_id FROM polar_subscriptions
          WHERE account_id = $1 AND provider = 'stripe' AND status = 'pending'
            AND polar_subscription_id IS NULL
            AND coalesce(checkout_expires_at, created_at + interval '1 day') > now()
         UNION
         SELECT checkout_id FROM subscription_gifts
          WHERE buyer_id = $1 AND provider = 'stripe' AND status = 'pending'
            AND coalesce(checkout_expires_at, created_at + interval '1 day') > now()
         UNION
         SELECT provider_transaction_id FROM shop_orders
          WHERE account_id = $1 AND provider = 'stripe' AND status IN ('pending', 'failed')
            AND provider_transaction_id IS NOT NULL AND provider_canceled_at IS NULL
            AND created_at > now() - interval '1 day'",
    )
    .bind(account)
    .fetch_all(&mut *conn)
    .await?;
    for checkout in &open {
        queue_close_checkout(conn, checkout, chrono::Duration::zero()).await?;
    }
    Ok(())
}

/// Queues the end of a subscription's renewal when its account can't end it any more: it was
/// blocked for good, or its deletion asked for, while the checkout was open. The account is locked,
/// so one closed at this moment either is seen here or sees the subscription itself.
pub async fn stop_if_closed(
    conn: &mut PgConnection,
    account: Uuid,
    polar_subscription_id: &str,
) -> DbResult<()> {
    let why: Option<String> = sqlx::query_scalar(
        "SELECT CASE WHEN deleted_at IS NOT NULL THEN 'account_deletion'
                     WHEN blocked_at IS NOT NULL AND blocked_until IS NULL THEN 'account_blocked' END
           FROM accounts WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(account)
    .fetch_optional(&mut *conn)
    .await?
    .flatten();
    if let Some(why) = why {
        queue_revoke(conn, account, polar_subscription_id, &why, "cancel", None).await?;
    }
    Ok(())
}

/// Whether a [`REVOKE_JOB`]'s `reason` is that its account was closed, so nobody can stop a payment
/// being tried again.
pub fn of_closed_account(reason: &str) -> bool {
    matches!(reason, "account_deletion" | "account_blocked")
}

/// Whether the subscription's last payment failed, as far as its provider told us.
pub async fn payment_failed(
    conn: &mut PgConnection,
    polar_subscription_id: &str,
) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM polar_subscriptions
                         WHERE polar_subscription_id = $1 AND status = ANY($2))",
    )
    .bind(polar_subscription_id)
    .bind(PAYMENT_FAILED.as_slice())
    .fetch_one(conn)
    .await?)
}

/// Whether what a [`REVOKE_JOB`] was queued for still holds. An account whose deletion was undone
/// or whose block was lifted keeps its renewal, which its owner may have turned on again.
pub async fn still_wanted(conn: &mut PgConnection, account: Uuid, reason: &str) -> DbResult<bool> {
    let column = match reason {
        "account_deletion" => "deleted_at IS NOT NULL",
        "account_blocked" => "blocked_at IS NOT NULL AND blocked_until IS NULL",
        _ => return Ok(true),
    };
    let holds: Option<bool> =
        sqlx::query_scalar(&format!("SELECT {column} FROM accounts WHERE id = $1"))
            .bind(account)
            .fetch_optional(conn)
            .await?;
    Ok(holds.unwrap_or(true))
}

/// A checkout is handed out again only while it stays payable at least this long.
pub const REUSE_MARGIN_MINUTES: i64 = 10;

/// A checkout the site just made, as Polar described it.
#[derive(Clone, Copy, Debug)]
pub struct NewCheckout<'a> {
    pub provider: &'a str,
    pub checkout_id: &'a str,
    pub currency: Option<&'a str>,
    pub url: Option<&'a str>,
    pub expires_at: Option<DateTime<Utc>>,
    /// The plan and the Polar product it was made for (ADR 0053).
    pub plan: crate::subscriptions::Plan,
    pub product_id: &'a str,
    /// The redeem code this checkout is the free trial of (ADR 0055).
    pub trial_code_id: Option<Uuid>,
    /// The campaign this checkout is the free trial of (ADR 0056).
    pub campaign_id: Option<Uuid>,
    /// A free trial's renewal as promised at checkout (ADR 0056); `None` for other checkouts.
    pub auto_renew: Option<bool>,
    /// A campaign trial's days of running access it was put after (ADR 0085); `None` otherwise.
    pub trial_head_days: Option<i32>,
    /// The subscription it takes over (ADR 0105).
    pub moves_from: Option<Uuid>,
}

/// Records a checkout the site just made for an account, with the currency Polar gave it, its
/// link while it can be paid, and the plan and product it was made for.
pub async fn insert_pending(
    conn: &mut PgConnection,
    account: Uuid,
    checkout: NewCheckout<'_>,
) -> DbResult<PolarSubscriptionRow> {
    Ok(sqlx::query_as(&format!(
        "INSERT INTO polar_subscriptions
                (id, account_id, checkout_id, currency, checkout_url, checkout_expires_at,
                 plan, product_id, trial_code_id, campaign_id, auto_renew, trial_head_days, provider,
                 moves_from)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING {ROW}"
    ))
    .bind(new_id())
    .bind(account)
    .bind(checkout.checkout_id)
    .bind(checkout.currency)
    .bind(checkout.url)
    .bind(checkout.expires_at)
    .bind(checkout.plan.as_str())
    .bind(checkout.product_id)
    .bind(checkout.trial_code_id)
    .bind(checkout.campaign_id)
    .bind(checkout.auto_renew)
    .bind(checkout.trial_head_days)
    .bind(checkout.provider)
    .bind(checkout.moves_from)
    .fetch_one(conn)
    .await?)
}

/// The plan and product the subscription now has: the latest paid order's, or the one Polar's
/// event names (a switch applied, in Polar's portal or scheduled by us). A scheduled change
/// to that same plan is over, so it is cleared with it.
pub async fn set_plan(
    conn: &mut PgConnection,
    id: Uuid,
    plan: crate::subscriptions::Plan,
    product_id: &str,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET plan = $2, product_id = $3,
                pending_plan = CASE WHEN pending_plan = $2 THEN NULL ELSE pending_plan END,
                pending_applies_at = CASE WHEN pending_plan = $2 THEN NULL ELSE pending_applies_at END,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(plan.as_str())
    .bind(product_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The account's subscription that is live at Polar, newest first, if any.
pub async fn live_of_account(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND polar_subscription_id IS NOT NULL AND status = ANY($2)
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(account)
    .bind(LIVE.as_slice())
    .fetch_optional(conn)
    .await?)
}

/// The account's newest checkout not paid yet that can still be paid for a while, if any.
pub async fn open_checkout_of_account(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND status = 'pending' AND polar_subscription_id IS NULL
            AND checkout_url IS NOT NULL
            AND checkout_expires_at > now() + make_interval(mins => $2)
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(account)
    .bind(i32::try_from(REUSE_MARGIN_MINUTES).unwrap_or(10))
    .fetch_optional(conn)
    .await?)
}

/// Any checkout of the account Polar may still take a payment for (its expiry not passed; one
/// without an expiry for a day after it was made, Polar's session length), newest first.
pub async fn payable_checkout_of_account(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND status = 'pending' AND polar_subscription_id IS NULL
            AND coalesce(checkout_expires_at, created_at + interval '1 day') > now()
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(account)
    .fetch_optional(conn)
    .await?)
}

/// Ends a checkout nobody paid: it takes no payment from now on (it ran out, or was closed at its
/// provider). The row stays, so what its provider says about it is still found.
pub async fn close_checkout(
    conn: &mut PgConnection,
    provider: &str,
    checkout_id: &str,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET checkout_expires_at = least(checkout_expires_at, now()), updated_at = now()
          WHERE checkout_id = $1 AND provider = $2 AND status = 'pending'
            AND polar_subscription_id IS NULL",
    )
    .bind(checkout_id)
    .bind(provider)
    .execute(conn)
    .await?;
    Ok(())
}

/// [`insert_pending`] unless the account has another checkout that can still be paid: then nothing
/// is stored and that one is answered. `known` is one it had before and may keep (about to run
/// out). The account row is locked, so of two checkouts made at once only one is stored.
pub async fn insert_only_pending(
    conn: &mut PgConnection,
    account: Uuid,
    checkout: NewCheckout<'_>,
    known: Option<&str>,
) -> DbResult<Option<PolarSubscriptionRow>> {
    sqlx::query("SELECT 1 FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *conn)
        .await?;
    let other = payable_checkout_of_account(conn, account)
        .await?
        .filter(|open| Some(open.checkout_id.as_str()) != known);
    if other.is_none() {
        insert_pending(conn, account, checkout).await?;
        close_if_closed(conn, account, checkout.provider, checkout.checkout_id).await?;
    }
    Ok(other)
}

/// [`open_checkout_of_account`] for one plan: a checkout is handed out again only for the plan
/// it was made for (ADR 0053). Never a free-trial checkout (ADR 0055) or one that moves a
/// subscription (ADR 0105).
pub async fn open_checkout_of_plan(
    conn: &mut PgConnection,
    account: Uuid,
    plan: crate::subscriptions::Plan,
    product_id: &str,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND status = 'pending' AND polar_subscription_id IS NULL
            AND checkout_url IS NOT NULL
            AND checkout_expires_at > now() + make_interval(mins => $2)
            AND plan = $3 AND product_id = $4 AND trial_code_id IS NULL
            AND campaign_id IS NULL AND moves_from IS NULL
          ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(account)
    .bind(i32::try_from(REUSE_MARGIN_MINUTES).unwrap_or(10))
    .bind(plan.as_str())
    .bind(product_id)
    .fetch_optional(conn)
    .await?)
}

/// The account's live subscription other than row `except`, if any.
pub async fn other_live(
    conn: &mut PgConnection,
    account: Uuid,
    except: Uuid,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND id <> $2 AND polar_subscription_id IS NOT NULL
            AND status = ANY($3)
          LIMIT 1"
    ))
    .bind(account)
    .bind(except)
    .bind(LIVE.as_slice())
    .fetch_optional(conn)
    .await?)
}

/// The account's subscription to show: the live one, else the newest its provider has confirmed. A
/// second one that gave nothing ([`DUPLICATE`]) only when there is no other.
pub async fn latest_of_account(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND polar_subscription_id IS NOT NULL
          ORDER BY status = ANY($2) DESC, status <> $3 DESC, created_at DESC LIMIT 1"
    ))
    .bind(account)
    .bind(LIVE.as_slice())
    .bind(DUPLICATE)
    .fetch_optional(conn)
    .await?)
}

/// One row, locked.
pub async fn lock(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The row by its ID, not locked.
pub async fn get(conn: &mut PgConnection, id: Uuid) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// The campaigns whose days came with the takeovers that lead from row `first` to row `last`
/// (ADR 0106, 0112). None when `last` doesn't come from `first`.
pub async fn campaigns_between(
    conn: &mut PgConnection,
    first: Uuid,
    last: Uuid,
) -> DbResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "WITH RECURSIVE back AS (
             SELECT id, moves_from, campaign_id FROM polar_subscriptions WHERE id = $2
             UNION
             SELECT s.id, s.moves_from, s.campaign_id
               FROM back b JOIN polar_subscriptions s ON s.id = b.moves_from
              WHERE b.id <> $1
         )
         SELECT DISTINCT campaign_id FROM back
          WHERE id <> $1 AND campaign_id IS NOT NULL
            AND EXISTS (SELECT 1 FROM back WHERE id = $1)",
    )
    .bind(first)
    .bind(last)
    .fetch_all(conn)
    .await?)
}

/// The subscription that took over row `from` and hasn't been paid for yet, if any. Also when it was
/// taken over itself since (ADR 0112): the free time of each rests on what was paid before it.
pub async fn unpaid_successor(
    conn: &mut PgConnection,
    from: Uuid,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "WITH RECURSIVE next AS (
             SELECT id, status, polar_subscription_id FROM polar_subscriptions
              WHERE moves_from = $1 AND polar_subscription_id IS NOT NULL
             UNION
             SELECT s.id, s.status, s.polar_subscription_id
               FROM next n JOIN polar_subscriptions s ON s.moves_from = n.id
              WHERE n.status = '{MOVED}' AND s.polar_subscription_id IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM polar_subscription_payments p
                                 WHERE p.polar_subscription_id = n.polar_subscription_id
                                   AND p.amount_cents > 0)
         )
         SELECT {ROW} FROM polar_subscriptions
          WHERE id IN (SELECT id FROM next WHERE status = 'trialing')
            AND NOT EXISTS (SELECT 1 FROM polar_subscription_payments p
                             WHERE p.polar_subscription_id = polar_subscriptions.polar_subscription_id
                               AND p.amount_cents > 0)
          ORDER BY created_at DESC LIMIT 1 FOR UPDATE"
    ))
    .bind(from)
    .fetch_optional(conn)
    .await?)
}

/// Marks a subscription as taken over by another ([`MOVED`]).
pub async fn set_moved(conn: &mut PgConnection, id: Uuid) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET status = $2, cancel_at_period_end = false, pending_plan = NULL,
                pending_applies_at = NULL, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(MOVED)
    .execute(conn)
    .await?;
    Ok(())
}

/// By the stored checkout ID, locked.
pub async fn lock_by_checkout(
    conn: &mut PgConnection,
    checkout_id: &str,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions WHERE checkout_id = $1 FOR UPDATE"
    ))
    .bind(checkout_id)
    .fetch_optional(conn)
    .await?)
}

/// By Polar's subscription ID, locked.
pub async fn lock_by_subscription(
    conn: &mut PgConnection,
    polar_subscription_id: &str,
) -> DbResult<Option<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions WHERE polar_subscription_id = $1 FOR UPDATE"
    ))
    .bind(polar_subscription_id)
    .fetch_optional(conn)
    .await?)
}

/// What Polar says about a subscription.
#[derive(Clone, Debug)]
pub struct Seen {
    pub polar_subscription_id: String,
    pub polar_customer_id: Option<String>,
    pub status: String,
    pub current_period_end: Option<DateTime<Utc>>,
    pub cancel_at_period_end: bool,
    /// Polar's `modified_at` of the subscription, when the payload has it.
    pub modified_at: Option<DateTime<Utc>>,
    /// The scheduled plan change the payload reports; `None` when the payload doesn't say
    /// (the row keeps what it has).
    pub pending: Option<PendingSeen>,
}

/// A scheduled plan change as Polar's `pending_update` says; both `None` when it is cleared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingSeen {
    pub plan: Option<String>,
    pub applies_at: Option<DateTime<Utc>>,
}

/// Writes what Polar says into the row (the first paid order names the subscription too). One set
/// to end forgets a switch of plan that waited to be planned again (`charge_switch_to`).
pub async fn record(conn: &mut PgConnection, id: Uuid, seen: &Seen) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET polar_subscription_id = $2,
                polar_customer_id = coalesce($3, polar_customer_id),
                status = $4,
                current_period_end = coalesce($5, current_period_end),
                cancel_at_period_end = $6,
                polar_modified_at = greatest(polar_modified_at, $7),
                pending_plan = CASE WHEN $8 THEN $9
                                    WHEN $6 AND charge_switch_to IS NOT NULL THEN NULL
                                    ELSE pending_plan END,
                pending_applies_at = CASE WHEN $8 THEN $10
                                          WHEN $6 AND charge_switch_to IS NOT NULL THEN NULL
                                          ELSE pending_applies_at END,
                charge_switch_to = CASE WHEN $6 THEN NULL ELSE charge_switch_to END,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(&seen.polar_subscription_id)
    .bind(&seen.polar_customer_id)
    .bind(&seen.status)
    .bind(seen.current_period_end)
    .bind(seen.cancel_at_period_end)
    .bind(seen.modified_at)
    .bind(seen.pending.is_some())
    .bind(seen.pending.as_ref().and_then(|p| p.plan.as_deref()))
    .bind(seen.pending.as_ref().and_then(|p| p.applies_at))
    .execute(conn)
    .await?;
    Ok(())
}

/// Sets just the scheduled plan change (after our own switch or keep call), so the page is
/// right before Polar's event arrives. `None` clears it. Either way it is the last word: a switch
/// that waited to be planned again (`charge_switch_to`) is forgotten.
pub async fn set_pending(
    conn: &mut PgConnection,
    id: Uuid,
    pending: Option<(crate::subscriptions::Plan, Option<DateTime<Utc>>)>,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET pending_plan = $2, pending_applies_at = $3, charge_switch_to = NULL,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(pending.map(|(plan, _)| plan.as_str()))
    .bind(pending.and_then(|(_, at)| at))
    .execute(conn)
    .await?;
    Ok(())
}

/// Sets just the cancel flag (after our own cancel or resume call), so the page is right before
/// Polar's event arrives. Cancelled, a switch of plan that waited to be planned again is over.
pub async fn set_cancel_flag(conn: &mut PgConnection, id: Uuid, cancel: bool) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscriptions
            SET cancel_at_period_end = $2,
                pending_plan = CASE WHEN $2 AND charge_switch_to IS NOT NULL THEN NULL
                                    ELSE pending_plan END,
                pending_applies_at = CASE WHEN $2 AND charge_switch_to IS NOT NULL THEN NULL
                                          ELSE pending_applies_at END,
                charge_switch_to = CASE WHEN $2 THEN NULL ELSE charge_switch_to END,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(cancel)
    .execute(conn)
    .await?;
    Ok(())
}

/// Remembers a subscription order Polar refunded in full before its payment was handled here.
/// `false` when it was remembered already.
pub async fn remember_refund(
    conn: &mut PgConnection,
    polar_order_id: &str,
    polar_subscription_id: Option<&str>,
) -> DbResult<bool> {
    Ok(sqlx::query(
        "INSERT INTO polar_refunded_orders (polar_order_id, polar_subscription_id)
         VALUES ($1, $2) ON CONFLICT (polar_order_id) DO NOTHING",
    )
    .bind(polar_order_id)
    .bind(polar_subscription_id)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}

/// Whether Polar refunded this subscription order before its payment was handled here.
pub async fn was_refunded(conn: &mut PgConnection, polar_order_id: &str) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM polar_refunded_orders WHERE polar_order_id = $1)",
    )
    .bind(polar_order_id)
    .fetch_one(conn)
    .await?)
}

// Payments (staff see them and refund one)

/// One paid order of a subscription of ours (`polar_subscription_payments`).
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct PaymentRow {
    pub polar_order_id: String,
    pub polar_subscription_id: String,
    pub account_id: Option<Uuid>,
    pub amount_cents: i64,
    pub currency: String,
    pub billing_reason: Option<String>,
    pub granted: bool,
    pub paid_at: DateTime<Utc>,
    pub refund_requested_at: Option<DateTime<Utc>>,
    pub polar_refund_id: Option<String>,
    pub refunded_at: Option<DateTime<Utc>>,
    pub provider: String,
}

const PAYMENT: &str = "polar_order_id, polar_subscription_id, account_id, amount_cents, currency,
    billing_reason, granted, paid_at, refund_requested_at, polar_refund_id, refunded_at,
    provider";

/// A payment as Polar's `order.paid` described it.
#[derive(Clone, Copy, Debug)]
pub struct NewPayment<'a> {
    pub provider: &'a str,
    pub polar_order_id: &'a str,
    pub polar_subscription_id: &'a str,
    pub account: Uuid,
    pub amount_cents: i64,
    pub currency: &'a str,
    pub billing_reason: Option<&'a str>,
    pub granted: bool,
}

/// Whether anything was ever paid for the subscription. `trialing` alone doesn't say: a charge put
/// off for free days is a trial to the providers too (ADR 0117).
pub async fn ever_paid(conn: &mut PgConnection, polar_subscription_id: &str) -> DbResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM polar_subscription_payments
                         WHERE polar_subscription_id = $1 AND amount_cents > 0)",
    )
    .bind(polar_subscription_id)
    .fetch_one(conn)
    .await?)
}

/// Records a paid subscription order once (a replay changes nothing).
pub async fn record_payment(conn: &mut PgConnection, p: NewPayment<'_>) -> DbResult<()> {
    sqlx::query(
        "INSERT INTO polar_subscription_payments
                (polar_order_id, polar_subscription_id, account_id, amount_cents, currency,
                 billing_reason, granted, provider)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (polar_order_id) DO NOTHING",
    )
    .bind(p.polar_order_id)
    .bind(p.polar_subscription_id)
    .bind(p.account)
    .bind(p.amount_cents)
    .bind(p.currency)
    .bind(p.billing_reason)
    .bind(p.granted)
    .bind(p.provider)
    .execute(conn)
    .await?;
    Ok(())
}

/// An account's subscription payments, newest first.
pub async fn payments_of_account(
    conn: &mut PgConnection,
    account: Uuid,
    limit: i64,
) -> DbResult<Vec<PaymentRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {PAYMENT} FROM polar_subscription_payments
          WHERE account_id = $1 ORDER BY paid_at DESC, polar_order_id LIMIT $2"
    ))
    .bind(account)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// One payment, not locked.
pub async fn payment(
    conn: &mut PgConnection,
    polar_order_id: &str,
) -> DbResult<Option<PaymentRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {PAYMENT} FROM polar_subscription_payments WHERE polar_order_id = $1"
    ))
    .bind(polar_order_id)
    .fetch_optional(conn)
    .await?)
}

/// Every subscription of the account that started, newest first (its data export).
pub async fn started_of_account(
    conn: &mut PgConnection,
    account: Uuid,
) -> DbResult<Vec<PolarSubscriptionRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {ROW} FROM polar_subscriptions
          WHERE account_id = $1 AND polar_subscription_id IS NOT NULL
          ORDER BY created_at DESC, id"
    ))
    .bind(account)
    .fetch_all(conn)
    .await?)
}

/// One payment, locked (a staff refund holds it while it decides, never while Polar answers).
pub async fn lock_payment(
    conn: &mut PgConnection,
    polar_order_id: &str,
) -> DbResult<Option<PaymentRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {PAYMENT} FROM polar_subscription_payments WHERE polar_order_id = $1 FOR UPDATE"
    ))
    .bind(polar_order_id)
    .fetch_optional(conn)
    .await?)
}

/// Marks a staff refund as asked of Polar (before the call).
pub async fn mark_refund_requested(conn: &mut PgConnection, polar_order_id: &str) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscription_payments
            SET refund_requested_at = now(), polar_refund_id = NULL
          WHERE polar_order_id = $1",
    )
    .bind(polar_order_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Polar refused the refund: the payment can be refunded again. Nothing when the webhook marked
/// it refunded meanwhile.
pub async fn clear_refund_request(conn: &mut PgConnection, polar_order_id: &str) -> DbResult<()> {
    sqlx::query(
        "UPDATE polar_subscription_payments SET refund_requested_at = NULL
          WHERE polar_order_id = $1 AND refunded_at IS NULL",
    )
    .bind(polar_order_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Polar took the refund: its ID, kept with the payment. Returns the payment.
/// `None` when we were told meanwhile that the refund failed ([`refund_rejected`]).
pub async fn set_refund_id(
    conn: &mut PgConnection,
    polar_order_id: &str,
    refund_id: &str,
) -> DbResult<Option<PaymentRow>> {
    Ok(sqlx::query_as(&format!(
        "UPDATE polar_subscription_payments
            SET polar_refund_id = $2, refund_requested_at = coalesce(refund_requested_at, now())
          WHERE polar_order_id = $1
            AND (refund_requested_at IS NOT NULL OR refunded_at IS NOT NULL)
          RETURNING {PAYMENT}"
    ))
    .bind(polar_order_id)
    .bind(refund_id)
    .fetch_optional(conn)
    .await?)
}

/// A refund of the payment failed after all: it reads as not refunded, so staff can try again. What
/// it paid for stays ended. The account it was of, or `None` when nothing changed: it wasn't being
/// refunded, or by another refund.
pub async fn refund_rejected(
    conn: &mut PgConnection,
    provider: &str,
    polar_order_id: &str,
    refund_id: Option<&str>,
) -> DbResult<Option<Option<Uuid>>> {
    Ok(sqlx::query_scalar(
        "UPDATE polar_subscription_payments
            SET refunded_at = NULL, refund_requested_at = NULL, polar_refund_id = NULL
          WHERE polar_order_id = $1 AND provider = $2
            AND (refunded_at IS NOT NULL OR refund_requested_at IS NOT NULL)
            AND (polar_refund_id IS NULL OR polar_refund_id = $3)
          RETURNING account_id",
    )
    .bind(polar_order_id)
    .bind(provider)
    .bind(refund_id)
    .fetch_optional(conn)
    .await?)
}

/// Polar's `order.refunded` (in full): the payment is refunded. `false` when it isn't stored or
/// was marked already.
pub async fn mark_payment_refunded(
    conn: &mut PgConnection,
    polar_order_id: &str,
) -> DbResult<bool> {
    Ok(sqlx::query(
        "UPDATE polar_subscription_payments SET refunded_at = now()
          WHERE polar_order_id = $1 AND refunded_at IS NULL",
    )
    .bind(polar_order_id)
    .execute(conn)
    .await?
    .rows_affected()
        == 1)
}
