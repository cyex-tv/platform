-- Polar as a payment provider next to Paddle (ADR 0049). Additive: nullable columns, and a
-- wider check on the order's provider.

-- The Polar product an item is sold as (a UUID); the Paddle price stays.
ALTER TABLE shop_items
    ADD COLUMN polar_product_id text
        CHECK (polar_product_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$');

ALTER TABLE shop_orders
    -- The item's Polar product when the checkout started, checked against Polar's payment.
    ADD COLUMN polar_product_id text,
    -- Polar's order ID, set when its payment arrives; what a Polar refund names. For a Polar
    -- order, provider_transaction_id is Polar's checkout ID and provider_adjustment_id the
    -- refund ID.
    ADD COLUMN provider_order_id text UNIQUE;

ALTER TABLE shop_orders DROP CONSTRAINT IF EXISTS shop_orders_provider_check;
ALTER TABLE shop_orders
    ADD CONSTRAINT shop_orders_provider_check CHECK (provider IN ('paddle', 'polar'));

-- Polar has no cancel call: the worker's sweep is for Paddle orders only.
DROP INDEX IF EXISTS shop_orders_to_cancel;
CREATE INDEX shop_orders_to_cancel ON shop_orders (id)
    WHERE status = 'failed' AND failed_reason IN ('replaced', 'expired')
      AND provider = 'paddle' AND provider_transaction_id IS NOT NULL
      AND provider_canceled_at IS NULL AND cancel_failed_at IS NULL;
