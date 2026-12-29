-- codes.delete (crates/shared/src/permissions.rs, ADR 0107): delete a revoked batch of codes. The
-- built-in Admin role gets it; the owners add it to other roles.
INSERT INTO role_permissions (role_id, permission)
SELECT r.id, 'codes.delete' FROM roles r WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
