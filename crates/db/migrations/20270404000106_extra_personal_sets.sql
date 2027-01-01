-- Further personal sets that staff make (ADR 0120). The set every account gets stays its one main
-- personal set; `is_extra` marks the others. NOT VALID here, checked in 20270404000108, so the
-- table isn't scanned under a lock.
ALTER TABLE emote_sets ADD COLUMN is_extra boolean NOT NULL DEFAULT false;
ALTER TABLE emote_sets
    ADD CONSTRAINT emote_sets_extra_is_personal CHECK (NOT is_extra OR kind = 'personal') NOT VALID;
