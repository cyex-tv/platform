-- Importing your own emotes from 7TV, BTTV and FFZ (ADR 0043), and the personal-use rules that
-- came with it.

-- Where an imported emote came from. Imports don't count against the pending-upload cap or the
-- hourly upload limit, so those counts leave these out.
ALTER TABLE emotes ADD COLUMN imported_from text
    CHECK (imported_from IS NULL OR imported_from IN ('7tv', 'bttv', 'ffz'));

-- The website shows the "bring your emotes" prompt once after sign-up.
ALTER TABLE account_prefs ADD COLUMN import_prompt_seen boolean NOT NULL DEFAULT false;

-- One import: a background job of one account, from one provider. At most one runs per account.
-- `updated_at` moves with every emote done: a running import that hasn't moved for a while was
-- cut off (the api restarted) and reads as failed.
CREATE TABLE emote_imports (
    id          uuid PRIMARY KEY,
    account_id  uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    provider    text NOT NULL CHECK (provider IN ('7tv', 'bttv', 'ffz')),
    state       text NOT NULL DEFAULT 'running' CHECK (state IN ('running', 'done', 'failed')),
    total       integer NOT NULL CHECK (total BETWEEN 0 AND 1000),
    error       text CHECK (error IS NULL OR char_length(error) <= 500),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz
);

CREATE INDEX emote_imports_account ON emote_imports (account_id, created_at DESC);
CREATE UNIQUE INDEX emote_imports_one_running ON emote_imports (account_id)
    WHERE state = 'running';

-- What happened to each emote of an import.
CREATE TABLE emote_import_items (
    import_id   uuid NOT NULL REFERENCES emote_imports (id) ON DELETE CASCADE,
    external_id text NOT NULL CHECK (char_length(external_id) BETWEEN 1 AND 64),
    name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    outcome     text NOT NULL CHECK (outcome IN ('imported', 'skipped', 'failed')),
    reason      text CHECK (reason IS NULL OR char_length(reason) <= 300),
    emote_id    uuid REFERENCES emotes (id) ON DELETE SET NULL,
    done_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (import_id, external_id)
);

-- Every emote brought in, once: the same provider emote is never imported twice.
CREATE TABLE imported_emotes (
    provider    text NOT NULL CHECK (provider IN ('7tv', 'bttv', 'ffz')),
    external_id text NOT NULL CHECK (char_length(external_id) BETWEEN 1 AND 64),
    emote_id    uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    account_id  uuid REFERENCES accounts (id) ON DELETE CASCADE,
    imported_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, external_id)
);

CREATE INDEX imported_emotes_account ON imported_emotes (account_id);
CREATE INDEX imported_emotes_emote ON imported_emotes (emote_id);

-- Personal emotes can't be wider than 3:1: every emote still waiting for a personal-use decision
-- that is wider is denied now (uploads and imports deny it as they come in).
UPDATE emotes e
   SET personal_review = 'denied', personal_reviewed_by = NULL, personal_reviewed_at = now(),
       personal_review_reason = 'Personal emotes can''t be wider than 3:1.', updated_at = now()
  FROM files f
 WHERE f.id = e.file_id
   AND e.personal_review = 'pending'
   AND e.deleted_at IS NULL
   AND f.width > 3 * f.height;
