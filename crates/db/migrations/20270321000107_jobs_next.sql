-- no-transaction
-- What a worker looks for, in the order it takes it (additive).
-- CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS jobs_next ON jobs (place, run_after, id) WHERE state IN ('queued', 'running');
