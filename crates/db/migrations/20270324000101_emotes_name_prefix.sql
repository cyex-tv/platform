-- no-transaction
-- Searches of one or two letters read the names starting with them as one range of this index (ADR 0004).
-- CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per file,
-- since that can't run in a transaction.
CREATE INDEX CONCURRENTLY IF NOT EXISTS emotes_name_prefix ON emotes (lower(name) text_pattern_ops);
