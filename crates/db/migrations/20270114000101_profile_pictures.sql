-- Custom profile pictures for subscribers (ADR 0051). Additive: new tables and nullable or
-- defaulted columns only.

-- The pictures an account uploaded: at most 5, newest first (the API keeps the cap in the
-- transaction that inserts). Files live under avatars/{sha256}/ and are shared by every account
-- that uploaded the same bytes; they are deleted when no row names the hash any more.
CREATE TABLE account_avatars (
    id          uuid PRIMARY KEY,
    account_id  uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    sha256      bytea NOT NULL CHECK (length(sha256) = 32),
    mime        text NOT NULL,
    width       integer NOT NULL CHECK (width > 0),
    height      integer NOT NULL CHECK (height > 0),
    frame_count integer NOT NULL DEFAULT 1 CHECK (frame_count > 0),
    animated    boolean NOT NULL DEFAULT false,
    state       text NOT NULL DEFAULT 'processing'
                CHECK (state IN ('processing', 'ready', 'failed')),
    -- Why the files couldn't be made (`failed`), in the media crate's words.
    error       text,
    -- The files made, in the shape emote files are recorded in.
    variants    jsonb NOT NULL DEFAULT '[]',
    -- Just uploaded: it becomes the account's picture once its files are made, so the account
    -- keeps showing its old one meanwhile. Cleared when the account picks another.
    use_when_ready boolean NOT NULL DEFAULT false,
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (account_id, sha256)
);

CREATE INDEX account_avatars_account ON account_avatars (account_id, created_at DESC);
CREATE INDEX account_avatars_sha256 ON account_avatars (sha256);

-- The picture the account shows (null: its connection's picture), and whether the animated
-- version of it shows (else its still first frame).
ALTER TABLE accounts
    ADD COLUMN current_avatar_id uuid REFERENCES account_avatars (id) ON DELETE SET NULL,
    ADD COLUMN avatar_animated boolean NOT NULL DEFAULT true;

-- Reads evaluate the subscription only for the few accounts that have a picture set.
CREATE INDEX accounts_current_avatar ON accounts (current_avatar_id)
    WHERE current_avatar_id IS NOT NULL;

-- Staff stopping an account from uploading profile pictures, for good (`until` null) or until a
-- time. Running: not lifted and not past `until`. Kept after it ends, for the history.
CREATE TABLE avatar_restrictions (
    id         uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    until      timestamptz,
    reason     text NOT NULL,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    lifted_at  timestamptz,
    lifted_by  uuid REFERENCES accounts (id) ON DELETE SET NULL
);

CREATE INDEX avatar_restrictions_account ON avatar_restrictions (account_id, created_at DESC);

-- The two new permissions go to every role that holds the general user-moderation permission
-- (`users.restrict`), saying what that role says, so moderators keep working.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT rp.role_id, t.new, rp.effect
  FROM role_permissions rp
  CROSS JOIN (VALUES ('avatars.remove'), ('avatars.restrict')) AS t (new)
 WHERE rp.permission = 'users.restrict'
ON CONFLICT DO NOTHING;
