-- Manual picks are shared by default. Preserve pre-existing differences, including None.
ALTER TABLE channels ADD COLUMN separate_sets boolean NOT NULL DEFAULT false;
UPDATE channels c SET separate_sets = true WHERE EXISTS (
    SELECT 1 FROM channels peer
    WHERE peer.account_id = c.account_id AND peer.active_set_id IS DISTINCT FROM c.active_set_id
);

-- Inherit the ordinary set, never a temporary scheduled override, on a new connection.
CREATE FUNCTION inherit_channel_set() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE peer record;
BEGIN
    PERFORM id FROM accounts WHERE id = NEW.account_id FOR NO KEY UPDATE;
    SELECT c.separate_sets, CASE WHEN s.running_id IS NULL THEN c.active_set_id
                                ELSE s.normal_set_id END AS manual_set
    INTO peer FROM channels c LEFT JOIN set_schedule_state s ON s.channel_id = c.id
    WHERE c.account_id = NEW.account_id AND c.id <> NEW.id ORDER BY c.id LIMIT 1;
    IF FOUND THEN
        NEW.separate_sets := peer.separate_sets;
        IF NOT peer.separate_sets THEN NEW.active_set_id := peer.manual_set; END IF;
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER inherit_channel_set BEFORE INSERT ON channels
FOR EACH ROW EXECUTE FUNCTION inherit_channel_set();
