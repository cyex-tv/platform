-- Developer apps and device sign-in (ADR 0083). Additive: two tables for apps and device grants,
-- one for wrong device codes, and one column on `sessions`.
--
-- - A developer app is a public client (no secret) that an account registered. It signs in with
--   a device code, a loopback redirect on its path, or one of its registered https redirects (a
--   website). Its `client_id` is what the app sends; built-in clients (cyex deck) stay in code and never appear here.
--   `sessions.app_client_id` is plain text (built-ins have no row to point at), so ending an app's
--   sessions is a trigger: deleting an app, by hand or with its owner's account, signs out every
--   session it made, and its codes and device grants go with it.
-- - `sessions.app_scopes` is what the person allowed, when it was less than all of the app's
--   scopes (the device flow's `scope`). NULL means all of them. What a session may do is always
--   this cut down to the app's scopes of now, so taking a scope off an app takes it off its
--   sessions too.
-- - A device grant (RFC 8628) keeps the sha256 of its device code and of its normalised user code,
--   never the codes. It is pending until someone allows or denies it on /activate, then used once
--   by the token call. Grants that expired over a day ago are cleared whenever a new one is made.
-- - `app_device_code_misses` counts wrong user codes per account (10 in 10 minutes).
CREATE TABLE developer_apps (
    id             uuid PRIMARY KEY,
    client_id      text NOT NULL UNIQUE CHECK (client_id ~ '^cyex_app_[a-z2-7]{20}$'),
    owner_id       uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    name           text NOT NULL CHECK (char_length(name) BETWEEN 2 AND 40),
    description    text CHECK (char_length(description) <= 200),
    homepage       text CHECK (char_length(homepage) <= 200 AND homepage LIKE 'https://%'),
    scopes         text[] NOT NULL CHECK (cardinality(scopes) >= 1),
    device_sign_in boolean NOT NULL DEFAULT true,
    redirect_path  text CHECK (char_length(redirect_path) <= 100 AND redirect_path LIKE '/%'),
    -- Registered https redirects for websites, matched exactly (the api checks each one).
    redirect_uris  text[] NOT NULL DEFAULT '{}' CHECK (cardinality(redirect_uris) <= 5),
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    CHECK (device_sign_in OR redirect_path IS NOT NULL OR cardinality(redirect_uris) > 0)
);

CREATE INDEX developer_apps_owner ON developer_apps (owner_id, created_at);

ALTER TABLE sessions ADD COLUMN app_scopes text[]
    CHECK (app_scopes IS NULL OR app_client_id IS NOT NULL);

CREATE TABLE app_device_grants (
    device_hash    bytea PRIMARY KEY CHECK (length(device_hash) = 32),
    user_code_hash bytea NOT NULL UNIQUE CHECK (length(user_code_hash) = 32),
    client_id      text NOT NULL CHECK (char_length(client_id) <= 64),
    scopes         text[] NOT NULL,
    status         text NOT NULL DEFAULT 'pending'
                   CHECK (status IN ('pending', 'approved', 'denied', 'used')),
    account_id     uuid REFERENCES accounts (id) ON DELETE CASCADE,
    interval_secs  integer NOT NULL CHECK (interval_secs BETWEEN 1 AND 600),
    polled_at      timestamptz,
    created_at     timestamptz NOT NULL DEFAULT now(),
    expires_at     timestamptz NOT NULL,
    session_id     uuid REFERENCES sessions (id) ON DELETE SET NULL
);

CREATE INDEX app_device_grants_expires ON app_device_grants (expires_at);
CREATE INDEX app_device_grants_client ON app_device_grants (client_id);

CREATE TABLE app_device_code_misses (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    at         timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX app_device_code_misses_account ON app_device_code_misses (account_id, at);

CREATE INDEX sessions_app_client ON sessions (app_client_id) WHERE app_client_id IS NOT NULL;

-- An app that goes (deleted by its owner, or with its owner's account) ends every sign-in it
-- made: sessions (their refresh tokens by CASCADE), unused codes and device grants.
CREATE FUNCTION developer_app_gone() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM sessions WHERE app_client_id = OLD.client_id;
    DELETE FROM app_auth_codes WHERE client_id = OLD.client_id;
    DELETE FROM app_device_grants WHERE client_id = OLD.client_id;
    RETURN OLD;
END;
$$;

CREATE TRIGGER developer_apps_gone AFTER DELETE ON developer_apps
    FOR EACH ROW EXECUTE FUNCTION developer_app_gone();
