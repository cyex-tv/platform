-- Seven broad staff permissions get finer ones (ADR 0010, amendment 2026/12/04). Additive: rows
-- only. The broad permission keeps working and still allows everything it allowed.
--
-- - codes.manage: codes.view, codes.create, codes.disable
-- - shop.manage: shop.items_view, shop.items_edit, shop.items_delete
-- - cosmetics.manage: cosmetics.delete
-- - users.notes: users.notes_view, users.notes_add, users.notes_delete
-- - events.manage: events.view, events.edit, events.delete, events.gift_goals
-- - sets.edit_any: sets.view_hidden, sets.edit_entries, sets.visibility, sets.capacity
-- - roles.manage: roles.limits, site.backfill
--
-- Every role that names a broad permission gets each finer one, saying what it says about the
-- broad one (allow or deny), so nobody gains or loses anything today. Running it again adds
-- nothing.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT rp.role_id, t.new, rp.effect
  FROM role_permissions rp
  JOIN (VALUES
        ('codes.manage', 'codes.view'),
        ('codes.manage', 'codes.create'),
        ('codes.manage', 'codes.disable'),
        ('shop.manage', 'shop.items_view'),
        ('shop.manage', 'shop.items_edit'),
        ('shop.manage', 'shop.items_delete'),
        ('cosmetics.manage', 'cosmetics.delete'),
        ('users.notes', 'users.notes_view'),
        ('users.notes', 'users.notes_add'),
        ('users.notes', 'users.notes_delete'),
        ('events.manage', 'events.view'),
        ('events.manage', 'events.edit'),
        ('events.manage', 'events.delete'),
        ('events.manage', 'events.gift_goals'),
        ('sets.edit_any', 'sets.view_hidden'),
        ('sets.edit_any', 'sets.edit_entries'),
        ('sets.edit_any', 'sets.visibility'),
        ('sets.edit_any', 'sets.capacity'),
        ('roles.manage', 'roles.limits'),
        ('roles.manage', 'site.backfill')
       ) AS t (old, new) ON rp.permission = t.old
ON CONFLICT DO NOTHING;
