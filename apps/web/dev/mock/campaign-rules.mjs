// Mock API: campaign trigger rules (ADR 0060). SAMPLE DATA ONLY: the seeded "emote-import" rule (as the
// migration makes it, with sample fire counts) and one that is off. The catalog and the checks mirror
// crates/shared/src/campaign_rules.rs closely enough to try the admin dialog: unknown keys, events,
// fields and operators, type mismatches and fixed values are refused with their path. Staff operations
// need the mock's admin account.
import { err } from './sets.mjs';

const iso = (ms) => new Date(ms).toISOString();
const DAY = 86_400_000;
const PLACEHOLDER = 'PASTE_CAMPAIGN_ID';
const KEYS = ['version', 'id', 'name', 'event', 'when', 'gives', 'once_per_account', 'starts_at', 'ends_at', 'enabled'];
const OPS = { INTEGER: ['eq', 'ne', 'gt', 'gte', 'lt', 'lte', 'in'], BOOLEAN: ['eq', 'ne'], TEXT: ['eq', 'ne', 'in', 'contains'] };
const ALL_OPS = ['eq', 'ne', 'gt', 'gte', 'lt', 'lte', 'in', 'contains'];
const f = (name, kind, description, values = []) => ({ name, kind, description, ops: OPS[kind], values });
const AGE = f('account_age_days', 'INTEGER', 'Whole days since the account was made.');
const PLATFORMS = ['twitch', 'kick'];

const EVENTS = [
  { name: 'emotes.imported', description: "One emote of an import of the account's own came in from 7TV, BTTV or FFZ.", fields: [
    f('provider', 'TEXT', 'Where it came from.', ['7tv', 'bttv', 'ffz']),
    f('imported_total', 'INTEGER', "The account's imported emotes so far, this one included (all imports)."),
    f('imported_this_run', 'INTEGER', 'Emotes this import brought in so far, this one included.'),
    f('animated', 'BOOLEAN', 'The emote is animated.'), AGE] },
  { name: 'emotes.uploaded', description: 'An emote was uploaded to the account, by itself or by an editor.', fields: [
    f('uploads_total', 'INTEGER', 'Emotes ever uploaded to the account (not imported), deleted ones and this one included.'),
    f('animated', 'BOOLEAN', 'The emote is animated.'), f('by_editor', 'BOOLEAN', 'An editor uploaded it for the account.'), AGE] },
  { name: 'account.created', description: 'A first sign-in made the account.', fields: [f('platform', 'TEXT', 'The platform it signed in with.', PLATFORMS)] },
  { name: 'account.linked', description: "Another platform's identity was linked to the account.", fields: [
    f('platform', 'TEXT', 'The platform linked.', PLATFORMS), f('identities_total', 'INTEGER', 'Identities the account has now, this one included.'),
    f('first_link', 'BOOLEAN', 'This login was never connected to cyex.tv before, on any account (ADR 0082).'),
    f('moved_identities', 'INTEGER', 'Logins of the account first connected to another account: moved over, or the account was deleted and made again.'), AGE] },
  { name: 'app.deck_signed_in', description: 'The account signed in from cyex deck for the first time (once per account).', fields: [AGE] },
];
const pretty = (o) => JSON.stringify(o, null, 2);
function template(e) {
  const first = e.fields[0];
  const value = first.kind === 'INTEGER' ? 1 : first.kind === 'BOOLEAN' ? true : first.values[0] ?? '';
  return pretty({ version: 1, name: 'New trigger', event: e.name, when: [{ field: first.name, op: first.kind === 'INTEGER' ? 'gte' : 'eq', value }],
    gives: { campaign: PLACEHOLDER }, once_per_account: true, starts_at: null, ends_at: null, enabled: false });
}
const CATALOG = { version: 1, events: EVENTS.map((e) => ({ ...e, template: template(e) })) };

const kindOf = (v) => v === null ? 'null' : Array.isArray(v) ? 'a list' : typeof v === 'boolean' ? 'true or false'
  : typeof v === 'number' ? (Number.isInteger(v) ? 'a whole number' : 'a number with a fraction') : typeof v === 'string' ? 'text' : 'an object';

