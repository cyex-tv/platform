# 0117: Subscription days in shop items, and free days before the next charge

- Status: proposed
- Date: 2027/01/01
- Amends: ADR 0053, 0055, 0104, 0105 and 0112 (given days queued behind a renewing subscription and its payment date stayed)

## Context

The owner wants to sell bundles of cosmetics and subscription days. The days come after all the time someone has, and someone who pays for a subscription uses up free days first: the next charge moves back by them, and the page shows the exact day.

Until now only a code's checkout (ADR 0112) and a campaign did that, by starting another subscription. Gifts, staff grants and codes without a checkout were put after the paid month while the charge came on its old date, so the free days were always one payment ahead and never used.

## What the providers allow

Read on 2027/01/01:

- **Stripe** moves the charge of an active subscription when `trial_end` is set with `proration_behavior=none`: nothing is prorated, the old date isn't billed, and the next period is a full one from the new date ([billing cycle](https://docs.stripe.com/billing/subscriptions/billing-cycle)). An invoice of 0 is made at the change. The date can be moved earlier again, and is at most 730 days ahead ([free trials](https://docs.stripe.com/billing/subscriptions/trials/free-trials), [update a subscription](https://docs.stripe.com/api/subscriptions/update)).
- **Managed Payments** subscriptions may be updated through the API ([how it works](https://docs.stripe.com/payments/managed-payments/how-it-works)). The update page names only the payment method as something that can't be. Nothing says in so many words that `trial_end` works, so it is a step for the sandbox (owner steps). Link sends its own mails, and may call the free stretch a trial.
- A subscription with a **plan switch waiting** has a schedule, which has to be given `trial_end` again with its phases ([schedules](https://docs.stripe.com/billing/subscriptions/subscription-schedules)).
- **Polar** takes `trial_end` on an active subscription, after the end of the period it is in ([update](https://polar.sh/docs/api-reference/subscriptions/update), [manage subscriptions](https://polar.sh/docs/features/subscriptions/manage)). It refuses one that is cancelled.

Either way the provider calls the subscription `trialing` until the new date.

## Decision

**A shop item can carry 1 to 3650 days** (`subscriptionDays`), the limit of a staff grant. An item still needs at least one cosmetic: plain time is what gifts sell, and "already owned" has nothing to go by without one. Someone who owns every cosmetic in an item can't buy it again for the days.

**Who sets them.** The shop's item permission, and `subscriptions.grant` too when the days are set or changed, or when the price, the currency or the product of an item with days changes. Otherwise anyone who edits items could sell a year for a cent, which is a grant by another name (ADR 0055). Taking days out needs the item permission only. A code batch that gives an item with days needs `subscriptions.grant` as well, and its codes give the days at once.

**An order gives what was sold.** The days are kept on the order, the cart line and the code batch. A checkout that is still open for an item whose days changed is replaced, like one whose price changed. Batches made before this give no days.

**Days are given when the payment is confirmed**, to whoever gets the item, after all the time they have (`account_subscriptions`, source `purchase`). One period per order line (`shop_sale_id`, unique), so a repeated webhook gives nothing. They are given even if the cosmetics are owned or deleted by then. A deleted account gets nothing.

**Ten years is the limit**, as for gifts and grants. The checkout is refused (`subscription_limit_reached`) when the time the recipient has, the item's days, and days the buyer has open for them come to more. Two payments at once can still pass it: what was paid for is given, and audited (`shop.order_days_over_cap`).

**Free days go before the next charge, whatever gave them:** a shop item, a gift, staff, a code without a checkout, a campaign. Every change of an account's time calls one function (`charge_dates::ask`), which queues `subscription.charge_sync` in the same transaction when the charge should have another date. Codes with a checkout keep working as in ADR 0112.

**The worker asks the provider** (`apps/worker/src/charge_dates.rs`):

- The job names the account, not a date. Each run works out the date again, so running it twice, late or out of order ends at the same one. One worker at a time per subscription, and no database connection is held during a call.
- It reads the subscription at the provider first. What it is about to ask for is written down before, so an answer that got lost is recognised and not asked again.
- A failure is tried again for days, and queued again after that. A provider that refuses for good (five times) keeps its date: the days then come after that payment, the page shows the date that holds, and it is audited (`shop.charge_move_refused`).
- While a checkout that takes the subscription over can still be paid, the job waits: that checkout was made with the old date.
- More than 729 days ahead is set in steps, every 60 days.

**No charge to move:** a subscription that is cancelled, failed or over keeps its days after the time it has, and the page says when it runs out. Resuming it moves the charge then. So does paying a failed one.

**Paid, not on a trial.** A subscription whose charge was put off is `trialing` at the provider, but was paid for. `trial` and `moved` in the billing answer, the words on the page, and the refusal of a plan switch apply to a subscription that hasn't been paid yet. An invoice or order of 0 gives no time.

**Refunds and chargebacks** end the period of that order or cart line only, and what comes after it moves up. The charge comes back by the same days: never before the date it had first, and never with less than 72 hours of notice. If the first date has passed by then, the account may have no access for those days; it isn't charged for them either.

**API (additive):** `ShopItem.subscriptionDays`, `ShopItemInput.subscriptionDays`, and on `SubscriptionBilling`: `chargeMovedFrom`, `chargeMovingTo`, `nextChargeCents`, `nextChargeCurrency`. `renewsAt` is always a date the provider has confirmed. `RedeemResult.subscriptionDays` includes an item's days. Two notification kinds: `subscription.days_added` and `subscription.days_removed`.

## Consequences

- No new webhook event: `customer.subscription.updated` and `invoice.paid` are already needed.
- People who have days waiting behind a payment today aren't all moved at once. Theirs moves with the next payment or the next days they get.
- The next payment may be a long way off for someone who is given many days. That is what was asked for.
- A charge moves a few minutes after the days arrive, not with them. Days that arrive within minutes of a charge may be too late for it; they then put off the one after.
- Tested against fake providers. A real subscription at Stripe and at Polar hasn't been moved yet.
