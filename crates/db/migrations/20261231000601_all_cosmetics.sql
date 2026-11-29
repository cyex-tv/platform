-- "All cosmetics": a staff-set flag on an account that makes it entitled to every badge and
-- paint, including ones made later. It is one more source, computed when ownership is asked:
-- no rows are copied into the entitlement tables, so turning it off needs no cleanup there.
ALTER TABLE accounts
    ADD COLUMN all_cosmetics_at timestamptz,
    ADD COLUMN all_cosmetics_by uuid REFERENCES accounts (id) ON DELETE SET NULL;

-- A selection used to point into the entitlement tables, so only held cosmetics could be shown.
-- With a computed source that is no longer enough: it points at the cosmetics themselves, and
-- the code keeps it to what the account owns (clearing it when the last source goes).
DO $$
DECLARE c record;
BEGIN
    FOR c IN
        SELECT conname FROM pg_constraint
        WHERE conrelid = 'cosmetic_selections'::regclass AND contype = 'f'
          AND confrelid IN ('badge_entitlements'::regclass, 'paint_entitlements'::regclass)
    LOOP
        EXECUTE format('ALTER TABLE cosmetic_selections DROP CONSTRAINT %I', c.conname);
    END LOOP;
END $$;

ALTER TABLE cosmetic_selections
    ADD FOREIGN KEY (badge_id) REFERENCES badges (id) ON DELETE SET NULL,
    ADD FOREIGN KEY (paint_id) REFERENCES paints (id) ON DELETE SET NULL;
