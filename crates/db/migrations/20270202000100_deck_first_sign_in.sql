-- The first time an account completed app sign-in from cyex deck (ADR 0060, event
-- `app.deck_signed_in`). Claimed once with UPDATE ... WHERE NULL, so the event fires once per
-- account. Additive: one nullable column.
ALTER TABLE accounts ADD COLUMN deck_first_sign_in_at timestamptz;
