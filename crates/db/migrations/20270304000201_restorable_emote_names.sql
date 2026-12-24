-- pg_restore runs with an empty search_path, so `emotes.name_initials` couldn't find
-- `emote_name_words` and a restored backup came back without the emotes table. Same function,
-- with the schema named; the stored values don't change.
CREATE OR REPLACE FUNCTION emote_name_initials(name text) RETURNS text
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT regexp_replace(public.emote_name_words(name), '([^ ])[^ ]*( |$)', '\1', 'g')
$$;
