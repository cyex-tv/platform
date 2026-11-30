-- A permission: `emotes.view_deleted`, see deleted emotes (their page, and in search when asked
-- for). Additive. The built-in Admin role gets it, and so does every role that already allows
-- reviewing emotes (`emotes.review` or `emotes.review_personal`) or deleting anyone's
-- (`emotes.delete_any`). A role that denies one of those is left alone. Running it twice changes
-- nothing.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT r.id, 'emotes.view_deleted', 'allow' FROM roles r WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (role_id, permission, effect)
SELECT DISTINCT role_id, 'emotes.view_deleted', 'allow' FROM role_permissions
WHERE permission IN ('emotes.review', 'emotes.review_personal', 'emotes.delete_any')
  AND effect = 'allow'
ON CONFLICT DO NOTHING;
