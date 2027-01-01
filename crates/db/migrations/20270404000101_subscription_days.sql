-- Subscription days in shop items, and charges put off while free days run (ADR 0117). Additive:
-- nullable columns only.

-- Days of the subscriber plan an item gives with its cosmetics. NULL: none.
ALTER TABLE shop_items ADD COLUMN subscription_days integer;
ALTER TABLE shop_items
    ADD CONSTRAINT shop_items_subscription_days_check
        CHECK (subscription_days BETWEEN 1 AND 3650) NOT VALID;

-- What was sold at checkout, like the cosmetics next to it: the order's own, or its line's.
ALTER TABLE shop_orders ADD COLUMN subscription_days integer;
ALTER TABLE shop_orders
    ADD CONSTRAINT shop_orders_subscription_days_check
        CHECK (subscription_days BETWEEN 1 AND 3650) NOT VALID;
ALTER TABLE shop_order_lines ADD COLUMN subscription_days integer;
ALTER TABLE shop_order_lines
    ADD CONSTRAINT shop_order_lines_subscription_days_check
        CHECK (subscription_days BETWEEN 1 AND 3650) NOT VALID;

-- The days of the batch's item when the batch was made: what its codes give, whatever becomes of
-- the item. NULL for every batch made before, so no code out there starts giving days.
ALTER TABLE code_batches ADD COLUMN item_subscription_days integer;
ALTER TABLE code_batches
    ADD CONSTRAINT code_batches_item_subscription_days_check
        CHECK (item_subscription_days BETWEEN 1 AND 3650) NOT VALID;

-- The one-item order or the cart line that gave a period. No foreign key: it is one of two tables,
-- and a period outlives neither. One period per sale: see 20270404000103.
ALTER TABLE account_subscriptions ADD COLUMN shop_sale_id uuid;
ALTER TABLE account_subscriptions
    ADD CONSTRAINT account_subscriptions_shop_source
        CHECK (shop_sale_id IS NULL OR source = 'purchase') NOT VALID;

-- A renewing subscription's next charge that was put off: when it was due before, and when it is
-- due now. Over once `current_period_end` is no longer `charge_moved_to`.
-- `charge_sync_until` is the worker's short lease on the subscription while it asks the provider,
-- so two jobs never set different dates at once.
ALTER TABLE polar_subscriptions
    ADD COLUMN charge_moved_from timestamptz,
    ADD COLUMN charge_moved_to timestamptz,
    ADD COLUMN charge_sync_until timestamptz;
