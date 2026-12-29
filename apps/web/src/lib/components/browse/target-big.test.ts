// The set you add to can be too big for one answer: the list of sets still knows all it holds.
import { expect, it, vi } from 'vitest';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const { session } = await import('$lib/tool/session.svelte');
const { target, used } = await import('./target.svelte');

it('holds every emote of a set of 6.000, not a part of it', async () => {
  const all = Array.from({ length: 6000 }, (_, i) => ({ name: `e${i}`, addedAt: '2026-11-01T00:00:00Z', emote: { id: `E${i}`, name: `e${i}`, host: '', animated: false, files: [] } }));
  let pages = 0;
  gql.mockImplementation(async (doc: string, v: { id: string; page: number; perPage: number }) => {
    if (doc.includes('query MySets')) return { mySets: [{ id: 'S1', name: 'Main', kind: 'CHANNEL', capacity: 10000, slotsUsed: 6000, owner: { id: 'ME', displayName: 'me' } }], editorSets: [], editorOf: [] };
    if (doc.includes('query MyChannels')) return { myChannels: [] };
    if (doc.includes('query PublicSet')) return { set: { id: 'S1', version: 1, slotsUsed: 6000, emotes: [] } };
    pages++;
    // Nothing of a half-read set shows as what the set holds.
    expect(target.current?.here).toBeUndefined();
    return { setEmotes: { total: 6000, items: all.slice((v.page - 1) * v.perPage, v.page * v.perPage) } };
  });
  session.me = { id: 'ME' } as unknown as typeof session.me;
  session.known = true;
  target.ensure();
  await vi.waitFor(() => expect(target.current?.here).toBe('all'));
  expect(pages).toBe(30);
  expect(used(target.current!)).toBe(6000);
  expect(target.current!.held.has('E5999')).toBe(true);
});
