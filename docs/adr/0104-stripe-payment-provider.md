# 0104: Stripe as a payment provider next to Polar

> 2026/12/29: Paddle has been removed. What this says about it no longer applies; see [ADR 0108](0108-no-paddle.md).

- Status: accepted (the owner's request, 2026/12/28); Polar stays the provider until the owner switches
- Date: 2026/12/28
- Amends: ADR 0049, 0053, 0055, 0073, 0076, 0085 (their rules now hold for either provider)

## Context

Everything paid goes through Polar: shop items and carts, subscriptions, gifts, trials from codes and campaigns. The owner wants to be able to sell through Stripe instead. Stripe's Managed Payments makes Link, a Stripe company, the merchant of record, so tax and invoices stay somebody else's job as they are with Polar. Subscribers can't be moved from one to the other by us, so both have to work side by side for as long as anyone renews at Polar.

## Decision

- `CYEX_TV_PAYMENT_PROVIDER=stripe` sends **new** checkouts to Stripe. The default stays `polar`.
- Whatever follows an earlier payment (renewals, cancelling, resuming, a plan switch, the billing portal, refunds, disputes) goes to the provider stored on that row. Every webhook stays live while its secret is set. Switching, and switching back, strands nobody.
- One set of rules decides what a payment gives. Stripe's events are turned into the payloads the Polar code reads, and go through the same code: amounts, duplicates, trials, refunds and second subscriptions behave the same. `apps/api/src/merchant.rs` is the one place that knows which provider a call goes to.
- Columns and API fields named `polar…` keep their names and hold Stripe's IDs on rows with `provider = 'stripe'`: the order is the payment (`pi_…`), the product is the price. Renaming would break the public API for no gain.
- Webhooks: the signature is checked with a tolerance of 5 minutes. An event only says that something changed; the object is read from Stripe before anything is written, so events may come late, twice or in any order. If Stripe can't be asked, the answer is an error and Stripe sends the event again.
- The Stripe account also sells cyex deck. Events about checkouts, subscriptions and prices that aren't ours are ignored.
- Shop items are sent with their name and price on each checkout; nothing is made in Stripe's catalogue. The two plans and two gifts are catalogue prices, named by ID in the environment.
- A plan switch waits for the renewal through a subscription schedule, which is released again when it is taken back.
- Stripe has no refund by line. A cart line's refund is its share of what was paid, tax included, and the shares of all lines add up to exactly the payment.
- Stripe's page can't be framed: the tab goes there and comes back. Someone who comes back unpaid can open the same page again.
- Each checkout asks for the site's dark theme (`branding_settings`: background, button, corners, font, icon). It isn't set in the dashboard, which cyex deck shares. If Stripe refuses the look, the checkout is made without it.

## Consequences

- Tested against a fake Stripe that keeps its own objects (`apps/api/tests/stripe_flow.rs`). A subscription, a plan switch, cancelling, refunds and the portal were also tried by hand in the sandbox. No live payment has been made; the owner steps list what to try before the switch.
- Someone whose Stripe checkout was closed by a newer one and still has its page open sees Stripe's page for expired checkouts.
- Existing subscribers stay at Polar until they move their subscription (ADR 0105), or cancel and subscribe again.
- Stripe may refund a buyer by itself under Managed Payments. The webhook takes back what was given, as with a refund in the dashboard.
- Both the api and the worker need Stripe's settings: the worker ends the subscription of an erased account.

## Addendum, 2026/12/28: after the switch

- **A renewal leaves no gap.** Stripe keeps a renewal's invoice as a draft for about an hour, so the payment comes in after the paid time has ended. Whatever a renewal follows now gives access for 24 hours past its billing end: a month (still at least 31 days), a year, a plan change, a trial that renews, a moved subscription, and one that is resumed. The next period stacks on the billing end, so nobody gains time by renewing. This changes ADR 0053's "a year has no grace". Time no renewal follows (gifts of a year, staff days, codes without a checkout, trials that end) is unchanged. A migration gives the day to the running last period of accounts that renew now.
- **An open checkout makes room.** Starting another plan, a trial code, a campaign's trial or a move closes the account's open Stripe checkout first and gives a held code its use back. If Stripe says it was finished, the answer stays `checkout_open`. Polar can't close a checkout, so one there still has to be finished or run out. Storing a new checkout checks again under the account's lock: an account never has two it can pay. `checkout.session.expired` closes the stored one too.
- **Trials take at most 730 days**, Stripe's limit. Codes and campaigns made before keep their days; when those, or the time an account still has on top, are longer than Stripe takes, the answer is `trial_too_long`. They aren't shortened, because fewer days than promised are never given.
- **The api doesn't start** with `CYEX_TV_PAYMENT_PROVIDER=stripe` and no Stripe key or webhook secret. The worker warns without the key.
- `shopStatus.provider` says who new checkouts go to; staff see who took each subscription payment and gift.

## Amendment 2026/12/29: events out of order, and failed payments of closed accounts
- A renewal told before the checkout its subscription started with is answered 503, so Stripe sends it again once the start has been handled (changed below). Subscriptions that didn't start with a checkout of ours are still answered 200.
- A trial's start that is told late gives the trial, and the subscription is then stored as it is by now.
- When an account is blocked for good or its deletion is asked for, a subscription whose last payment failed (`past_due`, `unpaid`) ends at once instead of at the period's end, at either provider, because that payment would be tried again. The same goes for a payment that fails later. Stripe stops collecting the open invoices of a subscription that has ended.

## Amendment 2026/12/29: what Stripe needs on its own
- **A renewal brings its start along.** When the event of a subscription's checkout wasn't handled, the first renewal reads that checkout and handles it first. Nobody pays month after month for nothing because one event never came.
- **A refund that fails later** (`refund.failed`) is flagged for staff for subscription payments and gifts too (`shop.refund_rejected`), and can be made again. The time stays ended; a gift reads `undeliverable`. `charge.refunded` is read from Stripe like everything else. The same goes for Polar.
- **A subscription Stripe doesn't know isn't an ended one.** Stripe keeps those that ended, so a 404 means the key is of another account or mode. The job is tried again until it works.
- **Open checkouts are closed** at Stripe by a job (`stripe.checkout_close`): all of an account's when it is blocked for good or its deletion is asked for, and an order's 15 minutes after its hold (75 minutes after it was made), so an old price or the last copy isn't sold for a day. One Stripe was still making when the account was closed is closed as soon as it is stored.
- **An invoice of an earlier period**, paid or told late, gives its time and leaves the subscription's end and plan. One paid from the customer's balance counts with its total.
- **A paid invoice that names no payment** is answered with an error, so Stripe sends it again: without the payment's ID it couldn't be refunded. After an hour the invoice stands in, as for one marked as paid by hand.
- **A payment that isn't what we sell** still gives nothing, but staff see it with the account's payments and can refund it.
- **The staff reason of a refund isn't sent** to a provider any more; it stays in our audit log, which erasing an account clears.
- A price that doesn't renew the way its setting says (a yearly one as the monthly plan) is neither shown nor sold, and is logged as an error. A provider's answer is read up to 1 MiB.

## Amendment 2027/01/01: free days before the next charge (ADR 0117)

The worker also moves the next charge, through `trial_end`. A subscription put off like that is `trialing` at the provider but not a trial. See [ADR 0117](0117-subscription-days-in-shop-items.md).
