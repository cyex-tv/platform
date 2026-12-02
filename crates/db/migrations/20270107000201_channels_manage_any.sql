-- `channels.manage_any` (ADR 0048): pick any channel's active set among its owner's channel sets.
-- Additive: the built-in Admin role, which starts with every permission, gets it; no other role
-- changes.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'channels.manage_any' FROM roles r WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
