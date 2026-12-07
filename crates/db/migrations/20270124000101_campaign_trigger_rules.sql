-- Campaign triggers as JSON rules (ADR 0060). Additive: two new tables, a seeded rule with its
-- fires backfilled, and a wider check on campaigns.trigger (added NOT VALID; 20270124000102
-- validates it).

-- A campaign can be opened only by the rules that name it.
ALTER TABLE campaigns
    DROP CONSTRAINT campaigns_trigger_check,
    ADD CONSTRAINT campaigns_trigger_check CHECK (trigger IN ('emote_import', 'rules')) NOT VALID;

-- A rule: the checked, normalised JSON document, plus the columns events and campaigns look
-- rules up by. What it gives is exactly one of a campaign (no foreign key: a rule may name a
-- campaign made later, and gives nothing while it doesn't exist) or a campaign trigger.
CREATE TABLE campaign_rules (
    id             text PRIMARY KEY CHECK (id ~ '^[a-z0-9][a-z0-9-]{0,63}$'),
    name           text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    event          text NOT NULL,
    doc            jsonb NOT NULL,
    enabled        boolean NOT NULL DEFAULT false,
    gives_campaign uuid,
    gives_trigger  text CHECK (gives_trigger IS NULL OR gives_trigger IN ('emote_import')),
    created_by     uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    CHECK ((gives_campaign IS NULL) <> (gives_trigger IS NULL))
);
CREATE INDEX campaign_rules_event ON campaign_rules (event) WHERE enabled;
CREATE INDEX campaign_rules_campaign ON campaign_rules (gives_campaign);
CREATE INDEX campaign_rules_trigger ON campaign_rules (gives_trigger);

-- Each account a rule fired for: once per account, or counted every time.
CREATE TABLE campaign_rule_fires (
    rule_id        text NOT NULL REFERENCES campaign_rules (id) ON DELETE CASCADE,
    account_id     uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    first_fired_at timestamptz NOT NULL DEFAULT now(),
    last_fired_at  timestamptz NOT NULL DEFAULT now(),
    fired_count    integer NOT NULL DEFAULT 1 CHECK (fired_count >= 1),
    PRIMARY KEY (rule_id, account_id)
);
CREATE INDEX campaign_rule_fires_account ON campaign_rule_fires (account_id);

-- The trigger that was code until now, as a rule with the same behaviour: an account that
-- imported at least one emote of its own opens every campaign whose trigger is emote_import.
INSERT INTO campaign_rules (id, name, event, doc, enabled, gives_trigger)
VALUES ('emote-import', 'Imported emotes', 'emotes.imported',
        '{"version": 1, "id": "emote-import", "name": "Imported emotes",
          "event": "emotes.imported",
          "when": [{"field": "imported_total", "op": "gte", "value": 1}],
          "gives": {"campaigns_with_trigger": "emote_import"},
          "once_per_account": true, "starts_at": null, "ends_at": null, "enabled": true}'::jsonb,
        true, 'emote_import')
ON CONFLICT (id) DO NOTHING;

-- Everyone who imported before keeps what the old trigger gave them (at their first import).
INSERT INTO campaign_rule_fires (rule_id, account_id, first_fired_at, last_fired_at, fired_count)
SELECT 'emote-import', i.account_id, min(it.done_at), min(it.done_at), 1
  FROM emote_imports i
  JOIN emote_import_items it ON it.import_id = i.id
 WHERE it.outcome = 'imported'
 GROUP BY i.account_id
ON CONFLICT DO NOTHING;
