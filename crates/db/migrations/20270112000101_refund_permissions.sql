-- Refunds get permissions of their own (ADR 0010, amendment 2027/01/12; ADR 0049). Owner rule:
-- every payment-related staff ability is switched on or off by itself in the role editor.
-- Additive: rows only.
--
-- - shop.refund: refund a one-time order (was part of shop.orders, which now only sees orders).
-- - subscriptions.refund: refund a subscription payment (new).
--
-- Every role that names shop.orders gets both, saying what it says about shop.orders (allow or
-- deny), so nobody gains or loses anything today. Running it again adds nothing.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT rp.role_id, t.new, rp.effect
  FROM role_permissions rp
 CROSS JOIN (VALUES ('shop.refund'), ('subscriptions.refund')) AS t (new)
 WHERE rp.permission = 'shop.orders'
ON CONFLICT DO NOTHING;
