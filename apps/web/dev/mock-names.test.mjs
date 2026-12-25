// The mock's emote name rules and set aliases: nameRules is public, switching scripts is for staff
// (never all off), and a set takes one emote several times under different names, each slot
// renamed and removed by its name.
import { spawn } from 'node:child_process';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { freePort } from './free-port.mjs';

const PORT = await freePort();
const BASE = `http://localhost:${PORT}`;
let child;

beforeAll(async () => {
  child = spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(PORT) }, stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(`${BASE}/mock/nothing`);
      return;
    } catch {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  throw new Error('mock did not start');
}, 15000);
afterAll(() => child?.kill());

const STAFF = 'mock_session=1; mock_admin=1';
const USER = 'mock_session=1';
async function gql(query, variables = {}, cookie = STAFF) {
  const headers = { 'content-type': 'application/json' };
  if (cookie) headers.cookie = cookie;
  const res = await fetch(`${BASE}/v1/gql`, { method: 'POST', headers, body: JSON.stringify({ query, variables }) });
  return res.json();
}
const code = (r) => r.errors?.[0]?.extensions?.code;

const READ = 'query NameRules { nameRules { scripts { id name sample enabled } symbols updatedAt updatedBy { displayName } } }';
const SWITCH = 'mutation SetNameScripts($blocked: [String!]!) { setNameScripts(blocked: $blocked) { scripts { id enabled } updatedBy { displayName } } }';
const SETS = 'query MySets { mySets { id kind capacity emotes { name emote { id name } } } }';
const ADD = 'mutation AddSetEmote($setId: String!, $emoteId: String!, $input: AddSetEmoteInput) { addSetEmote(setId: $setId, emoteId: $emoteId, input: $input) { name } }';
const UPDATE = 'mutation UpdateSetEmote($setId: String!, $emoteId: String!, $name: String, $input: UpdateSetEmoteInput!) { updateSetEmote(setId: $setId, emoteId: $emoteId, name: $name, input: $input) { name } }';
const REMOVE = 'mutation RemoveSetEmote($setId: String!, $emoteId: String!, $name: String) { removeSetEmote(setId: $setId, emoteId: $emoteId, name: $name) }';

describe('name rules', () => {
  it('are public, every script on, staff only see who changed them', async () => {
    const r = (await gql(READ, {}, null)).data.nameRules;
    expect(r.scripts.map((s) => s.id).slice(0, 3)).toEqual(['latin', 'cyrillic', 'greek']);
    expect(r.scripts.at(-1)).toMatchObject({ id: 'other', name: 'Other scripts', enabled: true });
    expect(r.scripts.find((s) => s.id === 'oriya').name).toBe('Odia');
    expect(r.symbols).toBe("_-.:;!?'()<>=+*&#^~");
    expect(r.updatedBy).toBeNull();
  });

  it('switch only for staff, never all off, and block new names in that script', async () => {
    expect(code(await gql(SWITCH, { blocked: ['arabic'] }, null))).toBe('signed_out');
    expect(code(await gql(SWITCH, { blocked: ['arabic'] }, USER))).toBe('forbidden');
    expect(code(await gql(SWITCH, { blocked: ['klingon'] }))).toBe('bad_name_scripts');
    const all = (await gql(READ)).data.nameRules.scripts.map((s) => s.id);
    expect(code(await gql(SWITCH, { blocked: all }))).toBe('bad_name_scripts');
    const r = (await gql(SWITCH, { blocked: ['arabic'] })).data.setNameScripts;
    expect(r.scripts.find((s) => s.id === 'arabic').enabled).toBe(false);
    expect(r.updatedBy.displayName).toBeTruthy();
    const set = (await gql(SETS)).data.mySets.find((s) => s.kind === 'CHANNEL' && s.emotes.length && s.emotes.length < s.capacity);
    const e = set.emotes[0].emote;
    const off = await gql(ADD, { setId: set.id, emoteId: e.id, input: { name: 'ابج' } });
    expect(code(off)).toBe('name_script_off');
    expect(off.errors[0].message).toBe('Names in Arabic are switched off for now.');
    await gql(SWITCH, { blocked: [] });
    expect((await gql(READ)).data.nameRules.scripts.every((s) => s.enabled)).toBe(true);
  });
});