/** The rule normalised, or its problems ({ path, message }). */
export function checkRule(text) {
  const problems = [];
  const bad = (path, message) => problems.push({ path, message });
  if (text.length > 16 * 1024) return { problems: [{ path: '', message: 'A rule is at most 16 KB of JSON.' }] };
  let doc;
  try {
    doc = JSON.parse(text);
  } catch (e) {
    return { problems: [{ path: '', message: `Not valid JSON: ${e.message}.` }] };
  }
  if (!doc || typeof doc !== 'object' || Array.isArray(doc)) return { problems: [{ path: '', message: `A rule is a JSON object, got ${kindOf(doc)}.` }] };
  for (const k of Object.keys(doc)) if (!KEYS.includes(k)) bad(k, `Unknown key; a rule has ${KEYS.join(', ')}.`);
  if (doc.version !== 1) bad('version', doc.version === undefined ? 'Missing: write "version": 1.' : `Only version 1 exists; got ${JSON.stringify(doc.version)}.`);
  if (doc.id != null && !(typeof doc.id === 'string' && /^[a-z0-9][a-z0-9-]{0,63}$/.test(doc.id))) bad('id', '1 to 64 of a-z, 0-9 and -, starting with a letter or digit.');
  const name = typeof doc.name === 'string' ? doc.name.trim() : '';
  if (!name || name.length > 80) bad('name', doc.name === undefined ? 'Missing.' : '1 to 80 characters, without hidden ones.');
  const event = EVENTS.find((e) => e.name === doc.event);
  if (!event) bad('event', doc.event === undefined ? 'Missing.' : `Unknown event "${doc.event}"; use one of ${EVENTS.map((e) => e.name).join(', ')}.`);
  let conditions = 0;
  const cond = (c, path, depth) => {
    if (!c || typeof c !== 'object' || Array.isArray(c)) return bad(path, `A condition is an object with field, op and value (or a group with any or all), got ${kindOf(c)}.`);
    for (const g of ['any', 'all']) if (g in c) {
      if (depth >= 3) return bad(path, 'Groups nest at most 3 levels deep.');
      if (!Array.isArray(c[g])) return bad(`${path}.${g}`, `Expected a list of conditions, got ${kindOf(c[g])}.`);
      if (!c[g].length) return bad(`${path}.${g}`, 'A group needs at least one condition.');
      return c[g].forEach((x, i) => cond(x, `${path}.${g}[${i}]`, depth + 1));
    }
    conditions += 1;
    for (const k of Object.keys(c)) if (!['field', 'op', 'value'].includes(k)) bad(`${path}.${k}`, 'Unknown key: a condition has field, op and value.');
    const spec = event?.fields.find((x) => x.name === c.field);
    if (event && !spec) bad(`${path}.field`, c.field === undefined ? 'Missing.' : `"${c.field}" isn't a field of ${event.name}; it has ${event.fields.map((x) => x.name).join(', ')}.`);
    if (!ALL_OPS.includes(c.op)) bad(`${path}.op`, c.op === undefined ? 'Missing.' : `Unknown operator "${c.op}"; use one of ${ALL_OPS.join(', ')}.`);
    else if (spec && !spec.ops.includes(c.op)) bad(`${path}.op`, `"${c.op}" doesn't apply to ${spec.kind.toLowerCase()} field "${spec.name}"; use ${spec.ops.join(', ')}.`);
    if (!('value' in c)) return bad(`${path}.value`, 'Missing.');
    if (!spec || !ALL_OPS.includes(c.op)) return;
    const fits = (v) => (spec.kind === 'INTEGER' ? Number.isInteger(v) : spec.kind === 'BOOLEAN' ? typeof v === 'boolean' : typeof v === 'string');
    const one = (v, at) => {
      if (!fits(v)) return bad(at, `"${spec.name}" is ${spec.kind.toLowerCase()}: got ${kindOf(v)}.`);
      if (spec.values.length && c.op !== 'contains' && !spec.values.includes(v)) bad(at, `"${spec.name}" takes ${spec.values.join(', ')}; got "${v}".`);
    };
    if (c.op === 'in') {
      if (!Array.isArray(c.value) || !c.value.length || c.value.length > 50) return bad(`${path}.value`, '"in" takes a list of 1 to 50 values.');
      c.value.forEach((v, i) => one(v, `${path}.value[${i}]`));
    } else one(c.value, `${path}.value`);
  };
  if (doc.when != null) {
    if (!Array.isArray(doc.when)) bad('when', `Expected a list of conditions, got ${kindOf(doc.when)}.`);
    else doc.when.forEach((c, i) => cond(c, `when[${i}]`, 1));
  }
  if (conditions > 20) bad('when', 'At most 20 conditions in one rule.');
  const g = doc.gives;
  if (!g || typeof g !== 'object' || Array.isArray(g)) bad('gives', g === undefined ? 'Missing: say what the rule opens.' : `Expected an object with campaign or campaigns_with_trigger, got ${kindOf(g)}.`);
  else {
    for (const k of Object.keys(g)) if (k !== 'campaign' && k !== 'campaigns_with_trigger') bad(`gives.${k}`, 'Unknown key: gives has campaign or campaigns_with_trigger.');
    if (('campaign' in g) === ('campaigns_with_trigger' in g)) bad('gives', 'Give exactly one of campaign (a campaign\'s id) or campaigns_with_trigger.');
    else if ('campaign' in g && !(typeof g.campaign === 'string' && /^[0-9A-Za-z]{26}$/.test(g.campaign.trim()))) bad('gives.campaign', 'Put a campaign\'s id here (26 characters; Copy ID on the campaign).');
    else if ('campaigns_with_trigger' in g && g.campaigns_with_trigger !== 'emote_import') bad('gives.campaigns_with_trigger', `Unknown campaign trigger "${g.campaigns_with_trigger}"; use emote_import.`);
  }
  for (const k of ['once_per_account', 'enabled']) if (k in doc && typeof doc[k] !== 'boolean') bad(k, `Expected true or false, got ${kindOf(doc[k])}.`);
  const time = (k) => {
    if (doc[k] == null) return null;
    const t = typeof doc[k] === 'string' ? Date.parse(doc[k]) : Number.NaN;
    if (Number.isNaN(t)) bad(k, 'Times are RFC 3339, like "2027-02-01T00:00:00Z".');
    return t;
  };
  const s = time('starts_at');
  const e = time('ends_at');
  if (s != null && e != null && !Number.isNaN(s) && !Number.isNaN(e) && e <= s) bad('ends_at', 'Pick an end after the start.');
  if (problems.length) return { problems };
  const out = { version: 1 };
  if (doc.id) out.id = doc.id;
  Object.assign(out, { name, event: doc.event, when: doc.when ?? [],
    gives: 'campaign' in g ? { campaign: g.campaign.trim().toUpperCase() } : { campaigns_with_trigger: g.campaigns_with_trigger },
    once_per_account: doc.once_per_account ?? true, starts_at: s == null ? null : iso(s).replace('.000Z', 'Z'), ends_at: e == null ? null : iso(e).replace('.000Z', 'Z'), enabled: doc.enabled ?? false });
  return { problems: [], rule: out };
}

