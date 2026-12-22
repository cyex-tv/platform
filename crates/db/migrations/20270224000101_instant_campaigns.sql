-- ADR 0081: a campaign gives free subscription days at once, with no checkout and no card
-- (`subscription_days`, the default from now on), or a Polar trial through a checkout with a card
-- on file (`subscription_trial`, as before). The running campaigns become instant gifts.
ALTER TABLE campaigns DROP CONSTRAINT IF EXISTS campaigns_reward_check;
UPDATE campaigns SET reward = 'subscription_days';
ALTER TABLE campaigns
    ALTER COLUMN reward SET DEFAULT 'subscription_days',
    ADD CONSTRAINT campaigns_reward_check
        CHECK (reward IN ('subscription_days', 'subscription_trial'));

-- An instant gift's claim is marked `gift`; `trial` and `paid` stay for Polar checkouts.
ALTER TABLE campaign_claims DROP CONSTRAINT IF EXISTS campaign_claims_claimed_via_check;
ALTER TABLE campaign_claims
    ADD CONSTRAINT campaign_claims_claimed_via_check
        CHECK (claimed_via IS NULL OR claimed_via IN ('gift', 'trial', 'paid'));
