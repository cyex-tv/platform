# 0108: Paddle is removed

- Status: accepted
- Date: 2026/12/29
- Amends: ADR 0016, 0047, 0049, 0055, 0059, 0073, 0104

## Context

The shop started on Paddle (ADR 0016). Polar became the main provider (ADR 0049) and Stripe followed (ADR 0104). As far as we know, Paddle was never used for a live sale. Keeping it meant a third set of webhooks, settings and code paths to maintain and test.

## Decision

- Stripe sells. Polar keeps its existing subscribers. Paddle is gone.
- Removed: the crate `cyex-tv-paddle`, `POST /v1/shop/paddle/webhook`, every `CYEX_TV_PADDLE_…` setting and the worker's sweep that cancelled old Paddle checkouts.
- `CYEX_TV_PAYMENT_PROVIDER` takes `polar` or `stripe`. The api refuses to start with anything else.
- Redeem codes with a checkout price of their own (`requiresCheckout`, `checkoutPriceId`, ADR 0047) are removed. Codes that give subscription days still start a trial (ADR 0055).

## What happens to old rows

Migration `20270325000101_no_paddle.sql`:

- Code batches that needed such a checkout are turned off, since without it they would give their rewards for nothing. Their open holds are ended and both columns are dropped. Don't turn such a batch on again; make a new one.
- Orders keep every record. `provider` `paddle` becomes `retired`, which staff see as "Closed provider". The admin page can't refund them. Their checkout links are removed.
- Both `paddle_price_id` columns (shop items and orders) are dropped.
- The table `paddle_events` is renamed to `payment_events`. It holds the handled webhook events of every provider.

## What other developers lose

These break the rule of ADR 0008 that v1 only adds. They served Paddle and nothing else.

- GraphQL fields `Checkout.clientToken`, `CodeCheckout.clientToken` and `ShopItem.paddlePriceId`, and the `paddlePriceId` input of shop items.
- The code batch fields `requiresCheckout` and `checkoutPriceId`.
- The error codes `bad_price_id` and `bad_checkout`.
- The route `POST /v1/shop/paddle/webhook`.

## Consequences

- A payment made at Paddle after the change reaches nothing. A refund there has to be done in Paddle's own dashboard, and what was given is taken back by hand.
- Going back to Paddle would mean writing it again.
