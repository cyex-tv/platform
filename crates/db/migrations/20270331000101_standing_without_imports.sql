-- Imports earn nothing (ADR 0041, amendment 5). What they gave goes out of the points and out of
-- the history: each history that has an import is counted again from its start without them, so
-- the points, the chart and the list of changes say the same number.
--
-- `standing_settings.imported_points` and `uploader_karma.from_imports` stay, at 0, for a release
-- before this one; nothing reads them any more.
ALTER TABLE standing_settings ALTER COLUMN imported_points SET DEFAULT 0;
UPDATE standing_settings SET imported_points = 0 WHERE imported_points <> 0;

DO $$
DECLARE
    account uuid;
    e record;
    -- Where the points stop: by penalties, and by time alone.
    lowest integer;
    decay_stop integer;
    -- The points without imports so far, before and after a change.
    old_points integer;
    new_points integer;
    -- What the last change said the points were, imports included.
    said integer;
BEGIN
    SELECT s.floor, s.decay_floor INTO lowest, decay_stop FROM standing_settings s WHERE s.id;
    lowest := coalesce(lowest, -50);
    decay_stop := coalesce(decay_stop, 0);
    FOR account IN
        SELECT DISTINCT account_id FROM uploader_karma_events WHERE kind = 'imported'
    LOOP
        PERFORM 1 FROM uploader_karma WHERE account_id = account FOR UPDATE;
        new_points := NULL;
        FOR e IN
            SELECT id, kind, delta, points_after FROM uploader_karma_events
             WHERE account_id = account ORDER BY at, id
        LOOP
            old_points := coalesce(new_points, e.points_after - e.delta);
            new_points := CASE e.kind
                WHEN 'imported' THEN old_points
                WHEN 'reset' THEN e.points_after
                WHEN 'decay' THEN greatest(old_points + e.delta, least(old_points, decay_stop))
                WHEN 'approved' THEN old_points + e.delta
                ELSE greatest(old_points + e.delta, least(old_points, lowest))
            END;
            said := e.points_after;
            IF e.kind = 'imported' OR (e.kind = 'decay' AND new_points = old_points) THEN
                DELETE FROM uploader_karma_events WHERE id = e.id;
            ELSE
                UPDATE uploader_karma_events
                   SET delta = new_points - old_points, points_after = new_points
                 WHERE id = e.id;
            END IF;
        END LOOP;
        -- Points the history doesn't explain keep what was known about them.
        UPDATE uploader_karma
           SET points = CASE WHEN points = said THEN new_points ELSE points - from_imports END,
               from_imports = 0,
               updated_at = now()
         WHERE account_id = account;
    END LOOP;
END $$;

UPDATE uploader_karma SET points = points - from_imports, from_imports = 0 WHERE from_imports > 0;
