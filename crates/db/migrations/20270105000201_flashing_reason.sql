-- A ready reject reason for flashing emotes (ADR 0046): fast flashing or strobing can set off
-- seizures, so it isn't allowed in public listings. Added after the existing reasons unless staff
-- already have it, the list is full (12, `review::REASONS_MAX`) or no position is left.
INSERT INTO review_reasons (position, body)
SELECT coalesce(max(position) + 1, 0), 'Flashing or strobing (photosensitivity risk)'
FROM review_reasons
HAVING count(*) < 12
   AND coalesce(max(position) + 1, 0) <= 99
   AND NOT (bool_or(lower(body) LIKE '%flashing%' OR lower(body) LIKE '%strob%') IS TRUE);
