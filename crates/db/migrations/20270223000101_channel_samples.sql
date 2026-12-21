-- Optional per-channel estimates. One rotating capability per channel, no viewer IDs.
CREATE TABLE channel_sampling (
    channel_id uuid PRIMARY KEY REFERENCES channels(id) ON DELETE CASCADE,
    enabled boolean NOT NULL DEFAULT true,
    ticket uuid,
    expires timestamptz,
    CHECK ((ticket IS NULL) = (expires IS NULL))
);
CREATE TABLE channel_samples (
    channel_id uuid NOT NULL REFERENCES channel_sampling(channel_id) ON DELETE CASCADE,
    day date NOT NULL,
    emote_id uuid NOT NULL REFERENCES emotes(id) ON DELETE CASCADE,
    name text NOT NULL,
    uses bigint NOT NULL CHECK (uses > 0),
    PRIMARY KEY(channel_id, day, emote_id)
);
CREATE INDEX channel_samples_day ON channel_samples(day);
CREATE INDEX channel_samples_emote ON channel_samples(emote_id);

-- A transferred connection starts private, with no prior owner's data.
CREATE FUNCTION reset_channel_sampling() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM channel_sampling WHERE channel_id = NEW.id;
    RETURN NEW;
END $$;
CREATE TRIGGER reset_channel_sampling AFTER UPDATE OF account_id ON channels
FOR EACH ROW WHEN (OLD.account_id IS DISTINCT FROM NEW.account_id)
EXECUTE FUNCTION reset_channel_sampling();
