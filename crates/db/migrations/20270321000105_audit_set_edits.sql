-- no-transaction
-- The ordinary set edits in the audit log by their age (additive): the worker's clean-up deletes the
-- old ones. CONCURRENTLY, so a live table isn't locked for writes while it builds; one statement per
-- file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS audit_log_set_edits ON audit_log (created_at)
    WHERE subject_account_id IS NOT NULL
      AND action IN ('set.emote_added', 'set.emote_removed', 'set.emote_updated');
