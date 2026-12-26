// Mock API: developer apps for staff (ADR 0100). See ../mock-api.mjs. The mock account's own apps
// (signed-in/developers.mjs, the same objects, so revoking one shows in Settings) and forty of other
// people: busy, never used, paused, revoked with and without a reason, with scopes removed, and one
// with the longest text the API takes. Staff only (MOCK_ADMIN=1). quietoak's app is an owner's.
import { ME_SUMMARY, OWNERS } from './config.mjs';
import { err } from './sets.mjs';
import { APPS } from './signed-in/developers.mjs';

const SCOPES = ['sets.emotes', 'channels.active_set', 'editors.read', 'cosmetics.select'];
const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const ago = (ms) => new Date(Date.now() - ms).toISOString();
const who = (a) => ({ id: a.id, displayName: a.displayName, avatar: a.avatar });
const client = (n) => `cyex_app_mock${'abcdefghijklmnopqrstuvwxyz'[n % 26]}${'abcdefghijklmnopqrstuvwxyz'[Math.floor(n / 26)]}pppppppppppppp`;
const PAUSED = new Set();

// name, owner, scopes, users, last used (ms ago or null), registered (days ago), more
const SEED = [
  ['Emote Deck for Stream Deck', 1, [0, 1, 3], 1284, 3 * 60_000, 61, { homepage: 'https://emotedeck.example.com', description: 'Swap your active set and add emotes from a Stream Deck key.' }],
  ['nora’s chat bot', 2, [0, 2], 342, 40 * 60_000, 48, { deviceSignIn: false, redirectUris: ['https://bot.example.com/cyex/callback', 'https://staging.bot.example.com/cyex/callback'] }],
  ['Paint picker', 3, [3], 57, 5 * HOUR, 33, {}],
  ['Free emotes now', 4, [0, 1, 2, 3], 0, 2 * DAY, 9, { revokedAt: ago(DAY), revokedReason: 'Added emotes to sets without the people signed in asking for it.', revokedBy: ME_SUMMARY }],
  ['set-sync', 5, [0], 21, 8 * HOUR, 27, { blockedScopes: ['channels.active_set', 'editors.read'] }],
  ['Overlay tools', 6, [0, 1], 4, 6 * DAY, 80, { paused: true }],
  ['My first app', 7, [3], 0, null, 1, {}],
  ['Old importer', 8, [0], 0, 90 * DAY, 200, { revokedAt: ago(20 * DAY), revokedReason: null, revokedBy: null }],
  ['W'.repeat(40), 9, [0, 1, 2, 3], 1234567, 20_000, 14, { homepage: `https://example.com/${'long'.repeat(40)}`, description: 'Unbroken'.repeat(25), redirectPath: `/${'p'.repeat(99)}`, longOwner: true }],
];
const STAFF_APPS = SEED.map(([name, owner, scopes, users, used, days, more], n) => {
  const { paused, longOwner, revokedBy, ...rest } = more;
  const app = {
    id: `9200000000${String(n + 1).padStart(9, '0')}`, clientId: client(n), name, description: null, homepage: null, scopes: scopes.map((i) => SCOPES[i]), blockedScopes: [],
    deviceSignIn: true, redirectPath: null, redirectUris: [], createdAt: ago(days * DAY), updatedAt: ago(days * DAY / 2), revokedAt: null, revokedReason: null,
    owner: longOwner ? { id: OWNERS[owner].id, displayName: 'a_streamer_with_an_extremely_long_display_name_that_never_ends', avatar: null } : who(OWNERS[owner]),
    lastUsedAt: used === null ? null : ago(used), users, ...rest,
    revokedBy: revokedBy ? who(revokedBy) : null,
  };
  if (paused) PAUSED.add(app.id);
  return app;
});
for (let n = STAFF_APPS.length; n < 40; n++)
  STAFF_APPS.push({
    id: `9200000000${String(n + 1).padStart(9, '0')}`, clientId: client(n), name: `Community tool ${n - 8}`, description: null, homepage: null, scopes: [SCOPES[n % 4]], blockedScopes: [], deviceSignIn: true, redirectPath: null, redirectUris: [],
    createdAt: ago((90 + n) * DAY), updatedAt: ago((90 + n) * DAY), revokedAt: null, revokedReason: null, revokedBy: null, owner: who(OWNERS[3 + (n % 9)]), lastUsedAt: ago(n * 7 * HOUR), users: (n * 13) % 40,
  });

