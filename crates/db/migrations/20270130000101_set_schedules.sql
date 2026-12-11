-- Channel set schedules (ADR 0065): a channel switches its active set by itself, once ("Subathon
-- from Fri 18:00 until Mon 08:00") or every week ("Night every day 23:00-07:00"), and goes back
-- to its normal set afterwards. Additive: two new tables. Dropping both removes the feature.

-- One schedule. A one-off has `starts_at` and `ends_at`; a weekly one has `days` (bit 0 Monday ..
-- bit 6 Sunday) and local times as minutes after midnight in `time_zone` (an IANA name); an end
-- at or before the start is the next day. The set is a channel set of the channel's owner.
CREATE TABLE set_schedules (
    id           uuid PRIMARY KEY,
    channel_id   uuid NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    set_id       uuid NOT NULL REFERENCES emote_sets (id) ON DELETE CASCADE,
    kind         text NOT NULL CHECK (kind IN ('once', 'weekly')),
    time_zone    text NOT NULL CHECK (char_length(time_zone) BETWEEN 1 AND 64),
    starts_at    timestamptz,
    ends_at      timestamptz,
    days         smallint CHECK (days BETWEEN 1 AND 127),
    start_minute smallint CHECK (start_minute BETWEEN 0 AND 1439),
    end_minute   smallint CHECK (end_minute BETWEEN 0 AND 1439),
    created_by   uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT set_schedules_shape CHECK (
        (kind = 'once' AND starts_at IS NOT NULL AND ends_at > starts_at
            AND days IS NULL AND start_minute IS NULL AND end_minute IS NULL)
        OR (kind = 'weekly' AND starts_at IS NULL AND ends_at IS NULL
            AND days IS NOT NULL AND start_minute IS NOT NULL AND end_minute IS NOT NULL
            AND start_minute <> end_minute)
    )
);

CREATE INDEX set_schedules_channel ON set_schedules (channel_id, created_at);

-- What the schedules did to a channel: the window being run (`running_id` and its start; no
-- foreign key, so a schedule removed mid-window is noticed and the channel goes back) and the
-- set to go back to, the one picked by hand. A hand pick during a window becomes that set.
CREATE TABLE set_schedule_state (
    channel_id    uuid PRIMARY KEY REFERENCES channels (id) ON DELETE CASCADE,
    running_id    uuid,
    running_from  timestamptz,
    normal_set_id uuid REFERENCES emote_sets (id) ON DELETE SET NULL,
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT set_schedule_state_running CHECK ((running_id IS NULL) = (running_from IS NULL))
);
