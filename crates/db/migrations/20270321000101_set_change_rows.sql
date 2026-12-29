-- Set versions with fewer rows (ADR 0035, ADR 0071). Additive: one function replaced, the triggers
-- that call it and the tables stay.
--
-- 1. A change of an emote or its files writes one row per set and emote instead of one per slot: an
--    emote may hold many slots of a set. The row names no slot, which a delta read applies to every
--    slot of the emote (as it does for rows from before slots had names).
-- 2. A transaction that sets `cyex_tv.defer_set_versions` to `on` bumps no set for the emotes it
--    changes: they are in very many sets, and the worker goes through those afterwards and bumps
--    each one then.
CREATE OR REPLACE FUNCTION set_versions_bump_emotes(emote_ids uuid[]) RETURNS void
LANGUAGE sql AS $$
    WITH held AS (
        SELECT DISTINCT m.set_id, m.emote_id FROM emote_set_members m
        WHERE m.emote_id = ANY(emote_ids)
          AND current_setting('cyex_tv.defer_set_versions', true) IS DISTINCT FROM 'on'
    ), locked AS (
        SELECT s.id FROM emote_sets s
        WHERE s.id IN (SELECT set_id FROM held)
        ORDER BY s.id
        FOR NO KEY UPDATE
    ), bumped AS (
        UPDATE emote_sets s SET version = s.version + 1
        FROM locked l WHERE s.id = l.id
        RETURNING s.id, s.version
    )
    INSERT INTO emote_set_changes (set_id, version, emote_id, kind)
    SELECT b.id, b.version, h.emote_id, 'emote'
    FROM held h JOIN bumped b ON b.id = h.set_id
$$;
