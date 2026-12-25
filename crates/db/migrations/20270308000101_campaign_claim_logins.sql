-- The logins an account had when it claimed a campaign (ADR 0082), so that a login moved to
-- another account afterwards doesn't open the campaign there again. As in the identity ledger:
-- only a SHA-256 of the login, and no foreign key to the account, whose rows this outlives.
CREATE TABLE campaign_claim_logins (
    campaign_id uuid NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
    key         bytea NOT NULL CHECK (octet_length(key) = 32),
    account_id  uuid NOT NULL,
    PRIMARY KEY (campaign_id, key)
);

INSERT INTO campaign_claim_logins (campaign_id, key, account_id)
SELECT c.campaign_id, identity_ledger_key(i.platform, i.platform_user_id), c.account_id
  FROM campaign_claims c JOIN identities i ON i.account_id = c.account_id
 WHERE c.claimed_at IS NOT NULL
ON CONFLICT DO NOTHING;
