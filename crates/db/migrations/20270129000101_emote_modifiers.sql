-- Emote modifiers (`KEKW+w`): which ones a channel's chat shows. `all` (default) shows every
-- modifier, `still` only the ones that don't move, `off` none. Additive: one column with a default.
ALTER TABLE channels
    ADD COLUMN modifiers text NOT NULL DEFAULT 'all'
        CONSTRAINT channels_modifiers_check CHECK (modifiers IN ('all', 'still', 'off'));
