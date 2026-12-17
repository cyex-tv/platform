-- Announcement types (2027/02/17, ADR 0075). Additive: three columns on `announcements` and one table.
-- An announcement now has one or more types: `banner` (the line under the header, what every
-- announcement was until now), `popup` (a window when the site opens) and `inbox` (a broadcast
-- notification every account sees in its inbox). Rows made before this are banners.
--   title:   the heading of the pop-up and of the inbox item, 1 to 80 characters (required with
--            `popup` or `inbox`; checked by the API).
--   details: the longer text of the pop-up and the inbox item, up to 1000 characters, may have
--            line breaks. Empty: the one line (`body`) is used.
ALTER TABLE announcements
    ADD COLUMN types text[] NOT NULL DEFAULT ARRAY['banner']
        CHECK (types <@ ARRAY['banner', 'popup', 'inbox']::text[] AND cardinality(types) BETWEEN 1 AND 3),
    ADD COLUMN title text CHECK (title IS NULL OR char_length(title) BETWEEN 1 AND 80),
    ADD COLUMN details text CHECK (details IS NULL OR char_length(details) BETWEEN 1 AND 1000);

-- Which broadcast inbox items an account has read: one row per account that read one, never one
-- per account per announcement up front. Inboxes read the announcement itself (ADR 0075).
CREATE TABLE announcement_reads (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    announcement_id uuid NOT NULL REFERENCES announcements (id) ON DELETE CASCADE,
    read_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (account_id, announcement_id)
);
CREATE INDEX announcement_reads_announcement ON announcement_reads (announcement_id);
CREATE INDEX announcements_inbox ON announcements (created_at DESC)
    WHERE ended_at IS NULL AND 'inbox' = ANY (types);
