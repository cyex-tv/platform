-- Uploader karma (ADR 0041) and the subscriber-first review queue (ADR 0042).
--
-- One row per account that has had a review outcome. `points` is the value at the last write;
-- the decay since then is derived when it is read: -10 for every full 30 days since
-- `last_approved_at`, minus the `decayed_periods` already taken off `points`. No cron runs.
CREATE TABLE uploader_karma (
    account_id       uuid PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    points           integer NOT NULL DEFAULT 0 CHECK (points >= -50),
    streak           integer NOT NULL DEFAULT 0 CHECK (streak >= 0),
    last_approved_at timestamptz,
    decayed_periods  integer NOT NULL DEFAULT 0 CHECK (decayed_periods >= 0),
    updated_at       timestamptz NOT NULL DEFAULT now()
);

-- Whether an emote's public listing has already counted for its owner's karma: set by the first
-- reviewer approval, and by an automatic one (which earns nothing), so the same emote never earns
-- twice (a rename sends it back to review). Emotes approved before karma existed count as done.
ALTER TABLE emotes ADD COLUMN karma_counted boolean NOT NULL DEFAULT false;
UPDATE emotes SET karma_counted = true WHERE listing_review = 'approved';

-- A subscriber (ADR 0038): holds a role whose `personal_set_slots` role limit is set, the same
-- test `personal_set_capacity` makes. The review queue lists their uploads first. The argument is
-- read as $1: a bare name would lose to a column of the same name inside the query (`roles.id`).
CREATE FUNCTION account_is_subscriber(account uuid) RETURNS boolean
    LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT 1
        FROM account_roles ar
        JOIN roles r ON r.id = ar.role_id
        WHERE ar.account_id = $1
          AND (r.limits ->> 'personal_set_slots') ~ '^[0-9]{1,7}$'
          AND (r.limits ->> 'personal_set_slots')::integer BETWEEN 1 AND 1000000
    )
$$;
