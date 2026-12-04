-- no-transaction
-- One period per gift (ADR 0053): `subscriptions::grant_gift` relies on it (ON CONFLICT). Built
-- CONCURRENTLY, so the live periods table isn't locked for writes while it builds; one statement per file,
-- outside a transaction.
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS account_subscriptions_gift ON account_subscriptions (gift_id);