/** Yours (the owner's side keeps no counts) and everyone else's. */
const all = () => [...APPS.map((a) => { a.owner ??= who(ME_SUMMARY); a.users ??= 12; a.lastUsedAt ??= ago(2 * HOUR); a.revokedBy ??= null; return a; }), ...STAFF_APPS];
const status = (a) => (a.revokedAt ? 'REVOKED' : PAUSED.has(a.id) ? 'PAUSED' : 'ACTIVE');
const out = (a) => ({ ...a, status: status(a) });

// The counts began 45 days ago for older apps, so 90 days is shorter than asked.
const COUNTED_DAYS = 45;
const day = (offset) => new Date(Date.now() - offset * DAY).toISOString().slice(0, 10);
function stats(a, days) {
  const age = Math.floor((Date.now() - Date.parse(a.createdAt)) / DAY) + 1;
  const n = Math.min(days, COUNTED_DAYS, age);
  const wave = (i, size) => Math.round(size * (0.6 + 0.4 * Math.abs(Math.sin(i * 1.7 + a.name.length))));
  const live = a.lastUsedAt !== null;
  const size = Math.max(a.users, live ? 3 : 0);
  return {
    users: a.users, sessions: Math.round(a.users * 1.3), activeWeek: Math.round(a.users * 0.6), activeMonth: Math.round(a.users * 0.85),
    countedFrom: day(Math.min(COUNTED_DAYS, age) - 1),
    days: Array.from({ length: n }, (_, k) => n - 1 - k).map((i) => ({ day: day(i), requests: wave(i, size * 24), signIns: Math.round(wave(i, size) / 20), refused: a.blockedScopes.length ? wave(i, size) : 0 })),
    scopes: a.scopes.map((scope, k) => ({ scope, users: Math.max(0, a.users - k * 3), uses: Array.from({ length: n }, (_, i) => wave(i, size * (4 - k))).reduce((x, y) => x + y, 0) })),
  };
}

const OPS = new Set(['DeveloperApps', 'DeveloperApp', 'DeveloperAppStats', 'RevokeDeveloperApp', 'RestoreDeveloperApp', 'SetDeveloperAppScopes']);

export function signedInDeveloperApps(op, body, v, ADMIN) {
  if (!OPS.has(op)) return null;
  if (!ADMIN) return err('Requires apps.view.', 'forbidden');
  if (op === 'DeveloperApps') {
    const f = v.filter ?? {};
    const q = (f.search ?? '').trim().toLowerCase();
    const rows = all().filter((a) => (!q || [a.name, a.clientId, a.owner.displayName].some((s) => s.toLowerCase().includes(q)))
      && (!f.status || status(a) === f.status) && (!f.scope || a.scopes.includes(f.scope)) && (!f.limited || a.blockedScopes.length));
    const by = { LAST_USED: (a, b) => Date.parse(b.lastUsedAt ?? 0) - Date.parse(a.lastUsedAt ?? 0), USERS: (a, b) => b.users - a.users, NAME: (a, b) => a.name.localeCompare(b.name) };
    rows.sort(by[v.sort] ?? ((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt)));
    const perPage = Math.min(100, Math.max(1, v.perPage ?? 50));
    const page = Math.max(1, v.page ?? 1);
    return { data: { developerApps: { items: rows.slice((page - 1) * perPage, page * perPage).map(out), total: rows.length, page, perPage } } };
  }
  const a = all().find((x) => x.id === v.id);
  if (op === 'DeveloperApp') return { data: { developerApp: a ? out(a) : null } };
  if (op === 'DeveloperAppStats') return { data: { developerAppStats: a ? stats(a, Math.min(90, Math.max(1, v.days ?? 30))) : null } };
  if (!a) return err('Not found.', 'not_found');
  if (a.owner.id === OWNERS[1].id) return err("Only an owner can change an owner's app.", 'owner_protected');
  if (op === 'RevokeDeveloperApp') {
    if (!a.revokedAt) Object.assign(a, { revokedAt: ago(0), revokedReason: (v.reason ?? '').trim() || null, revokedBy: who(ME_SUMMARY), users: 0 });
    return { data: { revokeDeveloperApp: out(a) } };
  }
  if (op === 'RestoreDeveloperApp') {
    Object.assign(a, { revokedAt: null, revokedReason: null, revokedBy: null });
    return { data: { restoreDeveloperApp: out(a) } };
  }
  const scopes = SCOPES.filter((s) => v.scopes.includes(s));
  if (!scopes.length || v.scopes.some((s) => !SCOPES.includes(s))) return err('An app needs at least one scope. To stop it, revoke it.', 'bad_scopes');
  a.blockedScopes = [...a.blockedScopes, ...a.scopes].filter((s, i, l) => !scopes.includes(s) && l.indexOf(s) === i);
  a.scopes = scopes;
  return { data: { setDeveloperAppScopes: out(a) } };
}
