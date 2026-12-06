-- Time-limited subscriber drops and campaigns (ADR 0056). Additive: new columns, tables and
-- rows; one unique index is narrowed (rebuilt as a partial index first, then the old one goes).

-- A subscriber reward (a "step") can end: from then on it gives nothing more. What it gave is
-- kept. Null: no end.
ALTER TABLE subscriber_rewards ADD COLUMN ends_at timestamptz;

-- One step per month count stays the rule only for steps with no end. Timed steps of the same
-- audience may follow one another (a monthly set replaces the last one) and may overlap.
CREATE UNIQUE INDEX subscriber_rewards_months_open ON subscriber_rewards (min_months)
    WHERE ends_at IS NULL;
DROP INDEX subscriber_rewards_months;
CREATE INDEX subscriber_rewards_by_months ON subscriber_rewards (min_months, ends_at);

-- Campaigns: reward accounts that did something (a trigger) with something (a reward).
CREATE TABLE campaigns (
    id          uuid PRIMARY KEY,
    -- Staff's name for it.
    name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    -- What eligible people see: a headline and a line under it.
    title       text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 80),
    body        text CHECK (body IS NULL OR char_length(body) <= 300),
    trigger     text NOT NULL CHECK (trigger IN ('emote_import')),
    reward      text NOT NULL CHECK (reward IN ('subscription_trial')),
    -- The free trial's length (Polar takes 1 to 1000 days).
    trial_days  integer NOT NULL CHECK (trial_days BETWEEN 1 AND 1000),
    -- Off: the subscription is set to end with the trial right after it starts; the person can
    -- turn renewal on themselves.
    auto_renew  boolean NOT NULL DEFAULT false,
    enabled     boolean NOT NULL DEFAULT false,
    starts_at   timestamptz NOT NULL DEFAULT now(),
    ends_at     timestamptz,
    note        text CHECK (note IS NULL OR char_length(note) <= 200),
    created_by  uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    CHECK (ends_at IS NULL OR ends_at > starts_at)
);

-- One row per account and campaign, made when the account first acts on the offer (dismiss or
-- claim). Eligibility itself is worked out from the trigger on every read.
CREATE TABLE campaign_claims (
    campaign_id           uuid NOT NULL REFERENCES campaigns (id) ON DELETE CASCADE,
    account_id            uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    created_at            timestamptz NOT NULL DEFAULT now(),
    dismissed_at          timestamptz,
    -- The latest Polar checkout made for it, and when the first one was made.
    checkout_id           text,
    checkout_started_at   timestamptz,
    claimed_at            timestamptz,
    -- `trial`: the trial started; `paid`: Polar gave no trial and the first month was paid.
    claimed_via           text CHECK (claimed_via IS NULL OR claimed_via IN ('trial', 'paid')),
    polar_subscription_id text,
    PRIMARY KEY (campaign_id, account_id),
    CHECK ((claimed_at IS NULL) = (claimed_via IS NULL))
);
CREATE INDEX campaign_claims_account ON campaign_claims (account_id);

-- The campaign a Polar trial checkout was made for. No foreign key: the row is a payment
-- record and outlives the campaign.
ALTER TABLE polar_subscriptions ADD COLUMN campaign_id uuid;

-- The trial's period, tied to its campaign. The checks are added NOT VALID;
-- 20270120000102 validates them in a transaction of its own.
ALTER TABLE account_subscriptions ADD COLUMN campaign_id uuid;
ALTER TABLE account_subscriptions
    ADD CONSTRAINT account_subscriptions_campaign_source
        CHECK (campaign_id IS NULL OR source = 'campaign') NOT VALID,
    DROP CONSTRAINT account_subscriptions_source_check,
    ADD CONSTRAINT account_subscriptions_source_check
        CHECK (source IN ('code', 'staff', 'purchase', 'gift', 'campaign')) NOT VALID;

-- Codes that start a free trial: whether the subscription renews after it. True keeps what
-- every code did so far.
ALTER TABLE code_batches ADD COLUMN auto_renew boolean NOT NULL DEFAULT true;

-- The new permission goes to every role allowing codes.manage (a deny isn't copied).
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'campaigns.manage' FROM role_permissions
 WHERE permission = 'codes.manage' AND effect = 'allow'
ON CONFLICT DO NOTHING;
