# 0074: Gifts in the shop cart

- Status: accepted (owner request of 2026/12/15: "in one cart and one payment, buy items for yourself and gift items to one or more people")
- Date: 2026/12/15
- Builds on: 0073 (shop cart), 0016 (shop and orders, gifts), 0049 (Polar)

## Context
The cart of ADR 0073 holds items for the buyer only, and a gift is bought one item at a time. Buyers want one payment for their own items and gifts for several people, the same item for more than one of them.

## Decision
- **A recipient per line.** Each cart line is for the buyer or a gift for another account. The same item may be in a cart once per recipient (never twice for one person); at most 25 lines as before. The order stays the buyer's (`shop_orders.recipient_id` is the buyer, `is_gift` false); each line has its own `recipient_id` and `is_gift`.
- **API (additive).** `startCartCheckout(lines: [CartLineInput!], itemIds, idempotencyKey)`: a line is `{ itemId, recipientId? }` (the recipient's account ID, as the people search gives it); no recipient is the buyer. `itemIds` keeps working, deprecated, as lines for the buyer put before `lines`. `OrderLine` gains `recipient` and `gift`. A new read, `cartGiftCheck(lines)`, says for each gift line whether the recipient can get a gift and owns the item already, so the cart flags those lines before checkout (signed in, heavy-read rate limit). New refusals of a cart: `self_gift` (a gift naming yourself), `recipient_not_found` (a recipient that can't get a gift); `cart_duplicate` now means an item twice for one person; `already_owned` names the item and, for a gift, the recipient.
- **Checks, per line.** A gift's recipient must be a live account (not deleted, not blocked), the same rule as a one-item gift; item gifts have no other opt-out or block list, and no anonymous option. Ownership is per recipient with the rule of the items' `owned` flag ("all cosmetics" owns everything), and each item has to add something no earlier line gives the same recipient. Stock: each line holds a copy, so the same item for three people needs three. Prices come from the items. A pending cart is handed out again only for the same items, recipients, prices and cosmetics.
- **Fulfilment.** `order.paid` gives each line to its own recipient, once; a recipient deleted by then leaves that line `unfulfilled` (`recipient_deleted`) for staff, as before. A gift line tells its recipient `cosmetic.granted` with "A gift: <item>" and the order, as a one-item gift does; the buyer's own lines say "Bought <item>".
- **What an order covers** (`shop_order_entitlements`) is now kept per account: its key gains `account_id`, so one order can give the same cosmetic to two people.
- **Refunds.** A line refund takes back only that line's cosmetics, from that line's recipient only (and only what no other line for the same recipient still covers). A whole-order refund takes back from every recipient and republishes each one's selection when it changed.
- **Who sees what.** Buyer and staff see every line with its recipient. A gift line's recipient sees the paid cart as a gift to them (`gift` true, `recipient` them), with only their lines and no money, in `myOrders` and `order(id)`, like a one-item gift.
- **Erasing an account.** The account row stays when an account is erased (ADR 0019), so a line's `recipient_id` is kept like a gift order's; a line whose recipient was erased before payment gives nothing (`recipient_deleted`) and is left for staff.
- **Website.** The cart in the browser keeps lines (item ID and, for a gift, the picked person: ID, name, login, picture), read back from the old list of item IDs. The gift dialog offers "Add to cart" beside paying now. Paying now for one gift is a cart of one line, so it goes to the account that was picked (by its ID), not to whoever has the login by then. The cart sheet groups lines by recipient ("For you", "Gift for <name>"), flags gift lines the check says can't be paid (owned, can't receive) and leaves them out of the total and the payment.

## Consequences
- Gifts no longer need one payment each; a single cart can make several people's gifts at once.
- A gift line's recipient learns the buyer's name from the notification and order, as with a one-item gift.

## Amendment (2026/12/29): the login that was shown
- A gift line may also say which platform and login the page showed for the person (`recipientPlatform` and `recipientLogin`). Both sent: the checkout starts only while that login still belongs to that account, checked at the platform like a gift by login. Otherwise it is `recipient_not_found` and names the login, so the buyer picks again. The website sends them. An ID alone works as before.
