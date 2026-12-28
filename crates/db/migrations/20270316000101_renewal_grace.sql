-- Access lasts a day past the paid time when a renewal is due then (ADR 0104): Stripe takes the
-- payment about an hour after it ended. New periods get the day when they are given; this gives it
-- to the time that runs now. Data only.
--
-- For every account whose subscription renews, its last period gets the day when it ends about when
-- the renewal is due. As since 20270227000401, the end so far becomes `billing_ends_at`, which the
-- next period stacks from, so nobody gains time. Idempotent: a period that has the day is skipped.
WITH last AS (
    SELECT DISTINCT ON (s.account_id) s.id, s.account_id,
           coalesce(s.billing_ends_at, s.ends_at) AS paid_until
      FROM account_subscriptions s
     WHERE s.revoked_at IS NULL AND s.ends_at > now()
     ORDER BY s.account_id, coalesce(s.billing_ends_at, s.ends_at) DESC, s.id DESC
)
UPDATE account_subscriptions s
   SET billing_ends_at = last.paid_until,
       ends_at = last.paid_until + interval '24 hours'
  FROM last
 WHERE s.id = last.id
   AND s.ends_at < last.paid_until + interval '24 hours'
   AND EXISTS (SELECT 1 FROM polar_subscriptions p
                WHERE p.account_id = last.account_id
                  AND p.polar_subscription_id IS NOT NULL
                  AND p.status IN ('active', 'trialing')
                  AND NOT p.cancel_at_period_end
                  AND last.paid_until < p.current_period_end + interval '24 hours');
