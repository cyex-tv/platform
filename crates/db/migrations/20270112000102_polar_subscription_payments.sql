-- Payments of the renewing subscription (ADR 0049), so staff see them and can refund one from
-- the site. Additive: one new table. A row is written when Polar's `order.paid` for a
-- subscription of ours is handled; `refunded_at` when its `order.refunded` (in full) arrives.
-- Kept when the account is erased, like shop orders (the payment happened): the account column
-- stays, as on `shop_orders`.
CREATE TABLE polar_subscription_payments (
    polar_order_id        text PRIMARY KEY CHECK (char_length(polar_order_id) BETWEEN 1 AND 100),
    polar_subscription_id text NOT NULL CHECK (char_length(polar_subscription_id) BETWEEN 1 AND 100),
    account_id            uuid REFERENCES accounts (id) ON DELETE SET NULL,
    -- What Polar took, tax included, in the smallest unit of `currency`.
    amount_cents          bigint NOT NULL CHECK (amount_cents >= 0),
    currency              text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    -- Polar's `billing_reason` (subscription_create, subscription_cycle).
    billing_reason        text CHECK (billing_reason ~ '^[a-z_]{1,32}$'),
    -- Whether it bought time; false for an account's second subscription (nothing granted,
    -- staff refund it).
    granted               boolean NOT NULL,
    paid_at               timestamptz NOT NULL DEFAULT now(),
    -- A staff refund asked of Polar (set before the call, cleared when Polar says no); Polar's
    -- refund ID once it answered. The money is only back when `refunded_at` is set.
    refund_requested_at   timestamptz,
    polar_refund_id       text CHECK (char_length(polar_refund_id) <= 100),
    refunded_at           timestamptz
);
CREATE INDEX polar_subscription_payments_account
    ON polar_subscription_payments (account_id, paid_at DESC);
