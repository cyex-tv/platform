-- Which of an emote's flags staff set: that it is private, and whether it is zero-width. Its owner
-- and their editors can't take those back, only staff can (ADR 0024). Additive.
ALTER TABLE emotes
    ADD COLUMN staff_private boolean NOT NULL DEFAULT false,
    ADD COLUMN staff_zero_width boolean NOT NULL DEFAULT false;
