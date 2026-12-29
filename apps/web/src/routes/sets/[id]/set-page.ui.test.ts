// The public set page in the Inspector shape (redesign, 2026/11/21): the panel holds the actions,
// the facts and the set's editors (only for whoever the API answers: here the owner); no chat preview
// and no visibility row (every set is public). The grid is the browse grid, with its Select switch.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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
