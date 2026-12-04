-- Subscription plans and gifts (ADR 0053). Additive: one new table, new columns on the periods
-- and on Polar subscriptions. New checks on existing tables are added NOT VALID, so each swap
-- holds its table lock only briefly; 20270115000103 validates them in its own transaction.

-- One gifted month or year, bought by one account for another through a one-time Polar
-- checkout. Recipient, anonymity and product are fixed here when the checkout is made and read
-- only from this row when Polar says it was paid (never from the webhook's metadata).
CREATE TABLE subscription_gifts (
    id                  uuid PRIMARY KEY,
    buyer_id            uuid REFERENCES accounts (id) ON DELETE SET NULL,
    recipient_id        uuid REFERENCES accounts (id) ON DELETE SET NULL,
    kind                text NOT NULL CHECK (kind IN ('month', 'year')),
    -- What it counts as (event gift goals count a year as 12) and the days it gives.
    months              smallint NOT NULL,
    days                integer NOT NULL CHECK (days IN (30, 365)),
    anonymous           boolean NOT NULL,
    product_id          text NOT NULL CHECK (char_length(product_id) BETWEEN 1 AND 100),
    checkout_id         text NOT NULL UNIQUE CHECK (char_length(checkout_id) BETWEEN 1 AND 100),
    checkout_url        text CHECK (char_length(checkout_url) <= 2000),
    checkout_expires_at timestamptz,
    currency            text CHECK (currency ~ '^[A-Z]{3}$'),
    status              text NOT NULL DEFAULT 'pending'
                        CHECK (status IN ('pending', 'paid', 'refunded', 'expired', 'mismatch',
                                          'undeliverable')),
    polar_order_id      text UNIQUE CHECK (char_length(polar_order_id) BETWEEN 1 AND 100),
    amount_cents        bigint CHECK (amount_cents >= 0),
    paid_at             timestamptz,
    refund_requested_at timestamptz,
    polar_refund_id     text CHECK (char_length(polar_refund_id) <= 100),
    refunded_at         timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    -- Nobody gifts themselves (also refused before the checkout is made).
    CONSTRAINT subscription_gifts_not_self CHECK (buyer_id <> recipient_id),
    CONSTRAINT subscription_gifts_kind_length CHECK (
        (kind = 'month' AND months = 1 AND days = 30)
        OR (kind = 'year' AND months = 12 AND days = 365)),
    -- Each status with what it needs: a payment Polar took has its order, a paid gift when it
    -- was paid, a refunded one when; a gift not paid by any order has none.
    CONSTRAINT subscription_gifts_order_status CHECK (
        status NOT IN ('paid', 'mismatch', 'undeliverable') OR polar_order_id IS NOT NULL),
    CONSTRAINT subscription_gifts_unpaid_status CHECK (
        status NOT IN ('pending', 'expired') OR polar_order_id IS NULL),
    CONSTRAINT subscription_gifts_paid_at CHECK (status <> 'paid' OR paid_at IS NOT NULL),
    CONSTRAINT subscription_gifts_refunded_at CHECK (status <> 'refunded' OR refunded_at IS NOT NULL)
);
CREATE INDEX subscription_gifts_buyer ON subscription_gifts (buyer_id, created_at DESC);
CREATE INDEX subscription_gifts_recipient ON subscription_gifts (recipient_id, paid_at DESC);
-- What event gift goals count: a buyer's paid gifts in a window.
CREATE INDEX subscription_gifts_goal_count ON subscription_gifts (buyer_id, paid_at)
    WHERE status = 'paid';

-- Gifted time is a period like any other, tied to its gift (one period per gift: the unique
-- index is built without a write lock by 20270115000105).
ALTER TABLE account_subscriptions ADD COLUMN gift_id uuid;
ALTER TABLE account_subscriptions
    ADD CONSTRAINT account_subscriptions_gift_fkey FOREIGN KEY (gift_id)
        REFERENCES subscription_gifts (id) ON DELETE SET NULL NOT VALID,
    ADD CONSTRAINT account_subscriptions_gift_source CHECK (gift_id IS NULL OR source = 'gift')
        NOT VALID,
    DROP CONSTRAINT account_subscriptions_source_check,
    ADD CONSTRAINT account_subscriptions_source_check
        CHECK (source IN ('code', 'staff', 'purchase', 'gift')) NOT VALID;

-- Monthly or yearly, from the product of the latest paid order.
ALTER TABLE polar_subscriptions
    ADD COLUMN plan text NOT NULL DEFAULT 'monthly',
    ADD COLUMN product_id text;
ALTER TABLE polar_subscriptions
    ADD CONSTRAINT polar_subscriptions_plan_check CHECK (plan IN ('monthly', 'yearly')) NOT VALID,
    ADD CONSTRAINT polar_subscriptions_product_check
        CHECK (char_length(product_id) BETWEEN 1 AND 100) NOT VALID;
