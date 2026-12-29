-- Why a paid one-item order gave nothing, as cart lines have it (shop_order_lines): `sold_out`
-- when its payment came after its hold ran out and the item's last copy had gone to someone else
-- (ADR 0016). Such an order takes no copy. Additive.
ALTER TABLE shop_orders
    ADD COLUMN unfulfilled_reason text CHECK (unfulfilled_reason = 'sold_out');

-- Refunds under way, which are few: the ones of sold out payments are sent until they get through.
CREATE INDEX shop_orders_refund_requested ON shop_orders (id) WHERE status = 'refund_requested';
CREATE INDEX shop_order_lines_refund_requested ON shop_order_lines (order_id)
    WHERE status = 'refund_requested';
