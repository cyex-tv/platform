# 0112: Codes stack on the time an account has

- Status: proposed
- Date: 2026/12/31
- Amends: ADR 0055 (a code with subscription days was refused while a subscription runs)

## Context

A code with subscription days starts a free trial through a 0$ checkout, unless its batch skips the checkout. Someone who was subscribed, or in a trial from another code, was refused. Someone with given time but no payment details was let through, but was charged as if that time weren't there.

## Decision

**The checkout is confirmed for every such code** (owner, 2026/12/31), also by someone who did it before. Nothing is given until it is finished, as before.

**The free time adds up.** The trial is as long as the time the account still has, in whole days rounded up, plus the code's days. The first payment comes after both. The account gets the code's own days only (`trial_head_days`, as campaigns do, ADR 0085).

**A running subscription is taken over** by the one the checkout starts, as a move to another provider does (ADR 0105): the old one is marked `moved` and ended at its provider once the new one has started. Until then nothing changes. The new one keeps the plan, or the plan a switch was scheduled to, and goes on renewing if the old one did, also with a code whose batch has renewal off.

**When the old one ended meanwhile** the trial starts all the same. When it can't be taken over (paid for longer than the new one is free), the new one is ended as a second subscription and the code is free again.

**Refunds.** Refunding a payment whose time went into a trial ends that trial's subscription, also after several takeovers, unless one in between was paid for itself. The days of a campaign one of them was moved with go too (ADR 0106); the code's own days stay.

**Refused:** a failed payment (`subscription_past_due`); a next payment less than 4 hours away (`renews_soon`), as it could be charged while the checkout is open; more than 730 free days together (`trial_too_long`); a running subscription while Polar sells (`already_subscribed`).

**API (additive):** `CodeCheckout.plan`, `freeUntil` and `replaces`.

## Consequences

- Someone who pays through Polar and redeems such a code pays through Stripe afterwards.
- Codes that skip the checkout work as before: the days queue, and a running subscription's payment date stays.
- Campaign offers (ADR 0056) still refuse someone whose subscription renews.

## Amendment 2027/01/01: free days before the next charge (ADR 0117)

Codes that skip the checkout put off the payment of a running subscription now, as every other free day does. See [ADR 0117](0117-subscription-days-in-shop-items.md).
