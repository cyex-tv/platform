-- Checks the existing rows against the constraints 20270404000101 added NOT VALID. VALIDATE
-- takes a lock that lets reads and writes go on while it scans.
ALTER TABLE shop_items VALIDATE CONSTRAINT shop_items_subscription_days_check;
ALTER TABLE shop_orders VALIDATE CONSTRAINT shop_orders_subscription_days_check;
ALTER TABLE shop_order_lines VALIDATE CONSTRAINT shop_order_lines_subscription_days_check;
ALTER TABLE code_batches VALIDATE CONSTRAINT code_batches_item_subscription_days_check;
ALTER TABLE account_subscriptions VALIDATE CONSTRAINT account_subscriptions_shop_source;
