-- no-transaction
-- One main personal set per account (ADR 0120). Takes over from `emote_sets_one_personal`, which
-- the next migration drops, so at no time can an account get two. Built CONCURRENTLY: one
-- statement per file, outside a transaction.
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS emote_sets_one_main_personal ON emote_sets (owner_account_id) WHERE kind = 'personal' AND NOT is_extra;
