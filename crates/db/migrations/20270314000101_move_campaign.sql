-- The campaign for moving from Polar to Stripe (ADR 0106). Additive: a wider check on
-- campaigns.trigger (added NOT VALID; 20270314000102 checks the rows that exist) and the campaign.
--
-- `provider_move` opens for subscribers who have paid or added a card at Polar and don't renew at
-- Stripe yet. It is worked out on every read, so nobody is written down before they claim.
ALTER TABLE campaigns
    DROP CONSTRAINT campaigns_trigger_check,
    ADD CONSTRAINT campaigns_trigger_check
        CHECK (trigger IN ('emote_import', 'rules', 'provider_move')) NOT VALID;

INSERT INTO campaigns (id, name, title, body, trigger, reward, trial_days, auto_renew, enabled)
VALUES ('0194c0de-7a10-7c3e-8b52-6d1f0a94e201', 'Move from Polar to Stripe',
        'Move to Stripe, get 30 days free',
        NULL, 'provider_move', 'subscription_trial', 30, true, true)
ON CONFLICT (id) DO NOTHING;
