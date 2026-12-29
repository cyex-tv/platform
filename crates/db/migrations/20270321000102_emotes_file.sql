-- no-transaction
-- Every emote made from one stored file, deleted ones included (additive): a takedown takes them
-- all, and the clean-up finds files nothing uses any more. `emotes_file_id` leaves the deleted ones
-- out. CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per
-- file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS emotes_file ON emotes (file_id);
