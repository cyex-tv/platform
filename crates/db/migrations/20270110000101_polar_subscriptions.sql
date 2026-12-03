-- The renewing monthly subscription sold through Polar (ADR 0049). Additive: one new table and
-- two nullable columns on the periods.

-- One row per subscription checkout the site made: `pending` until Polar's first paid order
-- names the subscription, then it follows Polar's `subscription.*` events. The account is found
-- by the stored checkout ID or Polar's subscription ID, never by metadata alone.
CREATE TABLE polar_subscriptions (
    id                    uuid PRIMARY KEY,
    account_id            uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    checkout_id           text NOT NULL UNIQUE CHECK (char_length(checkout_id) BETWEEN 1 AND 100),
    polar_subscription_id text UNIQUE CHECK (char_length(polar_subscription_id) BETWEEN 1 AND 100),
    polar_customer_id     text CHECK (char_length(polar_customer_id) <= 100),
    -- `pending` here, then Polar's own status (active, past_due, canceled, ...).
    status                text NOT NULL DEFAULT 'pending' CHECK (status ~ '^[a-z_]{1,32}$'),
    current_period_end    timestamptz,
    cancel_at_period_end  boolean NOT NULL DEFAULT false,
    created_at            timestamptz NOT NULL DEFAULT now(),
    updated_at            timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX polar_subscriptions_account ON polar_subscriptions (account_id, created_at DESC);

-- A period a Polar order paid for: that order grants its period once, and a refund of it ends
-- the period (`revoked_at`).
ALTER TABLE account_subscriptions
    ADD COLUMN polar_order_id        text UNIQUE,
    ADD COLUMN polar_subscription_id text;
