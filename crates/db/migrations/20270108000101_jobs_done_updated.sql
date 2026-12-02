-- no-transaction
-- The worker's hourly clean-up of finished jobs reads them by age (additive).
-- CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS jobs_done_updated ON jobs (updated_at) WHERE state = 'done';
