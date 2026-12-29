-- no-transaction
-- An account's last place in the line of emotes (additive).
-- CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS jobs_turns ON jobs (turn_of, place) WHERE state IN ('queued', 'running') AND turn_of IS NOT NULL;
