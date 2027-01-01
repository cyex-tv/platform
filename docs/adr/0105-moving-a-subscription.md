# 0105: Moving a subscription from Polar to Stripe

- Status: accepted (the owner's request, 2026/12/28)
- Date: 2026/12/28
- Amends: ADR 0104 (existing subscribers no longer have to cancel and subscribe again)

## Context

A subscription can't be handed from Polar to Stripe. Polar can copy customers and cards with its support's help, but not subscriptions, and Stripe's Managed Payments only takes subscriptions that began in its own checkout. So the subscriber has to enter a card once. It must not cost them a second payment, a gap or their months.

## Decision

- `moveSubscription` makes a Stripe checkout for the plan the account has, or the one it has scheduled. The checkout is free until the exact end of the time paid for at Polar. `mySubscription` says when it is offered (`canMove`) and when a move waits for its first payment (`moved`).
- Nothing changes until Stripe says the new subscription started. Then, in one transaction, Polar's row reads `moved` and Stripe's becomes the live one; after that Polar's subscription is **revoked**, not cancelled. A cancelled one could be resumed in Polar's portal, and both would charge. The paid time is ours to keep (`account_subscriptions`), so ending it early at Polar takes nothing away. If Polar doesn't answer, the worker tries again for about a day.
- Offered only with at least 3 days of paid time left. Stripe wants a first charge to be 2 days away and keeps a checkout open for up to a day, so Polar can't renew while one is open, and there is time to retry the revoke.
- Not offered in a free trial or with a failed payment. A cancelled subscription can move; that renews it.
- It grants nothing: no days, no rewards, no trial in the statistics.
- When there is nothing to take over any more (refunded meanwhile, or paid for longer after a plan change in Polar's portal), the new subscription is ended before it charges, and the old one stays as it is.
- A payment Polar takes for time after the move gives nothing, is listed for staff to refund (`shop.subscription_duplicate`), and the subscription is revoked again. One made before the move and only heard of later still counts.
- Refunding a payment of the old subscription also ends the new one, unless it has been paid for itself.
- The plan can't be switched before the first payment at Stripe: the schedule that does it could end the free time.

## Consequences

- Nobody moves by themselves. Whoever doesn't press the button keeps renewing at Polar, so Polar has to stay open until they have moved or left.
- Only Polar to Stripe. After switching back to Polar, Stripe's subscribers stay there.

## Amendment 2027/01/01: free days before the next charge (ADR 0117)

A move to another provider starts from the date the charge had before free days put it off, and the free days follow it. See [ADR 0117](0117-subscription-days-in-shop-items.md).
