-- Every login an account ever had (ADR 0082), so an offer given once per login can't be opened
-- again by unlinking the login that had it. As in the identity ledger: only a SHA-256 of the
-- login, and no foreign key to the account, whose rows this outlives.
CREATE TABLE account_login_history (
    account_id uuid NOT NULL,
    key        bytea NOT NULL CHECK (octet_length(key) = 32),
    PRIMARY KEY (account_id, key)
);
CREATE INDEX account_login_history_key ON account_login_history (key);

-- No login is added between the new trigger function and the fill below.
LOCK TABLE identities IN SHARE ROW EXCLUSIVE MODE;

CREATE OR REPLACE FUNCTION identity_ledger_note() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO identity_ledger (key, first_account)
    VALUES (identity_ledger_key(NEW.platform, NEW.platform_user_id), NEW.account_id)
    ON CONFLICT (key) DO UPDATE SET links = identity_ledger.links + 1;
    INSERT INTO account_login_history (account_id, key)
    VALUES (NEW.account_id, identity_ledger_key(NEW.platform, NEW.platform_user_id))
    ON CONFLICT DO NOTHING;
    RETURN NEW;
END $$;

-- What is known of the logins so far: those connected now, the first account of each, and the
-- ones accounts had when they claimed a campaign.
INSERT INTO account_login_history (account_id, key)
SELECT account_id, identity_ledger_key(platform, platform_user_id) FROM identities
UNION
SELECT first_account, key FROM identity_ledger
UNION
SELECT account_id, key FROM campaign_claim_logins;
