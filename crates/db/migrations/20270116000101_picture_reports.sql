-- Reports on profile pictures, and the pictures staff removed (ADR 0054). Additive. New checks
-- and keys on the existing `reports` table are added NOT VALID, so the swap holds its lock only
-- briefly; 20270116000102 validates them in their own transaction.

-- A report is about an emote (as before) or about one picture (`account_avatars` row). A picture
-- report keeps the picture's hash too, so it still says what was reported after the row is gone
-- (deleted by its owner, removed by staff, or erased with the account: then `avatar_id` is null).
-- No account is named on the report; the uploader is whoever the row belongs to.
ALTER TABLE reports ALTER COLUMN emote_id DROP NOT NULL;
ALTER TABLE reports
    ADD COLUMN kind text NOT NULL DEFAULT 'emote',
    ADD COLUMN avatar_id uuid,
    ADD COLUMN avatar_sha256 bytea;
ALTER TABLE reports
    ADD CONSTRAINT reports_kind_check CHECK (kind IN ('emote', 'avatar')) NOT VALID,
    ADD CONSTRAINT reports_avatar_fkey FOREIGN KEY (avatar_id)
        REFERENCES account_avatars (id) ON DELETE SET NULL NOT VALID,
    ADD CONSTRAINT reports_avatar_sha_check
        CHECK (avatar_sha256 IS NULL OR length(avatar_sha256) = 32) NOT VALID,
    ADD CONSTRAINT reports_target_check CHECK (
        (kind = 'emote' AND emote_id IS NOT NULL AND avatar_id IS NULL AND avatar_sha256 IS NULL)
        OR (kind = 'avatar' AND emote_id IS NULL AND avatar_sha256 IS NOT NULL)
    ) NOT VALID;

-- One open report per picture and reporter (the emote one is `reports_one_open`).
CREATE UNIQUE INDEX reports_one_open_avatar ON reports (avatar_id, reporter_id)
    WHERE state = 'open' AND avatar_id IS NOT NULL;
CREATE INDEX reports_avatar ON reports (avatar_id) WHERE avatar_id IS NOT NULL;

-- Pictures staff removed: an upload with one of these hashes is refused, from anyone, until a
-- moderator lifts the block. Only the hash and who blocked it are kept: no reason, no uploader,
-- so erasing an account leaves nothing of it here (the staff member's id is set to null when
-- their account is erased).
CREATE TABLE avatar_blocked_hashes (
    sha256     bytea PRIMARY KEY CHECK (length(sha256) = 32),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX avatar_blocked_hashes_created ON avatar_blocked_hashes (created_at DESC);
