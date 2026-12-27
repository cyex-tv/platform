// The profile's sections are separate chunks: Uploaded emotes is part of the page, every other tab
// loads when it is asked for. Moving to Emote sets (the address changes, no new page load) loads the
// section and shows its content; the page's load fetches the one the address asks for.
import { cleanup, render, screen } from '@testing-library/svelte';
import { SvelteURL } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './[id]/[[tab]]/+page.svelte';
import { goto } from '$app/navigation';
import { forgetProfile } from '$lib/profile/data.svelte';
import { lazySection, preloadFor } from '$lib/profile/sections/lazy.svelte';
import { session } from '$lib/tool/session.svelte';

const { gql, url } = vi.hoisted(() => ({ gql: vi.fn(), url: { current: null as unknown as URL } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { get url() { return url.current; }, data: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const data = {
  id: 'U1',
  profile: { identities: [], activeSets: [], editors: [], roles: [], createdAt: '2026-11-10T09:00:00Z' },
  creator: { id: 'U1', displayName: 'nora', avatar: null },
  look: { badge: null, paint: null },
  items: [],
  total: 0,
  error: null,
  meta: {},
};

beforeEach(() => {
  forgetProfile();
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    const q = String(doc);
    if (q.includes('accountSets')) return { accountSets: [{ id: 'S1', name: 'Winter set', kind: 'CHANNEL', capacity: 100, slotsUsed: 3, active: false, preview: [] }] };
    return {};
  });
  url.current = new SvelteURL('http://x/users/U1');
});
afterEach(() => {
  vi.mocked(goto).mockClear();
  cleanup();
  session.me = null;
});

describe('profile tabs', () => {
  it('a tab opened after the page is there shows its section', async () => {
    render(Page, { data: data as never });
    expect(screen.getByRole('link', { name: /Emote sets/ })).toBeTruthy();
    // What the router does when a tab link is followed: the address changes, the page stays.
    url.current.pathname = '/users/U1/sets';
    // The section's code loads first, which takes a while when every test runs at once.
    expect(await screen.findByText('Winter set', {}, { timeout: 4000 })).toBeTruthy();
    expect(screen.getByRole('link', { name: /Emote sets/ }).getAttribute('aria-current')).toBe('page');
    expect(screen.queryByText('Loading…')).toBeNull();
  });

  it('the page’s load fetches the section the address asks for: public ones on the server, all in the browser', async () => {
    await preloadFor('activity', true);
    expect(lazySection('activity')).toBeDefined();
    await preloadFor('editors', true);
    expect(lazySection('editors')).toBeUndefined();
    await preloadFor('editors', false);
    expect(lazySection('editors')).toBeDefined();
  });

  it('the owner always has an Overview tab, whichever section they are on and wherever they came from', async () => {
    session.me = { id: 'U1', createdAt: '2026-11-10T12:00:00.000Z', permissions: [], roles: [], identities: [] } as unknown as typeof session.me;
    for (const s of [null, 'sets', 'cosmetics']) {
      url.current = new SvelteURL(`http://x/users/U1${s ? `/${s}` : ''}`);
      render(Page, { data: data as never });
      const nav = screen.getByRole('navigation', { name: /profile$/ });
      const first = nav.querySelector('a');
      expect(first?.getAttribute('aria-label')).toBe('Overview');
      expect(first?.getAttribute('href')).toBe('/users/U1/overview');
      // With no tab in the address the owner opens Overview, so that is the one current tab; on any other tab it is not.
      expect(first?.getAttribute('aria-current')).toBe(s ? null : 'page');
      cleanup();
    }
  });

  it('the owner has no Notifications tab, except as the current one while on it', () => {
    session.me = { id: 'U1', createdAt: '2026-11-10T12:00:00.000Z', permissions: [], roles: [], identities: [] } as unknown as typeof session.me;
    for (const s of ['sets', 'notifications']) {
      url.current = new SvelteURL(`http://x/users/U1/${s}`);
      render(Page, { data: data as never });
      const nav = screen.getByRole('navigation', { name: /profile$/ });
      const tab = nav.querySelector('a[href="/users/U1/notifications"]');
      expect(tab?.getAttribute('aria-current') ?? null).toBe(s === 'notifications' ? 'page' : null);
      expect(!!tab).toBe(s === 'notifications');
      cleanup();
    }
  });

  it('a direct load of /users/<id>/<tab> opens that tab, and the tabs are plain links', async () => {
    url.current = new SvelteURL('http://x/users/U1/sets');
    render(Page, { data: data as never });
    expect(await screen.findByText('Winter set')).toBeTruthy();
    const sets = screen.getByRole('link', { name: /Emote sets/ });
    expect(sets.getAttribute('href')).toBe('/users/U1/sets');
    expect(sets.getAttribute('aria-current')).toBe('page');
    expect(goto).not.toHaveBeenCalled();
  });

  // A wide window shows a picked emote in the side panel, but not in Uploads (owner, 2026/12/24).
  it('an upload opens its own page, not the side panel', async () => {
    vi.stubGlobal('matchMedia', (query: string) => ({ matches: true, media: query, addEventListener: vi.fn(), removeEventListener: vi.fn() }));
    try {
      url.current = new SvelteURL('http://x/users/U1/uploads?e=E1');
      const items = [{ id: 'E1', name: 'fernYawn', host: 'https://cdn.example/E1', animated: false, files: [], owner: data.creator }];
      render(Page, { data: { ...data, items, total: 1, uploadsPage: 1, uploadsPerPage: 40 } as never });
      expect(screen.queryByText('Selected emote')).toBeNull();
      const tile = document.querySelector<HTMLAnchorElement>('a.tile')!;
      expect(tile.getAttribute('href')).toBe('/emotes/E1');
      let left: boolean | null = null;
      tile.addEventListener('click', (e) => { left = !e.defaultPrevented; e.preventDefault(); });
      tile.click();
      expect(left).toBe(true);
      expect(goto).not.toHaveBeenCalled();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('an old ?s=<tab> address is put right in place, other parameters kept', () => {
    url.current = new SvelteURL('http://x/users/U1?s=sets&page=2');
    render(Page, { data: data as never });
    expect(goto).toHaveBeenCalledWith('/users/U1/sets?page=2', expect.objectContaining({ replaceState: true }));
  });

  it('an unknown tab shows the default tab and its address goes back to the bare one', () => {
    url.current = new SvelteURL('http://x/users/U1/nope');
    render(Page, { data: data as never });
    expect(screen.getByRole('link', { name: /Active/ }).getAttribute('aria-current')).toBe('page');
    expect(goto).toHaveBeenCalledWith('/users/U1', expect.objectContaining({ replaceState: true }));
  });

  it('everyone else has no Overview tab', () => {
    render(Page, { data: data as never });
    expect(screen.queryByRole('link', { name: 'Overview' })).toBeNull();
  });
});
