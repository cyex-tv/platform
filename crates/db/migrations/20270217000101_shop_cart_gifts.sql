-- Gifts in the shop cart (ADR 0074): each line of a cart order has its own recipient, the buyer
-- or another account. Additive: a recipient and a gift flag on the lines, the same item allowed
-- once per recipient, and the links of what an order covers kept per account.

ALTER TABLE shop_order_lines
    -- Who gets the line's cosmetics. Kept when the account is erased (the account row stays);
    -- set to NULL only if an account row were ever deleted, and then the line can't be given.
    ADD COLUMN recipient_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    -- Bought for another account, as decided at checkout (stays when either account is gone).
    ADD COLUMN is_gift boolean NOT NULL DEFAULT false;

-- Every cart so far was for its buyer.
UPDATE shop_order_lines l SET recipient_id = o.recipient_id
  FROM shop_orders o WHERE o.id = l.order_id;

-- The same item once per recipient (it was once per order).
ALTER TABLE shop_order_lines DROP CONSTRAINT shop_order_lines_order_id_item_id_key;
ALTER TABLE shop_order_lines
    ADD CONSTRAINT shop_order_lines_one_per_recipient UNIQUE (order_id, item_id, recipient_id);

-- Gifts an account got through carts, for its order list.
CREATE INDEX shop_order_lines_recipient ON shop_order_lines (recipient_id) WHERE is_gift;

-- One order can now give the same cosmetic to two accounts: what it covers is kept per account.
ALTER TABLE shop_order_entitlements DROP CONSTRAINT shop_order_entitlements_pkey;
ALTER TABLE shop_order_entitlements ADD PRIMARY KEY (order_id, account_id, kind, cosmetic_id);
