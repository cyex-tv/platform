-- no-transaction
-- The job counts for metrics read the jobs that are not done, by kind and state (additive).
-- CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS jobs_open ON jobs (kind, state) WHERE state <> 'done';
