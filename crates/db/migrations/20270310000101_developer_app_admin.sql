-- Developer apps for staff (ADR 0100): revoking one, scopes staff took away, and what an app is
-- used for, in numbers. Additive.

-- - A revoked app keeps its row, so its owner can't delete it and start over; it signs nobody in
--   (`developer_apps::find_live` leaves it out).
-- - `blocked_scopes` are the scopes staff took off: the owner can't put them back.
-- - `last_used_at` and the counts below are written about every minute from memory, never by a
--   request. `counted_from` is the first UTC day the counts cover: today for the apps there are.
ALTER TABLE developer_apps
    ADD COLUMN revoked_at     timestamptz,
    ADD COLUMN revoked_by     uuid REFERENCES accounts (id) ON DELETE SET NULL,
    ADD COLUMN revoked_reason text CHECK (char_length(revoked_reason) BETWEEN 1 AND 500),
    ADD COLUMN blocked_scopes text[] NOT NULL DEFAULT '{}',
    ADD COLUMN last_used_at   timestamptz,
    ADD COLUMN counted_from   date NOT NULL DEFAULT (now() AT TIME ZONE 'utc')::date,
    ADD CONSTRAINT developer_apps_revoked
        CHECK (revoked_at IS NOT NULL OR (revoked_by IS NULL AND revoked_reason IS NULL));

-- The apps there are start from their sessions' last use.
UPDATE developer_apps d
   SET last_used_at = s.last_seen_at
  FROM (SELECT app_client_id, max(last_seen_at) AS last_seen_at
          FROM sessions WHERE app_client_id IS NOT NULL GROUP BY app_client_id) s
 WHERE s.app_client_id = d.client_id;

-- What an app did per UTC day: `requests`, `sign_ins`, `refused` (calls outside its scopes) and
-- `scope:<id>` (calls a scope allowed). Never who for. Kept for 90 days.
CREATE TABLE developer_app_usage (
    app_id uuid NOT NULL REFERENCES developer_apps (id) ON DELETE CASCADE,
    day    date NOT NULL,
    metric text NOT NULL CHECK (char_length(metric) BETWEEN 1 AND 64),
    count  bigint NOT NULL CHECK (count >= 0),
    PRIMARY KEY (app_id, day, metric)
);
CREATE INDEX developer_app_usage_day ON developer_app_usage (day);
