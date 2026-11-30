-- Staff permissions of their own (ADR 0010, amendment 2026/11/30). Owner rule: every ability
-- for "admins and users with the proper perms" is a permission a role switches on or off by
-- itself, not a ride on a broader one. Additive: rows only.
--
-- Each new permission goes to every role that had the ability before, saying what that role
-- said: a role that allowed one of the old permissions allows the new one; a role that only
-- denied them denies it. So nobody gains or loses anything today.
--
-- - accounts.view_private (someone else's profile Overview and Editors, read-only): was users.view.
-- - cosmetics.grant_all (the "all cosmetics" flag): was cosmetics.grant.
-- - users.restriction_history (an account's restriction history): was users.view or any
--   restrict permission.
-- - users.karma (someone else's upload standing and its history): was users.view,
--   users.restrict or users.restrict_uploads.
-- - users.karma_reset (reset it): was users.restrict or users.restrict_uploads.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT DISTINCT ON (rp.role_id, t.new) rp.role_id, t.new, rp.effect
  FROM role_permissions rp
  JOIN (VALUES
        ('accounts.view_private', 'users.view'),
        ('cosmetics.grant_all', 'cosmetics.grant'),
        ('users.restriction_history', 'users.view'),
        ('users.restriction_history', 'users.restrict'),
        ('users.restriction_history', 'users.restrict_uploads'),
        ('users.restriction_history', 'users.restrict_tickets'),
        ('users.restriction_history', 'users.block'),
        ('users.karma', 'users.view'),
        ('users.karma', 'users.restrict'),
        ('users.karma', 'users.restrict_uploads'),
        ('users.karma_reset', 'users.restrict'),
        ('users.karma_reset', 'users.restrict_uploads')
       ) AS t (new, old) ON rp.permission = t.old
 ORDER BY rp.role_id, t.new, (rp.effect = 'allow') DESC
ON CONFLICT DO NOTHING;
