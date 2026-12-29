-- What the website calls a badge (ADR 0109). Apart from `badges`, so nothing that serves a badge to
-- chat clients picks it up. No row: the website shows the badge's own name.
CREATE TABLE badge_site_names (
    badge_id uuid PRIMARY KEY REFERENCES badges (id) ON DELETE CASCADE,
    name     text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 32)
);
