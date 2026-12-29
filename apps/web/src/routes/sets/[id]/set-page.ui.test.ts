// The public set page in the Inspector shape (redesign, 2026/11/21): the panel holds the actions,
// the facts and the set's editors (only for whoever the API answers: here the owner); no chat preview
// and no visibility row (every set is public). The grid is the browse grid, with its Select switch.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';
import Page from './+page.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/sets/S1'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn() }));

const OWNER = { id: 'OWN', displayName: 'quietoak', avatar: null };
const pic = (id: string, name: string) => ({ id, name, host: `https://cdn.example/${id}`, animated: false, files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }], owner: OWNER, flags: 0, state: 'APPROVED' });
const member = (id: string, name: string) => ({ name, zeroWidth: false, addedAt: '2026-11-01T00:00:00Z', emote: pic(id, name) });
const SET = {
  id: 'S1', name: 'Main', kind: 'CHANNEL', visibility: 'LISTED', capacity: 1000, slotsUsed: 2, createdAt: '2026-11-10T10:00:00Z', owner: OWNER, tags: [], isDefault: false, capacityOverride: null,
  emotes: [member('E1', 'Pog'), member('E2', 'Kappa')],
};
// The page's own load result, loosely typed for the test (enums as strings).
const data = { id: 'S1', set: SET, meta: {} } as unknown as import('./$types').PageData;

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: string) => {
    if (doc.includes('query SetEditors')) return { setEditors: [{ id: 'NORA', displayName: 'nora_byte', avatar: null }] };
    if (doc.includes('query MySets')) return { mySets: [], editorSets: [], editorOf: [] };
    return {};
  });
  session.known = true;
});
afterEach(() => {
  cleanup();
  session.me = null;
});

