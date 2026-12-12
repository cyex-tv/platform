-- Emote aliases and name scripts (ADR 0071).
--
-- 1. A set member is a slot named by (set_id, name): the same emote can be in a set several
--    times under different names. The primary key moves from (set_id, emote_id) to
--    (set_id, name), which the old UNIQUE (set_id, name) already enforced; (set_id, emote_id)
--    keeps an index for the lookups by emote. The key keeps its name, `emote_set_members_pkey`,
--    and now means "that name is taken in the set".
-- 2. Change rows carry the slot's name (and, for a rename, the old one), and the triggers diff
--    slots by name, so renaming or removing one slot of an emote logs that slot only.
-- 3. Kept memberships of a deleted emote (restore) are keyed by slot as well.
-- 4. `name_settings`: the scripts staff switched off for new names.

ALTER TABLE emote_set_members DROP CONSTRAINT emote_set_members_pkey;
ALTER TABLE emote_set_members DROP CONSTRAINT emote_set_members_set_id_name_key;
ALTER TABLE emote_set_members ADD CONSTRAINT emote_set_members_pkey PRIMARY KEY (set_id, name);
CREATE INDEX emote_set_members_set_emote ON emote_set_members (set_id, emote_id);

ALTER TABLE emote_deleted_members DROP CONSTRAINT emote_deleted_members_pkey;
ALTER TABLE emote_deleted_members ADD PRIMARY KEY (emote_id, set_id, name);

-- Null on rows written before this migration.
ALTER TABLE emote_set_changes
    ADD COLUMN name     text,
    ADD COLUMN old_name text;

CREATE OR REPLACE FUNCTION set_versions_members_added() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    WITH locked AS (
        SELECT s.id FROM emote_sets s
        WHERE s.id IN (SELECT DISTINCT set_id FROM added)
        ORDER BY s.id
        FOR NO KEY UPDATE
    ), bumped AS (
        UPDATE emote_sets s SET version = s.version + 1
        FROM locked l WHERE s.id = l.id
        RETURNING s.id, s.version
    )
    INSERT INTO emote_set_changes (set_id, version, emote_id, name, kind)
    SELECT b.id, b.version, a.emote_id, a.name, 'added'
    FROM added a JOIN bumped b ON b.id = a.set_id;
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION set_versions_members_removed() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    WITH locked AS (
        SELECT s.id FROM emote_sets s
        WHERE s.id IN (SELECT DISTINCT set_id FROM removed)
        ORDER BY s.id
        FOR NO KEY UPDATE
    ), bumped AS (
        UPDATE emote_sets s SET version = s.version + 1
        FROM locked l WHERE s.id = l.id
        RETURNING s.id, s.version
    )
    INSERT INTO emote_set_changes (set_id, version, emote_id, name, kind)
    SELECT b.id, b.version, r.emote_id, r.name, 'removed'
    FROM removed r JOIN bumped b ON b.id = r.set_id;
    RETURN NULL;
END $$;

-- Slots changed. An old and a new row are the same slot when they have the same set and emote
-- and either the same name, or are the only row of that emote in that set on both sides (a
-- rename: the write paths rename one slot per statement). Paired slots whose name or zero-width
-- flag changed are `renamed` (with the old name); unpaired old rows are `removed` and unpaired
-- new ones `added` (an emote merge moves a slot to another emote this way).
CREATE OR REPLACE FUNCTION set_versions_members_changed() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    WITH o AS (
        SELECT b.*, count(*) OVER (PARTITION BY b.set_id, b.emote_id) AS k FROM before_rows b
    ), n AS (
        SELECT a.*, count(*) OVER (PARTITION BY a.set_id, a.emote_id) AS k FROM after_rows a
    ), pairs AS (
        SELECT o.set_id, o.emote_id, o.name AS old_name, n.name AS new_name,
               o.zero_width AS old_zw, n.zero_width AS new_zw
        FROM o JOIN n ON n.set_id = o.set_id AND n.emote_id = o.emote_id
                     AND (n.name = o.name OR (o.k = 1 AND n.k = 1))
    ), touched AS (
        SELECT p.set_id, p.emote_id, p.new_name AS name, p.old_name, 'renamed' AS kind
        FROM pairs p
        WHERE p.old_name IS DISTINCT FROM p.new_name OR p.old_zw IS DISTINCT FROM p.new_zw
        UNION
        SELECT o.set_id, o.emote_id, o.name, NULL, 'removed' FROM o
        WHERE NOT EXISTS (SELECT 1 FROM pairs p
                          WHERE p.set_id = o.set_id AND p.emote_id = o.emote_id
                            AND p.old_name = o.name)
        UNION
        SELECT n.set_id, n.emote_id, n.name, NULL, 'added' FROM n
        WHERE NOT EXISTS (SELECT 1 FROM pairs p
                          WHERE p.set_id = n.set_id AND p.emote_id = n.emote_id
                            AND p.new_name = n.name)
    ), locked AS (
        SELECT s.id FROM emote_sets s
        WHERE s.id IN (SELECT DISTINCT set_id FROM touched)
        ORDER BY s.id
        FOR NO KEY UPDATE
    ), bumped AS (
        UPDATE emote_sets s SET version = s.version + 1
        FROM locked l WHERE s.id = l.id
        RETURNING s.id, s.version
    )
    INSERT INTO emote_set_changes (set_id, version, emote_id, name, old_name, kind)
    SELECT b.id, b.version, r.emote_id, r.name, r.old_name, r.kind
    FROM touched r JOIN bumped b ON b.id = r.set_id;
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION set_versions_bump_emotes(emote_ids uuid[]) RETURNS void
LANGUAGE sql AS $$
    WITH locked AS (
        SELECT s.id FROM emote_sets s
        WHERE s.id IN (SELECT DISTINCT m.set_id FROM emote_set_members m
                       WHERE m.emote_id = ANY(emote_ids))
        ORDER BY s.id
        FOR NO KEY UPDATE
    ), bumped AS (
        UPDATE emote_sets s SET version = s.version + 1
        FROM locked l WHERE s.id = l.id
        RETURNING s.id, s.version
    )
    INSERT INTO emote_set_changes (set_id, version, emote_id, name, kind)
    SELECT b.id, b.version, m.emote_id, m.name, 'emote'
    FROM emote_set_members m JOIN bumped b ON b.id = m.set_id
    WHERE m.emote_id = ANY(emote_ids)
$$;

-- The scripts switched off for new emote names (ids of `name_rules::SCRIPTS`). One row.
CREATE TABLE name_settings (
    id              boolean PRIMARY KEY DEFAULT true CHECK (id),
    blocked_scripts text[] NOT NULL DEFAULT '{}',
    updated_at      timestamptz NOT NULL DEFAULT now(),
    updated_by      uuid REFERENCES accounts (id) ON DELETE SET NULL
);

INSERT INTO name_settings DEFAULT VALUES;

-- names.settings (crates/shared/src/permissions.rs): the built-in Admin role gets it.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'names.settings'
  FROM roles r
 WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
