-- Subscriber rewards count the month someone is in (ADR 0061), not the months they finished:
-- subscribing starts month 1, so the 1 month step is given at once; 30 days in, month 2 starts
-- and the next run gives the 2 months step; and so on. A month is still 30 days of subscribed
-- time in total (ADR 0050).
-- With a running period: finished months + 1. Without one (lapsed, or a refund left only past
-- time): the months that time reached, a started one included (rounded up), so a lapse right at
-- the end of a month doesn't count the next one. No time and no period: 0.
-- `account_subscribed_months` stays as it was (the emote slots count from it).
CREATE FUNCTION account_reward_months(account uuid) RETURNS integer
    LANGUAGE sql STABLE AS $$
    SELECT CASE
             WHEN account_has_subscription($1) THEN (t.secs / 2592000)::integer + 1
             ELSE ((t.secs + 2591999) / 2592000)::integer
           END
      FROM (SELECT account_subscribed_seconds($1, now()) AS secs) t
$$;
