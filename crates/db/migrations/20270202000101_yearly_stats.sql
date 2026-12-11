-- Yearly stats (ADR 0066): numbers that only exist as current state (channels showing each emote,
-- the size of each account's live set), kept once per Berlin year for a future "Wrapped". Written
-- by the worker at the end of a year; never for years before 2027. Additive: one new table.
CREATE TABLE yearly_stats (
    year       smallint NOT NULL CHECK (year >= 2027),
    scope      text NOT NULL CHECK (scope IN ('account', 'emote', 'meta')),
    -- The account or emote; the nil UUID for `meta` rows.
    subject_id uuid NOT NULL,
    key        text NOT NULL CHECK (key ~ '^[a-z][a-z0-9_]{1,63}$'),
    value      bigint NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (year, scope, key, subject_id)
);

-- "This account's year", for a Wrapped page.
CREATE INDEX yearly_stats_subject ON yearly_stats (subject_id, year);
