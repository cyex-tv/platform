-- no-transaction
-- One period per sale (ADR 0117): `subscriptions::grant_sale` relies on it (ON CONFLICT). Built
-- CONCURRENTLY, so the live periods table isn't locked for writes while it builds; one statement per file,
-- outside a transaction.
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS account_subscriptions_sale ON account_subscriptions (shop_sale_id);
