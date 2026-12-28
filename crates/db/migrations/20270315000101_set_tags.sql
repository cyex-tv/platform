-- Tags on emote sets (ADR 0107): up to 10 per set, cleaned like emote tags by the API.
-- Additive: a constant default, so no table rewrite; older binaries never read the column.
ALTER TABLE emote_sets ADD COLUMN tags text[] NOT NULL DEFAULT '{}';
