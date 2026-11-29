-- Uploader karma history (ADR 0041, amendment 1): one row per change of an account's karma,
-- written in the transaction that changes `uploader_karma`, so the standing can be graphed.
--
-- `delta` is what the change did to the points (after the floor), `points_after` and
-- `streak_after` the standing right after it. Decay is still worked out when read: a write that
-- folds decay in first writes one `decay` row per 30-day period it takes off, dated at the end of
-- that period. Periods not folded yet are added by the reader and never stored.
-- `actor` is who caused it (a reviewer or staff); null for decay and when that account is erased.
CREATE TABLE uploader_karma_events (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account_id   uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    at           timestamptz NOT NULL DEFAULT now(),
    kind         text NOT NULL CHECK (kind IN ('approved', 'denied', 'removed', 'reset', 'decay')),
    delta        integer NOT NULL,
    points_after integer NOT NULL CHECK (points_after >= -50),
    streak_after integer NOT NULL CHECK (streak_after >= 0),
    emote_id     uuid REFERENCES emotes (id) ON DELETE SET NULL,
    actor        uuid REFERENCES accounts (id) ON DELETE SET NULL
);

CREATE INDEX uploader_karma_events_account ON uploader_karma_events (account_id, at DESC, id DESC);
-- Erasing an account clears it as the actor of others' rows.
CREATE INDEX uploader_karma_events_actor ON uploader_karma_events (actor) WHERE actor IS NOT NULL;
