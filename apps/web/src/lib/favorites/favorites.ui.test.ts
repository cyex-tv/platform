// Favorite emotes: the shared store (loaded once, changes shown at once and put back when refused)
// and the hearts on the emote page and in the tile menu.
import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import TileMenu from '$lib/components/browse/TileMenu.svelte';
import EmoteView from '$lib/components/emote/EmoteView.svelte';
import FavoriteButton from '$lib/components/emote/FavoriteButton.svelte';
import { changeFavoriteEmotes, myFavoriteEmotes } from '$lib/queries/favorites';
import { toasts } from '$lib/tool/notices.svelte';
import { forgetMe, session } from '$lib/tool/session.svelte';
import { favorites } from './store.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/emotes/E1'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn() }));

type Change = { add?: string[]; remove?: string[] };
type Held = { change: Change; ok: () => void; fail: (code: string) => void };

/** The account on the server, and the changes held back until the test answers them. */
let server: string[] = [];
let version = 0;
let held: Held[] = [];
let hold = false;
const answer = () => ({ keys: [...server], version, limit: 1000 });
const apply = (c: Change) => {
  for (const k of c.add ?? []) if (!server.includes(k)) (server.push(k), version++);
  for (const k of c.remove ?? []) if (server.includes(k)) (server.splice(server.indexOf(k), 1), version++);
  return { changeFavoriteEmotes: { version } };
};
const sent = () => gql.mock.calls.filter(([d]) => d === changeFavoriteEmotes).map(([, v]) => v);
const reads = () => gql.mock.calls.filter(([d]) => d === myFavoriteEmotes).length;

let account = 0;
const signIn = () => (session.me = { id: `A${++account}`, createdAt: '', permissions: [], identities: [] } as unknown as typeof session.me);
const load = async () => {
  favorites.ensure();
  await waitFor(() => expect(favorites.loaded).toBe(true));
};

beforeEach(() => {
  server = [];
  version = 0;
  held = [];
  hold = false;
  toasts.splice(0);
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, vars: Change) => {
    if (doc === myFavoriteEmotes) return { myFavoriteEmotes: answer() };
    if (doc !== changeFavoriteEmotes) return new Promise(() => {});
    if (!hold) return apply(vars);
    return new Promise((resolve, reject) => {
      held.push({ change: vars, ok: () => resolve(apply(vars)), fail: (code) => reject(new ApiError('Refused.', code)) });
    });
  });
  forgetMe();
  session.known = true;
  signIn();
});
afterEach(() => {
  cleanup();
  forgetMe();
});

describe('the favorites store', () => {
  it('reads once per account, and nothing signed out', async () => {
    server = ['7tv:abc', 'cyextv:E1'];
    favorites.ensure();
    await load();
    favorites.ensure();
    expect(reads()).toBe(1);
    expect(favorites.keys).toEqual(['7tv:abc', 'cyextv:E1']);
    session.me = null;
    expect(favorites.keys).toEqual([]);
    expect(favorites.has('cyextv:E1')).toBe(false);
    favorites.ensure();
    expect(reads()).toBe(1);
    expect(await favorites.set('cyextv:E2', true)).toBe(false);
    expect(sent()).toEqual([]);
  });

  it('says when the list could not be read, and reads again when asked', async () => {
    gql.mockRejectedValueOnce(new ApiError('Down.', 'offline'));
    await favorites.load();
    expect(favorites.failed).toBe(true);
    server = ['cyextv:E1'];
    await favorites.load();
    expect(favorites.failed).toBe(false);
    expect(favorites.keys).toEqual(['cyextv:E1']);
  });

  it('shows a change at once and puts it back with a message when refused', async () => {
    await load();
    hold = true;
    const done = favorites.set('cyextv:E1', true);
    expect(favorites.has('cyextv:E1')).toBe(true);
    await waitFor(() => expect(held).toHaveLength(1));
    held[0].fail('internal');
    expect(await done).toBe(false);
    expect(favorites.has('cyextv:E1')).toBe(false);
    expect(toasts.map((t) => [t.text, t.error])).toEqual([['Refused.', true]]);
  });

  it('names the limit when the list is full', async () => {
    await load();
    hold = true;
    const done = favorites.set('cyextv:E1', true);
    await waitFor(() => expect(held).toHaveLength(1));
    held[0].fail('favorites_full');
    await done;
    expect(toasts[0].text).toBe('You can have up to 1.000 favorites. Remove one to add another.');
  });

  it('sends overlapping changes one at a time, and a failure undoes only its own', async () => {
    await load();
    hold = true;
    const a = favorites.set('cyextv:A', true);
    const off = favorites.set('cyextv:A', false);
    const b = favorites.set('cyextv:B', true);
    expect(favorites.keys).toEqual(['cyextv:B']);
    await waitFor(() => expect(held).toHaveLength(1));
    // The first press on A was overtaken before it left: only the later one is sent.
    expect(held[0].change).toEqual({ remove: ['cyextv:A'] });
    held[0].fail('internal');
    await waitFor(() => expect(held).toHaveLength(2));
    held[1].ok();
    expect([await a, await off, await b]).toEqual([true, false, true]);
    expect(favorites.keys).toEqual(['cyextv:B']);
  });

  it('keeps a later press while an earlier answer arrives', async () => {
    await load();
    hold = true;
    void favorites.set('cyextv:A', true);
    await waitFor(() => expect(held).toHaveLength(1));
    const off = favorites.set('cyextv:A', false);
    held[0].ok();
    await waitFor(() => expect(held).toHaveLength(2));
    expect(favorites.has('cyextv:A')).toBe(false);
    held[1].ok();
    await off;
    expect(server).toEqual([]);
    expect(favorites.keys).toEqual([]);
  });

  it('reads again after a lost answer, since the change may have happened', async () => {
    await load();
    hold = true;
    const done = favorites.set('cyextv:A', true);
    await waitFor(() => expect(held).toHaveLength(1));
    server = ['cyextv:A'];
    version = 1;
    held[0].fail('timeout');
    await done;
    await waitFor(() => expect(favorites.has('cyextv:A')).toBe(true));
  });

  it('toggles on the version alone, and reads again when it is not the expected one', async () => {
    await load();
    await favorites.set('cyextv:A', true);
    expect(reads()).toBe(1);
    expect(favorites.keys).toEqual(['cyextv:A']);
    // Another device added one meanwhile.
    server.push('7tv:abc');
    version++;
    await favorites.set('cyextv:B', true);
    await waitFor(() => expect(favorites.keys).toEqual(['cyextv:A', '7tv:abc', 'cyextv:B']));
    expect(reads()).toBe(2);
    // A lower version is as much a reason as a higher one.
    server = [];
    version = 0;
    await favorites.set('cyextv:C', true);
    await waitFor(() => expect(favorites.keys).toEqual(['cyextv:C']));
    expect(reads()).toBe(3);
  });

  it('never sends a waiting change for the next account', async () => {
    await load();
    hold = true;
    void favorites.set('cyextv:A', true);
    const waiting = favorites.set('cyextv:B', true);
    await waitFor(() => expect(held).toHaveLength(1));
    signIn();
    favorites.ensure();
    held[0].ok();
    expect(await waiting).toBe(false);
    expect(sent()).toEqual([{ add: ['cyextv:A'] }]);
  });
});

