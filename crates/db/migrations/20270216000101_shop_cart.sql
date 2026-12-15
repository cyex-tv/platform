-- The shop cart (ADR 0073): one order pays for several items at once. Additive: two columns on
-- shop_orders, a line table, and the one-pending index narrowed to one-item orders (a cart has
-- its own).
-- One-item orders are left as they are: they have no lines.

ALTER TABLE shop_orders
    -- A cart order: what it sells is in shop_order_lines; item_id and item_name are its first
    -- item and a summary.
    ADD COLUMN is_cart boolean NOT NULL DEFAULT false,
    -- The one-off Polar product made for a cart's total (shop_orders.polar_product_id) was
    -- archived at Polar, so it can't be bought again.
    ADD COLUMN polar_product_archived_at timestamptz;

-- At most one pending one-item order per buyer, item and recipient (as before), and one pending
-- cart per buyer.
DROP INDEX IF EXISTS shop_orders_one_pending;
CREATE UNIQUE INDEX shop_orders_one_pending ON shop_orders (account_id, item_id, recipient_id)
    WHERE status = 'pending' AND NOT is_cart;
CREATE UNIQUE INDEX shop_orders_one_pending_cart ON shop_orders (account_id)
    WHERE status = 'pending' AND is_cart;

-- The worker's sweep for cart products still to archive.
CREATE INDEX shop_orders_to_archive ON shop_orders (id)
    WHERE is_cart AND polar_product_id IS NOT NULL AND polar_product_archived_at IS NULL
      AND status <> 'pending';

-- The items of a cart order, at their price and with their cosmetics as they were at checkout.
CREATE TABLE shop_order_lines (
    id                  uuid PRIMARY KEY,
    order_id            uuid NOT NULL REFERENCES shop_orders (id) ON DELETE CASCADE,
    position            smallint NOT NULL CHECK (position >= 0),
    item_id             uuid NOT NULL REFERENCES shop_items (id),
    item_name           text NOT NULL,
    amount_cents        integer NOT NULL CHECK (amount_cents >= 0),
    badge_ids           uuid[] NOT NULL DEFAULT '{}',
    paint_ids           uuid[] NOT NULL DEFAULT '{}',
    -- `pending` until the order is paid; then `granted` or `unfulfilled` (nothing could be
    -- given: staff refund it); `refund_requested` while a staff refund of it is sent to Polar;
    -- `refunded`.
    status              text NOT NULL DEFAULT 'pending'
                            CHECK (status IN ('pending', 'granted', 'unfulfilled',
                                              'refund_requested', 'refunded')),
    unfulfilled_reason  text,
    refund_reason       text,
    refund_requested_at timestamptz,
    refunded_at         timestamptz,
    -- Polar's refund of this line's share.
    provider_refund_id  text,
    refund_rejected_at  timestamptz,
    UNIQUE (order_id, item_id),
    UNIQUE (order_id, position)
);
CREATE INDEX shop_order_lines_item ON shop_order_lines (item_id);

