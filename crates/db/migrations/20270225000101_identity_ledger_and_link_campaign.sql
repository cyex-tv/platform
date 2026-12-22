-- ADR 0082: every Twitch or Kick login ever connected to cyex.tv, so a reward for linking one
-- can't be had twice with the same login (unlink and link again, move it to another account,
-- or delete the account and make it again).
--
-- Only a SHA-256 of "<platform>:<platform user id>" is kept, with the first account it came to
-- (no foreign key: the row outlives that account) and how many times it was linked. Unlinking
-- or erasing an account leaves the row (the privacy policy says so).
CREATE TABLE identity_ledger (
    key             bytea PRIMARY KEY CHECK (octet_length(key) = 32),
    first_account   uuid NOT NULL,
    first_linked_at timestamptz NOT NULL DEFAULT now(),
    links           integer NOT NULL DEFAULT 1 CHECK (links >= 1)
);

CREATE FUNCTION identity_ledger_key(platform text, platform_user_id text) RETURNS bytea
    LANGUAGE sql IMMUTABLE STRICT
    RETURN sha256(convert_to(platform || ':' || platform_user_id, 'UTF8'));

-- Each identity row inserted (a first sign-in or a link) is one more link of that login.
CREATE FUNCTION identity_ledger_note() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO identity_ledger (key, first_account)
    VALUES (identity_ledger_key(NEW.platform, NEW.platform_user_id), NEW.account_id)
    ON CONFLICT (key) DO UPDATE SET links = identity_ledger.links + 1;
    RETURN NEW;
END $$;

CREATE TRIGGER identities_ledger AFTER INSERT ON identities
    FOR EACH ROW EXECUTE FUNCTION identity_ledger_note();

-- The logins connected now count as linked once, to the account they're on.
INSERT INTO identity_ledger (key, first_account, first_linked_at)
SELECT identity_ledger_key(platform, platform_user_id), account_id, linked_at
  FROM identities
ON CONFLICT (key) DO NOTHING;

-- The campaign: 14 free days, given at once, for linking another platform with a login that was
-- never connected before, on an account none of whose logins came from another account.
INSERT INTO campaigns (id, name, title, body, trigger, reward, trial_days, auto_renew, enabled)
VALUES ('0193f6a4-5c2e-7d10-9a41-2f0b6c8e1d01', 'Link another platform',
        '14 days on us for linking',
        'You linked another platform to your account. Here are 14 days of everything a subscription gives, as a thank-you.',
        'rules', 'subscription_days', 14, false, true)
ON CONFLICT (id) DO NOTHING;

-- A rule names its campaign by the campaign's ULID (the same id as the UUID above).
INSERT INTO campaign_rules (id, name, event, doc, enabled, gives_campaign)
VALUES ('platform-link', 'Linked another platform', 'account.linked',
        '{"version": 1, "id": "platform-link", "name": "Linked another platform",
          "event": "account.linked",
          "when": [{"field": "first_link", "op": "eq", "value": true},
                   {"field": "moved_identities", "op": "eq", "value": 0}],
          "gives": {"campaign": "01JFVA8Q1EFM89MG9F1DP8W781"},
          "once_per_account": true, "starts_at": null, "ends_at": null, "enabled": true}'::jsonb,
        true, '0193f6a4-5c2e-7d10-9a41-2f0b6c8e1d01')
ON CONFLICT (id) DO NOTHING;
