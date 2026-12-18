-- The paint generator's history, per account: the paints a staff member generated in the admin
-- paint studio, so they survive a reload, another browser and a redeploy. One row per account;
-- `entries` is the studio's own JSON list (newest first), checked and capped by the API.
CREATE TABLE paint_studio_history (
    account_id uuid PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    entries    jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(entries) = 'array'),
    updated_at timestamptz NOT NULL DEFAULT now()
);
