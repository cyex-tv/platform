// Your favorites under your own uploads: only on your own list, cyex.tv emotes read in batches,
// other platforms counted, gone emotes left out, and a failed read can be tried again.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { favorites } from '$lib/favorites/store.svelte';
import { forgetMe, session } from '$lib/tool/session.svelte';
import MyUploads from './sections/MyUploads.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/U1/uploads'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn() }));

const emote = (id: string, over: Record<string, unknown> = {}) => ({
  id, name: `n${id}`, host: `https://cdn.example/${id}`, animated: false, owner: null, state: 'APPROVED',
  files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }], flags: { private: false, zeroWidth: false, wide: false },
  visibility: 'PUBLIC', createdAt: '', deleted: null, mergedInto: null, ...over,
});
let answers: Record<string, Record<string, unknown>> = {};

let keys: string[] = [];
let missing = new Set<string>();
let removed = new Set<string>();
let listFails = false;
let readFails = 0;
const asked = (name: string) => gql.mock.calls.filter(([d]) => String(d).includes(name)).map(([, v]) => v);
const reads = () => asked('EmotesByIds').map((v) => v.ids as string[]);

let account = 0;
beforeEach(() => {
  keys = [];
  missing = new Set();
  removed = new Set();
  answers = {};
  listFails = false;
  readFails = 0;
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, vars: { ids?: string[]; remove?: string[] }) => {
    const d = String(doc);
    if (d.includes('ChangeFavoriteEmotes')) {
      keys = keys.filter((k) => !vars.remove?.includes(k));
      return { changeFavoriteEmotes: { keys, version: 2, limit: 1000 } };
    }
    if (d.includes('MyFavoriteEmotes')) {
      if (listFails) throw new ApiError('Down.', 'offline');
      return { myFavoriteEmotes: { keys, version: 1, limit: 1000 } };
    }
    if (d.includes('EmotesByIds')) {
      if (readFails > 0) {
        readFails--;
        throw new ApiError('Down.', 'offline');
      }
      return { emotes: vars.ids!.filter((id) => !missing.has(id)).map((id) => emote(id, removed.has(id) ? { deleted: { at: '2027-01-01T00:00:00Z' } } : answers[id])) };
    }
    if (d.includes('MyEmotes')) return { myEmotes: { items: [], total: 0 } };
    if (d.includes('AccountEmotes')) return { accountEmotes: { items: [], total: 0 } };
    return new Promise(() => {});
  });
  forgetMe();
  session.known = true;
  session.me = { id: `F${++account}`, createdAt: '', permissions: [], identities: [] } as unknown as typeof session.me;
});
afterEach(() => {
  cleanup();
  forgetMe();
});

const grid = () => screen.findByRole('list', { name: 'Favorite emotes' });
const tiles = async () => within(await grid()).getAllByRole('listitem');

it('lists your cyex.tv favorites and counts the rest on your own uploads', async () => {
  keys = ['cyextv:E1', '7tv:a', 'bttv:b', 'twitch:c', 'cyextv:E2'];
  render(MyUploads, {});
  expect(await tiles()).toHaveLength(2);
  expect(screen.getByRole('heading', { name: 'Favorites' })).not.toBeNull();
  expect(screen.getByText('3 from 7TV, BTTV, FFZ, Twitch and Kick, shown in the extension')).not.toBeNull();
  expect(reads()).toEqual([['E1', 'E2']]);
});

it('is never shown or asked for on someone else’s account, staff included', async () => {
  session.me = { ...session.me!, permissions: ['accounts.view_private', 'editors.manage_any', 'emotes.view_deleted', 'users.view'] };
  keys = ['cyextv:E1'];
  render(MyUploads, { accountId: 'OTHER', name: 'lumen_fox' });
  await screen.findByText('No emotes yet');
  expect(screen.queryByRole('heading', { name: 'Favorites' })).toBeNull();
  expect(asked('FavoriteEmotes')).toEqual([]);
  expect(reads()).toEqual([]);
});

it('says there are none', async () => {
  render(MyUploads, {});
  expect(await screen.findByText('No favorites yet.')).not.toBeNull();
  expect(reads()).toEqual([]);
});

