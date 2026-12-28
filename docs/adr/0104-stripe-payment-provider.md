# 0104: Stripe as a payment provider next to Polar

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
- Existing subscribers stay at Polar until they move their subscription (ADR 0105), or cancel and subscribe again.
- Stripe may refund a buyer by itself under Managed Payments. The webhook takes back what was given, as with a refund in the dashboard.
- Both the api and the worker need Stripe's settings: the worker ends the subscription of an erased account.
