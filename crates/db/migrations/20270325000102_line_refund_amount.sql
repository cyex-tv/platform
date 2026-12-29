-- What was asked back for a cart line (ADR 0073): decided once, when its refund is first asked for,
-- so every later try asks for the same. In the amounts the provider refunds in. Empty for a line
-- nobody refunded, and for refunds from before this column. Additive.
ALTER TABLE shop_order_lines
    ADD COLUMN refund_amount_cents bigint CHECK (refund_amount_cents >= 0);
