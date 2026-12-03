# 0049: Polar as payment provider, Paddle kept switchable

- Status: accepted
- Date: 2026/12/03

## Context
ADR 0016 sells the shop through cyex.tv's own Paddle account. The owner wants Polar (polar.sh, also a merchant of record) as the main provider, and Paddle kept working: orders already paid through it must still refund, and switching back must be a setting, not a code change.

## Decision
- **One provider per new checkout:** `CYEX_TV_PAYMENT_PROVIDER` is `polar` (default) or `paddle`, read once at start by the api and the worker and logged. A checkout needs the chosen provider's keys and the item's ID for it (`polar_product_id` or `paddle_price_id`); otherwise `checkout_unavailable`. A pending order of the other provider is replaced by the next checkout.
- **Both webhooks stay live** whenever their secret is set. Refunds (staff, `refundOrder`) always go to the provider stored on the order (`shop_orders.provider`), whatever the setting is now.
- **Polar client** (`cyex-tv-polar`): `CYEX_TV_POLAR_ENV` (`production`, the default, or `sandbox`), `CYEX_TV_POLAR_ACCESS_TOKEN` (scopes `checkouts:write`, `refunds:write`), `CYEX_TV_POLAR_WEBHOOK_SECRET`. There is no sandbox account; everything is tested against a fake server, like Paddle. One Polar product per shop item (`shopItems.polarProductId`, pasted in admin like the Paddle price).
- **API version:** every request sends `Polar-Version: 2027-01` (`cyex_tv_polar::API_VERSION`), and the webhook endpoint is created with the same API version (format Raw). Field names read from the 2027-01 reference match the ones used here.
- **Checkout:** `POST /v1/checkouts/` with the product, `metadata.cyex_tv_order_id`, `external_customer_id` (our account ID), `embed_origin` (the site), `success_url`, `allow_discount_codes: false`. The checkout ID is stored as the order's `provider_transaction_id`. The link is only handed out when its host is `polar.sh`, `buy.polar.sh` or `sandbox.polar.sh`. `Checkout` gets the additive field `provider`; the website opens Polar's overlay (`@polar-sh/checkout`, pinned) over the page, and the hosted link in the same tab when the overlay doesn't load. The overlay's `success` event is never trusted: the order is polled until the webhook has paid it.
- **Webhook** `POST /v1/shop/polar/webhook` (Standard Webhooks: `webhook-id`, `webhook-timestamp`, `webhook-signature`; HMAC-SHA256 over `id.timestamp.body`, 5 minutes, constant time). The key is tried both ways Polar has used: the base64-decoded part after `whsec_`, and the secret string itself. Events are recorded once as `polar:<webhook-id>` in the table Paddle's share. 401 for a bad or stale signature, 503 without a secret, 200 for unknown types.
  - `order.paid`: the order is found by the stored checkout ID only (`metadata` has to agree, never decides); then the same rules as Paddle's `transaction.completed`: idempotent, late payments taken for replaced or expired orders, and the payment must be the order's product, in the currency Polar gave the checkout, and not below the order's price (tax comes on top; discounts are off). Otherwise `shop.order_mismatch`, nothing granted. Polar's order ID is kept for refunds (`provider_order_id`).
  - `checkout.expired`: like Paddle's cancel; a replaced or expired order is then marked cancelled and takes no late payment.
  - `order.refunded` and `refund.created`/`refund.updated`: a full refund takes the cosmetics back exactly as Paddle's adjustment does; partial ones are audited; a failed or canceled refund of an order refunded here flags it for staff.
- **Staff refund of a Polar order:** `POST /v1/refunds/` with the order, the amount paid, reason `customer_request` and the staff reason as the comment; the cosmetics are taken back as before, and an order Polar says is refunded already answers `already_refunded`.
- **Stale checkouts:** Polar documents no cancel call, so a replaced or expired Polar order is closed locally only (its session ends by itself after 24 hours); a payment before that is still taken. The worker's cancel sweep is for Paddle orders only.
- **Database (additive):** `shop_items.polar_product_id`; `shop_orders.polar_product_id`, `provider_order_id`; the order's provider check allows `polar`.
- **Redeem-code checkouts (ADR 0047) stay on Paddle.**

## Subscription (renewing, monthly)
- **Product:** `CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID`. Unset, or Paddle as provider: `startSubscriptionCheckout` answers `subscription_unavailable`.
- **Money-to-time:** a paid subscription order adds one period of the subscriber plan (`account_subscriptions`, source `purchase`, `polar_order_id` unique), ending at Polar's `current_period_end` (a month when that is missing or odd), starting after a period still running, so days from codes and renewals add up. One Polar order grants once, however often it is delivered.
- **Which account:** the site stores the checkout ID it made (`polar_subscriptions`, status `pending`). The first `order.paid` (`billing_reason` `subscription_create`) finds the row by that ID and stores Polar's subscription ID; renewals (`subscription_cycle`) find it by that ID. Metadata never finds an account; anything not tied to a stored checkout or subscription (another product of the same Polar organisation) is answered 200 and ignored. `subscription_update` and `purchase` orders add nothing.
- **State:** `subscription.updated`, `.canceled`, `.uncanceled`, `.revoked` keep the row (status, period end, cancel flag) in step with Polar. A cancel or revoke never shortens paid time.
- **Cancel, resume:** `PATCH /v1/subscriptions/{id}` with `cancel_at_period_end` true or false. **Portal:** `POST /v1/customer-sessions/` with `external_customer_id` and `return_url`; the link is handed out only on `polar.sh` or a subdomain.
- **Refund:** a fully refunded subscription order (`order.refunded`, status `refunded`) ends its period at once (`revoked_at`) and the subscription is revoked at Polar (`DELETE /v1/subscriptions/{id}`) so it doesn't renew. If Polar refuses, the period still ends and the audit row says so. Refunds are done in Polar's dashboard. A partial refund changes nothing.
- **Account deletion:** scheduling it asks Polar to stop renewing (best effort); the erase removes the rows.
- **API (additive):** `mySubscription`, `startSubscriptionCheckout`, `cancelSubscription`, `resumeSubscription`, `subscriptionPortal`, `accountSubscriptionBilling` (staff, read-only), the types `SubscriptionBilling`, `SubscriptionCheckout`, and the codes `subscription_unavailable`, `already_subscribed`, `no_subscription`.
- **Tokens and events:** extra scopes `subscriptions:write`, `customer_sessions:write`; extra events `subscription.updated`, `.canceled`, `.uncanceled`, `.revoked`.
- **Not verified against real Polar:** the shapes of the subscription events and of `order.subscription`, the portal link's host, whether a refund also ends the subscription at Polar by itself, whether renewal orders carry the checkout metadata (not relied on), and the error body of a revoke of an ended subscription.

## Consequences
- Staff paste a Polar product ID per item (a Paddle price can stay beside it for a switch back).
- The API only grew: `Checkout.provider`, `ShopItem.polarProductId`, `ShopItemInput.polarProductId`, the Polar webhook route, the error code `bad_polar_product_id`.
- The site's CSP allows frames from Polar's checkout hosts; nothing else.
- Not verified against real Polar before the first live purchase: the exact payload fields (`checkout_id`, `product_id`, `total_amount`), refund event shapes, and which key form the webhook signing uses.
