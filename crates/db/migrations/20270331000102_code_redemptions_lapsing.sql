-- no-transaction
-- The checkout holds that ran out are read every minute (ADR 0055); this keeps that read to the
-- open ones, oldest to newest by the end of the hold. CONCURRENTLY, so a live table isn't locked
-- for writes while it builds; one statement per file, since that can't run in a transaction.
CREATE INDEX CONCURRENTLY IF NOT EXISTS code_redemptions_lapsing ON code_redemptions (held_until) WHERE status = 'pending';
