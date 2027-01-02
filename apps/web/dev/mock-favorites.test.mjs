// The mock's favorite emotes: private to the signed-in account, with the API's limits and codes.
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

async function gql(query, variables = {}, cookie = 'mock_session=1') {
  const headers = { 'content-type': 'application/json' };
  if (cookie) headers.cookie = cookie;
  const res = await fetch(`${BASE}/v1/gql`, { method: 'POST', headers, body: JSON.stringify({ query, variables }) });
  return res.json();
}
const code = (r) => r.errors?.[0]?.extensions?.code;

const FIELDS = 'keys version limit accountId accountName';
const LIST = `query MyFavoriteEmotes { myFavoriteEmotes { ${FIELDS} } }`;
const CHANGE = `mutation ChangeFavoriteEmotes($add: [String!], $remove: [String!]) { changeFavoriteEmotes(add: $add, remove: $remove) { ${FIELDS} } }`;
const change = async (add, remove) => gql(CHANGE, { add, remove });
const list = async () => (await gql(LIST)).data.myFavoriteEmotes;
const many = (from, n) => Array.from({ length: n }, (_, i) => `7tv:e${from + i}`);

describe('favorite emotes', () => {
  it('are for the signed-in account only', async () => {
    expect(code(await gql(LIST, {}, null))).toBe('signed_out');
    expect(code(await gql(CHANGE, { add: ['7tv:a'] }, null))).toBe('signed_out');
    const mine = await list();
    expect(mine).toMatchObject({ keys: [], version: 0, limit: 1000, accountName: 'lumen_fox' });
    const me = await gql('query Me { me { id } }');
    expect(mine.accountId).toBe(me.data.me.id);
  });

  it('keep the order added, and the version grows only on a change', async () => {
    const first = (await change(['twitch:25', 'cyextv:952978523096800002'])).data.changeFavoriteEmotes;
    expect(first).toMatchObject({ keys: ['twitch:25', 'cyextv:952978523096800002'], version: 1 });
    expect((await change(['cyextv:952978523096800002'], ['7tv:nope'])).data.changeFavoriteEmotes.version).toBe(1);
    const again = (await change(['cyextv:2', 'cyextv:2'], ['twitch:25'])).data.changeFavoriteEmotes;
    expect(again).toMatchObject({ keys: ['cyextv:952978523096800002', 'cyextv:2'], version: 2 });
  });

  it('refuse bad keys, a key in both lists and long lists, changing nothing', async () => {
    const before = await list();
    for (const bad of ['', '7tv', '7tv:', 'youtube:a', '7TV:a', '7tv:a b', 'kick:a\n', `7tv:${'a'.repeat(65)}`, 'cyextv:abc', 'cyextv:1a'])
      expect(code(await change(['7tv:fine', bad])), JSON.stringify(bad)).toBe('bad_favorites');
    expect(code(await change(['kick:7'], ['kick:7']))).toBe('bad_favorites');
    expect(code(await change(many(0, 201)))).toBe('too_many_keys');
    expect(code(await change([], many(0, 201)))).toBe('too_many_keys');
    expect(await list()).toEqual(before);
  });

  it('hold 1000, and a change past that does nothing', async () => {
    await change([], (await list()).keys);
    for (const from of [0, 200, 400, 600]) await change(many(from, 200));
    await change(many(800, 199));
    expect(code(await change(many(999, 2)))).toBe('favorites_full');
    expect((await list()).keys).toHaveLength(999);
    await change(many(999, 1));
    expect(code(await change(many(1000, 2), many(0, 1)))).toBe('favorites_full');
    const swapped = (await change(many(1000, 1), many(0, 1))).data.changeFavoriteEmotes;
    expect(swapped.keys).toEqual(many(1, 1000));
  });
});
