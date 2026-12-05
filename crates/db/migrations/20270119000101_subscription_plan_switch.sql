-- A switch between the monthly and the yearly plan at the next renewal (ADR 0053). Additive:
-- two nullable columns, no rows changed. Polar keeps the scheduled change as the
-- subscription's `pending_update`; these hold what it said (`pending_plan` has the same words
-- as `plan`).
ALTER TABLE polar_subscriptions
    ADD COLUMN pending_plan text,
    ADD COLUMN pending_applies_at timestamptz;
