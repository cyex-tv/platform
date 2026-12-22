-- A campaign can be claimed once per account, or once per trigger occurrence (owner,
-- 2026/12/22; ADR 0086). Additive: a column on campaigns, a key on claims, and a table of the
-- keys rules fired with.
--
-- `repeat`: `once` (one claim per account and campaign, as before) or `per_trigger` (one claim
-- per key a rule fired with; for `account.linked` the key is the platform linked).
ALTER TABLE campaigns
    ADD COLUMN repeat text NOT NULL DEFAULT 'once' CHECK (repeat IN ('once', 'per_trigger'));

-- A claim is per campaign, account and key; '' for `once` campaigns and every claim made
-- before this.
ALTER TABLE campaign_claims ADD COLUMN claim_key text NOT NULL DEFAULT '';
ALTER TABLE campaign_claims DROP CONSTRAINT campaign_claims_pkey;
ALTER TABLE campaign_claims ADD PRIMARY KEY (campaign_id, account_id, claim_key);

-- The keys a rule fired with for an account (the platform of `account.linked`), each once,
-- whether or not the rule fires once per account. Erased with the account like its fires.
CREATE TABLE campaign_rule_fire_keys (
    rule_id    text NOT NULL REFERENCES campaign_rules (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    fire_key   text NOT NULL CHECK (fire_key <> ''),
    fired_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (rule_id, account_id, fire_key)
);
CREATE INDEX campaign_rule_fire_keys_account ON campaign_rule_fire_keys (account_id);

-- The seeded link campaign (ADR 0082) gives its days once per platform linked; the import
-- campaign stays once.
UPDATE campaigns SET repeat = 'per_trigger'
 WHERE id = '0193f6a4-5c2e-7d10-9a41-2f0b6c8e1d01';
