-- A campaign's free trial starts after the subscription time an account has running (owner,
-- 2026/12/22; ADR 0085). Additive: one nullable column.
--
-- `trial_head_days` is the whole days of access the account had running when the trial
-- checkout was made: Polar's trial was made that much longer than the campaign's days, so the
-- first charge lands after both. The webhook gives the campaign's days, not the head again.
-- NULL: none (every other checkout, and trial checkouts made before this).
ALTER TABLE polar_subscriptions ADD COLUMN trial_head_days integer;
ALTER TABLE polar_subscriptions
    ADD CONSTRAINT polar_subscriptions_trial_head_days_check
        CHECK (trial_head_days IS NULL OR trial_head_days >= 0) NOT VALID;