const now = Date.now();
const row = (doc, o = {}) => ({ id: doc.id, doc, fired: 0, lastFiredAt: null, createdAt: iso(now - 6 * DAY), updatedAt: iso(now - 6 * DAY), ...o });
const RULES = [
  row({ version: 1, id: 'emote-import', name: 'Imported emotes', event: 'emotes.imported', when: [{ field: 'imported_total', op: 'gte', value: 1 }],
    gives: { campaigns_with_trigger: 'emote_import' }, once_per_account: true, starts_at: null, ends_at: null, enabled: true }, { fired: 412, lastFiredAt: iso(now - 2 * 3600_000) }),
  row({ version: 1, id: 'kick-welcome', name: 'Signed up with Kick', event: 'account.created', when: [{ field: 'platform', op: 'eq', value: 'kick' }],
    gives: { campaign: '01JD8XCAMPAIGN000000000002' }, once_per_account: true, starts_at: null, ends_at: null, enabled: false }, { fired: 0 }),
  row({ version: 1, id: 'platform-link', name: 'Linked another platform', event: 'account.linked',
    when: [{ field: 'first_link', op: 'eq', value: true }, { field: 'moved_identities', op: 'eq', value: 0 }],
    gives: { campaign: '01JD8XCAMPAIGN000000000004' }, once_per_account: true, starts_at: null, ends_at: null, enabled: true }, { fired: 58, lastFiredAt: iso(now - 3600_000) }),
];

