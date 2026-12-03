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

## Consequences
- Staff paste a Polar product ID per item (a Paddle price can stay beside it for a switch back).
- The API only grew: `Checkout.provider`, `ShopItem.polarProductId`, `ShopItemInput.polarProductId`, the Polar webhook route, the error code `bad_polar_product_id`.
- The site's CSP allows frames from Polar's checkout hosts; nothing else.
- Not verified against real Polar before the first live purchase: the exact payload fields (`checkout_id`, `product_id`, `total_amount`), refund event shapes, and which key form the webhook signing uses.
