-- Seasonal emotes, phase 1 (ADR 0063): the seasons staff curate, families of copies of one emote,
-- links saying "emote V is the <season> version of this family", their own review, and reports on
-- them. Additive: new tables, seeded rows and permission rows only.

-- The seasons. `default_start` and `default_end` are month * 100 + day (1201 is December 1), both
-- days included; an end before the start wraps over the new year. A moving season (Easter, Lunar
-- New Year) has no default: staff enter each year's dates in `season_years`.
CREATE TABLE seasons (
    id            uuid PRIMARY KEY,
    key           text NOT NULL CHECK (key ~ '^[a-z][a-z0-9_]{1,31}$'),
    name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 50),
    default_start smallint CHECK (default_start / 100 BETWEEN 1 AND 12 AND default_start % 100 BETWEEN 1 AND 31),
    default_end   smallint CHECK (default_end / 100 BETWEEN 1 AND 12 AND default_end % 100 BETWEEN 1 AND 31),
    created_by    uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    -- Retired seasons take no new links; their links stay.
    retired_at    timestamptz,
    CONSTRAINT seasons_default_both CHECK ((default_start IS NULL) = (default_end IS NULL))
);

CREATE UNIQUE INDEX seasons_key ON seasons (key);
CREATE UNIQUE INDEX seasons_name ON seasons (lower(name));

-- One year's dates of a season (the year its window starts in), for moving seasons, or to shift a
-- fixed one for a year.
CREATE TABLE season_years (
    season_id uuid NOT NULL REFERENCES seasons (id) ON DELETE CASCADE,
    year      integer NOT NULL CHECK (year BETWEEN 2000 AND 2200),
    starts_on date NOT NULL,
    ends_on   date NOT NULL,
    set_by    uuid REFERENCES accounts (id) ON DELETE SET NULL,
    set_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (season_id, year),
    CONSTRAINT season_years_order CHECK (ends_on >= starts_on AND ends_on - starts_on <= 92),
    CONSTRAINT season_years_starts_in_year CHECK (extract(year FROM starts_on) = year)
);

-- Copies of one emote (near-identical uploads), grouped by moderators. A link points at the
-- family, so every copy shows the versions.
CREATE TABLE emote_families (
    id         uuid PRIMARY KEY,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- An emote is in at most one family.
CREATE TABLE emote_family_members (
    family_id uuid NOT NULL REFERENCES emote_families (id) ON DELETE CASCADE,
    emote_id  uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    added_by  uuid REFERENCES accounts (id) ON DELETE SET NULL,
    added_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (family_id, emote_id)
);

CREATE UNIQUE INDEX emote_family_members_emote ON emote_family_members (emote_id);

-- "Emote `version_emote_id` is the `season_id` version of family `family_id`". `original_emote_id`
-- is the family member it was suggested for. The link is locked to `file_sha256`, the version's
-- file when it was made: it is served only while the version's file still has that hash.
-- `similarity` is 0 to 100 from the dHash distance to the closest family member (NULL: no hash
-- to compare). A low or missing score needs two different moderators: `first_reviewer_id` holds
-- the first approval until the second one (`second_reviewer_id`) decides it. A report sets
-- `pulled_at`: the link isn't served until a moderator keeps or rejects it.
CREATE TABLE seasonal_links (
    id                 uuid PRIMARY KEY,
    version_emote_id   uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    family_id          uuid NOT NULL REFERENCES emote_families (id),
    original_emote_id  uuid NOT NULL REFERENCES emotes (id) ON DELETE CASCADE,
    season_id          uuid NOT NULL REFERENCES seasons (id),
    state              text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'approved', 'rejected')),
    file_sha256        bytea NOT NULL CHECK (length(file_sha256) = 32),
    similarity         smallint CHECK (similarity BETWEEN 0 AND 100),
    source             text NOT NULL CHECK (source IN ('upload', 'suggestion')),
    created_by         uuid REFERENCES accounts (id) ON DELETE SET NULL,
    first_reviewer_id  uuid REFERENCES accounts (id) ON DELETE SET NULL,
    first_reviewed_at  timestamptz,
    second_reviewer_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    -- Who approved (the last approval) or rejected it, and when.
    decided_by         uuid REFERENCES accounts (id) ON DELETE SET NULL,
    decided_at         timestamptz,
    reason             text CHECK (char_length(reason) BETWEEN 1 AND 500),
    pulled_at          timestamptz,
    -- When it last entered the queue (made, or sent back by a change).
    queued_at          timestamptz NOT NULL DEFAULT now(),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT seasonal_links_not_self CHECK (version_emote_id <> original_emote_id),
    -- Never one moderator twice (the columns may only go NULL when an account is erased).
    CONSTRAINT seasonal_links_two_moderators CHECK (second_reviewer_id IS DISTINCT FROM first_reviewer_id
        OR second_reviewer_id IS NULL),
    CONSTRAINT seasonal_links_first_review CHECK (first_reviewer_id IS NULL OR first_reviewed_at IS NOT NULL),
    CONSTRAINT seasonal_links_approved_reviewed CHECK (state <> 'approved' OR first_reviewed_at IS NOT NULL),
    CONSTRAINT seasonal_links_decided CHECK ((state = 'pending') = (decided_at IS NULL)),
    CONSTRAINT seasonal_links_pending_unreviewed CHECK (state <> 'pending' OR second_reviewer_id IS NULL)
);

