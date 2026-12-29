// The mock with a set too big for one answer (MOCK_SET_SIZE=6000): `emotesUpTo` leaves its emotes out,
// and setEmotes gives them in pages, signed in or not.
import { spawn } from 'node:child_process';
import { afterAll, beforeAll, expect, it, vi } from 'vitest';
import { freePort } from './free-port.mjs';

const PORT = await freePort();
let child;

beforeAll(async () => {
  child = spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(PORT), MOCK_SET_SIZE: '6000' }, stdio: 'ignore' });
  await vi.waitFor(() => fetch(`http://localhost:${PORT}/health`), { timeout: 15000, interval: 100 });
}, 20000);
afterAll(() => child?.kill());

async function gql(query, variables, cookie = '') {
  const res = await fetch(`http://localhost:${PORT}/v1/gql`, { method: 'POST', headers: { 'content-type': 'application/json', cookie }, body: JSON.stringify({ query, variables }) });
  return (await res.json()).data;
}
const MAIN = '01JD8XSET0000000000000MAIN';
const SET = 'query PublicSet($id: String!, $emotesUpTo: Int) { set(id: $id, emotesUpTo: $emotesUpTo) { slotsUsed emotes { name } } }';
const PAGE = 'query SetEmotes($id: String!, $page: Int, $perPage: Int) { setEmotes(id: $id, page: $page, perPage: $perPage) { total items { name } } }';

it('leaves the emotes out past `emotesUpTo` and pages through them', async () => {
  for (const cookie of ['', 'mock_session=1']) {
    expect((await gql(SET, { id: MAIN, emotesUpTo: 2000 }, cookie)).set).toMatchObject({ slotsUsed: 6000, emotes: [] });
    expect((await gql(SET, { id: MAIN, emotesUpTo: 6000 }, cookie)).set.emotes).toHaveLength(6000);
    const last = (await gql(PAGE, { id: MAIN, page: 30, perPage: 200 }, cookie)).setEmotes;
    expect(last.total).toBe(6000);
    expect(last.items).toHaveLength(200);
  }
});
