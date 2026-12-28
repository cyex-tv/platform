-- Emote slot settings (ADR 0103): the numbers of unlocked emote slots (ADR 0057), changed at
-- runtime by staff with `slots.manage` instead of fixed in the code. One row; every default is the
-- value used before, so nothing changes until someone saves different numbers.
CREATE TABLE emote_slot_settings (
    id         boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- Slots every account's channel sets have.
    base       integer NOT NULL DEFAULT 1000 CHECK (base BETWEEN 100 AND 10000),
    -- What subscribing and every subscribed month add.
    step       integer NOT NULL DEFAULT 50 CHECK (step BETWEEN 1 AND 1000),
    -- The most subscribed time unlocks.
    most       integer NOT NULL DEFAULT 2500,
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    CHECK (most BETWEEN base AND 10000)
);
INSERT INTO emote_slot_settings DEFAULT VALUES;

-- What an account's subscribed time unlocks under these numbers: `base` before any period started
-- (refunded ones left out), else a step for starting and one for every whole month, at most
-- `most`. The same rule in Rust: `set_slots::Rules::unlocked`.
CREATE FUNCTION account_set_slots_by(account uuid, base integer, step integer, most integer)
RETURNS integer LANGUAGE sql STABLE AS $$
    SELECT CASE
        WHEN EXISTS (SELECT 1 FROM account_subscriptions s
                      WHERE s.account_id = $1 AND s.revoked_at IS NULL AND s.starts_at <= now())
        THEN least($4::bigint, $2 + $3::bigint * (account_subscribed_months($1) + 1))::integer
        ELSE $2
    END
$$;

CREATE OR REPLACE FUNCTION account_set_slots(account uuid) RETURNS integer
    LANGUAGE sql STABLE AS $$
    SELECT account_set_slots_by($1, r.base, r.step, r.most) FROM emote_slot_settings r WHERE r.id
$$;

-- A new account starts at the base of the moment.
CREATE FUNCTION emote_slots_base() RETURNS integer LANGUAGE sql STABLE AS $$
    SELECT coalesce((SELECT r.base FROM emote_slot_settings r WHERE r.id), 1000)
$$;
ALTER TABLE accounts ALTER COLUMN set_slots_unlocked SET DEFAULT emote_slots_base();

-- The stored number may go past the old 2.500 now. Validated by 20270311000102.
ALTER TABLE accounts DROP CONSTRAINT accounts_set_slots_unlocked_check;
ALTER TABLE accounts ADD CONSTRAINT accounts_set_slots_unlocked_check
    CHECK (set_slots_unlocked BETWEEN 100 AND 10000) NOT VALID;

-- slots.view and slots.manage (crates/shared/src/permissions.rs): the built-in Admin role gets them.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, p.permission
  FROM roles r CROSS JOIN (VALUES ('slots.view'), ('slots.manage')) AS p (permission)
 WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
