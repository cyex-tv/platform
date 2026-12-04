-- Subscription time without Polar's checkout is a staff ability of its own (ADR 0055). Additive:
-- two columns, no rows changed.

-- A batch whose codes give their subscription days at once. Only staff with
-- `subscriptions.grant` make one. Every other code that gives days opens a 0$ Polar trial
-- checkout first, also codes made before this column existed (the default).
ALTER TABLE code_batches
    ADD COLUMN skip_checkout boolean NOT NULL DEFAULT false;

-- The redeem code whose free trial a Polar checkout is. The code's rewards are given when
-- Polar says the trial started. No foreign key: the row is a payment record and outlives its
-- code.
ALTER TABLE polar_subscriptions
    ADD COLUMN trial_code_id uuid;
