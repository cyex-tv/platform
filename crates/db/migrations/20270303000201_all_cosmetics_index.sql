-- The few accounts with "all cosmetics" count as owners of every badge and paint, so each owner
-- count reads them.
CREATE INDEX accounts_all_cosmetics ON accounts (id)
    WHERE all_cosmetics_at IS NOT NULL AND deleted_at IS NULL;
