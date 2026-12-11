# 0060: Campaign triggers as JSON rules

- Status: accepted (owner request, 2026/12/07)
- Date: 2026/12/07
- Builds on: 0056 (campaigns), 0043 (emote import), 0010 (permissions)

## Context
A campaign's trigger (0056) is code: `emote_import` is a SQL query in the API, and a new trigger means a release. The owner wants to add, change and remove triggers without a redeploy, by pasting a JSON rule into the admin Campaigns page, written by hand or by the agent.

## Decision

### A rule
JSON, checked by the API against a versioned schema. Unknown keys, events, payload fields and operators, and values of the wrong type are refused, each with its path and reason (`when[0].op: "gte" doesn't apply to boolean field "animated"`). Nothing runs: no code, expressions or templates.

```json
{
  "version": 1,
  "id": "emote-import",
  "name": "Imported emotes",
  "event": "emotes.imported",
  "when": [{ "field": "imported_total", "op": "gte", "value": 1 }],
  "gives": { "campaigns_with_trigger": "emote_import" },
  "once_per_account": true,
  "starts_at": null,
  "ends_at": null,
  "enabled": true
}
```

- `version` (required, `1`). `id` (optional): 1 to 64 of `a-z 0-9 -`, starting with a letter or digit; importing a rule with a known id replaces it, without one a new id is made. `name` (required, 1 to 80 characters).
- `event` (required): one of the catalog below.
- `when` (default `[]`, always true): conditions that must all hold. A condition is `{ "field", "op", "value" }`; `{ "any": [...] }` and `{ "all": [...] }` group them (three levels deep, 20 conditions in all). Operators: `eq`, `ne`, `gt`, `gte`, `lt`, `lte` and `in` for whole numbers; `eq`, `ne`, `in` and `contains` (substring) for text; `eq` and `ne` for true/false. `in` takes a list of 1 to 50 values. A text field with a fixed set of values only takes those.
- `gives` (required), exactly one of: `campaign` (a campaign's id: that campaign's offer) or `campaigns_with_trigger` (`emote_import`: every campaign whose trigger is that, as campaigns made before this ADR are).
- `once_per_account` (default true): the rule fires once per account; off, it counts every time. Either way a campaign is still claimed once.
- `starts_at`, `ends_at` (RFC 3339 or null): the rule fires only inside this window. `enabled` (default false, as campaigns): off, it never fires.
- At most 16 KB. The API stores and shows the rule normalised (every key, in this order).

Ready-to-copy rules live in `docs/campaign-rules/`: `template.json` is the seeded rule, and `examples/` has one rule per event. The examples are off and name the placeholder campaign `PASTECAMPAIGNIDHERE0000000`; paste a real id (Copy ID on the campaign) before switching one on. A shared unit test keeps every file valid.

### Event catalog
Served by the `campaignRuleCatalog` query (events, fields, types, operators, fixed values, and a template per event). Each event is evaluated where it happens, in its transaction.

