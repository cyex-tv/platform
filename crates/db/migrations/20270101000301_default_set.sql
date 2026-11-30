-- Each account's default set (the channel set made at sign-up, named after the account) is marked,
-- so it can't be deleted. Existing accounts: their oldest channel set. One default per account.
ALTER TABLE emote_sets ADD COLUMN is_default boolean NOT NULL DEFAULT false;

UPDATE emote_sets s SET is_default = true
FROM (
    SELECT DISTINCT ON (owner_account_id) id
    FROM emote_sets
    WHERE kind = 'channel' AND owner_account_id IS NOT NULL
    ORDER BY owner_account_id, created_at, id
) d
WHERE s.id = d.id;

CREATE UNIQUE INDEX emote_sets_one_default ON emote_sets (owner_account_id) WHERE is_default;
