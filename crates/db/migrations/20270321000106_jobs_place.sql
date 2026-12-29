-- The order due jobs are taken in, the lowest place first (additive). 0 is anything quick, 1 and 2
-- are profile pictures and cosmetics, and from 3 up stand the pictures of emotes, where accounts
-- take turns (`jobs::enqueue_turn`). What nobody waits for comes last.
ALTER TABLE jobs
    ADD COLUMN place bigint NOT NULL DEFAULT 0,
    -- Whose turn it takes: a hash of the account's ID, so the queue names nobody.
    ADD COLUMN turn_of bigint;

-- The emotes that wait now stand in line as if one account had sent them all.
UPDATE jobs j SET place = w.place
  FROM (SELECT id, CASE kind
                   WHEN 'avatar.transcode' THEN 1
                   WHEN 'cosmetic.transcode' THEN 2
                   WHEN 'emote.transcode' THEN 2 + row_number() OVER (PARTITION BY kind ORDER BY id)
                   ELSE 9223372036854775807 END AS place
          FROM jobs
         WHERE state IN ('queued', 'running')
           AND kind IN ('avatar.transcode', 'cosmetic.transcode', 'emote.transcode',
                        'emotes.avif_backfill')) w
 WHERE j.id = w.id;
