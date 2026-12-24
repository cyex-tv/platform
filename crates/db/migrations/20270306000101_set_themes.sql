-- Set themes (ADR 0063, phase 2): one set, and per theme another emote for some of its slots.
--
-- Turning a theme on writes the version's emote into the slot (`emote_set_members.emote_id`), so
-- every read, version trigger, count and client works as for any other set. `set_theme_normals`
-- holds the normal emote of a slot for as long as it shows something else.
-- Additive: new tables; the daily snapshot and the channel counts follow the normal emotes.

CREATE TABLE set_themes (
    id         uuid PRIMARY KEY,
    set_id     uuid NOT NULL REFERENCES emote_sets (id) ON DELETE CASCADE,
    -- The season it is for; NULL for one the owner made (or whose season staff deleted).
    season_id  uuid REFERENCES seasons (id) ON DELETE SET NULL,
    name       text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 50),
    -- On by itself while the season's dates run, in `time_zone` (an IANA name).
    automatic  boolean NOT NULL DEFAULT false,
    time_zone  text NOT NULL DEFAULT 'UTC' CHECK (char_length(time_zone) BETWEEN 1 AND 64),
    -- Turned off by hand during its window: not on by itself again until this day is over.
    skip_until date,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (id, set_id)
);
CREATE UNIQUE INDEX set_themes_season ON set_themes (set_id, season_id) WHERE season_id IS NOT NULL;
CREATE UNIQUE INDEX set_themes_name ON set_themes (set_id, lower(name));
CREATE INDEX set_themes_by_season ON set_themes (season_id);
CREATE INDEX set_themes_automatic ON set_themes (id) WHERE automatic;
CREATE INDEX set_themes_creator ON set_themes (created_by);

-- The version a theme shows in a slot. A slot is named by (set, name): a rename follows, and
-- taking the emote out of the set takes its versions with it.
CREATE TABLE set_theme_versions (
    theme_id  uuid NOT NULL,
    set_id    uuid NOT NULL,
    name      text NOT NULL,
    emote_id  uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    picked_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    picked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (theme_id, name),
    FOREIGN KEY (theme_id, set_id) REFERENCES set_themes (id, set_id) ON DELETE CASCADE,
    FOREIGN KEY (set_id, name) REFERENCES emote_set_members (set_id, name)
        ON UPDATE CASCADE ON DELETE CASCADE
);
CREATE INDEX set_theme_versions_slot ON set_theme_versions (set_id, name);
CREATE INDEX set_theme_versions_emote ON set_theme_versions (emote_id);
CREATE INDEX set_theme_versions_picker ON set_theme_versions (picked_by);

-- The normal emote of a slot that shows a version now.
CREATE TABLE set_theme_normals (
    set_id   uuid NOT NULL,
    name     text NOT NULL,
    emote_id uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    PRIMARY KEY (set_id, name),
    FOREIGN KEY (set_id, name) REFERENCES emote_set_members (set_id, name)
        ON UPDATE CASCADE ON DELETE CASCADE
);
CREATE INDEX set_theme_normals_emote ON set_theme_normals (emote_id);

-- The theme a set shows; no row: its normal emotes. `scheduled`: it ends with its season.
CREATE TABLE set_theme_state (
    set_id      uuid PRIMARY KEY REFERENCES emote_sets (id) ON DELETE CASCADE,
    theme_id    uuid NOT NULL,
    scheduled   boolean NOT NULL DEFAULT false,
    switched_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (theme_id, set_id) REFERENCES set_themes (id, set_id) ON DELETE CASCADE
);
CREATE INDEX set_theme_state_theme ON set_theme_state (theme_id);

-- A day's snapshot (ADR 0079) keeps the normal emotes: a theme is no edit of the set.
CREATE OR REPLACE FUNCTION freeze_set_slots() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    target uuid := CASE WHEN TG_OP = 'DELETE' THEN OLD.set_id ELSE NEW.set_id END;
    boundary timestamptz := set_midnight();
BEGIN
    IF NOT EXISTS (SELECT FROM set_midnights WHERE set_id = target AND midnight = boundary)
       AND EXISTS (SELECT FROM emote_sets WHERE id = target AND created_at <= boundary)
       AND EXISTS (SELECT FROM set_history_start WHERE started_at <= boundary) THEN
        INSERT INTO set_midnights(set_id, midnight, slots)
        SELECT target, boundary,
               COALESCE(jsonb_object_agg(m.name, COALESCE(n.emote_id, m.emote_id)), '{}'::jsonb)
        FROM emote_set_members m
        LEFT JOIN set_theme_normals n ON n.set_id = m.set_id AND n.name = m.name
        WHERE m.set_id = target
        ON CONFLICT DO NOTHING;
    END IF;
    IF TG_OP = 'DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END
$$;

-- Channel counts (20261210002001): a slot counts for its normal emote too.
CREATE OR REPLACE FUNCTION queue_channel_counts_of_sets(set_ids uuid[]) RETURNS void
LANGUAGE sql AS $$
    INSERT INTO emote_channel_count_queue (emote_id)
    SELECT m.emote_id FROM emote_set_members m WHERE m.set_id = ANY(set_ids)
    UNION
    SELECT n.emote_id FROM set_theme_normals n WHERE n.set_id = ANY(set_ids)
$$;
CREATE TRIGGER set_theme_normals_counts_removed
    AFTER DELETE ON set_theme_normals
    REFERENCING OLD TABLE AS removed
    FOR EACH STATEMENT EXECUTE FUNCTION queue_channel_counts_members_removed();