-- One live (pending or approved) link per version and season.
CREATE UNIQUE INDEX seasonal_links_live ON seasonal_links (version_emote_id, season_id) WHERE state <> 'rejected';
-- The review queue, oldest first.
CREATE INDEX seasonal_links_queue ON seasonal_links (queued_at, id) WHERE state = 'pending';
-- The "Reported" section.
CREATE INDEX seasonal_links_pulled ON seasonal_links (pulled_at, id) WHERE pulled_at IS NOT NULL AND state <> 'rejected';
-- An emote page: the versions of its family, and what a version is a version of.
CREATE INDEX seasonal_links_family ON seasonal_links (family_id, season_id) WHERE state = 'approved';
CREATE INDEX seasonal_links_version ON seasonal_links (version_emote_id);
CREATE INDEX seasonal_links_original ON seasonal_links (original_emote_id);
CREATE INDEX seasonal_links_season ON seasonal_links (season_id);
-- The per-creator caps (pending links, links a day).
CREATE INDEX seasonal_links_creator ON seasonal_links (created_by, created_at) WHERE created_by IS NOT NULL;
-- Decided links, newest first.
CREATE INDEX seasonal_links_decided ON seasonal_links (decided_at DESC, id) WHERE decided_at IS NOT NULL;

-- Reports on a link. Kept apart from `reports` so `/admin/reports` and takedowns don't change;
-- they are worked through in the Seasonal review tab.
CREATE TABLE seasonal_link_reports (
    id          uuid PRIMARY KEY,
    link_id     uuid NOT NULL REFERENCES seasonal_links (id) ON DELETE CASCADE,
    reporter_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    reason      text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    state       text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'kept', 'rejected')),
    resolved_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz,
    CONSTRAINT seasonal_link_reports_resolved CHECK ((state = 'open') = (resolved_at IS NULL))
);

-- One open report per link and reporter.
CREATE UNIQUE INDEX seasonal_link_reports_one_open ON seasonal_link_reports (link_id, reporter_id) WHERE state = 'open';
CREATE INDEX seasonal_link_reports_link ON seasonal_link_reports (link_id, created_at);
-- The hourly report cap, shared with emote and picture reports.
CREATE INDEX seasonal_link_reports_reporter ON seasonal_link_reports (reporter_id, created_at);

-- The seasons to start with. Easter and Lunar New Year move: staff enter each year's dates.
INSERT INTO seasons (id, key, name, default_start, default_end)
SELECT gen_random_uuid(), s.key, s.name, s.default_start, s.default_end
  FROM (VALUES ('christmas', 'Christmas', 1201::smallint, 1226::smallint),
               ('halloween', 'Halloween', 1017::smallint, 1101::smallint),
               ('pride', 'Pride', 601::smallint, 630::smallint),
               ('easter', 'Easter', NULL::smallint, NULL::smallint),
               ('lunar_new_year', 'Lunar New Year', NULL::smallint, NULL::smallint)
       ) AS s (key, name, default_start, default_end)
ON CONFLICT DO NOTHING;

-- Permissions (crates/shared/src/permissions.rs):
-- - seasonal.review: approving and rejecting links, families. Every role that names emotes.review
--   gets it, saying what it says about emotes.review (allow or deny).
-- - seasons.manage: the season list and its dates. The built-in Admin role gets both.
INSERT INTO role_permissions (role_id, permission, effect)
SELECT rp.role_id, 'seasonal.review', rp.effect
  FROM role_permissions rp
 WHERE rp.permission = 'emotes.review'
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (role_id, permission)
SELECT r.id, p
  FROM roles r CROSS JOIN (VALUES ('seasons.manage'), ('seasonal.review')) AS t (p)
 WHERE r.system = 'admin'
ON CONFLICT DO NOTHING;
