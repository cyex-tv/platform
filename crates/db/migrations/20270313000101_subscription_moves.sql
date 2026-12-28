-- Moving a subscription to another payment provider (ADR 0105). Additive: one nullable column.
--
-- `moves_from` is the subscription a checkout takes over: it starts free and is first charged when
-- the time paid for there ends. Once it starts, the old row's status is `moved` (never live again,
-- whatever its provider says next). NULL: every other checkout. No foreign key: an erased account's
-- rows go together, and a row that names one that is gone moves nothing.
ALTER TABLE polar_subscriptions ADD COLUMN moves_from uuid;
