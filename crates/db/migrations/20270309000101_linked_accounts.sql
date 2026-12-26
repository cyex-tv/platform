-- Linked accounts and IP restrictions (ADR 0097). Additive.

-- Where an account was used from: an IP address (IPv6 as its /64) or a browser (the SHA-256 of the
-- sign-in cookie `cyex_tv_browser`, never its value). One row per account and value; the worker
-- deletes rows not seen for 90 days, erasing the account deletes them all.
CREATE TABLE account_seen (
    account_id    uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    kind          text NOT NULL CHECK (kind IN ('ip', 'browser')),
    value         text NOT NULL CHECK (char_length(value) BETWEEN 1 AND 64),
    -- The browser that last used it from there, to tell two devices behind one address apart.
    user_agent    text CHECK (char_length(user_agent) <= 512),
    first_seen_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, kind, value)
);
CREATE INDEX account_seen_value ON account_seen (kind, value, last_seen_at DESC);
CREATE INDEX account_seen_last ON account_seen (last_seen_at);

-- Restrictions on an IP address, for good or until a time. A row over for 90 days is deleted.
CREATE TABLE ip_restrictions (
    id         uuid PRIMARY KEY,
    network    text NOT NULL CHECK (char_length(network) BETWEEN 1 AND 64),
    kind       text NOT NULL CHECK (kind IN ('new_accounts', 'uploads', 'sign_in')),
    reason     text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    -- NULL: for good.
    ends_at    timestamptz CHECK (ends_at IS NULL OR ends_at > created_at),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    lifted_at  timestamptz,
    lifted_by  uuid REFERENCES accounts (id) ON DELETE SET NULL
);
-- One of a kind per address; placing another replaces it.
CREATE UNIQUE INDEX ip_restrictions_running ON ip_restrictions (network, kind) WHERE lifted_at IS NULL;
CREATE INDEX ip_restrictions_created ON ip_restrictions (created_at DESC);

-- Reads of the login ledger (ADR 0082) from the first account, and by a login's key.
CREATE INDEX identity_ledger_first_account ON identity_ledger (first_account);
CREATE INDEX identities_ledger_key ON identities (identity_ledger_key(platform, platform_user_id));
