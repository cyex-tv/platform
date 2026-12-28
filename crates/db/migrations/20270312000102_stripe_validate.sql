-- Checks the constraint 20270312000101 added against the existing rows, without blocking writes.
ALTER TABLE shop_orders VALIDATE CONSTRAINT shop_orders_provider_check;
