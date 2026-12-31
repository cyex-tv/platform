// The mock's review hints (ADR 0046): queue items carry the upload country, its region and the
// name's script; the queue filters by them and reviewQueueFacets counts them; rejections and
// denials may come without a reason; accountCosmetics gives the name colour on request.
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
async function gql(query, variables = {}, cookie = STAFF) {
  const res = await fetch(`${BASE}/v1/gql`, { method: 'POST', headers: { 'content-type': 'application/json', cookie }, body: JSON.stringify({ query, variables }) });
  return res.json();
}
const code = (r) => r.errors?.[0]?.extensions?.code;

const QUEUE = `query ReviewQueue($filter: ReviewQueueFilter) { reviewQueue(filter: $filter, perPage: 100) { total
  items { id name uploadCountry uploadRegion nameScript } } }`;
const FACETS = `query ReviewQueueFacets($filter: ReviewQueueFilter) { reviewQueueFacets(filter: $filter) { regions { key count } countries { key count } scripts { key count } } }`;

describe('review hints', () => {
  it('are on queue items, varied, with some uploads from nowhere known', async () => {
    const { items } = (await gql(QUEUE)).data.reviewQueue;
    const countries = new Set(items.map((e) => e.uploadCountry));
    expect(countries.size).toBeGreaterThan(5);
    expect(countries.has(null)).toBe(true);
    expect(items.find((e) => e.uploadCountry === null).uploadRegion).toBe('UNKNOWN');
    expect(items.find((e) => e.uploadCountry === 'RU').uploadRegion).toBe('CIS');
    const scripts = new Set(items.map((e) => e.nameScript));
    for (const s of ['LATIN', 'CYRILLIC', 'ARABIC']) expect(scripts.has(s)).toBe(true);
  });

  it('filter the queue and count it, each list ignoring its own filter', async () => {
    const all = (await gql(QUEUE)).data.reviewQueue;
    const cis = (await gql(QUEUE, { filter: { region: 'CIS' } })).data.reviewQueue;
    expect(cis.total).toBeGreaterThan(0);
    expect(cis.items.every((e) => e.uploadRegion === 'CIS')).toBe(true);
    const cyr = (await gql(QUEUE, { filter: { script: 'CYRILLIC' } })).data.reviewQueue;
    expect(cyr.items.every((e) => e.nameScript === 'CYRILLIC')).toBe(true);
    const de = (await gql(QUEUE, { filter: { country: 'de' } })).data.reviewQueue;
    expect(de.items.every((e) => e.uploadCountry === 'DE')).toBe(true);
    expect(code(await gql(QUEUE, { filter: { country: 'DEU' } }))).toBe('bad_country');

    const f = (await gql(FACETS)).data.reviewQueueFacets;
    expect(f.regions.reduce((n, x) => n + x.count, 0)).toBe(all.total);
    expect(f.scripts.reduce((n, x) => n + x.count, 0)).toBe(all.total);
    const narrowed = (await gql(FACETS, { filter: { region: 'CIS' } })).data.reviewQueueFacets;
    expect(narrowed.regions).toEqual(f.regions);
    expect(narrowed.scripts.reduce((n, x) => n + x.count, 0)).toBe(cis.total);
  });

  it('are staff only', async () => {
    expect(code(await gql(FACETS, {}, 'mock_session=1'))).toBe('forbidden');
  });
});

describe('verdicts without a reason', () => {
  it('reject and deny with no reason', async () => {
    const { items } = (await gql(QUEUE)).data.reviewQueue;
    const r = await gql(`mutation Reject($id: String!, $reason: String) { rejectEmote(id: $id, reason: $reason) { id state visibility } }`, { id: items[0].id });
    expect(r.data.rejectEmote).toMatchObject({ state: 'APPROVED', visibility: 'UNLISTED' });
    const b = await gql(`mutation ReviewEmotes($ids: [String!]!) { reviewEmotes(ids: $ids, verdict: REJECT) { done } }`, { ids: [items[1].id] });
    expect(b.data.reviewEmotes.done).toEqual([items[1].id]);
    const d = await gql(`mutation ReviewApprovals($ids: [String!]!, $input: ApprovalsInput!) { reviewApprovals(ids: $ids, input: $input) { done } }`, { ids: [items[2].id], input: { publicListing: 'DENY' } });
    expect(d.data.reviewApprovals.done).toEqual([items[2].id]);
    const gone = `mutation ReviewEmotes($ids: [String!]!, $verdict: ReviewVerdict!) { reviewEmotes(ids: $ids, verdict: $verdict) { done failed { code } } }`;
    expect((await gql(gone, { ids: [items[3].id], verdict: 'DELETE' })).data.reviewEmotes.done).toEqual([items[3].id]);
    expect((await gql(gone, { ids: [items[3].id], verdict: 'DELETE' })).data.reviewEmotes.failed).toEqual([{ code: 'not_found' }]);
  });

  it('offer the flashing reason', async () => {
    const r = await gql(`query ReviewReasons { reviewReasons }`);
    expect(r.data.reviewReasons).toContain('Flashing or strobing (photosensitivity risk)');
  });
});

describe('accountCosmetics nameColor', () => {
  it('lists accounts with only a role colour when asked', async () => {
    const ids = (await gql(QUEUE)).data.reviewQueue.items.map((e) => e.id);
    expect(ids.length).toBeGreaterThan(0);
    const people = await gql(`query ReviewQueue { reviewQueue(perPage: 100) { items { owner { id } } } }`);
    const owners = [...new Set(people.data.reviewQueue.items.map((e) => e.owner?.id).filter(Boolean))];
    const plain = await gql(`query AccountCosmetics($accountIds: [String!]!) { accountCosmetics(accountIds: $accountIds) { accountId nameColor } }`, { accountIds: owners });
    const named = await gql(`query ReviewUploaderNames($accountIds: [String!]!) { accountCosmetics(accountIds: $accountIds, withNameColor: true) { accountId nameColor } }`, { accountIds: owners });
    expect(named.data.accountCosmetics.length).toBeGreaterThanOrEqual(plain.data.accountCosmetics.length);
    expect(named.data.accountCosmetics.some((c) => c.nameColor)).toBe(true);
  });
});
