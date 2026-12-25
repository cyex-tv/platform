-- Name fonts (ADR 0094): the font a subscriber's username shows in. An ID from the list in
-- apps/api/src/cosmetics/fonts.rs; one that isn't there any more shows as none.
ALTER TABLE cosmetic_selections
    ADD COLUMN font_id text CHECK (font_id ~ '^[a-z0-9-]{1,32}$');
