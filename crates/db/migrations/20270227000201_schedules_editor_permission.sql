-- Set schedules get their own editor flag (ADR 0014, amendment 2026/12/22; owner, 2026/12/22).
-- Until now an editor with `channels` or `sets` could add and remove a channel's set schedules
-- (ADR 0065). From now on that is `schedules`, so every grant holding either gets `schedules`
-- written down: nobody loses what they could do. (Every `sets` grant already holds `channels`
-- since 20261215004101, unless it was granted later; both are covered.) Picking the active set by
-- hand, a scheduled or seasonal one too, stays with `sets` (and `channels`).
--
-- 1. The flag list allows `schedules`; up to 11 names (every grantable flag plus the retired
--    `emote_transfer`, which a few stored grants may still hold).
ALTER TABLE account_editors
    DROP CONSTRAINT account_editors_permissions_check,
    ADD CONSTRAINT account_editors_permissions_check CHECK (
        cardinality(permissions) BETWEEN 1 AND 11
        AND permissions <@ ARRAY[
            'emotes', 'sets', 'editors', 'profile', 'channels', 'schedules',
            'emote_upload', 'emote_manage', 'emote_transfer',
            'billing_payment', 'billing_subscription'
        ]::text[]
    );

-- 2. Additive, data only. Running it twice changes nothing.
UPDATE account_editors
SET permissions = array_append(permissions, 'schedules')
WHERE ('channels' = ANY (permissions) OR 'sets' = ANY (permissions))
  AND NOT ('schedules' = ANY (permissions));
