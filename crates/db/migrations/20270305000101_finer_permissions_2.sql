-- Finer permissions, part 2 (ADR 0010, amendment 2026/12/24). Additive: rows only. The broad
-- permission keeps working and still allows everything it allowed.
--
-- Every role that names a broad permission gets each finer one, saying what it says about the
-- broad one (allow or deny), so nobody gains or loses anything today. Running it again adds
-- nothing.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT rp.role_id, t.new, rp.effect
  FROM role_permissions rp
  JOIN (VALUES
        ('cosmetics.manage', 'cosmetics.badges'),
        ('cosmetics.manage', 'cosmetics.paints'),
        ('campaigns.manage', 'campaigns.view'),
        ('campaigns.manage', 'campaigns.edit'),
        ('campaigns.manage', 'campaigns.delete'),
        ('shop.manage', 'shop.status'),
        ('shop.orders', 'stats.money'),
        ('users.api_tokens', 'users.api_tokens_view'),
        ('users.api_tokens', 'users.api_tokens_create'),
        ('users.api_tokens', 'users.api_tokens_revoke'),
        ('sets.edit_any', 'sets.delete')
       ) AS t (old, new) ON rp.permission = t.old
ON CONFLICT DO NOTHING;

-- An everyday permission: everyone may register developer apps, as today, until a more senior
-- role denies it.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT id, 'apps.register', 'allow' FROM roles WHERE system = 'user'
ON CONFLICT DO NOTHING;