describe('the heart', () => {
  it('is a pressed button that works from the keyboard', async () => {
    const user = userEvent.setup();
    render(FavoriteButton, { emoteId: 'E1' });
    const heart = screen.getByRole('button', { name: 'Favorite' });
    expect(heart.getAttribute('aria-pressed')).toBe('false');
    await user.tab();
    await user.keyboard('{Enter}');
    expect(heart.getAttribute('aria-pressed')).toBe('true');
    await waitFor(() => expect(server).toEqual(['cyextv:E1']));
    await user.keyboard(' ');
    expect(heart.getAttribute('aria-pressed')).toBe('false');
    await waitFor(() => expect(server).toEqual([]));
  });

  it('leads to sign-in when signed out', () => {
    session.me = null;
    render(FavoriteButton, { emoteId: 'E1' });
    expect(screen.getByRole('link', { name: 'Sign in to favorite' }).getAttribute('href')).toBe('/signin?back=%2Femotes%2FE1');
  });

  const emote = (over: Record<string, unknown> = {}) =>
    ({
      id: 'E1', name: 'wave', state: 'APPROVED', animated: false, tags: [], host: 'https://cdn.example/E1', createdAt: '2026-11-17T10:00:00.000Z',
      channelCount: 0, visibility: 'PUBLIC', flags: { zeroWidth: false, private: false, wide: false }, owner: null,
      files: [{ name: '1x.webp', format: 'WEBP', scale: 1, width: 32, height: 32, size: 900, isStatic: false }],
      ...over,
    }) as never;
  const view = (e: never) => render(EmoteView, { emote: e, more: [], channels: null, channelCount: 0, back: { href: '/search', label: 'All emotes', back: false } });

  it('is on the emote page, in the header and the phone bar, but not for a deleted emote', () => {
    view(emote());
    expect(screen.getAllByRole('button', { name: 'Favorite' })).toHaveLength(2);
    cleanup();
    view(emote({ deleted: { at: '2026-11-18T10:00:00.000Z' } }));
    expect(screen.queryByRole('button', { name: 'Favorite' })).toBeNull();
  });

  it('is a checkable row in the tile menu', async () => {
    const user = userEvent.setup();
    server = ['cyextv:E1'];
    const onclose = vi.fn();
    render(TileMenu, { emotes: [emote()], x: 10, y: 10, selecting: false, onclose });
    const row = screen.getByRole('menuitemcheckbox', { name: 'Favorite' });
    await waitFor(() => expect(row.getAttribute('aria-checked')).toBe('true'));
    await user.click(row);
    expect(onclose).toHaveBeenCalledWith(true);
    await waitFor(() => expect(server).toEqual([]));
    await waitFor(() => expect(toasts.map((t) => t.text)).toContain('Removed wave from favorites.'));
  });

  it('offers sign-in in the tile menu when signed out', () => {
    session.me = null;
    render(TileMenu, { emotes: [emote()], x: 10, y: 10, selecting: false, onclose: vi.fn() });
    expect(screen.getByRole('menuitem', { name: 'Sign in to favorite' }).getAttribute('href')).toContain('/signin?back=');
    expect(screen.queryByRole('menuitemcheckbox')).toBeNull();
  });
});
