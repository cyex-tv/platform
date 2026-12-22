-- A paid month keeps the account subscribed at least 31 days from its start (owner,
-- 2026/12/22; ADR 0049, 0053). Additive: one nullable column, and the running months stretched.
--
-- `billing_ends_at` is where the period's paid (or gifted) time ends, the point the next
-- period stacks from. `ends_at` stays the end of the account's access and may run past it: the
-- extra day or days are grace that the next period overlaps, not time added to the chain, so a
-- renewing subscriber doesn't gain days month after month. NULL means the same as `ends_at`
-- (every period that has no grace: trials, codes, staff, campaigns, yearly and plan changes).
ALTER TABLE account_subscriptions ADD COLUMN billing_ends_at timestamptz;
ALTER TABLE account_subscriptions
    ADD CONSTRAINT account_subscriptions_billing_end_check
        CHECK (billing_ends_at IS NULL OR billing_ends_at <= ends_at) NOT VALID;

-- Running monthly periods get the rule now: a purchase of a subscription on the monthly plan
-- (27 to 31 days long, so a plan change's odd-length period is left alone), and a gifted month.
-- Their old end becomes the billing end, so whatever is stacked behind them stays where it is.
-- Idempotent: a period that has a billing end, or runs 31 days already, is skipped.
UPDATE account_subscriptions s
   SET billing_ends_at = s.ends_at,
       ends_at = s.starts_at + interval '31 days'
 WHERE s.revoked_at IS NULL
   AND s.billing_ends_at IS NULL
   AND s.ends_at > now()
   AND s.ends_at < s.starts_at + interval '31 days'
   AND (
       (s.source = 'purchase'
        AND s.ends_at - s.starts_at >= interval '27 days'
        AND EXISTS (SELECT 1 FROM polar_subscriptions p
                     WHERE p.polar_subscription_id = s.polar_subscription_id
                       AND p.plan = 'monthly'))
       OR (s.source = 'gift'
           AND EXISTS (SELECT 1 FROM subscription_gifts g
                        WHERE g.id = s.gift_id AND g.kind = 'month'))
   );
