-- Bug reports (ADR 0062): anyone signed in can report a bug from any page, staff with
-- `bugs.view` see them and `bugs.manage` assigns, prioritises and closes them. Additive: a new
-- table, new columns, a widened check and a replaced trigger function.
CREATE TABLE bug_reports (
    id          uuid PRIMARY KEY,
    reporter_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    summary     text NOT NULL CHECK (char_length(summary) BETWEEN 3 AND 120),
    details     text NOT NULL DEFAULT '' CHECK (char_length(details) <= 4000),
    -- The site-relative path and query the person was on.
    page        text NOT NULL DEFAULT '/' CHECK (char_length(page) BETWEEN 1 AND 500 AND left(page, 1) = '/'),
    -- One line the site builds: browser, window size, theme, input.
    client      text NOT NULL DEFAULT '' CHECK (char_length(client) <= 300),
    status      text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_progress', 'done', 'closed')),
    -- Empty until someone sets it.
    priority    text CHECK (priority IN ('low', 'medium', 'high', 'critical')),
    assignee_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    -- Set while the status is done or closed.
    done_at     timestamptz,
    CHECK ((status IN ('done', 'closed')) = (done_at IS NOT NULL))
);

-- The one-per-10-minutes check and an account's own reports.
CREATE INDEX bug_reports_reporter ON bug_reports (reporter_id, created_at DESC);
-- The queue, by status, newest first.
CREATE INDEX bug_reports_status ON bug_reports (status, created_at DESC);

-- A fourth hold: no bug reports. Like the others it may end (*_until; NULL: for good).
ALTER TABLE accounts
    ADD COLUMN bug_reports_blocked_at    timestamptz,
    ADD COLUMN bug_reports_blocked_until timestamptz;

-- It follows the person too (migrations identity_holds and timed_restrictions).
ALTER TABLE identity_holds
    ADD COLUMN bug_reports_blocked_at    timestamptz,
    ADD COLUMN bug_reports_blocked_until timestamptz;
ALTER TABLE identity_holds DROP CONSTRAINT identity_holds_some;
ALTER TABLE identity_holds ADD CONSTRAINT identity_holds_some
    CHECK (restricted_at IS NOT NULL OR blocked_at IS NOT NULL OR tickets_blocked_at IS NOT NULL
           OR bug_reports_blocked_at IS NOT NULL);

-- The restriction history takes the new kind.
ALTER TABLE account_restrictions DROP CONSTRAINT account_restrictions_kind_check;
ALTER TABLE account_restrictions ADD CONSTRAINT account_restrictions_kind_check
    CHECK (kind IN ('uploads', 'tickets', 'account', 'bug_reports'));

-- As in timed_restrictions, with the bug report hold kept as well.
CREATE OR REPLACE FUNCTION identities_hold_restricted() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO identity_holds (platform, platform_user_id, account_id,
                                restricted_at, restricted_until, blocked_at, blocked_until,
                                tickets_blocked_at, tickets_blocked_until,
                                bug_reports_blocked_at, bug_reports_blocked_until)
    SELECT OLD.platform, OLD.platform_user_id, a.id,
           r.at, r.until, b.at, b.until, t.at, t.until, g.at, g.until
      FROM accounts a,
           LATERAL (SELECT CASE WHEN a.restricted_until IS NULL OR a.restricted_until > now() THEN a.restricted_at END AS at,
                           CASE WHEN a.restricted_until > now() THEN a.restricted_until END AS until) r,
           LATERAL (SELECT CASE WHEN a.blocked_until IS NULL OR a.blocked_until > now() THEN a.blocked_at END AS at,
                           CASE WHEN a.blocked_until > now() THEN a.blocked_until END AS until) b,
           LATERAL (SELECT CASE WHEN a.tickets_blocked_until IS NULL OR a.tickets_blocked_until > now() THEN a.tickets_blocked_at END AS at,
                           CASE WHEN a.tickets_blocked_until > now() THEN a.tickets_blocked_until END AS until) t,
           LATERAL (SELECT CASE WHEN a.bug_reports_blocked_until IS NULL OR a.bug_reports_blocked_until > now() THEN a.bug_reports_blocked_at END AS at,
                           CASE WHEN a.bug_reports_blocked_until > now() THEN a.bug_reports_blocked_until END AS until) g
     WHERE a.id = OLD.account_id
       AND (r.at IS NOT NULL OR b.at IS NOT NULL OR t.at IS NOT NULL OR g.at IS NOT NULL)
    ON CONFLICT (platform, platform_user_id) DO UPDATE
       SET account_id = EXCLUDED.account_id,
           restricted_until = CASE
               WHEN EXCLUDED.restricted_at IS NULL THEN identity_holds.restricted_until
               WHEN identity_holds.restricted_at IS NULL THEN EXCLUDED.restricted_until
               WHEN identity_holds.restricted_until IS NULL OR EXCLUDED.restricted_until IS NULL THEN NULL
               ELSE greatest(identity_holds.restricted_until, EXCLUDED.restricted_until) END,
           restricted_at = coalesce(identity_holds.restricted_at, EXCLUDED.restricted_at),
           blocked_until = CASE
               WHEN EXCLUDED.blocked_at IS NULL THEN identity_holds.blocked_until
               WHEN identity_holds.blocked_at IS NULL THEN EXCLUDED.blocked_until
               WHEN identity_holds.blocked_until IS NULL OR EXCLUDED.blocked_until IS NULL THEN NULL
               ELSE greatest(identity_holds.blocked_until, EXCLUDED.blocked_until) END,
           blocked_at = coalesce(identity_holds.blocked_at, EXCLUDED.blocked_at),
           tickets_blocked_until = CASE
               WHEN EXCLUDED.tickets_blocked_at IS NULL THEN identity_holds.tickets_blocked_until
               WHEN identity_holds.tickets_blocked_at IS NULL THEN EXCLUDED.tickets_blocked_until
               WHEN identity_holds.tickets_blocked_until IS NULL OR EXCLUDED.tickets_blocked_until IS NULL THEN NULL
               ELSE greatest(identity_holds.tickets_blocked_until, EXCLUDED.tickets_blocked_until) END,
           tickets_blocked_at = coalesce(identity_holds.tickets_blocked_at, EXCLUDED.tickets_blocked_at),
           bug_reports_blocked_until = CASE
               WHEN EXCLUDED.bug_reports_blocked_at IS NULL THEN identity_holds.bug_reports_blocked_until
               WHEN identity_holds.bug_reports_blocked_at IS NULL THEN EXCLUDED.bug_reports_blocked_until
               WHEN identity_holds.bug_reports_blocked_until IS NULL OR EXCLUDED.bug_reports_blocked_until IS NULL THEN NULL
               ELSE greatest(identity_holds.bug_reports_blocked_until, EXCLUDED.bug_reports_blocked_until) END,
           bug_reports_blocked_at = coalesce(identity_holds.bug_reports_blocked_at, EXCLUDED.bug_reports_blocked_at),
           held_at = now();
    RETURN OLD;
END
$$;
