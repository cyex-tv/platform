-- When staff last gave an emote to another account. Its new owner didn't upload it, so campaign rules
-- don't count it as an upload of theirs (ADR 0060). Additive.
ALTER TABLE emotes ADD COLUMN transferred_at timestamptz;
