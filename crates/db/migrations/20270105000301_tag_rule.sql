-- Tags follow the API's rule (crates/shared text::is_tag_char, moderation::MAX_TAG_LEN): letters,
-- digits and combining marks of any script, `-` and `_`, 1 to 32 characters, NFC and lower case.
-- The old check allowed only `[a-z0-9_]{1,30}`, so a tag the API accepted ("смех", "my-tag", a
-- 31-character one) failed the insert and the upload answered an internal error. The API checks
-- the characters; the database keeps a length and no-space guard.
ALTER TABLE emote_tags DROP CONSTRAINT emote_tags_tag_check;
ALTER TABLE emote_tags ADD CONSTRAINT emote_tags_tag_check
    CHECK (char_length(tag) BETWEEN 1 AND 32 AND tag !~ '[[:space:][:cntrl:]]');
