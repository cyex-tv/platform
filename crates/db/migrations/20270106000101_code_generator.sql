-- The code generator, subscription grants, the checkout gate and subscriber-only cosmetics
-- (ADR 0047). Additive: new columns with defaults that keep every existing batch, code and
-- redemption working as before, wider checks, and one new table.

-- Batches: a custom code or generated ones, how long the random part is, limits over the batch
-- and per account, a start, a staff note, days of subscription, and the checkout gate.
ALTER TABLE code_batches
    ADD COLUMN custom            boolean NOT NULL DEFAULT false,
    -- Random characters per generated code. Batches from before used 16.
    ADD COLUMN code_length       integer NOT NULL DEFAULT 16 CHECK (code_length BETWEEN 4 AND 32),
    -- Uses over every code of the batch. NULL: only the per-code limit.
    ADD COLUMN max_uses          integer CHECK (max_uses BETWEEN 1 AND 1000000),
    -- Codes of this batch one account may redeem. NULL: any number (one use per code).
    ADD COLUMN per_account_limit integer CHECK (per_account_limit BETWEEN 1 AND 1000),
    ADD COLUMN starts_at         timestamptz,
    ADD COLUMN note              text NOT NULL DEFAULT '' CHECK (char_length(note) <= 500),
    -- Days of subscription a code gives (granted or added after the current one).
    ADD COLUMN subscription_days integer CHECK (subscription_days BETWEEN 1 AND 3650),
    -- Redeeming goes through a Paddle checkout of this price first; the grant waits for it.
    ADD COLUMN requires_checkout boolean NOT NULL DEFAULT false,
    ADD COLUMN checkout_price_id text CHECK (checkout_price_id ~ '^pri_[a-z0-9]{1,64}$'),
    ADD CONSTRAINT code_batches_checkout_price
        CHECK (NOT requires_checkout OR checkout_price_id IS NOT NULL),
    ADD CONSTRAINT code_batches_window
        CHECK (starts_at IS NULL OR expires_at IS NULL OR expires_at > starts_at);

-- A custom code has no prefix of its own, and one code may be used up to a million times.
ALTER TABLE code_batches
    DROP CONSTRAINT code_batches_prefix_check,
    ADD CONSTRAINT code_batches_prefix_check CHECK (prefix ~ '^[A-Z0-9]{0,12}$'),
    DROP CONSTRAINT code_batches_uses_per_code_check,
    ADD CONSTRAINT code_batches_uses_per_code_check CHECK (uses_per_code BETWEEN 1 AND 1000000);

-- Codes: what staff see of one (a custom code in full, the last four characters of a generated
-- one, never enough to redeem it), and turning one code off.
ALTER TABLE redeem_codes
    ADD COLUMN hint        text NOT NULL DEFAULT '' CHECK (char_length(hint) <= 48),
    ADD COLUMN disabled_at timestamptz,
    ADD COLUMN disabled_by uuid REFERENCES accounts (id) ON DELETE SET NULL;

-- Redemptions: a checkout-gated code holds a use while its checkout is open (`pending` until
-- `held_until`); Paddle's completion makes it `done`. Every earlier row is done.
ALTER TABLE code_redemptions
    ADD COLUMN status                  text NOT NULL DEFAULT 'done'
                                           CHECK (status IN ('done', 'pending', 'canceled')),
    ADD COLUMN held_until              timestamptz,
    ADD COLUMN provider_transaction_id text UNIQUE,
    ADD COLUMN completed_at            timestamptz;
UPDATE code_redemptions SET completed_at = redeemed_at WHERE completed_at IS NULL;
CREATE INDEX code_redemptions_account ON code_redemptions (account_id);
CREATE INDEX code_redemptions_open ON code_redemptions (code_id) WHERE status = 'pending';

-- Subscriptions: periods of the subscriber plan. A grant that lands while one runs starts when
-- it ends. Only the code path writes them for now; a sold plan would add its own source.
CREATE TABLE account_subscriptions (
    id         uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    plan       text NOT NULL DEFAULT 'subscriber' CHECK (plan ~ '^[a-z_]{1,32}$'),
    source     text NOT NULL CHECK (source IN ('code', 'staff', 'purchase')),
    code_id    uuid REFERENCES redeem_codes (id) ON DELETE SET NULL,
    batch_id   uuid REFERENCES code_batches (id) ON DELETE SET NULL,
    starts_at  timestamptz NOT NULL,
    ends_at    timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    CHECK (ends_at > starts_at)
);
CREATE INDEX account_subscriptions_account ON account_subscriptions (account_id, ends_at DESC);

-- Whether an account has a running subscription period.
CREATE FUNCTION account_has_subscription(account uuid) RETURNS boolean
    LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT 1 FROM account_subscriptions s
        WHERE s.account_id = $1 AND s.revoked_at IS NULL
          AND s.starts_at <= now() AND s.ends_at > now()
    )
$$;

-- A subscriber is now also an account with a running subscription period, besides a holder of
-- a role with `personal_set_slots` (ADR 0038). The review queue order follows.
CREATE OR REPLACE FUNCTION account_is_subscriber(account uuid) RETURNS boolean
    LANGUAGE sql STABLE AS $$
    SELECT account_has_subscription($1) OR EXISTS (
        SELECT 1
        FROM account_roles ar
        JOIN roles r ON r.id = ar.role_id
        WHERE ar.account_id = $1
          AND (r.limits ->> 'personal_set_slots') ~ '^[0-9]{1,7}$'
          AND (r.limits ->> 'personal_set_slots')::integer BETWEEN 1 AND 1000000
    )
$$;

-- A running subscription gives the personal-set slots of the role called "Subscriber" (the
-- role ADR 0038 sets up), as if the account held it.
CREATE OR REPLACE FUNCTION personal_set_capacity(owner_id uuid, override_slots integer) RETURNS integer
    LANGUAGE sql STABLE AS $$
    SELECT COALESCE(override_slots, (
        SELECT max(v.n)
        FROM (
            SELECT CASE WHEN (r.limits ->> 'personal_set_slots') ~ '^[0-9]{1,7}$'
                        THEN (r.limits ->> 'personal_set_slots')::integer END AS n
            FROM account_roles ar
            JOIN roles r ON r.id = ar.role_id
            WHERE ar.account_id = owner_id
            UNION ALL
            SELECT CASE WHEN (r.limits ->> 'personal_set_slots') ~ '^[0-9]{1,7}$'
                        THEN (r.limits ->> 'personal_set_slots')::integer END
            FROM roles r
            WHERE lower(r.name) = 'subscriber' AND account_has_subscription(owner_id)
        ) v
        WHERE v.n BETWEEN 1 AND 1000000
    ), 3)
$$;

-- Subscriber-only cosmetics: anyone may own one, only a subscriber shows it.
ALTER TABLE badges ADD COLUMN requires_subscription boolean NOT NULL DEFAULT false;
ALTER TABLE paints ADD COLUMN requires_subscription boolean NOT NULL DEFAULT false;
