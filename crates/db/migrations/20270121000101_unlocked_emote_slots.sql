-- Unlocked emote slots (ADR 0057). A channel set holds 1.000 slots; the first subscribed moment
-- unlocks 1.050 and every whole month of subscribed time 50 more, up to 2.500. Unlocked slots are
-- kept for good: the stored number only goes up (a lapse or a refund never lowers it).
--
-- Additive: a new column with a constant default (no table rewrite), its check added NOT VALID
-- and validated by 20270121000102 in a transaction of its own.
ALTER TABLE accounts ADD COLUMN set_slots_unlocked integer NOT NULL DEFAULT 1000;
ALTER TABLE accounts ADD CONSTRAINT accounts_set_slots_unlocked_check
    CHECK (set_slots_unlocked BETWEEN 1000 AND 2500) NOT VALID;

-- What an account's subscribed time unlocks now: 1.000 before any period started (refunded ones
-- left out), else 1.000 + 50 for every whole month plus one, at most 2.500. The same rule in Rust:
-- `set_slots::unlocked`.
CREATE FUNCTION account_set_slots(account uuid) RETURNS integer
    LANGUAGE sql STABLE AS $$
    SELECT CASE
        WHEN EXISTS (SELECT 1 FROM account_subscriptions s
                      WHERE s.account_id = $1 AND s.revoked_at IS NULL AND s.starts_at <= now())
        THEN least(2500, 1000 + 50 * (account_subscribed_months($1) + 1))
        ELSE 1000
    END
$$;

-- Accounts with subscribed time get what it unlocked so far.
UPDATE accounts a
   SET set_slots_unlocked = account_set_slots(a.id)
 WHERE a.id IN (SELECT s.account_id FROM account_subscriptions s
                 WHERE s.revoked_at IS NULL AND s.starts_at <= now())
   AND account_set_slots(a.id) > a.set_slots_unlocked;

-- Their channel sets at the old default move up with them; sets set lower (or raised by staff)
-- keep their number.
UPDATE emote_sets e
   SET capacity = a.set_slots_unlocked, updated_at = now()
  FROM accounts a
 WHERE e.owner_account_id = a.id
   AND e.kind = 'channel'
   AND e.capacity = 1000
   AND a.set_slots_unlocked > 1000;
