# 0076: Shop items without Polar products, a shop pause and a shop banner

- Status: accepted (owner requests of 2026/12/17: "How does adding new shop items work now that we have the cart? Do I still have to add them as a regular unique Polar product?", a pause switch for the shop, and a banner for the shop page only)
- Date: 2026/12/17
- Builds on: 0016 (shop and orders), 0049 (Polar), 0073 (cart, one-off products), 0074 (cart gifts), 0010 (permissions)

## Context
Since ADR 0073 a cart makes its own private Polar product per checkout, but buying one item (or gifting one) still needed a Polar product that staff made in Polar's dashboard and pasted into the item. Staff also had no way to stop sales for a while (a price mistake, a provider problem) other than hiding every item, and no place to tell shoppers about the shop only: the site announcement shows on every page.

## Decision

### One-off products for single orders
- **An item needs no Polar product.** A one-item checkout (for yourself or a gift) of an item without `polarProductId` makes a product for that order, exactly as a cart does: private, one-time, the item's price and currency, named "cyex.tv order <last 8 of the order ID>", the item's name as description, `metadata.cyex_tv_order_id`. The checkout is then made for that product.
- **Items that have a Polar product keep it** (the simpler, safe option): their checkouts go on using it, so nothing changes for them and no migration of items is needed. Staff can clear it on the item, and its checkouts then make their own products. The admin form no longer has the field; it says products are made at checkout and, for an item that still has one, names it. The API field `ShopItemInput.polarProductId` stays (additive only), optional and checked as before.
- **The order holds its product.** `shop_orders.polar_product_id` is the one-off product, with the new flag `polar_product_one_off` (migration `shop_settings`, additive; carts set it too). The `order.paid` checks (our checkout, that product, the currency, at least the price), fulfilment, gift notices, refunds and idempotency are unchanged, as they read the order.
- **Pending orders.** Asking again for the same item and recipient within the hold hands out the same checkout without a new product. A pending one-off order is replaced when the item gained a product of its own meanwhile, and a pending order of an item's own product is replaced when the item lost it.
- **Archiving.** The worker's clean-up now archives the product of every order with the flag past checkout (carts as before, and single one-off orders). An item's own product is never archived. A refused archive is still audited as `shop.cart_product_archive_failed` (name kept for its readers). As with carts, a replaced single order's archived product can no longer take a late payment; orders of an item's own product still can (ADR 0049).
- Subscriptions and subscription gifts keep their own Polar products (ADR 0049, 0053).

### Pause
- One switch, `setShopPaused(paused)`, for `shop.manage`, audited `shop.paused` / `shop.resumed` (no change, no audit). Stored in the single-row table `shop_settings` with when it was paused and who changed it last.
- While paused, `startCheckout` and `startCartCheckout` answer `shop_paused` (503) before anything else, so a pending checkout isn't handed out again either. Checkouts made before the pause can still be paid: webhooks, fulfilment and refunds don't look at the pause.
- **Not paused:** redeem codes (including codes that open a checkout: they are a separate promise to whoever holds the code, and staff can disable a batch), subscriptions and subscription gifts, refunds.
- The public `shopStatus` says whether the shop is paused. The shop page keeps showing the items, with a fixed notice at the top, and Buy, Gift, Add to cart and Checkout are off (taking items out of the cart still works). A `shop_paused` answer to a page opened before the pause turns the page paused too.

### Shop banner
- One banner, for `/shop` only, set with `setShopBanner(input)` (`shop.manage`, audited `shop.banner_changed` with before and after; `null` removes it): one line of 1 to 200 characters (`bad_text`), an optional safe link (https or a site path, `bad_link`), a tone (`NEUTRAL`, `INFO`, `WARNING`), on or off, and an optional start and end (the end in the future and after the start, `bad_time`).
- `shopStatus.banner` is the banner only while it's on and inside its times; `shopSettings` (staff) has it always with `bannerLive`.
- **Dismissal per version.** The banner has a `version` that goes up when its text, link or tone change (not for on/off or times). Closing it stores that version in the cookie `cyexShopBanner` (path `/shop`, a year, `SameSite=Lax`, no personal data), which the page's server load reads, so a closed banner never flashes on load and a changed one shows again.
- While the shop is paused the paused notice shows above the banner and can't be closed.

### API (additive)
Queries `shopStatus` (public) and `shopSettings` (`shop.manage`); mutations `setShopPaused` and `setShopBanner`; types `ShopStatus`, `ShopSettings`, `ShopBanner`, input `ShopBannerInput`, enum `ShopBannerTone`; error code `shop_paused`.

## Consequences
- Staff add a shop item with its cosmetics and price only; Polar products appear by themselves, one per order, private and archived after checkout.
- Polar's product list gains one private, archived product per single order too.
- The Polar token needs `products:write` (already needed for carts, ADR 0073).
- **Not verified against real Polar** (as in ADR 0073): that a private product can be bought through an API checkout and that an archived product's open checkout can no longer be paid.
