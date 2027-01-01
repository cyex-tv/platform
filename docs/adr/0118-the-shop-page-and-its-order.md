# 0118: The shop page and its order

Date: 2027/01/01. Status: accepted.

## The page

Top to bottom: the subscription for everyone who has none running (hidden for subscribers), one featured item large on the visitor's own name, a shelf for each kind (bundles, paints, badges), and a strip with where cosmetics show and the ways on. There is no side panel. An item opens in a pop-up.

## The order

Staff arrange the shop by dragging, not by typing numbers. One order decides the whole page:

- the first item on sale is the featured one, and the next three can be put in its place by a visitor;
- the other items stand on the shelf of their kind, in the same order;
- the shelf whose item comes first is the first shelf.

`arrangeShopItems(ids)` stores the order in one transaction (`sort_order` 0, 1, 2, ...). Items it doesn't name (made by someone else meanwhile) keep their order after the rest, so an old page never loses one. It locks the items by ID, as checkouts do.

`ShopItemInput.sortOrder` stays for apps that send it. Left out, a new item goes last and a changed item stays where it is (it was 0 before), so saving an item from an old form doesn't undo an arrangement.

## Permission

`shop.items_arrange`, part of `shop.manage`. It also sees hidden and scheduled items, as the other item permissions do. Every change is in the audit log as `shop_items.arranged`, with the order before and after.
