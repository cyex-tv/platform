-- Animated offline screens for subscribers (ADR 0093). Additive: new tables, nullable or
-- defaulted columns, and one more kind of report (checked NOT VALID; 20270304000102 validates).

-- One upload of one account, from the signed URL to the finished files. The API never sees the
-- bytes, so the hash and everything read from the file are null until the media worker has
-- looked at it. Files live under offline-screens/{sha256}/ in the media bucket and are shared by
-- every account with the same bytes; they go when no row names the hash any more.
CREATE TABLE offline_screens (
    id             uuid PRIMARY KEY,
    account_id     uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    state          text NOT NULL DEFAULT 'uploading'
                   CHECK (state IN ('uploading', 'checking', 'converting', 'ready', 'failed')),
    -- 0 to 100 while converting.
    progress       smallint NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 100),
    -- A stable code (`failed`), and the sentence shown with it.
    error_code     text,
    error          text,
    -- As declared when the upload was opened.
    declared_bytes bigint NOT NULL CHECK (declared_bytes > 0),
    declared_mime  text NOT NULL,
    sha256         bytea CHECK (sha256 IS NULL OR length(sha256) = 32),
    animated       boolean,
    width          integer CHECK (width > 0),
    height         integer CHECK (height > 0),
    duration_ms    integer CHECK (duration_ms >= 0),
    -- Strong flashing found: clients show the still picture until the viewer presses play.
    flashing       boolean NOT NULL DEFAULT false,
    flash_score    real,
    -- The files made: [{ "height": 1080, "bytes": 1234 }], largest first; empty for a still.
    files          jsonb NOT NULL DEFAULT '[]',
    -- It becomes the account's screen once ready; cleared when the account picks another.
    use_when_ready boolean NOT NULL DEFAULT true,
    created_at     timestamptz NOT NULL DEFAULT now(),
    -- The signed URL's end; an upload never finalized is cleaned up after it.
    expires_at     timestamptz NOT NULL,
    ready_at       timestamptz,
    CHECK (state <> 'ready' OR (sha256 IS NOT NULL AND width IS NOT NULL AND height IS NOT NULL))
);

CREATE INDEX offline_screens_account ON offline_screens (account_id, created_at DESC);
CREATE INDEX offline_screens_sha256 ON offline_screens (sha256) WHERE sha256 IS NOT NULL;
CREATE INDEX offline_screens_recent ON offline_screens (ready_at DESC, id DESC) WHERE state = 'ready';
CREATE INDEX offline_screens_open ON offline_screens (expires_at) WHERE state = 'uploading';

-- The screen the account shows (null: none), and on which platforms.
ALTER TABLE accounts
    ADD COLUMN current_offline_screen_id uuid REFERENCES offline_screens (id) ON DELETE SET NULL,
    ADD COLUMN offline_screen_twitch boolean NOT NULL DEFAULT true,
    ADD COLUMN offline_screen_kick boolean NOT NULL DEFAULT true;

CREATE INDEX accounts_current_offline_screen ON accounts (current_offline_screen_id)
    WHERE current_offline_screen_id IS NOT NULL;

-- As avatar_restrictions, avatar_upload_attempts and avatar_blocked_hashes.
CREATE TABLE offline_screen_restrictions (
    id         uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    until      timestamptz,
    reason     text NOT NULL,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    lifted_at  timestamptz,
    lifted_by  uuid REFERENCES accounts (id) ON DELETE SET NULL
);

CREATE INDEX offline_screen_restrictions_account
    ON offline_screen_restrictions (account_id, created_at DESC);

CREATE TABLE offline_screen_upload_attempts (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    at         timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX offline_screen_upload_attempts_account
    ON offline_screen_upload_attempts (account_id, at DESC);

CREATE TABLE offline_screen_blocked_hashes (
    sha256     bytea PRIMARY KEY CHECK (length(sha256) = 32),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX offline_screen_blocked_hashes_created
    ON offline_screen_blocked_hashes (created_at DESC);

-- Reports on a screen, as the ones on a picture (ADR 0054).
ALTER TABLE reports
    ADD COLUMN offline_screen_id uuid,
    ADD COLUMN offline_screen_sha256 bytea;
ALTER TABLE reports DROP CONSTRAINT reports_kind_check, DROP CONSTRAINT reports_target_check;
ALTER TABLE reports
    ADD CONSTRAINT reports_kind_check
        CHECK (kind IN ('emote', 'avatar', 'offline_screen')) NOT VALID,
    ADD CONSTRAINT reports_offline_screen_fkey FOREIGN KEY (offline_screen_id)
        REFERENCES offline_screens (id) ON DELETE SET NULL NOT VALID,
    ADD CONSTRAINT reports_target_check CHECK (
        (kind = 'emote' AND emote_id IS NOT NULL AND avatar_id IS NULL AND avatar_sha256 IS NULL
            AND offline_screen_id IS NULL AND offline_screen_sha256 IS NULL)
        OR (kind = 'avatar' AND emote_id IS NULL AND avatar_sha256 IS NOT NULL
            AND offline_screen_id IS NULL AND offline_screen_sha256 IS NULL)
        OR (kind = 'offline_screen' AND emote_id IS NULL AND avatar_id IS NULL
            AND avatar_sha256 IS NULL AND length(offline_screen_sha256) = 32)
    ) NOT VALID;

CREATE UNIQUE INDEX reports_one_open_offline_screen ON reports (offline_screen_id, reporter_id)
    WHERE state = 'open' AND offline_screen_id IS NOT NULL;
CREATE INDEX reports_offline_screen ON reports (offline_screen_id)
    WHERE offline_screen_id IS NOT NULL;

-- The staff queue's Removed tab reads these rows newest first.
CREATE INDEX audit_log_offline_screen_removed ON audit_log (id DESC)
    WHERE action = 'offline_screen.removed';

-- Each new permission goes to the roles that hold the matching profile picture one, saying what
-- that role says, so moderators keep working. Both can be changed per role afterwards.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT rp.role_id, t.new, rp.effect
  FROM role_permissions rp
  JOIN (VALUES
        ('offline_screens.remove', 'avatars.remove'),
        ('offline_screens.restrict', 'avatars.restrict')
       ) AS t (new, old) ON rp.permission = t.old
ON CONFLICT DO NOTHING;
