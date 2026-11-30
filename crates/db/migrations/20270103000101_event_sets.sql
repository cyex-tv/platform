-- Event sets (ADR 0044) and switchable global sets (ADR 0045). Additive for every client: a new
-- set kind, new tables, and one nullable column on each entitlement table.

-- A set kind `event`: no owner, like a global set, always listed. The old checks are found by
-- what they say, since the first migration left them unnamed.
DO $$
DECLARE c record;
BEGIN
    FOR c IN
        SELECT conname FROM pg_constraint
        WHERE conrelid = 'emote_sets'::regclass AND contype = 'c'
          AND (pg_get_constraintdef(oid) LIKE '%''channel''%'
               OR pg_get_constraintdef(oid) LIKE '%owner_account_id IS NULL%')
    LOOP
        EXECUTE format('ALTER TABLE emote_sets DROP CONSTRAINT %I', c.conname);
    END LOOP;
END $$;

ALTER TABLE emote_sets
    ADD CONSTRAINT emote_sets_kind_check CHECK (kind IN ('channel', 'personal', 'global', 'event')),
    ADD CONSTRAINT emote_sets_owner_check CHECK ((kind IN ('global', 'event')) = (owner_account_id IS NULL)),
    ADD CONSTRAINT emote_sets_event_listed CHECK (kind <> 'event' OR visibility = 'listed');

-- Several global sets (seasonal versions); exactly one is active, named here (ADR 0045).
DROP INDEX emote_sets_one_global;

CREATE TABLE global_set_state (
    -- One row.
    id               boolean PRIMARY KEY DEFAULT true CHECK (id),
    active_set_id    uuid NOT NULL REFERENCES emote_sets (id),
    -- A switch at `scheduled_at`, and optionally back to `revert_set_id` at `revert_at`.
    scheduled_set_id uuid REFERENCES emote_sets (id),
    scheduled_at     timestamptz,
    revert_set_id    uuid REFERENCES emote_sets (id),
    revert_at        timestamptz,
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CHECK ((scheduled_set_id IS NULL) = (scheduled_at IS NULL)),
    CHECK ((revert_set_id IS NULL) = (revert_at IS NULL)),
    -- Once the switch happened the schedule is cleared and only the way back stays.
    CHECK (revert_at IS NULL OR scheduled_at IS NULL OR revert_at > scheduled_at)
);

INSERT INTO global_set_state (active_set_id)
SELECT id FROM emote_sets WHERE kind = 'global' ORDER BY id LIMIT 1;

-- Events: staff campaigns that give one event set and optionally badges and paints.
CREATE TABLE events (
    id              uuid PRIMARY KEY,
    slug            text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9]([a-z0-9-]{0,46}[a-z0-9])?$'),
    title           text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 64),
    description     text NOT NULL DEFAULT '' CHECK (char_length(description) <= 1000),
    banner_image_id uuid REFERENCES cosmetic_images (id) ON DELETE SET NULL,
    set_id          uuid NOT NULL UNIQUE REFERENCES emote_sets (id) ON DELETE CASCADE,
    state           text NOT NULL DEFAULT 'draft' CHECK (state IN ('draft', 'live', 'ended')),
    claim_from      timestamptz,
    claim_until     timestamptz,
    claim_role_id   uuid REFERENCES roles (id) ON DELETE SET NULL,
    created_by      uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CHECK (claim_from IS NULL OR claim_until IS NULL OR claim_until > claim_from)
);

CREATE TABLE event_cosmetics (
    event_id uuid NOT NULL REFERENCES events (id) ON DELETE CASCADE,
    badge_id uuid REFERENCES badges (id) ON DELETE CASCADE,
    paint_id uuid REFERENCES paints (id) ON DELETE CASCADE,
    CHECK ((badge_id IS NULL) <> (paint_id IS NULL))
);
CREATE UNIQUE INDEX event_cosmetics_badge ON event_cosmetics (event_id, badge_id) WHERE badge_id IS NOT NULL;
CREATE UNIQUE INDEX event_cosmetics_paint ON event_cosmetics (event_id, paint_id) WHERE paint_id IS NOT NULL;

-- Who holds which event set. Any number per account; all of them show in chat.
CREATE TABLE event_set_holders (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    set_id     uuid NOT NULL REFERENCES emote_sets (id) ON DELETE CASCADE,
    source     text NOT NULL CHECK (source IN ('grant', 'list', 'code', 'claim')),
    -- The code batch for `code`.
    source_ref uuid,
    reason     text CHECK (char_length(reason) <= 200),
    granted_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    granted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, set_id)
);
CREATE INDEX event_set_holders_set ON event_set_holders (set_id, granted_at DESC);

-- Code batches can give event sets too.
CREATE TABLE code_batch_events (
    batch_id uuid NOT NULL REFERENCES code_batches (id) ON DELETE CASCADE,
    event_id uuid NOT NULL REFERENCES events (id) ON DELETE CASCADE,
    PRIMARY KEY (batch_id, event_id)
);

-- Badges and paints an event gave say which event.
ALTER TABLE badge_entitlements ADD COLUMN event_id uuid REFERENCES events (id) ON DELETE SET NULL;
ALTER TABLE paint_entitlements ADD COLUMN event_id uuid REFERENCES events (id) ON DELETE SET NULL;

-- The new permissions go to every role allowing the matching cosmetics one (a deny isn't copied).
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'events.manage' FROM role_permissions WHERE permission = 'cosmetics.manage' AND effect = 'allow'
ON CONFLICT DO NOTHING;
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'events.grant' FROM role_permissions WHERE permission = 'cosmetics.grant' AND effect = 'allow'
ON CONFLICT DO NOTHING;
-- Each staff ability is its own permission, toggled per role: editing a held event set goes with
-- managing events, revoking with granting, and switching the active global set with editing it.
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'events.edit_held' FROM role_permissions WHERE permission = 'cosmetics.manage' AND effect = 'allow'
ON CONFLICT DO NOTHING;
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'events.revoke' FROM role_permissions WHERE permission = 'cosmetics.grant' AND effect = 'allow'
ON CONFLICT DO NOTHING;
INSERT INTO role_permissions (role_id, permission)
SELECT role_id, 'global_set.switch' FROM role_permissions WHERE permission = 'global_set.edit' AND effect = 'allow'
ON CONFLICT DO NOTHING;
