-- The currency Polar gave the subscription checkout (ADR 0049). Additive. A subscription
-- order is granted only in this currency, for the configured product and more than nothing.
-- Rows made before this have none, and their currency isn't checked.
ALTER TABLE polar_subscriptions
    ADD COLUMN currency text CHECK (currency ~ '^[A-Z]{3}$');
