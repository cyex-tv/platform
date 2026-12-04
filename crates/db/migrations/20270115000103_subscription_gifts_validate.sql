-- Checks the existing rows against the constraints 20270115000101 added NOT VALID. VALIDATE
-- takes a lock that lets reads and writes go on while it scans.
ALTER TABLE account_subscriptions VALIDATE CONSTRAINT account_subscriptions_gift_fkey;
ALTER TABLE account_subscriptions VALIDATE CONSTRAINT account_subscriptions_gift_source;
ALTER TABLE account_subscriptions VALIDATE CONSTRAINT account_subscriptions_source_check;
ALTER TABLE polar_subscriptions VALIDATE CONSTRAINT polar_subscriptions_plan_check;
ALTER TABLE polar_subscriptions VALIDATE CONSTRAINT polar_subscriptions_product_check;
