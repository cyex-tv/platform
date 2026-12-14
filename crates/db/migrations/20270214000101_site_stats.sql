-- Site statistics (ADR 0072): daily totals for the staff statistics page, the emotes most channels
-- show, and the anonymous daily visitor count. Days are Berlin calendar days. Additive: new tables
-- and one permission; nothing here holds an account.

-- One number per day and key (`accounts_new`, `emotes_live`, `revenue_eur`, ...). The worker
-- writes it from the timestamped tables (`cyex_tv_db::stats`); the history before its first run is
-- backfilled once.
CREATE TABLE daily_stats (
    day        date NOT NULL,
    key        text NOT NULL CHECK (key ~ '^[a-z][a-z0-9_]{1,63}$'),
    value      bigint NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (day, key)
);

-- The emotes the most channels show, with the sets they are in, refreshed by the worker about
-- hourly, so the statistics page never ranks the whole emotes table.
CREATE TABLE emote_use_ranks (
    rank         smallint PRIMARY KEY CHECK (rank BETWEEN 1 AND 100),
    emote_id     uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    channels     integer NOT NULL CHECK (channels >= 0),
    sets         integer NOT NULL CHECK (sets >= 0),
    refreshed_at timestamptz NOT NULL DEFAULT now()
);

-- Unique website visitors per day: the only visitor number that is kept.
CREATE TABLE visitor_days (
    day      date PRIMARY KEY,
    visitors bigint NOT NULL DEFAULT 0 CHECK (visitors >= 0)
);

-- The day's random salt, shared by every api instance. Dropped once the day is over (the api on
-- its first visit of the next day, the worker within minutes), so a day's marks can never be tied
-- to an address afterwards. Unlogged: never in the WAL, and emptied by a crash.
CREATE UNLOGGED TABLE visitor_salts (
    day  date PRIMARY KEY,
    salt bytea NOT NULL CHECK (length(salt) = 32)
);

-- The day's marks: 16 bytes of the salted hash of address and user agent, only so a visitor is
-- counted once a day. Dropped with the salt.
CREATE UNLOGGED TABLE visitor_marks (
    day  date NOT NULL,
    mark bytea NOT NULL CHECK (length(mark) = 16),
    PRIMARY KEY (day, mark)
);

-- stats.view (crates/shared/src/permissions.rs): the built-in Admin role gets it.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'stats.view'
  FROM roles r
 WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