const out = (r) => ({
  id: r.id, name: r.doc.name, event: r.doc.event, enabled: r.doc.enabled, oncePerAccount: r.doc.once_per_account, startsAt: r.doc.starts_at, endsAt: r.doc.ends_at,
  givesCampaignId: r.doc.gives.campaign ?? null, givesTrigger: r.doc.gives.campaigns_with_trigger ? 'EMOTE_IMPORT' : null,
  json: pretty(r.doc), fired: r.fired, lastFiredAt: r.lastFiredAt, createdAt: r.createdAt, updatedAt: r.updatedAt,
});
let seq = 1;

/** As the API: a rule that fired keeps its event and what it gives. The problems a change would have. */
function fixedChanges(old, rule) {
  if (!old || !old.fired) return [];
  const out = [];
  if (old.doc.event !== rule.event) out.push({ path: 'event', message: `This rule has already fired, so its event stays "${old.doc.event}". Make a new rule for a different reward.` });
  if (JSON.stringify(old.doc.gives) !== JSON.stringify(rule.gives)) out.push({ path: 'gives', message: 'This rule has already fired, so what it gives stays. Make a new rule for a different reward.' });
  return out;
}

/** Answers the trigger rule operations by name, or null for any other. */
export function signedInCampaignRules(op, v, ADMIN, campaigns) {
  const need = () => (ADMIN ? null : err('Requires campaigns.manage.', 'forbidden'));
  switch (op) {
    case 'CampaignRules':
      return need() ?? { data: { campaignRules: RULES.map(out) } };
    case 'CampaignRuleCatalog':
      return need() ?? { data: { campaignRuleCatalog: CATALOG } };
    case 'ValidateCampaignRule': {
      const denied = need();
      if (denied) return denied;
      const { problems, rule } = checkRule(String(v.json ?? ''));
      if (!rule) return { data: { validateCampaignRule: { ok: false, problems, json: null, notes: [] } } };
      const notes = [];
      const old = rule.id && RULES.find((r) => r.id === rule.id);
      const fixed = fixedChanges(old, rule);
      if (fixed.length) return { data: { validateCampaignRule: { ok: false, problems: fixed, json: null, notes: [] } } };
      if (old) notes.push(`Replaces the rule "${old.doc.name}" (id ${old.id}); the ${old.fired} accounts it fired for keep their fires.`);
      if (old?.fired) notes.push('It has fired, so its event and what it gives stay; make a new rule for a different reward.');
      if (rule.gives.campaign && !campaigns.some((c) => c.id === rule.gives.campaign)) notes.push('No campaign has this id yet: the rule gives nothing until one does.');
      if (!rule.enabled) notes.push('The rule is off ("enabled": false): it fires once switched on.');
      return { data: { validateCampaignRule: { ok: true, problems: [], json: pretty(rule), notes } } };
    }
    case 'ImportCampaignRule': {
      const denied = need();
      if (denied) return denied;
      const { problems, rule } = checkRule(String(v.json ?? ''));
      if (!rule) return err(problems.map((p) => (p.path ? `${p.path}: ${p.message}` : p.message)).join('\n'), 'bad_rule');
      rule.id ??= `mockrule${String(seq++).padStart(4, '0')}`;
      const doc = { version: 1, id: rule.id, ...rule };
      const old = RULES.find((r) => r.id === rule.id);
      const fixed = fixedChanges(old, rule);
      if (fixed.length) return err(fixed.map((p) => `${p.path}: ${p.message}`).join('\n'), 'rule_in_use');
      if (old) Object.assign(old, { doc, updatedAt: iso(Date.now()) });
      else RULES.push(row(doc, { createdAt: iso(Date.now()), updatedAt: iso(Date.now()) }));
      return { data: { importCampaignRule: out(RULES.find((r) => r.id === rule.id)) } };
    }
    case 'SetCampaignRuleEnabled': {
      const denied = need();
      if (denied) return denied;
      const r = RULES.find((x) => x.id === v.id);
      if (!r) return err('Not found.', 'not_found');
      r.doc = { ...r.doc, enabled: !!v.enabled };
      r.updatedAt = iso(Date.now());
      return { data: { setCampaignRuleEnabled: out(r) } };
    }
    case 'DeleteCampaignRule': {
      const denied = need();
      if (denied) return denied;
      const i = RULES.findIndex((x) => x.id === v.id);
      if (i < 0) return { data: { deleteCampaignRule: false } };
      if (RULES[i].fired) return err('Turn it off instead; it has already given rewards.', 'rule_in_use');
      RULES.splice(i, 1);
      return { data: { deleteCampaignRule: true } };
    }
    default:
      return null;
  }
}
