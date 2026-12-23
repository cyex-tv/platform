-- API tokens staff make for an account (ADR 0091). Additive: one table and one permission.
--
-- - A token acts as the account, like the person's own console token (ADR 0028), but lives in a
--   table of its own: it may last longer than 3 days or for good, there may be several, and
--   signing out or making a console token never touches it.
-- - Staff never see the token. The row is made without one; the account's owner reveals it once on
--   the website, and only its sha256 is kept then (`token_hash` and `revealed_at` go together).
-- - `expires_at` NULL means it doesn't expire.
CREATE TABLE issued_tokens (
    id            uuid PRIMARY KEY,
    account_id    uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
    token_hash    bytea UNIQUE CHECK (octet_length(token_hash) = 32),
    created_by    uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    expires_at    timestamptz CHECK (expires_at > created_at),
    revealed_at   timestamptz,
    last_used_at  timestamptz,
    CHECK ((token_hash IS NULL) = (revealed_at IS NULL))
);

CREATE INDEX issued_tokens_account ON issued_tokens (account_id, created_at);
CREATE INDEX issued_tokens_created_by ON issued_tokens (created_by) WHERE created_by IS NOT NULL;
CREATE INDEX issued_tokens_expires ON issued_tokens (expires_at) WHERE expires_at IS NOT NULL;

INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'users.api_tokens' FROM roles r WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