it('reads 1.000 favorites a hundred at a time, as they are shown', async () => {
  const user = userEvent.setup();
  keys = Array.from({ length: 1000 }, (_, i) => `cyextv:E${i}`);
  render(MyUploads, {});
  expect(await tiles()).toHaveLength(100);
  expect(reads().map((b) => b.length)).toEqual([100]);
  await user.click(screen.getByRole('button', { name: 'Show 100 more' }));
  await waitFor(async () => expect(await tiles()).toHaveLength(200));
  expect(reads().map((b) => b.length)).toEqual([100, 100]);
  expect(reads()[1][0]).toBe('E100');
});

it('leaves out emotes deleted since', async () => {
  keys = ['cyextv:E1', 'cyextv:E2', 'cyextv:E3'];
  missing = new Set(['E1']);
  removed = new Set(['E3']);
  render(MyUploads, {});
  expect(await tiles()).toHaveLength(1);
  expect((await grid()).textContent).toContain('nE2');
});

it('is empty when every one of them is gone', async () => {
  keys = ['cyextv:E1'];
  missing = new Set(['E1']);
  render(MyUploads, {});
  expect(await screen.findByText('No favorites yet.')).not.toBeNull();
});

it('only counts other platforms’ favorites', async () => {
  keys = Array.from({ length: 12 }, (_, i) => `7tv:${i}`);
  render(MyUploads, {});
  expect(await screen.findByText('12 from 7TV, BTTV, FFZ, Twitch and Kick, shown in the extension')).not.toBeNull();
  expect(screen.queryByText('No favorites yet.')).toBeNull();
  expect(screen.queryByRole('list', { name: 'Favorite emotes' })).toBeNull();
  expect(reads()).toEqual([]);
});

it('drops a tile as soon as it stops being a favorite', async () => {
  keys = ['cyextv:E1', 'cyextv:E2'];
  render(MyUploads, {});
  expect(await tiles()).toHaveLength(2);
  await favorites.set('cyextv:E1', false);
  await waitFor(async () => expect(await tiles()).toHaveLength(1));
  expect(reads()).toHaveLength(1);
});

it('can try again when the list could not be read', async () => {
  const user = userEvent.setup();
  keys = ['cyextv:E1'];
  listFails = true;
  render(MyUploads, {});
  const again = await screen.findByRole('button', { name: /try again/i });
  expect(screen.queryByText('No favorites yet.')).toBeNull();
  listFails = false;
  await user.click(again);
  expect(await tiles()).toHaveLength(1);
});

it('can try again when the emotes could not be read', async () => {
  const user = userEvent.setup();
  keys = ['cyextv:E1'];
  readFails = 1;
  render(MyUploads, {});
  await user.click(await screen.findByRole('button', { name: /try again/i }));
  expect(await tiles()).toHaveLength(1);
  expect(reads()).toHaveLength(2);
});

it('never shows someone else’s private or refused emote, even to staff the API would answer', async () => {
  session.me = { ...session.me!, permissions: ['emotes.review'] };
  const other = { id: 'OTHER', displayName: 'lumen_fox' };
  const mine = { id: session.me!.id, displayName: 'quietoak' };
  keys = ['cyextv:P', 'cyextv:V', 'cyextv:R', 'cyextv:T', 'cyextv:MINE', 'cyextv:OPEN'];
  answers = {
    P: { owner: other, flags: { private: true, zeroWidth: false, wide: false } },
    V: { owner: other, visibility: 'PRIVATE' },
    R: { owner: other, state: 'REJECTED' },
    T: { owner: other, state: 'TAKEN_DOWN' },
    MINE: { owner: mine, visibility: 'PRIVATE' },
    OPEN: { owner: other },
  };
  render(MyUploads, {});
  expect(await tiles()).toHaveLength(2);
  expect([...(await grid()).querySelectorAll('a.tile')].map((a) => a.getAttribute('href'))).toEqual(['/emotes/MINE', '/emotes/OPEN']);
});

it('shows a merged favorite as the emote it was merged into, once', async () => {
  keys = ['cyextv:OLD', 'cyextv:NEW'];
  answers = { OLD: { name: 'nNEW', mergedInto: 'NEW' } };
  render(MyUploads, {});
  expect(await tiles()).toHaveLength(1);
  expect((await grid()).querySelector('a.tile')?.getAttribute('href')).toBe('/emotes/NEW');
});
