-- One live Polar subscription per account (ADR 0049). Additive.
-- A second subscription's first payment for an account that already has a live one is marked
-- `duplicate` (not live), granted nothing, revoked at Polar and audited for staff to refund.
CREATE UNIQUE INDEX polar_subscriptions_one_live ON polar_subscriptions (account_id)
    WHERE polar_subscription_id IS NOT NULL
      AND status IN ('active', 'trialing', 'past_due', 'unpaid', 'incomplete');

-- A started checkout is handed out again while it can still be paid, instead of a second one.
ALTER TABLE polar_subscriptions
    ADD COLUMN checkout_url        text CHECK (char_length(checkout_url) <= 2000),
    ADD COLUMN checkout_expires_at timestamptz;
