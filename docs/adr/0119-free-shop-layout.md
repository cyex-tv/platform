# 0119: A free layout for the shop page

Date: 2027/01/01. Status: accepted. Changes 0118: what staff arrange is a layout, not only an order.

## The layout

The shop page is an arranged part on top, and the rest under it.

- The arranged part is a list of **rows**. A row has a height (small, medium, large) and 1 to 4 **blocks** side by side. A block has a width (a whole percentage, at least 20; the widths of a row add up to 100) and holds one item, or a **group** of up to 12 items in 1 to 4 columns (2 by 2, for example).
- **The rest** is every item that isn't in a row, in the shop's order: on a shelf for each kind (`SHELVES`, as in 0118) or together in one grid (`GRID`). So an item made later is always shown, and an empty arranged part is a plain shop by category.

Until staff save a layout, the page lays out the first items itself: the first one at 60 percent, the next ones in a group beside it, and the rest on shelves. No item takes the whole width unless staff give it that, and visitors no longer switch between featured items.

On narrow screens blocks stand under each other; a group keeps at most two columns.

## Storage

One row in `shop_layout`: the rows as JSON, `rest`, and a `version`. Only the API writes it, after checking every number and ID, and only numbers and known IDs are stored. The page makes its sizes from those numbers, never from text.

`saveShopLayout` stores the layout and the order of all items in one transaction. It names the version it started from; if someone saved meanwhile it answers `layout_changed` and changes nothing.

`shopLayout` gives visitors only the items on sale: a hidden or scheduled item in a row isn't named, and blocks and rows left empty are left out. With `all: true` staff get the whole layout, with the same permissions as `shopItems(all: true)`.

`arrangeShopItems` stays for apps that send it.

## Permission

`shop.items_arrange`, part of `shop.manage`, as before. Saves are in the audit log as `shop_layout.saved`, with the layout before and after.
