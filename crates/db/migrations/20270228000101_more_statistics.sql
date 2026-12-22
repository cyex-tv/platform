-- More site statistics (ADR 0072, amended 2026/12/22). Additive: one column, two small tables,
-- two indexes and the day tracking of returns began.
--
-- - `accounts.first_return_at`: the first time the account was seen on a later Berlin day than
--   the one it was made on. It is written by the session touch that already happens at most
--   hourly per session (and by a sign-in), only while it is still null, so it adds no write per
--   request. The new-user funnel reads "came back within 7 and 30 days" from it.
-- - `search_misses`: emote searches that found nothing, per day and normalized text (trimmed,
--   lower case, at most 64 characters). Anonymous: no account, no address. The API counts them in
--   memory and writes the top ones about once a minute; the worker drops rows after 90 days.
-- - `cosmetic_use_ranks`: the ten badges and the ten paints most accounts show, with how many
--   own them. Refreshed with the hourly stocks, like `emote_use_ranks`.
-- - `account_subscriptions_ends`: the subscription statistics read periods by the day they
--   ended, and the running ones.
-- - `jobs_failed_updated`: failed uploads per day read the failed jobs by when they failed; the
--   index holds only those rows, so it stays tiny.
ALTER TABLE accounts ADD COLUMN first_return_at timestamptz;

CREATE TABLE search_misses (
    day      date   NOT NULL,
    query    text   NOT NULL CHECK (char_length(query) BETWEEN 1 AND 64),
    searches bigint NOT NULL CHECK (searches > 0),
    PRIMARY KEY (day, query)
);

CREATE TABLE cosmetic_use_ranks (
    kind        text     NOT NULL CHECK (kind IN ('badge', 'paint')),
    rank        smallint NOT NULL CHECK (rank BETWEEN 1 AND 10),
    cosmetic_id uuid     NOT NULL,
    name        text     NOT NULL,
    shown       integer  NOT NULL CHECK (shown >= 0),
    owned       integer  NOT NULL CHECK (owned >= 0),
    PRIMARY KEY (kind, rank)
);

CREATE INDEX account_subscriptions_ends ON account_subscriptions (ends_at);
CREATE INDEX jobs_failed_updated ON jobs (updated_at) WHERE state = 'failed';

-- Returns are only known from today on; cohorts before it show none.
INSERT INTO daily_stats (day, key, value)
VALUES ((now() AT TIME ZONE 'Europe/Berlin')::date, 'returns_since', 1)
ON CONFLICT (day, key) DO NOTHING;
