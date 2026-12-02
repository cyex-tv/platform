-- Uploader karma, amendment 3 (ADR 0041, owner decision of 2026/12/02), replacing "imports never
-- earn": every emote that comes in through an import gives its owner a flat +1 upload standing,
-- the streak untouched. Nothing while the rating is paused.

-- The history gets a new kind of change: `imported`. (The constraint is the one from
-- 20270101000201_uploader_karma_events.sql; no later migration touched it.)
ALTER TABLE uploader_karma_events DROP CONSTRAINT uploader_karma_events_kind_check;
ALTER TABLE uploader_karma_events ADD CONSTRAINT uploader_karma_events_kind_check
    CHECK (kind IN ('approved', 'denied', 'removed', 'reset', 'decay', 'imported'));

-- Past imports are paid out once, now: +1 for every emote an account imported, counting every
-- emote still on record with an `imported_from`. Accounts whose rating is paused by the staff flag
-- (`instant_approval_at`) get nothing, as they would not have earned it. The points go up with no
-- decay folded in and the decay clock stays where it was; the history gets ONE `imported` row per
-- account with the whole delta, dated now, with the streak as it stands.
WITH past AS (
    SELECT e.owner_account_id AS account_id, count(*)::integer AS n
      FROM emotes e
      JOIN accounts a ON a.id = e.owner_account_id
     WHERE e.imported_from IS NOT NULL
       AND a.instant_approval_at IS NULL
     GROUP BY e.owner_account_id
),
added AS (
    INSERT INTO uploader_karma (account_id, points)
    SELECT account_id, n FROM past
    ON CONFLICT (account_id) DO UPDATE
        SET points = uploader_karma.points + EXCLUDED.points, updated_at = now()
    RETURNING account_id, points, streak
)
INSERT INTO uploader_karma_events (account_id, at, kind, delta, points_after, streak_after)
SELECT p.account_id, now(), 'imported', p.n, a.points, a.streak
  FROM past p
  JOIN added a ON a.account_id = p.account_id;
