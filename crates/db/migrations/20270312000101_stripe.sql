-- Stripe as a payment provider beside Polar (ADR 0104). Every payment says which provider took
-- it, so cancelling, switching and refunding go there whatever new checkouts use. The tables and
-- columns named after Polar keep their names and hold Stripe's IDs for rows of `stripe`: the
-- payment (`pi_...`) as the order, `sub_...`, `cus_...` and `re_...`. Existing rows are Polar's.
ALTER TABLE polar_subscriptions
    ADD COLUMN provider text NOT NULL DEFAULT 'polar'
        CONSTRAINT polar_subscriptions_provider_check CHECK (provider IN ('polar', 'stripe'));
ALTER TABLE polar_subscription_payments
    ADD COLUMN provider text NOT NULL DEFAULT 'polar'
        CONSTRAINT polar_subscription_payments_provider_check
        CHECK (provider IN ('polar', 'stripe'));
ALTER TABLE subscription_gifts
    ADD COLUMN provider text NOT NULL DEFAULT 'polar'
        CONSTRAINT subscription_gifts_provider_check CHECK (provider IN ('polar', 'stripe'));

-- Validated by 20270312000102.
ALTER TABLE shop_orders DROP CONSTRAINT IF EXISTS shop_orders_provider_check;
ALTER TABLE shop_orders
    ADD CONSTRAINT shop_orders_provider_check
        CHECK (provider IN ('paddle', 'polar', 'stripe')) NOT VALID;