describe('set page', () => {
  it('tells in each tile’s tooltip when the emote was added', () => {
    session.me = null;
    const { container } = render(Page, { data });
    const tip = container.querySelector('a.tile')?.getAttribute('title') ?? '';
    expect(tip).toMatch(/\nAdded (\d+ days ago|\d{4}\/\d{2}\/\d{2})$/);
  });

  it('says so when the set could not be read, and reads it again', async () => {
    session.me = null;
    let down = true;
    gql.mockImplementation(async (doc: string) => {
      if (!doc.includes('query PublicSet')) return {};
      if (down) throw new ApiError('The site is busy. Try again.', 'busy');
      return { set: SET };
    });
    render(Page, { data: { ...data, set: null } as unknown as import('./$types').PageData });
    await screen.findByText('The site is busy. Try again.');
    expect(screen.queryByText('Set not found.')).toBeNull();
    down = false;
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await screen.findByRole('complementary', { name: 'About Main' });
  });

  it('shows the actions and facts in the panel (no chat preview), the set menu button, and the grid with Select', async () => {
    session.me = null;
    render(Page, { data });
    const panel = screen.getByRole('complementary', { name: 'About Main' });
    expect(within(panel).getByRole('heading', { name: 'Actions' })).toBeTruthy();
    expect(within(panel).getAllByRole('link', { name: 'Sign in to clone' }).length).toBe(1);
    expect(within(panel).getByRole('heading', { name: 'Details' })).toBeTruthy();
    expect(within(panel).getByText('Channel set')).toBeTruthy();
    expect(within(panel).queryByText('Listed')).toBeNull();
    expect(within(panel).getByRole('meter', { name: 'How full' })).toBeTruthy();
    expect(within(panel).queryByRole('heading', { name: 'Chat preview' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Set actions for Main' })).toBeTruthy();
    // Signed out: no editors block, and nobody is asked for them.
    expect(within(panel).queryByRole('heading', { name: /Editors/ })).toBeNull();
    expect(gql.mock.calls.some(([d]) => String(d).includes('query SetEditors'))).toBe(false);
    expect(screen.getByRole('switch', { name: 'Select' })).toBeTruthy();
    expect(screen.getByRole('list', { name: 'Emotes in Main' })).toBeTruthy();
  });

  it('name clashes: only for who may edit; nothing is asked until Check names; rows and the empty state', async () => {
    session.me = null;
    const { unmount } = render(Page, { data });
    expect(screen.queryByRole('heading', { name: 'Name clashes' })).toBeNull();
    unmount();
    session.me = { id: 'OWN', permissions: [], identities: [{ displayName: 'quietoak' }] } as unknown as typeof session.me;
    const kappa = { name: 'Kappa', zeroWidth: false, addedAt: '2026-11-01T00:00:00Z', emote: pic('E2', 'Kappa') };
    gql.mockImplementation(async (doc: string) => {
      if (doc.includes('query SetEditors')) return { setEditors: [] };
      if (doc.includes('query MySets')) return { mySets: [], editorSets: [], editorOf: [] };
      if (doc.includes('query SetNameClashes'))
        return { setNameClashes: { channel: 'quietoak', checked: ['SEVEN_TV'], unavailable: ['FFZ'], note: null,
          clashes: [{ name: 'Kappa', emote: kappa, sources: [{ provider: 'SEVEN_TV', scope: 'CHANNEL' }, { provider: 'BTTV', scope: 'GLOBAL' }] }] } };
      return {};
    });
    render(Page, { data });
    const panel = screen.getByRole('complementary', { name: 'About Main' });
    expect(within(panel).getByRole('heading', { name: 'Name clashes' })).toBeTruthy();
    expect(gql.mock.calls.some(([d]) => String(d).includes('query SetNameClashes'))).toBe(false);
    await userEvent.click(within(panel).getByRole('button', { name: 'Check names' }));
    await waitFor(() => expect(within(panel).getByText('also on 7TV channel set and BTTV global set')).toBeTruthy());
    expect(within(panel).getByText('Kappa')).toBeTruthy();
    expect(within(panel).getByText(/Couldn’t read FFZ just now/)).toBeTruthy();
    // The empty state.
    gql.mockImplementation(async (doc: string) => (doc.includes('query SetNameClashes') ? { setNameClashes: { channel: 'quietoak', checked: ['SEVEN_TV'], unavailable: [], note: null, clashes: [] } } : doc.includes('query SetEditors') ? { setEditors: [] } : { mySets: [], editorSets: [], editorOf: [] }));
    await userEvent.click(within(panel).getByRole('button', { name: 'Check again' }));
    await waitFor(() => expect(within(panel).getByText('No clashes.')).toBeTruthy());
  });

  it('for the owner: Edit and the set’s editors', async () => {
    session.me = { id: 'OWN', permissions: [], identities: [{ displayName: 'quietoak' }] } as unknown as typeof session.me;
    render(Page, { data });
    const panel = screen.getByRole('complementary', { name: 'About Main' });
    expect(within(panel).getByRole('button', { name: 'Edit' })).toBeTruthy();
    await waitFor(() => expect(within(panel).getByRole('heading', { name: /Editors/ })).toBeTruthy());
    expect(within(panel).getAllByText('nora_byte').length).toBeGreaterThan(0);
    expect(within(panel).getByRole('link', { name: 'Manage' }).getAttribute('href')).toBe('/me/settings/editors');
  });

  it('sorts the loaded emotes by view only, and remembers the choice', async () => {
    localStorage.clear();
    const user = userEvent.setup();
    render(Page, { data });
    const names = () => [...screen.getByRole('list', { name: 'Emotes in Main' }).querySelectorAll('li')].map((li) => li.textContent ?? '');
    const before = names();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Sort emotes' }), 'name');
    const sorted = names();
    expect(sorted.findIndex((t) => t.includes('Kappa'))).toBeLessThan(sorted.findIndex((t) => t.includes('Pog')));
    expect(before.findIndex((t) => t.includes('Pog'))).toBeLessThan(before.findIndex((t) => t.includes('Kappa')));
    expect(localStorage.getItem('cyex.sets.sort')).toBe('name');
    localStorage.clear();
  });

  it('turning Select on shows the selection bar; Escape with nothing picked turns it off', async () => {
    const user = userEvent.setup();
    render(Page, { data });
    await user.click(screen.getByRole('switch', { name: 'Select' }));
    expect((screen.getByRole('switch', { name: 'Select' }) as HTMLInputElement).checked).toBe(true);
    await waitFor(() => expect(screen.getByText(/selected/)).toBeTruthy());
    (document.activeElement as HTMLElement).blur();
    await user.keyboard('{Escape}');
    expect((screen.getByRole('switch', { name: 'Select' }) as HTMLInputElement).checked).toBe(false);
  });

  it('the tile menu: the owner may remove from this set and delete their emote; a visitor may do neither', async () => {
    const { fireEvent } = await import('@testing-library/svelte');
    session.me = { id: 'OWN', permissions: [], identities: [] } as unknown as typeof session.me;
    const view = render(Page, { data });
    const tile = () => document.querySelector('li[data-id="E1"] .tile')!;
    await fireEvent.contextMenu(tile(), { clientX: 30, clientY: 30 });
    expect(screen.getByRole('menuitem', { name: 'Remove from this set' })).toBeTruthy();
    expect(screen.getByRole('menuitem', { name: 'Delete emote' })).toBeTruthy();
    view.unmount();

    session.me = { id: 'VISITOR', permissions: [], identities: [] } as unknown as typeof session.me;
    render(Page, { data });
    await fireEvent.contextMenu(tile(), { clientX: 30, clientY: 30 });
    expect(screen.getByRole('menu')).toBeTruthy();
    expect(screen.queryByRole('menuitem', { name: 'Remove from this set' })).toBeNull();
    expect(screen.queryByRole('menuitem', { name: 'Delete emote' })).toBeNull();
  });

  it('search inside the set narrows the grid and says how many match', async () => {
    const user = userEvent.setup();
    render(Page, { data });
    await user.type(screen.getByRole('searchbox', { name: 'Search this set' }), 'kap');
    expect(screen.getByText(/1 of 2/)).toBeTruthy();
  });
});

describe('a set too big for one answer', () => {
  let n = 0;
  let all: ReturnType<typeof member>[] = [];
  /** Pages wait here until the test lets them go. */
  let gates: Map<number, () => void>;
  let open: boolean;
  let broken: number;
  let asked: number[];
  const big = () => {
    all = Array.from({ length: 2450 }, (_, i) => member(`B${i}`, i === 2300 ? 'Zebra' : i === 2301 ? 'Aardvark' : `emote${String(i).padStart(4, '0')}`));
    const id = `BIG${++n}`;
    return { id, set: { ...SET, id, version: 1, capacity: 10000, slotsUsed: 2450, emotes: [] }, meta: {} } as unknown as import('./$types').PageData;
  };
  const free = (page: number) => waitFor(() => gates.has(page) || expect.fail(`page ${page} wasn’t asked for`)).then(() => gates.get(page)!());
  const tiles = () => screen.getByRole('list', { name: 'Emotes in Main' }).querySelectorAll('li[data-id]').length;

  beforeEach(() => {
    localStorage.clear();
    session.me = null;
    gates = new Map();
    open = false;
    broken = 0;
    asked = [];
    gql.mockImplementation(async (doc: string, v: { page: number; perPage: number }) => {
      if (!doc.includes('query SetEmotes')) return {};
      asked.push(v.page);
      if (!open) await new Promise<void>((go) => gates.set(v.page, go));
      if (broken === v.page) throw new ApiError('Something broke.', 'server');
      return { setEmotes: { total: all.length, items: all.slice((v.page - 1) * v.perPage, v.page * v.perPage) } };
    });
  });

  it('shows the first emotes at once and says that more is loading until all are there', async () => {
    const { container } = render(Page, { data: big() });
    // The number is the set's own from the start, never what is loaded.
    expect(container.querySelector('.total')?.textContent?.replace(/\s+/g, ' ').trim()).toBe('2.450 emotes');
    expect(screen.queryByText('This set is empty.')).toBeNull();
    expect(screen.getByText('Loading all 2.450 emotes. So far: 0')).toBeTruthy();
    await free(1);
    await waitFor(() => expect(tiles()).toBe(120));
    expect(screen.getByText('Loading all 2.450 emotes. So far: 200')).toBeTruthy();
    const first = container.querySelector('li[data-id]');
    open = true;
    for (const go of gates.values()) go();
    await waitFor(() => expect(screen.queryByText(/So far/)).toBeNull());
    expect(container.querySelector('li[data-id]')).toBe(first);
    expect(container.querySelector('.total')?.textContent?.replace(/\s+/g, ' ').trim()).toBe('2.450 emotes');
    expect(asked).toHaveLength(13);
  });

  it('search says it is still looking, and finds what comes late', async () => {
    const user = userEvent.setup();
    render(Page, { data: big() });
    await free(1);
    await waitFor(() => expect(tiles()).toBe(120));
    await user.type(screen.getByRole('searchbox', { name: 'Search this set' }), 'zebra');
    expect(screen.queryByText(/Nothing matches/)).toBeNull();
    expect(screen.getByText('Searching the set…')).toBeTruthy();
    expect(screen.getByText('Searching all 2.450 emotes. So far: 200')).toBeTruthy();
    open = true;
    for (const go of gates.values()) go();
    await waitFor(() => expect(tiles()).toBe(1));
    expect(screen.getByText(/1 of 2\.450/)).toBeTruthy();
  });

  it('sorts once all are there', async () => {
    const user = userEvent.setup();
    const { container } = render(Page, { data: big() });
    await free(1);
    await waitFor(() => expect(tiles()).toBe(120));
    await user.selectOptions(screen.getByRole('combobox', { name: 'Sort emotes' }), 'name');
    expect(container.querySelector<HTMLElement>('li[data-id]')?.dataset.id).toBe('B0');
    expect(screen.getByText('Sorts once all 2.450 are here. So far: 200')).toBeTruthy();
    open = true;
    for (const go of gates.values()) go();
    await waitFor(() => expect(container.querySelector<HTMLElement>('li[data-id]')?.dataset.id).toBe('B2301'));
    localStorage.clear();
  });

  it('a page that fails twice says so with the API’s words, and Try again reads the rest', async () => {
    open = true;
    broken = 3;
    const user = userEvent.setup();
    const { container } = render(Page, { data: big() });
    await waitFor(() => expect(screen.getByText('Only 400 of 2.450 loaded.')).toBeTruthy(), { timeout: 3000 });
    expect(container.querySelector('.total')?.textContent).toMatch(/2\.450/);
    await user.type(screen.getByRole('searchbox', { name: 'Search this set' }), 'zebra');
    expect(screen.getByText('Couldn’t load this set’s emotes.')).toBeTruthy();
    expect(screen.getByText(/Something broke\./)).toBeTruthy();
    broken = 0;
    await user.click(screen.getAllByRole('button', { name: 'Try again' })[0]);
    await waitFor(() => expect(tiles()).toBe(1));
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
  });

  it('stops reading when the page is left', async () => {
    const { unmount } = render(Page, { data: big() });
    await free(1);
    await waitFor(() => expect(asked).toHaveLength(5));
    unmount();
    open = true;
    for (const go of gates.values()) go();
    await new Promise((r) => setTimeout(r, 30));
    expect(asked).toHaveLength(5);
  });
});
