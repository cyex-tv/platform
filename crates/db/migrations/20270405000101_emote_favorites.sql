-- Favorite emotes on the account (ADR 0122). Private: only the account itself reads or changes
-- them, and nothing public joins them. A key is `provider:id`, as the browser extension writes it;
-- no name or picture is kept. Additive: two new tables.
--
-- The api checks the 1.000 favorites an account may have under a lock on the account row. Erasing
-- an account removes its rows (`privacy::erase_account`), since the account row itself stays.
CREATE TABLE emote_favorites (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    key        text COLLATE "C" NOT NULL,
    added_at   timestamptz NOT NULL DEFAULT now(),
    -- The order they were added in.
    seq        bigint GENERATED ALWAYS AS IDENTITY,
    PRIMARY KEY (account_id, key),
    -- A cyex.tv ID is a Snowflake: digits within bigint, no leading zeros.
    CONSTRAINT emote_favorites_key CHECK (
        key ~ '^(7tv|bttv|ffz|twitch|kick):[A-Za-z0-9_-]{1,64}$'
        OR (key ~ '^cyextv:(0|[1-9][0-9]{0,18})$'
            AND (char_length(key) < 26 OR key <= 'cyextv:9223372036854775807'))
    )
);

-- Who has a cyex.tv emote among their favorites: read when it is merged into another (ADR 0040).
CREATE INDEX emote_favorites_cyextv ON emote_favorites (key) WHERE key LIKE 'cyextv:%';

-- Grows with every change to what an account's list shows and never goes down, so a client can
-- tell whether its copy is current without reading the list. No row: never changed (0).
CREATE TABLE emote_favorite_versions (
    account_id uuid PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    version    bigint NOT NULL CHECK (version > 0)
);