| Event | When | Payload |
|---|---|---|
| `emotes.imported` | One emote of an import of the account's own came in (in that emote's transaction). | `provider` (text: `7tv`, `bttv`, `ffz`), `imported_total` (the account's imported emotes, this one included), `imported_this_run` (this import's, this one included), `animated` (bool), `account_age_days` |
| `emotes.uploaded` | An emote was uploaded to the account, by itself or an editor (in the upload's transaction). | `uploads_total` (emotes ever uploaded to the account, not imported, deleted ones and this one included), `animated` (bool), `by_editor` (bool), `account_age_days` |
| `account.created` | A first sign-in made the account (right after it, in a transaction of its own). | `platform` (text: `twitch`, `kick`) |
| `account.linked` | Another platform's identity was linked to the account. | `platform` (text: `twitch`, `kick`), `identities_total` |
| `app.deck_signed_in` | The account completed app sign-in (ADR 0021) from cyex deck for the first time. Fires once per account (a marker on the account, so later sign-ins and a signed-out session never repeat it); runs after the token exchange has committed, in a transaction of its own, and is not replayed. | `account_age_days` |

Subscriptions have no single hook (purchase, gift, code, staff and campaign each give time), so there is no subscription event yet.

### Storage and evaluation
- `campaign_rules`: the rule as JSON plus its id, name, event, `enabled`, and what it gives (`gives_campaign` or `gives_trigger`), who made it and when. `campaign_rule_fires`: one row per rule and account (first and last fire, count). Migration `20270124000101_campaign_trigger_rules.sql`, with `..._validate.sql` for the widened campaign trigger check.
- When an event happens the API loads the event's enabled rules inside their window, builds the payload only if there is one, and records a fire for each rule whose conditions hold (once per account: insert or nothing; otherwise the count goes up). A rule whose stored JSON no longer reads is skipped with a warning.
- The emote events (`emotes.imported`, `emotes.uploaded`) run their rules in a savepoint of the import's or upload's transaction. The emote and its fires commit together. A rule that fails (a database error, say) is logged and its savepoint rolled back; the emote still comes in, without that fire.
- `account.created` and `account.linked` run after the sign-in has committed, in a short transaction of their own. If that fails it is logged and the event is not replayed: a rule on it misses that account.
- **Eligibility** for a campaign: a fire of a rule that gives it (by id, or by its trigger). Fires stay when a rule is turned off or its window ends (as imports made before a campaign started count for it, 0056). A rule can name a campaign that is gone or not made yet; it gives nothing until the campaign exists.
- A rule that has fired gave rewards, so it is fixed:
  - It can't be deleted (`rule_in_use`, "Turn it off instead"). Only a rule that never fired can be deleted.
  - Importing over it may change its name, conditions, window and once-per-account, but not its `event` or `gives` (`rule_in_use`, "Make a new rule for a different reward"). The dry run lists those as problems at `event` and `gives`, and its notes say so.
- Campaign triggers get `rules` (`CampaignTrigger.RULES`): a campaign that only rules naming it by id open. `emote_import` stays for the existing campaigns.

### The old trigger
The migration seeds the rule above (enabled) and backfills a fire for every account that ever imported an emote (at its first import), so every existing eligibility stays.

The old condition also stays as a fallback: a campaign with the trigger `emote_import` is open to every account with an imported emote, as well as to the fires of the rules that give it. The Triggered count is both, each account once. This covers:
- imports no rule saw, such as those handled by an API without rules during a rolling deploy;
- a backfill that was lost.

So switching the seeded rule off doesn't close `emote_import` campaigns: end the campaign for that, or make a `rules` campaign. A rule giving `emote_import` campaigns on another event adds accounts on top of the importers.

### Permission, API, audit
- `campaigns.manage`, as campaigns.
- Queries `campaignRules`, `campaignRuleCatalog`; mutations `importCampaignRule(json)` (create, or replace by id; a replaced rule keeps its fires), `deleteCampaignRule(id)`, `setCampaignRuleEnabled(id, enabled)`, `validateCampaignRule(json)` (a dry run: the errors, or the normalised rule; it also says when the named campaign doesn't exist). Additive.
- Error codes `bad_rule` (400, the message lists each path and reason) and `rule_in_use` (400: deleting a rule that fired, or changing its event or reward).
- Audit: `campaign_rule.created`, `.updated`, `.deleted`, `.enabled`, `.disabled`, each with the rule's JSON.

### Website
The Campaigns page gets a Triggers section: each rule's name, event, gives, fires and last fire, an on/off switch, Edit, Copy JSON and Delete (confirmed; offered only for a rule that never fired). Import JSON opens a dialog with a monospace editor, live validation listing each path and reason, a Template button for the chosen event, and Save.

## Consequences
- New triggers on existing events need no release; a new event (a new hook point) still does.
- Firing costs one indexed read per event when no rule listens, and the payload queries only when one does.
