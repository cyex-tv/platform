# 0053: Subscription plans and gifted subscriptions

- Status: accepted (owner request, 2026/12/02; defaults below until the owner answers)
- Date: 2026/12/04
- Builds on: 0047 (subscription periods), 0049 (Polar, monthly subscription), 0050 (subscriber cosmetics)

## Context
The subscription is monthly only (0049). The owner wants a yearly plan (12 months for the price of 10) and gifts: anyone signed in buys a month or a year of the subscription for another account, optionally without showing their name. Gifts later count toward event gift goals (built separately).

## Decision

### Products
- Three more optional Polar products, for the api and the worker, next to `CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID` (monthly, 3.99 USD): `CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID` (recurring yearly, 39.90 USD), `CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID` (one-time, 3.99 USD), `CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID` (one-time, 39.90 USD). Unset, that plan or gift isn't offered. Two equal IDs among the four are a config error at start: one product must never be both a plan and a gift.
- Prices shown on the site come from Polar (`GET /v1/products/{id}`, the first fixed, live price), kept 10 minutes, one lookup per product at a time, all products at once and before a database connection is taken; when Polar doesn't answer (3-second timeout) the last known price is shown and Polar is asked again after a minute; no price at all means "price at checkout". The access token gains `products:read`.

### Yearly plan
- `startSubscriptionCheckout(plan: MONTHLY | YEARLY = MONTHLY)`; a plan not set up answers `plan_unavailable` (`subscription_unavailable` while none is). An open checkout is handed out again only for the same plan and product; while a checkout of the other plan can still be paid, a second one isn't made (`checkout_open`: Polar has no call to close a checkout, so the buyer finishes it or lets it run out).
- `polar_subscriptions` gains `plan` (`monthly` default, `yearly`) and `product_id`; each paid order sets them from the ordered product. An order of either plan's product, or the row's own stored product, is accepted (a plan switch in Polar's portal is no longer a mismatch).
- **Period length (fixes a bug):** a paid order's period lasts Polar's billing period (`current_period_end - current_period_start`) when that is 1 to 400 days, else 30 days (monthly) or 365 days (yearly), and never ends before Polar's period end unless that is more than 400 days away. A renewal queued behind other time (a gift) keeps its full length; before, it got a fixed month.
- **Plan changes in Polar's portal:** a paid `subscription_update` order (more than nothing, our product and currency) adds the time from the end of that subscription's paid time up to Polar's new period end (at most 400 days away), queued after any gifted time, once per order; the plan follows the product. A free one adds nothing. **Polar's proration is not verified against the live API**: until it is tested, turning off plan changes in Polar's customer portal is the safe setting.
- `mySubscription` gains `plan` (while a subscription runs), `offers` and `giftOffers` (configured ones, with prices).

### Gifts
- **`subscription_gifts`** (one row per gift; checks pair each status with its order and times): buyer, recipient, kind (`month` 1 month and 30 days, `year` 12 months and 365 days), anonymous, product, Polar's checkout (unique), currency, status (`pending`, `paid`, `refunded`, `expired`, `mismatch`, `undeliverable`), Polar's order (unique), amount, refund columns. A DB check refuses `buyer_id = recipient_id`.
- **The row decides.** Recipient, anonymity and product are written when the checkout is made and bound to Polar's checkout ID. The webhook finds the gift by that ID (a refund also by the order) and reads nothing from the metadata, which is only an audit hint.
- **Start** (`startGiftCheckout(recipientId, kind, anonymous)`), checks in order: gift set up (`gift_unavailable`); the checkout rate limit; the ID reads as one; not yourself (`self_gift`); a live account, not deleted or blocked (`recipient_not_found`, the identical answer for each, so it doesn't reveal which); the recipient's queued time plus the caller's own gifts to them still open for payment stays within 10 years (`gift_limit_reached`; other buyers' unpaid gifts don't count, and several paid at once are audited, below). The same recipient, kind and anonymity gets its open checkout again; three open checkouts are the most (`too_many_open_gifts`); else Polar makes a one-time checkout (discounts off, `external_customer_id` the buyer) with no connection held, and the row is saved under a per-buyer lock after the checks run again (a checkout not saved is never handed out). Success URL `/me/subscription?gift={CHECKOUT_ID}`.
- **Gifted time** is a period (`account_subscriptions`, source `gift`, `gift_id` unique): it starts after any time the recipient has, so a paid renewal date at Polar never moves. One period per gift.
- **`order.paid`** of a gift's checkout, in order: an order refunded already grants nothing (`shop.gift_paid_after_refund`); a gift settled before is a replay for the same order, else a second order of the checkout (`shop.gift_duplicate_order`); a wrong product, currency, no amount or a renewing order is `mismatch` (`shop.gift_mismatch`); a recipient whose account is gone is `undeliverable` (`shop.gift_undeliverable`). Otherwise the days are given, then the launched subscriber rewards the recipient qualifies for (0050), the buyer's gift goals are recounted, the recipient is notified (`subscription.gift_received`, at most 10 a day; days are still given), audited `shop.gift_paid`. A payment that takes the recipient past ten years (several paid at once) still gives the days and is audited `shop.gift_over_cap`. A checkout that expired at Polar and is paid late is still delivered. Mismatched and undeliverable gifts are refunded by staff, not automatically.
- **`order.refunded`** in full: a paid gift's period ends at once and the recipient's later periods move up so no gap is left (`revoke_period`, gifts only; paid-subscription refunds are unchanged), the recipient is told (`subscription.gift_revoked`, never who bought it), goals recounted, `shop.gift_refunded`. Before the payment: remembered in `polar_refunded_orders` and the gift settled `refunded`, so the payment never grants. Partial: audited only. `checkout.expired`: `expired`.
- **Idempotent** on the webhook ID (`polar:<id>`), Polar's order ID (unique, and a gift settles once) and the gift ID (one period per gift).
- **Anonymity:** an anonymous buyer is never in the notification payload, `myReceivedGifts`, the recipient's data export, any public read or socket event. Staff see the buyer (`accountSubscriptionGifts`), and so does the audit trail.
- **Reads:** `myReceivedGifts(limit)` (only gifts that gave time; state `RUNNING`, `QUEUED`, `ENDED`, `REFUNDED`), `mySentGifts(limit)` (pending ones too, for polling), limit 1 to 50 (`bad_limit`), their cost growing with the limit. `Me.subscribed`. `SubscriberProgress.totalDays` and `currentCosmetics` (the every-subscriber reward and the highest step reached, while subscribed).
- **Staff:** `accountSubscriptionGifts(accountId)` (`billing.view`, `subscriptions.manage` or `shop.orders`); `refundSubscriptionGift(giftId, reason)` (`subscriptions.refund`), the pattern of `refundSubscriptionPayment` (0049 amendment): lock, mark, audit, commit, then Polar with no connection held; a refusal clears the mark, no answer keeps it (retry after 10 minutes). Only the webhook takes the days back. Errors `no_gift`, `already_refunded`, `refund_in_progress`, `refund_unavailable`, `refund_failed`.
- **Privacy:** gifts are payments and stay when either account is erased (like orders); the gifted periods go with the recipient's periods. The export lists gifts sent in full and gifts received as the recipient sees them.
- **Event gift goals:** staff attach badges and paints to "gift X months during this event" (`events.manage`; `eventGiftGoals`, `create/update/deleteEventGiftGoal`; errors `bad_goal`, `goal_taken`, `cosmetic_in_goal`). A buyer's count is the months of their paid gifts (1-year = 12, anonymous ones too) whose `paid_at` is inside the goal's window. Reaching the number gives the goal's cosmetics with source `gift_goal` and the event set; a refund recounts and takes back only what `gift_goal` gave, never another source's row; a cosmetic something else gives too (a paid order, a code, an event set, a subscriber reward) becomes that source's (ADR 0016). The recount locks per buyer (advisory transaction lock) and is idempotent; a goal that is created or changed recounts every buyer in batches of 1000. The public event page lists goals without counts or buyers; `myEventGiftProgress(eventId)` shows the caller's own count. Migrations `20270115000102_event_gift_goals.sql` (checks `NOT VALID`) and `20270115000104_event_gift_goals_validate.sql`.

## Defaults until the owner answers
Renewal date at Polar isn't moved. A blocked recipient at payment time still gets the days (only a missing or deleted account is undeliverable). No plan switching on the site. Recipients can't refuse gifts. A chargeback counts as a full refund once Polar says the dispute is lost or was settled by giving the money back (`dispute.created`, `dispute.updated`).

## Consequences
- Additive API: `SubscriptionPlan`, `GiftKind`, `SubscriptionOffer`, `GiftOffer`, `GiftParty`, `ReceivedGift`, `SentGift`, `StaffGift`, the fields above, error codes `plan_unavailable`, `gift_unavailable`, `self_gift`, `gift_limit_reached`, `too_many_open_gifts`, `no_gift`, notification kinds `subscription.gift_received` and `subscription.gift_revoked`.
- Migration `20270115000101_subscription_gifts.sql` adds the new checks on existing tables `NOT VALID`; `20270115000103_subscription_gifts_validate.sql` validates them in its own transaction; `20270115000105_subscription_gift_periods.sql` builds the unique index on `account_subscriptions.gift_id` `CONCURRENTLY`. Error code `checkout_open`.
- **Not verified against real Polar:** that one-time orders carry `subscription_id` null and the product as `product_id`; the product read's price shape; whether a gift checkout paid by someone else merges customers by email.

## Changed 2026/12/04: paid refunds close the gap too (owner's decision)

- A full refund of a paid subscription payment (`order.refunded` of a subscription order, whether staff asked with `refundSubscriptionPayment` or not) now ends its period through the same `subscriptions::revoke_period` as a refunded gift: the account's later live periods (renewals, gifted time) move up by the time the refunded period took away, so no unsubscribed hole is left. Their lengths stay; nothing is extended, and an ended period gives nothing back so nothing moves. `end_polar_order` finds the order's period and calls `revoke_period`; it stays idempotent (a period revoked already is `None`).
- A refunded or charged-back gift now also takes back the subscriber rewards its time earned (ADR 0050, same date).
- Tests: `crates/db/tests/subscription_gifts.rs` (`a_refunded_payment_moves_later_time_up_like_a_refunded_gift`).

## Changed 2026/12/05: switching between monthly and yearly at the next renewal

This replaces the default "No plan switching on the site" above. A subscriber changes plan without cancelling and subscribing again, and nothing is charged or credited now.

- **Polar does the work.** `changeSubscriptionPlan(plan)` sends `PATCH /v1/subscriptions/{id}` with the other plan's product and `proration_behavior: next_period`; Polar keeps it as the subscription's `pending_update` and applies it when the period turns over. `keepSubscriptionPlan` (and `changeSubscriptionPlan` to the plan the subscription already has) clears it with `{"pending_update": null}`. Polar may refuse or replace a change while one is pending (its docs disagree), so a pending change is cleared first, then the new one is scheduled. The paid time is never cut; the renewal order of the new plan is booked as that plan's period (`plan_of_order`).
- **Rules.** A live subscription with a Polar ID is needed (`no_subscription`); the plan must be set up (`plan_unavailable`, `subscription_unavailable`). A cancelling subscription is refused with `subscription_canceling` (Polar takes no change then: resume first), a past-due one with `subscription_past_due`. The same plan with nothing scheduled changes nothing. The checkout rate limit applies, as for cancel and resume. Nothing is audited, like cancel and resume.
- **State.** `polar_subscriptions.pending_plan` and `pending_applies_at` (migration `20270119000101_subscription_plan_switch.sql`, both nullable) hold what Polar says. They are written right after Polar answers and by every `subscription.*` event that carries `pending_update` (null clears it; a product that is not a configured plan is logged and read as no change). When an event names another configured `product_id` than the row's, the row's plan and product follow it and a pending change to that plan is cleared. A cancel leaves the pending fields as Polar reports them.
- **API.** `SubscriptionBilling.nextPlan` and `nextPlanAt`, set only while the state is `ACTIVE` and a switch is scheduled. The site offers the switch in the plan block of an active subscription (not during a free trial, a cancel or a failed payment), asks once, and shows "Switches to yearly on 2027/01/05." with a Keep action while one is scheduled.
- **Not verified against real Polar:** that a product change with `next_period` leaves `pending_update.applies_at` at the period end, and that the renewal's `subscription.updated` names the new `product_id` and a null `pending_update` as assumed here. Both are read defensively: the order's own product decides the period either way.

## Changed 2026/12/22: a month stays active 31 days (owner's decision)

The owner: "a normal paid subscription stays active for 31 days, however any subscription duration rewards are counted by 30 days." Also amends ADR 0049's money-to-time rule.

| Period | Access (`ends_at`) | Where the next period stacks (`billing_ends_at`, else `ends_at`) |
|---|---|---|
| Paid month (Polar, monthly plan) | at least 31 days from its start: `max(billing end, start + 31 days)` | Polar's billing end (its period, 30 days without dates) |
| Paid year, a plan change's extra time | unchanged: Polar's period (365 days without dates) | the same |
| Gifted month | 31 days | 30 days, so n gifted months back to back run 30 x n + 1 days |
| Gifted year | 365 days | the same |
| Trials, campaign and instant free time, codes, staff | their nominal days (a 7-day trial is 7 days) | the same |

- **No drift.** The extra day or days are grace that the next period overlaps, not paid time added to the chain. Every grant starts at the latest billing end of the account's periods still running (or now), never on a grace day, so renewals stay on Polar's billing cycle: a year of monthly renewals is a year plus at most the last month's grace, with no gap between renewals (31 days covers the longest calendar month, and a renewal handled late during the grace starts then).
- **Schema.** `account_subscriptions.billing_ends_at` (nullable; migration `20270227000401_subscription_month_grace.sql`): set only when access runs past the billing end. NULL means "the same as `ends_at`". A refund moves later periods up by the paid time left (billing end), as before; the refunded month's grace goes with it.
- **Shown.** `paidUntil`, `subscribed`, the profile badge and every "is subscribed" check read `ends_at`, so they include the grace. `renewsAt` stays Polar's `current_period_end`: it is when Polar charges, not when access ends.
- **Running periods.** The migration stretched running monthly purchases (27 to 31 days, of a monthly Polar subscription) and running gifted months to 31 days from their start, keeping their old end as the billing end so nothing stacked behind them moves. Idempotent.
- **Rewards.** Unchanged rule, see ADR 0050: 30-day months of the union of the periods, so grace and overlaps count once.
- Code: `subscriptions::{paid_span, gift_span, stack_start, MONTH_ACTIVE_DAYS}`; tests in `crates/db/src/subscriptions.rs`, `crates/db/tests/subscription_gifts.rs`, `apps/api/tests/shop_flow.rs`.

## Amendment (2026/12/29): the login that was shown
`startGiftCheckout` takes the platform and login the page showed (`recipientPlatform`, `recipientLogin`), as cart gifts do (ADR 0074, amendment 2026/12/29). An ID alone works as before.

## Amendment 2027/01/01: free days before the next charge (ADR 0117)

Gifts to someone who renews no longer wait behind their next payment: the charge moves back by them. See [ADR 0117](0117-subscription-days-in-shop-items.md).
