-- Uploader karma, amendment 2 (ADR 0041, owner decisions of 2026/11/30). Additive: columns with
-- defaults, one permission, and the decay already due under the old rule folded in.

-- The staff-set "Instant approval" flag: while set, the account's uploads skip review whatever
-- its points, and its rating is paused (no karma changes, no decay). Like `all_cosmetics_at`.
ALTER TABLE accounts
    ADD COLUMN instant_approval_at timestamptz,
    ADD COLUMN instant_approval_by uuid REFERENCES accounts (id) ON DELETE SET NULL;

-- "Keep unlisted": the owner did not ask for a public listing. Such an emote is usable (approved)
-- but not in the public-listing queue, and nothing that happens to it moves karma. Every emote
-- until now asked for a listing.
ALTER TABLE emotes ADD COLUMN listing_requested boolean NOT NULL DEFAULT true;

-- The decay clock now runs from the last upload or import, not the last approval: -10 for every
-- full 30 days since `decay_from`, less the `decayed_periods` already taken off `points`, never
-- below 0 by time alone.
ALTER TABLE uploader_karma ADD COLUMN decay_from timestamptz;

-- First, the decay due under the old rule (since `last_approved_at`) is folded in, as a write
-- would, with the new floor for decay (owner, 2026/11/30): time alone never takes points below 0,
-- and takes nothing from points at or below 0. One `decay` row per period not taken yet, dated at
-- the end of it, until 0.
WITH due AS (
    SELECT account_id, points, streak, last_approved_at, decayed_periods,
           (floor(extract(epoch FROM now() - last_approved_at) / 86400))::integer / 30 AS periods
      FROM uploader_karma
     WHERE last_approved_at IS NOT NULL AND points > 0
)
INSERT INTO uploader_karma_events (account_id, at, kind, delta, points_after, streak_after)
SELECT d.account_id,
       d.last_approved_at + make_interval(days => 30 * n),
       'decay',
       greatest(0, d.points - 10 * (n - d.decayed_periods))
           - greatest(0, d.points - 10 * (n - d.decayed_periods - 1)),
       greatest(0, d.points - 10 * (n - d.decayed_periods)),
       d.streak
  FROM due d
 CROSS JOIN LATERAL generate_series(d.decayed_periods + 1, d.periods) AS n
 WHERE d.points - 10 * (n - d.decayed_periods - 1) > 0
 ORDER BY d.account_id, n;

UPDATE uploader_karma k
   SET points = greatest(0, k.points - 10 * greatest(0,
           (floor(extract(epoch FROM now() - k.last_approved_at) / 86400))::integer / 30
           - k.decayed_periods))
 WHERE k.last_approved_at IS NOT NULL AND k.points > 0;

-- Then the clock moves to the later of the last approval and the last upload, with the periods
-- since then counted as taken: nothing is charged again and nothing is given back.
UPDATE uploader_karma k
   SET decay_from = a.at,
       decayed_periods = CASE WHEN a.at IS NULL THEN 0
           ELSE greatest(0, (floor(extract(epoch FROM now() - a.at) / 86400))::integer / 30) END
  FROM (
      SELECT u.account_id,
             greatest(u.last_approved_at,
                      (SELECT max(e.created_at) FROM emotes e
                        WHERE e.owner_account_id = u.account_id)) AS at
        FROM uploader_karma u
  ) a
 WHERE a.account_id = k.account_id;

-- uploads.grant_instant ("Grant instant approval"): the built-in Admin role.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'uploads.grant_instant' FROM roles r WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
