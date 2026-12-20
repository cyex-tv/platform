CREATE TABLE set_activity (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    set_id uuid NOT NULL REFERENCES emote_sets(id) ON DELETE CASCADE,
    actor uuid REFERENCES accounts(id) ON DELETE SET NULL,
    action text NOT NULL CHECK (action IN ('added','removed','renamed','restored')),
    name text NOT NULL,
    next_name text,
    happened_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX set_activity_recent ON set_activity(set_id, seq DESC);
CREATE INDEX set_activity_actor ON set_activity(actor);

-- A day's first edit freezes the membership as it was at midnight (fixed UTC+1).
-- Quiet dates share the next frozen state, or the live state if still unchanged.
CREATE TABLE set_history_start (started_at timestamptz NOT NULL);
INSERT INTO set_history_start VALUES (clock_timestamp());
CREATE TABLE set_midnights (
    set_id uuid NOT NULL REFERENCES emote_sets(id) ON DELETE CASCADE,
    midnight timestamptz NOT NULL,
    slots jsonb NOT NULL,
    PRIMARY KEY (set_id, midnight)
);
CREATE INDEX set_midnights_expiry ON set_midnights(midnight);

CREATE FUNCTION set_midnight() RETURNS timestamptz LANGUAGE sql STABLE AS $$
    SELECT date_trunc('day', statement_timestamp() AT TIME ZONE INTERVAL '+01:00')
           AT TIME ZONE INTERVAL '+01:00'
$$;

CREATE FUNCTION freeze_set_slots() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    target uuid := CASE WHEN TG_OP = 'DELETE' THEN OLD.set_id ELSE NEW.set_id END;
    boundary timestamptz := set_midnight();
BEGIN
    IF NOT EXISTS (SELECT FROM set_midnights WHERE set_id = target AND midnight = boundary)
       AND EXISTS (SELECT FROM emote_sets WHERE id = target AND created_at <= boundary)
       AND EXISTS (SELECT FROM set_history_start WHERE started_at <= boundary) THEN
        INSERT INTO set_midnights(set_id, midnight, slots)
        SELECT target, boundary, COALESCE(jsonb_object_agg(name, emote_id), '{}'::jsonb)
        FROM emote_set_members WHERE set_id = target
        ON CONFLICT DO NOTHING;
    END IF;
    IF TG_OP = 'DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER freeze_set_slots BEFORE INSERT OR DELETE OR UPDATE OF name, emote_id
ON emote_set_members FOR EACH ROW EXECUTE FUNCTION freeze_set_slots();