describe('set aliases', () => {
  it('add one emote several times under different names, each a slot, renamed and removed by name', async () => {
    const set = (await gql(SETS)).data.mySets.find((s) => s.kind === 'CHANNEL' && s.emotes.length > 1 && s.emotes.length + 2 < s.capacity);
    const [first, second] = set.emotes;
    const e = first.emote;
    // The quick add under its own name: that slot exists.
    expect(code(await gql(ADD, { setId: set.id, emoteId: e.id }))).toBe('already_in_set');
    expect(code(await gql(ADD, { setId: set.id, emoteId: e.id, input: { name: second.name } }))).toBe('name_taken');
    expect(code(await gql(ADD, { setId: set.id, emoteId: e.id, input: { name: 'cat😀' } }))).toBe('bad_name');
    expect((await gql(ADD, { setId: set.id, emoteId: e.id, input: { name: 'aliasOne' } })).data.addSetEmote.name).toBe('aliasOne');
    expect(code(await gql(ADD, { setId: set.id, emoteId: e.id, input: { name: 'aliasOne' } }))).toBe('already_in_set');
    const after = (await gql(SETS)).data.mySets.find((s) => s.id === set.id);
    expect(after.emotes.length).toBe(set.emotes.length + 1);
    expect(after.emotes.filter((m) => m.emote.id === e.id).map((m) => m.name)).toEqual([first.name, 'aliasOne']);

    const ambiguous = await gql(UPDATE, { setId: set.id, emoteId: e.id, input: { name: 'x' } });
    expect(code(ambiguous)).toBe('member_ambiguous');
    expect(ambiguous.errors[0].message).toBe('This emote is in the set more than once; name the one to change.');
    expect((await gql(UPDATE, { setId: set.id, emoteId: e.id, name: 'aliasOne', input: { name: 'aliasTwo' } })).data.updateSetEmote.name).toBe('aliasTwo');
    expect(code(await gql(UPDATE, { setId: set.id, emoteId: e.id, name: 'aliasTwo', input: { name: first.name } }))).toBe('name_taken'); // as the API: the key is (set, name)

    expect(code(await gql(REMOVE, { setId: set.id, emoteId: e.id }))).toBe('member_ambiguous');
    expect((await gql(REMOVE, { setId: set.id, emoteId: e.id, name: 'aliasTwo' })).data.removeSetEmote).toBe(true);
    const back = (await gql(SETS)).data.mySets.find((s) => s.id === set.id);
    expect(back.emotes.filter((m) => m.emote.id === e.id).map((m) => m.name)).toEqual([first.name]);
    const swap = (replaceEmoteId, keepAs) => gql(ADD, { setId: set.id, emoteId: e.id, input: { name: second.name, replaceEmoteId, keepAs } });
    expect(code(await swap('stale'))).toBe('slot_changed');
    expect(code(await swap(second.emote.id, first.name))).toBe('name_taken');
    expect((await swap(second.emote.id, 'keptOld')).data.addSetEmote.name).toBe(second.name);
    const kept = (await gql(SETS)).data.mySets.find((s) => s.id === set.id);
    expect(kept.emotes.find((m) => m.name === 'keptOld').emote.id).toBe(second.emote.id);
    expect(kept.emotes.find((m) => m.name === second.name).emote.id).toBe(e.id);
    expect((await gql(ADD, { setId: set.id, emoteId: second.emote.id, input: { name: second.name, replaceEmoteId: e.id } })).data.addSetEmote.name).toBe(second.name);
    const replaced = (await gql(SETS)).data.mySets.find((s) => s.id === set.id);
    expect(replaced.emotes.length).toBe(kept.emotes.length);
    expect(replaced.emotes.find((m) => m.name === second.name).emote.id).toBe(second.emote.id);
  });
});
