-- Webhooks rest on whoever set their URL (`created_by`, ADR 0034). Additive.
--
-- 1. `editor_removed`: the webhook is off because that account may no longer manage the channel.
ALTER TABLE webhooks
    DROP CONSTRAINT webhooks_disabled_reason_check,
    ADD CONSTRAINT webhooks_disabled_reason_check
        CHECK (disabled_reason IN ('manual', 'failures', 'blocked', 'editor_removed'));

-- 2. When the worker last took a delivery of this webhook's channel: the channel that waited
--    longest goes next. Set on all of a channel's webhooks at once.
ALTER TABLE webhooks ADD COLUMN last_claimed_at timestamptz;
