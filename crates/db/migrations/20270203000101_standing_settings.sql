-- Upload standing settings (ADR 0070): the numbers of uploader karma (ADR 0041 and its
-- amendments), tuned at runtime by staff with `standing.settings` instead of fixed in the code.
-- One row; every default is the value the code used before, so nothing changes until someone
-- saves different numbers. Changing them never rewrites stored points: a new floor applies to an
-- account at its next change.
CREATE TABLE standing_settings (
    id                  boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- Points for instant approval.
    threshold           integer NOT NULL DEFAULT 100 CHECK (threshold BETWEEN 1 AND 10000),
    -- The lowest penalties take points.
    floor               integer NOT NULL DEFAULT -50 CHECK (floor BETWEEN -1000 AND 0),
    -- Decay alone never takes points below this.
    decay_floor         integer NOT NULL DEFAULT 0 CHECK (decay_floor BETWEEN -1000 AND 10000),
    denied_penalty      integer NOT NULL DEFAULT 3 CHECK (denied_penalty BETWEEN 0 AND 1000),
    removed_penalty     integer NOT NULL DEFAULT 10 CHECK (removed_penalty BETWEEN 0 AND 1000),
    decay_points        integer NOT NULL DEFAULT 10 CHECK (decay_points BETWEEN 0 AND 1000),
    decay_days          integer NOT NULL DEFAULT 30 CHECK (decay_days BETWEEN 1 AND 365),
    imported_points     integer NOT NULL DEFAULT 1 CHECK (imported_points BETWEEN 0 AND 100),
    -- An approval adds step1_points while the streak is up to step1_up_to, step2_points up to
    -- step2_up_to, and step3_points after that.
    step1_points        integer NOT NULL DEFAULT 1 CHECK (step1_points BETWEEN 0 AND 100),
    step1_up_to         integer NOT NULL DEFAULT 10 CHECK (step1_up_to BETWEEN 1 AND 10000),
    step2_points        integer NOT NULL DEFAULT 2 CHECK (step2_points BETWEEN 0 AND 100),
    step2_up_to         integer NOT NULL DEFAULT 20 CHECK (step2_up_to BETWEEN 2 AND 10000),
    step3_points        integer NOT NULL DEFAULT 3 CHECK (step3_points BETWEEN 0 AND 100),
    -- The least points that may suggest seasonal links (ADR 0063).
    seasonal_min_points integer NOT NULL DEFAULT 0,
    updated_at          timestamptz NOT NULL DEFAULT now(),
    updated_by          uuid REFERENCES accounts (id) ON DELETE SET NULL,
    CHECK (removed_penalty >= denied_penalty),
    CHECK (step2_up_to > step1_up_to),
    CHECK (floor <= decay_floor AND decay_floor < threshold),
    CHECK (floor <= seasonal_min_points AND seasonal_min_points <= threshold)
);

INSERT INTO standing_settings DEFAULT VALUES;

-- The floor can go down to -1000 now.
ALTER TABLE uploader_karma DROP CONSTRAINT uploader_karma_points_check;
ALTER TABLE uploader_karma ADD CONSTRAINT uploader_karma_points_check CHECK (points >= -1000);
ALTER TABLE uploader_karma_events DROP CONSTRAINT uploader_karma_events_points_after_check;
ALTER TABLE uploader_karma_events
    ADD CONSTRAINT uploader_karma_events_points_after_check CHECK (points_after >= -1000);

-- standing.settings (crates/shared/src/permissions.rs): the built-in Admin role gets it.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'standing.settings'
  FROM roles r
 WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
