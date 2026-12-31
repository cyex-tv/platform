// The review queue, when an upload isn't what the reviewer had on screen any more: the verdict (here from the
// keyboard) names what was seen, a refused one saves nothing, and that one upload can be read again in its place.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/admin/review'), state: {}, params: {}, data: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { ApiError } from '$lib/api';
import { UNDO_MS } from '$lib/admin/review/verdicts.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';
import Page from './+page.svelte';

const op = (doc: unknown) => /(?:query|mutation)\s+(\w+)/.exec(String(doc))?.[1] ?? '';
const upload = (id: string, name: string) => ({
  id, name, state: 'PENDING', processing: 'READY', animated: false, tags: [], host: `https://cdn.example/${id}`, createdAt: '2026-12-01T12:00:00Z', channelCount: 0, visibility: 'UNLISTED',
  approvals: { publicListing: 'PENDING', personalUse: 'PENDING', listingRequested: true }, flags: { zeroWidth: false, private: false, wide: false }, deleted: null,
  owner: { id: 'U1', displayName: 'nora_byte', avatar: null }, uploadCountry: 'CH', uploadRegion: 'EUROPE', nameScript: 'LATIN',
  files: [{ name: '1x.webp', format: 'webp', scale: 1, width: 32, height: 32, size: 900, isStatic: false }],
});
let approved: unknown[] = [];

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  toasts.length = 0;
  approved = [];
  session.known = true;
  session.me = { id: 'ME', permissions: ['emotes.review'], identities: [], roles: [] } as unknown as typeof session.me;
  gql.mockReset().mockImplementation(async (doc: unknown, vars: { id: string; seenName: string }) => {
    switch (op(doc)) {
      case 'ReviewQueue':
        return { reviewQueue: { total: 2, counts: { pending: 2, public: 2, limited: 0, personal: 0 }, subscriberIds: [], items: [upload('E1', 'pupHmm'), upload('E2', 'longBoi')] } };
      case 'Emote':
        return { emote: { ...upload(vars.id, 'pupHmm2'), tags: ['dog'], mergedInto: null } };
      case 'Approve':
        approved.push(vars);
        if (vars.seenName !== 'pupHmm2') throw new ApiError('This emote was renamed since you opened it. Reload it to see its new name.', 'not_pending');
        return { approveEmote: { id: vars.id, state: 'APPROVED', visibility: 'PUBLIC' } };
      // What the page asks beside the queue; the closed drawer holds the current upload's inspector, which asks too.
      default:
        return {
          reviewQueueFacets: { regions: [], countries: [], scripts: [] }, reviewReasons: [], accountCosmetics: [], reviewTopUploaders: [],
          emoteHistory: [], emoteDuplicates: [], emoteNotes: [], accountEmotes: { total: 0, next: null, items: [] },
        };
    }
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it('names what was on screen, and reads one renamed upload again in its place', async () => {
  render(Page);
  await waitFor(() => expect(screen.getAllByText('pupHmm').length).toBeGreaterThan(0));
  await fireEvent.keyDown(document.body, { key: 'a' });
  await vi.advanceTimersByTimeAsync(UNDO_MS + 50);
  expect(approved).toEqual([{ id: 'E1', seenName: 'pupHmm', seenTags: [] }]);
  expect(toasts.map((t) => t.text).join()).toContain('was renamed since you opened it');
  const queueReads = () => gql.mock.calls.filter(([doc]) => op(doc) === 'ReviewQueue').length;
  const before = queueReads();

  toasts.find((t) => t.action?.label === 'Reload it')!.action!.run!();
  await waitFor(() => expect(screen.getAllByText('pupHmm2').length).toBeGreaterThan(0));
  expect(screen.queryByText('pupHmm')).toBeNull();
  expect(screen.getAllByText('longBoi').length).toBeGreaterThan(0);
  // That one alone: the rest of the queue wasn't read again.
  expect(queueReads()).toBe(before);

  await fireEvent.keyDown(document.body, { key: 'a' });
  await vi.advanceTimersByTimeAsync(UNDO_MS + 50);
  expect(approved.at(-1)).toEqual({ id: 'E1', seenName: 'pupHmm2', seenTags: ['dog'] });
});

const sent = () => gql.mock.calls.filter(([doc]) => /mutation/.test(String(doc))).map(([doc, vars]) => [op(doc), JSON.stringify(vars)] as const);
const cards = () => [...document.querySelectorAll<HTMLElement>('[data-card]')];
const pickedCards = () => cards().filter((c) => c.classList.contains('picked')).map((c) => c.dataset.card);
async function shown() {
  render(Page);
  await waitFor(() => expect(cards()).toHaveLength(2));
}

it('decides on everything selected with one key, once, and undoes it as one', async () => {
  await shown();
  await fireEvent.click(cards()[0].querySelector('.nm')!, { ctrlKey: true });
  await fireEvent.click(cards()[1].querySelector('.nm')!, { shiftKey: true });
  expect(pickedCards()).toEqual(['E1', 'E2']);
  // Hammered: the second press can't decide on anything that wasn't selected.
  await fireEvent.keyDown(document.body, { key: 'a' });
  await fireEvent.keyDown(document.body, { key: 'a' });
  await fireEvent.keyDown(document.body, { key: 'u' });
  await waitFor(() => expect(cards()).toHaveLength(2));
  await vi.advanceTimersByTimeAsync(UNDO_MS + 50);
  // Taken back: nothing was approved, both are at the end of the queue (ADR 0024).
  expect(sent()).toEqual([['RequeueEmotes', '{"ids":["E1","E2"]}']]);
  gql.mockClear();

  await fireEvent.keyDown(document.body, { key: 'a', ctrlKey: true });
  await fireEvent.keyDown(document.body, { key: 'a' });
  await vi.advanceTimersByTimeAsync(UNDO_MS + 50);
  expect(sent()).toHaveLength(1);
  expect(sent()[0][1]).toContain('E1');
  expect(sent()[0][1]).toContain('E2');
});

it('leaves what is not selected alone', async () => {
  await shown();
  await fireEvent.click(cards()[1].querySelector('.nm')!, { ctrlKey: true });
  await fireEvent.keyDown(document.body, { key: 'a' });
  await vi.advanceTimersByTimeAsync(UNDO_MS + 50);
  expect(sent()).toHaveLength(1);
  expect(sent()[0][1]).toContain('E2');
  expect(sent()[0][1]).not.toContain('E1');
});

it('ignores Delete without the permission for it, however many are selected', async () => {
  await shown();
  await fireEvent.keyDown(document.body, { key: 'a', ctrlKey: true });
  await fireEvent.keyDown(document.body, { key: 'Delete' });
  await vi.advanceTimersByTimeAsync(UNDO_MS + 50);
  expect(sent()).toEqual([]);
  expect(pickedCards()).toEqual(['E1', 'E2']);
});

it('draws a selection out with Shift and the arrow keys, and takes it back in', async () => {
  await shown();
  await fireEvent.keyDown(document.body, { key: 'ArrowRight', shiftKey: true });
  expect(pickedCards()).toEqual(['E1', 'E2']);
  await fireEvent.keyDown(document.body, { key: 'ArrowLeft', shiftKey: true });
  expect(pickedCards()).toEqual(['E1']);
  await fireEvent.keyDown(document.body, { key: 'Escape' });
  expect(pickedCards()).toEqual([]);
});
