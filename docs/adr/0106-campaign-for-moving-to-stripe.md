# 0106: A campaign for moving from Polar to Stripe

- Status: accepted (the owner's request, 2026/12/28)
- Date: 2026/12/28
- Amends: ADR 0056 (a third trigger), ADR 0105 (a free trial can move too)

## Context

Every new payment goes through Stripe. Polar has to stay open until its subscribers have moved, and nobody moves by themselves. The owner wants to thank those who do with 30 free days, and to ask them in a pop-up they can put away. It must never reach someone who has nothing to do with Polar.

## Decision

- A campaign trigger `provider_move`, and one seeded campaign: 30 days, renews, once per account. Staff edit it or turn it off under Admin → Campaigns like any other.
- Who it opens for is worked out on every read. All of this has to hold:
  - Stripe is the provider that sells.
  - Subscription time is running, whoever gave it.
  - The account got through a checkout at Polar: a subscription or a trial with a card, a shop order it paid, or a gift it paid for. A checkout that was only opened doesn't count, and neither do codes, campaign days or gifts received.
  - It has no renewing subscription, or one at Polar that can move right now (ADR 0105: at least 3 days left, no failed payment).
- With a subscription at Polar, claiming moves it: the same checkout as `moveSubscription`, free for the campaign's days on top of the time that is left. `moveSubscription` gives the same days while the campaign runs, so it doesn't matter which button someone finds.
- Without one, claiming starts a new monthly subscription after the time that runs, as any trial campaign does (ADR 0085).
- The days are given when Stripe says the subscription started, once per claim. A campaign turned off in between is still honoured.
- Refunding the payment that was moved takes the days back.
- A free trial at Polar can move as well; it runs to its end first.
- `CampaignOffer` says whether claiming moves a subscription (`moves`) and when the first payment would be (`firstPaymentAt`).

## Consequences

- Someone can take the days and cancel before the first payment. That is so for every trial.
- The count of accounts it opens for, shown to staff, is who could move now plus who has.
- When Polar is closed for good, turn the campaign off.

## Amendment 2026/12/29
- It counts once per login too, like every campaign (ADR 0082). Without the offer a subscription can still move, for the time that is left.
- Its days are free, so making it, turning it on or changing it while it is on also needs `subscriptions.grant`. Turning it off doesn't.
