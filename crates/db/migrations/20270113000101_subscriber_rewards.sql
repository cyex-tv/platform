-- Subscriber cosmetics (ADR 0050): rewards (bundles of badges and paints, one per month step),
-- what they gave, the runs that give them, the entitlement source `subscriber`, the months
-- function, and two permissions.

CREATE TABLE subscriber_rewards (
    id          uuid PRIMARY KEY,
    -- 0: every subscriber. One reward per step.
    min_months  integer NOT NULL DEFAULT 0 CHECK (min_months BETWEEN 0 AND 1200),
    note        text CHECK (note IS NULL OR char_length(note) <= 200),
    -- When it launches by itself (the next run after this time); null: no time set.
    launch_at   timestamptz,
    -- Null: not launched, gives nothing.
    launched_at timestamptz,
    created_by  uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX subscriber_rewards_months ON subscriber_rewards (min_months);

-- A cosmetic is in at most one reward.
CREATE TABLE subscriber_reward_items (
    reward_id uuid NOT NULL REFERENCES subscriber_rewards (id) ON DELETE CASCADE,
    badge_id  uuid UNIQUE REFERENCES badges (id) ON DELETE CASCADE,
    paint_id  uuid UNIQUE REFERENCES paints (id) ON DELETE CASCADE,
    added_at  timestamptz NOT NULL DEFAULT now(),
    CHECK ((badge_id IS NULL) <> (paint_id IS NULL))
);
CREATE INDEX subscriber_reward_items_reward ON subscriber_reward_items (reward_id);

-- What a reward gave an account, kept whatever else covers the cosmetic: the run gives only where
-- there is no record, and a refund of another source falls back to it.
CREATE TABLE subscriber_reward_grants (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    badge_id   uuid REFERENCES badges (id) ON DELETE CASCADE,
    paint_id   uuid REFERENCES paints (id) ON DELETE CASCADE,
    reward_id  uuid REFERENCES subscriber_rewards (id) ON DELETE SET NULL,
    -- The account's subscribed months when it was given.
    months     integer NOT NULL CHECK (months >= 0),
    given_at   timestamptz NOT NULL DEFAULT now(),
    CHECK ((badge_id IS NULL) <> (paint_id IS NULL))
);
CREATE UNIQUE INDEX subscriber_reward_grants_badge ON subscriber_reward_grants (account_id, badge_id)
    WHERE badge_id IS NOT NULL;
CREATE UNIQUE INDEX subscriber_reward_grants_paint ON subscriber_reward_grants (account_id, paint_id)
    WHERE paint_id IS NOT NULL;
CREATE INDEX subscriber_reward_grants_reward ON subscriber_reward_grants (reward_id);

-- Runs: twice a day by the worker's schedule, or by staff (all pending, or one reward pushed).
CREATE TABLE subscriber_reward_runs (
    id           uuid PRIMARY KEY,
    trigger      text NOT NULL CHECK (trigger IN ('schedule', 'manual', 'push')),
    -- The 00:00 or 12:00 Europe/Berlin slot a scheduled run is for.
    slot         timestamptz UNIQUE,
    reward_id    uuid REFERENCES subscriber_rewards (id) ON DELETE SET NULL,
    requested_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    state        text NOT NULL DEFAULT 'queued' CHECK (state IN ('queued', 'running', 'done', 'failed')),
    launched     integer NOT NULL DEFAULT 0,
    given        integer NOT NULL DEFAULT 0,
    accounts     integer NOT NULL DEFAULT 0,
    error        text,
    created_at   timestamptz NOT NULL DEFAULT now(),
    started_at   timestamptz,
    finished_at  timestamptz,
    -- Last sign of life (start, then every batch): a run without one for 2 hours is stuck.
    heartbeat_at timestamptz,
    CHECK ((trigger = 'schedule') = (slot IS NOT NULL))
);
-- One queued or running run at a time.
CREATE UNIQUE INDEX subscriber_reward_runs_one_open ON subscriber_reward_runs ((true))
    WHERE state IN ('queued', 'running');
CREATE INDEX subscriber_reward_runs_created ON subscriber_reward_runs (created_at DESC);

-- A new entitlement source. Added NOT VALID so the swap holds the table lock only briefly;
-- 20270113000102 validates the existing rows in its own transaction.
ALTER TABLE badge_entitlements
    DROP CONSTRAINT badge_entitlements_source_check,
    ADD CONSTRAINT badge_entitlements_source_check
        CHECK (source IN ('grant', 'purchase', 'event', 'code', 'subscriber')) NOT VALID;
ALTER TABLE paint_entitlements
    DROP CONSTRAINT paint_entitlements_source_check,
    ADD CONSTRAINT paint_entitlements_source_check
        CHECK (source IN ('grant', 'purchase', 'event', 'code', 'subscriber')) NOT VALID;

-- Subscribed time so far: the union of the account's periods (overlaps once), each clipped to
-- `at`, leaving out revoked (refunded) ones. A month is 30 days of it.
CREATE FUNCTION account_subscribed_seconds(account uuid, at timestamptz) RETURNS bigint
    LANGUAGE sql STABLE AS $$
    SELECT coalesce(sum(extract(epoch FROM upper(r) - lower(r)))::bigint, 0)
      FROM unnest((
          SELECT range_agg(tstzrange(s.starts_at, least(s.ends_at, $2)))
            FROM account_subscriptions s
           WHERE s.account_id = $1 AND s.revoked_at IS NULL AND s.starts_at < $2
      )) AS r
$$;

CREATE FUNCTION account_subscribed_months(account uuid) RETURNS integer
    LANGUAGE sql STABLE AS $$
    SELECT (account_subscribed_seconds($1, now()) / 2592000)::integer
$$;

-- The permissions go to every role allowing cosmetics.grant (a deny isn't copied).
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'cosmetics.subscriber_rewards' FROM role_permissions
 WHERE permission = 'cosmetics.grant' AND effect = 'allow'
ON CONFLICT DO NOTHING;
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'cosmetics.subscriber_run' FROM role_permissions
 WHERE permission = 'cosmetics.grant' AND effect = 'allow'
ON CONFLICT DO NOTHING;
