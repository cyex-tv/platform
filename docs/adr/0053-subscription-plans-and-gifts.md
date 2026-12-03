# 0053: Subscription plans and gifted subscriptions

- Status: accepted (owner request, 2026/12/02; defaults below until the owner answers)
- Date: 2026/12/04
- Builds on: 0047 (subscription periods), 0049 (Polar, monthly subscription), 0050 (subscriber cosmetics)

## Context
The subscription is monthly only (0049). The owner wants a yearly plan (12 months for the price of 10) and gifts: anyone signed in buys a month or a year of the subscription for another account, optionally without showing their name. Gifts later count toward event gift goals (built separately).

## Decision

### Products
- Three more optional Polar products, for the api and the worker, next to `CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID` (monthly, 3.99 USD): `CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID` (recurring yearly, 39.90 USD), `CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID` (one-time, 3.99 USD), `CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID` (one-time, 39.90 USD). Unset, that plan or gift isn't offered. Two equal IDs among the four are a config error at start: one product must never be both a plan and a gift.
- Prices shown on the site come from Polar (`GET /v1/products/{id}`, the first fixed, live price), kept 10 minutes, a failure 1 minute, 3-second timeout; no price means "price at checkout". The access token gains `products:read`.

### Yearly plan
- `startSubscriptionCheckout(plan: MONTHLY | YEARLY = MONTHLY)`; a plan not set up answers `plan_unavailable` (`subscription_unavailable` while none is). An open checkout is handed out again only for the same plan and product.
- `polar_subscriptions` gains `plan` (`monthly` default, `yearly`) and `product_id`; each paid order sets them from the ordered product. An order of either plan's product, or the row's own stored product, is accepted (a plan switch in Polar's portal is no longer a mismatch).
- **Period length (fixes a bug):** a paid order's period lasts Polar's billing period (`current_period_end - current_period_start`) when that is 1 to 400 days, else 30 days (monthly) or 365 days (yearly), and never ends before Polar's period end unless that is more than 400 days away. A renewal queued behind other time (a gift) keeps its full length; before, it got a fixed month.
- `mySubscription` gains `plan` (while a subscription runs), `offers` and `giftOffers` (configured ones, with prices).

### Gifts
- **`subscription_gifts`** (one row per gift): buyer, recipient, kind (`month` 1 month and 30 days, `year` 12 months and 365 days), anonymous, product, Polar's checkout (unique), currency, status (`pending`, `paid`, `refunded`, `expired`, `mismatch`, `undeliverable`), Polar's order (unique), amount, refund columns. A DB check refuses `buyer_id = recipient_id`.
- **The row decides.** Recipient, anonymity and product are written when the checkout is made and bound to Polar's checkout ID. The webhook finds the gift by that ID (a refund also by the order) and reads nothing from the metadata, which is only an audit hint.
- **Start** (`startGiftCheckout(recipientId, kind, anonymous)`), checks in order: gift set up (`gift_unavailable`); the checkout rate limit; the ID reads as one; not yourself (`self_gift`); a live account, not deleted or blocked (`recipient_not_found`, the identical answer for each, so it doesn't reveal which); the recipient's queued time stays within 10 years (`gift_limit_reached`). Then, under a per-buyer transaction lock (`checkout_busy` while another start runs): the same recipient, kind and anonymity gets its open checkout again; three open checkouts are the most (`too_many_open_gifts`); else Polar makes a one-time checkout (discounts off, `external_customer_id` the buyer) and the row is saved. Success URL `/me/subscription?gift={CHECKOUT_ID}`.
- **Gifted time** is a period (`account_subscriptions`, source `gift`, `gift_id` unique): it starts after any time the recipient has, so a paid renewal date at Polar never moves. One period per gift.
- **`order.paid`** of a gift's checkout, in order: an order refunded already grants nothing (`shop.gift_paid_after_refund`); a gift settled before is a replay for the same order, else a second order of the checkout (`shop.gift_duplicate_order`); a wrong product, currency, no amount or a renewing order is `mismatch` (`shop.gift_mismatch`); a recipient whose account is gone is `undeliverable` (`shop.gift_undeliverable`). Otherwise the days are given, then the launched subscriber rewards the recipient qualifies for (0050), the buyer's gift goals are recounted, the recipient is notified (`subscription.gift_received`, at most 10 a day; days are still given), audited `shop.gift_paid`. A checkout that expired at Polar and is paid late is still delivered. Mismatched and undeliverable gifts are refunded by staff, not automatically.
- **`order.refunded`** in full: a paid gift's period ends at once and the recipient's later periods move up so no gap is left (`revoke_period`, gifts only; paid-subscription refunds are unchanged), the recipient is told (`subscription.gift_revoked`, never who bought it), goals recounted, `shop.gift_refunded`. Before the payment: remembered in `polar_refunded_orders` and the gift settled `refunded`, so the payment never grants. Partial: audited only. `checkout.expired`: `expired`.
- **Idempotent** on the webhook ID (`polar:<id>`), Polar's order ID (unique, and a gift settles once) and the gift ID (one period per gift).
- **Anonymity:** an anonymous buyer is never in the notification payload, `myReceivedGifts`, the recipient's data export, any public read or socket event. Staff see the buyer (`accountSubscriptionGifts`), and so does the audit trail.
- **Reads:** `myReceivedGifts(limit)` (only gifts that gave time; state `RUNNING`, `QUEUED`, `ENDED`, `REFUNDED`), `mySentGifts(limit)` (pending ones too, for polling), limit 1 to 50 (`bad_limit`), their cost growing with the limit. `Me.subscribed`. `SubscriberProgress.totalDays` and `currentCosmetics` (the every-subscriber reward and the highest step reached, while subscribed).
- **Staff:** `accountSubscriptionGifts(accountId)` (`billing.view`, `subscriptions.manage` or `shop.orders`); `refundSubscriptionGift(giftId, reason)` (`subscriptions.refund`), the pattern of `refundSubscriptionPayment` (0049 amendment): lock, mark, audit, commit, then Polar with no connection held; a refusal clears the mark, no answer keeps it (retry after 10 minutes). Only the webhook takes the days back. Errors `no_gift`, `already_refunded`, `refund_in_progress`, `refund_unavailable`, `refund_failed`.
- **Privacy:** gifts are payments and stay when either account is erased (like orders); the gifted periods go with the recipient's periods. The export lists gifts sent in full and gifts received as the recipient sees them.

## Defaults until the owner answers
Renewal date at Polar isn't moved. A blocked recipient at payment time still gets the days (only a missing or deleted account is undeliverable). No plan switching on the site. Recipients can't refuse gifts. A chargeback counts when Polar sends `order.refunded`.

## Consequences
- Additive API: `SubscriptionPlan`, `GiftKind`, `SubscriptionOffer`, `GiftOffer`, `GiftParty`, `ReceivedGift`, `SentGift`, `StaffGift`, the fields above, error codes `plan_unavailable`, `gift_unavailable`, `self_gift`, `gift_limit_reached`, `too_many_open_gifts`, `no_gift`, notification kinds `subscription.gift_received` and `subscription.gift_revoked`.
- Migration `20270115000101_subscription_gifts.sql` adds the new checks on existing tables `NOT VALID`; `20270115000103_subscription_gifts_validate.sql` validates them in its own transaction.
- **Not verified against real Polar:** that one-time orders carry `subscription_id` null and the product as `product_id`; the product read's price shape; whether a gift checkout paid by someone else merges customers by email.
