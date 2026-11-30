-- Restoring deleted emotes (owner request 2026/11/30). Additive.
--
-- `emote_deleted_members` keeps the set memberships a deleted emote left, so a restore within
-- 7 days can put it back where it was. A row goes with its set (a deleted set can't take it back)
-- and with its emote; a restore removes the rows it read.
CREATE TABLE emote_deleted_members (
    emote_id   uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    set_id     uuid NOT NULL REFERENCES emote_sets (id) ON DELETE CASCADE,
    name       text NOT NULL,
    zero_width boolean NOT NULL DEFAULT false,
    added_by   uuid REFERENCES accounts (id) ON DELETE SET NULL,
    added_at   timestamptz NOT NULL,
    PRIMARY KEY (emote_id, set_id)
);

-- emotes.restore: the built-in Admin role, and every role that allows deleting anyone's emote
-- or taking one down. A role that denies one of those is left alone.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT r.id, 'emotes.restore', 'allow' FROM roles r WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (role_id, permission, effect)
SELECT DISTINCT role_id, 'emotes.restore', 'allow' FROM role_permissions
WHERE permission IN ('emotes.delete_any', 'emotes.takedown') AND effect = 'allow'
ON CONFLICT DO NOTHING;

-- emotes.view_deleted also goes to roles that allow taking emotes down (owner answer, 2026/11/30).
INSERT INTO role_permissions (role_id, permission, effect)
SELECT DISTINCT role_id, 'emotes.view_deleted', 'allow' FROM role_permissions
WHERE permission = 'emotes.takedown' AND effect = 'allow'
ON CONFLICT DO NOTHING;
