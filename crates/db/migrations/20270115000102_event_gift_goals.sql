-- Event gift goals (ADR 0053): staff pick badges and paints an account unlocks by gifting a
-- number of subscription months during an event's window (a 1-year gift counts as 12).

CREATE TABLE event_gift_goals (
    id            uuid PRIMARY KEY,
    event_id      uuid NOT NULL REFERENCES events (id) ON DELETE CASCADE,
    -- Months of paid gifts to reach it (a year gift is 12).
    gifts_needed  integer NOT NULL CHECK (gifts_needed BETWEEN 1 AND 1000),
    -- Gifts paid in [counts_from, counts_until) count.
    counts_from   timestamptz NOT NULL,
    counts_until  timestamptz NOT NULL,
    note          text CHECK (note IS NULL OR char_length(note) <= 200),
    created_by    uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (counts_until > counts_from),
    CONSTRAINT event_gift_goals_step UNIQUE (event_id, gifts_needed)
);

-- A cosmetic is in at most one goal, so taking a goal's cosmetics back never touches another's.
CREATE TABLE event_gift_goal_items (
    goal_id  uuid NOT NULL REFERENCES event_gift_goals (id) ON DELETE CASCADE,
    badge_id uuid UNIQUE REFERENCES badges (id) ON DELETE CASCADE,
    paint_id uuid UNIQUE REFERENCES paints (id) ON DELETE CASCADE,
    added_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((badge_id IS NULL) <> (paint_id IS NULL))
);
CREATE INDEX event_gift_goal_items_goal ON event_gift_goal_items (goal_id);

-- Which accounts a goal gave its cosmetics to. A row stays after a refund with `revoked_at` set.
CREATE TABLE event_gift_goal_grants (
    goal_id    uuid NOT NULL REFERENCES event_gift_goals (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    given_at   timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    PRIMARY KEY (goal_id, account_id)
);
CREATE INDEX event_gift_goal_grants_account ON event_gift_goal_grants (account_id);

-- A new entitlement source. Added NOT VALID so the swap holds the table lock only briefly;
-- 20270115000104 validates the existing rows in its own transaction.
ALTER TABLE badge_entitlements
    DROP CONSTRAINT badge_entitlements_source_check,
    ADD CONSTRAINT badge_entitlements_source_check
        CHECK (source IN ('grant', 'purchase', 'event', 'code', 'subscriber', 'gift_goal')) NOT VALID;
ALTER TABLE paint_entitlements
    DROP CONSTRAINT paint_entitlements_source_check,
    ADD CONSTRAINT paint_entitlements_source_check
        CHECK (source IN ('grant', 'purchase', 'event', 'code', 'subscriber', 'gift_goal')) NOT VALID;
