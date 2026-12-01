-- Review hints (ADR 0046), additive. Staff see where an upload came from and what script its name
-- and tags are in, and can filter the review queue by them.
--
-- `upload_country`: Cloudflare's `CF-IPCountry` at upload time (two letters), never the IP. NULL
-- for older uploads, imports, and when Cloudflare didn't say (`XX`, `T1`).
-- `name_script`: the main script of the name and tags, written by the API on every write of
-- either (`cyex_tv_shared::review_hints::NameScript::of`).
ALTER TABLE emotes
    ADD COLUMN upload_country text CHECK (upload_country ~ '^[A-Z]{2}$'),
    ADD COLUMN name_script text NOT NULL DEFAULT 'latin' CHECK (name_script IN
        ('latin', 'cyrillic', 'arabic', 'hebrew', 'greek', 'chinese', 'japanese', 'korean',
         'thai', 'devanagari', 'other'));

-- The queue filters within one state; country and script narrow it further.
CREATE INDEX emotes_pending_country ON emotes (upload_country) WHERE state = 'pending';
CREATE INDEX emotes_pending_script ON emotes (name_script) WHERE state = 'pending';

-- Existing emotes with any non-ASCII text in the name or a tag get their script once, here, by
-- the same Unicode blocks the API uses (letters of scripts not listed stay 'latin'; the next
-- rename or retag writes the API's answer). Plain ASCII emotes are 'latin' already.
CREATE FUNCTION review_hints_backfill_script(t text) RETURNS text
LANGUAGE sql IMMUTABLE AS $$
    WITH n AS (
        SELECT
            length(regexp_replace(t, '[^\u0400-\u052F\u1C80-\u1C8F\u2DE0-\u2DFF\uA640-\uA69F]', '', 'g')) AS cyrillic,
            length(regexp_replace(t, '[^\u0600-\u065F\u066E-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]', '', 'g')) AS arabic,
            length(regexp_replace(t, '[^\u05D0-\u05EA\uFB1D-\uFB4F]', '', 'g')) AS hebrew,
            length(regexp_replace(t, '[^\u0370-\u03FF\u1F00-\u1FFF]', '', 'g')) AS greek,
            length(regexp_replace(t, '[^\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF]', '', 'g')) AS han,
            length(regexp_replace(t, '[^\u3040-\u30FF\u31F0-\u31FF\uFF66-\uFF9F]', '', 'g')) AS kana,
            length(regexp_replace(t, '[^\u1100-\u11FF\u3130-\u318F\uA960-\uA97F\uAC00-\uD7FF\uFFA0-\uFFDC]', '', 'g')) AS hangul,
            length(regexp_replace(t, '[^\u0E01-\u0E30\u0E32-\u0E33\u0E40-\u0E46]', '', 'g')) AS thai,
            length(regexp_replace(t, '[^\u0904-\u0939\u093D\u0950\u0958-\u0961\u0971-\u097F]', '', 'g')) AS devanagari
    ), c AS (
        SELECT * FROM (VALUES
            (1, 'cyrillic', (SELECT cyrillic FROM n)),
            (2, 'arabic', (SELECT arabic FROM n)),
            (3, 'hebrew', (SELECT hebrew FROM n)),
            (4, 'greek', (SELECT greek FROM n)),
            (5, 'chinese', (SELECT CASE WHEN kana > 0 OR hangul > 0 THEN 0 ELSE han END FROM n)),
            (6, 'japanese', (SELECT kana + CASE WHEN kana > 0 THEN han ELSE 0 END FROM n)),
            (7, 'korean', (SELECT hangul + CASE WHEN kana = 0 AND hangul > 0 THEN han ELSE 0 END FROM n)),
            (8, 'thai', (SELECT thai FROM n)),
            (9, 'devanagari', (SELECT devanagari FROM n))
        ) AS v (pos, script, count)
    )
    SELECT coalesce(
        (SELECT script FROM c WHERE count > 0 ORDER BY count DESC, pos LIMIT 1),
        'latin')
$$;

UPDATE emotes e
SET name_script = review_hints_backfill_script(
        e.name || ' ' || coalesce((SELECT string_agg(t.tag, ' ') FROM emote_tags t
                                   WHERE t.emote_id = e.id), ''))
WHERE e.name ~ '[^\x01-\x7F]'
   OR EXISTS (SELECT 1 FROM emote_tags t WHERE t.emote_id = e.id AND t.tag ~ '[^\x01-\x7F]');

DROP FUNCTION review_hints_backfill_script(text);
