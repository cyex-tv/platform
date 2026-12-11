-- Discord as a sign-in connection (identity only). Additive: the identity, sign-in state, hold and
-- display-platform checks accept 'discord'. Channels stay Twitch and Kick: Discord has no channel,
-- so `channels.platform` keeps its check.
--
-- Each old check is found by what it lists (the platform names), not by its generated name, then
-- replaced by one that also allows 'discord'.

DO $$
DECLARE
    spec record;
    old  record;
BEGIN
    FOR spec IN
        SELECT * FROM (VALUES
            ('identities', 'platform'),
            ('oauth_states', 'platform'),
            ('identity_holds', 'platform'),
            ('accounts', 'display_platform')
        ) AS t (tbl, col)
    LOOP
        FOR old IN
            SELECT c.conname
              FROM pg_constraint c
             WHERE c.conrelid = format('public.%I', spec.tbl)::regclass
               AND c.contype = 'c'
               AND pg_get_constraintdef(c.oid) LIKE '%''twitch''%'
               AND pg_get_constraintdef(c.oid) LIKE '%' || spec.col || '%'
        LOOP
            EXECUTE format('ALTER TABLE %I DROP CONSTRAINT %I', spec.tbl, old.conname);
        END LOOP;
        EXECUTE format(
            'ALTER TABLE %I ADD CONSTRAINT %I CHECK (%I IN (''twitch'', ''kick'', ''discord''))',
            spec.tbl, spec.tbl || '_' || spec.col || '_check', spec.col);
    END LOOP;
END $$;
