// The emote grids (2026/11/30): numbered pages under them (Pagination), one square tile per emote
// (wide ones too), the tile menu with what each viewer may do (Remove from this set, Delete
// emote), and the compact confirm bubble.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetMe, session } from '$lib/tool/session.svelte';
import EmoteGrid from './EmoteGrid.svelte';
import Pagination from './Pagination.svelte';
import TileMenu from './browse/TileMenu.svelte';
import Confirm from '$lib/tool/Confirm.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/U1'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn() }));

const OWNER = { id: 'OWN', displayName: 'quietoak' };
const emote = (id: string, w = 32, h = 32) => ({
  id, name: `n${id}`, host: `https://cdn.example/${id}`, animated: false, owner: OWNER,
  files: [{ name: '1x.webp', width: w, height: h, isStatic: false }], flags: null,
});
const me = (id: string, permissions: string[] = []) => ({ id, createdAt: '', permissions, identities: [] }) as unknown as typeof session.me;

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    const d = String(doc);
    if (d.includes('EditorOf')) return { editorOf: [] };
    if (d.includes('MySets')) return { mySets: [], editorSets: [], editorOf: [], myChannels: [] };
    if (d.includes('DeleteEmote')) return { deleteEmote: true };
    return {};
  });
  forgetMe();
  session.known = true;
});
afterEach(() => {
  cleanup();
  forgetMe();
});

describe('Pagination', () => {
  const props = (page: number, last: number) => ({ page, last, href: (p: number) => `/search?page=${p}`, onpage: vi.fn(), label: 'Emote pages' });

  it('shows previous, the pages around (with the first and last), next, the range and the max page', () => {
    render(Pagination, { ...props(5, 25), total: 2490, perPage: 100 });
    const nav = screen.getByRole('navigation', { name: 'Emote pages' });
    const pages = within(nav).getAllByRole('link', { name: /^Page \d+$/ }).map((a) => a.textContent);
    expect(pages).toEqual(['1', '4', '5', '6', '25']);
    expect(within(nav).getByRole('link', { name: 'Page 5' }).getAttribute('aria-current')).toBe('page');
    for (const n of ['Previous page', 'Next page']) expect(within(nav).getByRole('link', { name: n })).toBeTruthy();
    expect(within(nav).queryByRole('link', { name: 'First page' })).toBeNull();
    expect(within(nav).getByRole('link', { name: 'Next page' }).getAttribute('href')).toBe('/search?page=6');
    expect(nav.textContent).toContain('401–500 of 2.490');
    expect(nav.textContent).toContain('of 25');
  });

  it('a click goes through onpage; the ends have nowhere to go on the first page', async () => {
    const p = props(1, 3);
    render(Pagination, p);
    expect(screen.queryByRole('link', { name: 'Previous page' })).toBeNull();
    await fireEvent.click(screen.getByRole('link', { name: 'Page 3' }));
    expect(p.onpage).toHaveBeenCalledWith(3);
  });

  it('the arrow keys turn the page while focus is in the row', async () => {
    const p = props(2, 4);
    render(Pagination, p);
    const link = screen.getByRole('link', { name: 'Page 3' });
    await fireEvent.keyDown(link, { key: 'ArrowRight' });
    expect(p.onpage).toHaveBeenLastCalledWith(3);
    await fireEvent.keyDown(link, { key: 'ArrowLeft' });
    expect(p.onpage).toHaveBeenLastCalledWith(1);
  });

  it('Go to page jumps, clamped to the last page', async () => {
    const user = userEvent.setup();
    const p = props(2, 9);
    render(Pagination, p);
    await user.type(screen.getByLabelText('Go to page'), '40{Enter}');
    expect(p.onpage).toHaveBeenCalledWith(9);
  });

  it('is not drawn for one page', () => {
    render(Pagination, props(1, 1));
    expect(screen.queryByRole('navigation')).toBeNull();
  });
});

describe('square tiles', () => {
  it('a wide emote takes one cell like the rest, fitted into the square', () => {
    render(EmoteGrid, { items: [emote('A'), emote('W', 128, 32)], label: 'Emotes' });
    const items = within(screen.getByRole('list', { name: 'Emotes' })).getAllByRole('listitem');
    expect(items.map((li) => li.className.includes('wide'))).toEqual([false, false]);
    expect(document.querySelector('.tile.wide')).toBeNull();
    // Still named wide for screen readers.
    expect(items[1].textContent).toContain('wide');
  });

  it('loads an emote page on press, not on hover, like the search grid (no API calls per tile swept over)', () => {
    render(EmoteGrid, { items: [emote('A')], label: 'Emotes' });
    expect(screen.getByRole('list', { name: 'Emotes' }).getAttribute('data-sveltekit-preload-data')).toBe('tap');
  });
});

describe('tile menu, per viewer', () => {
  const open = (over: Record<string, unknown> = {}) =>
    render(TileMenu, { emotes: [emote('E1')], x: 10, y: 10, selecting: false, onclose: vi.fn(), ...over });

  it('on a set you may change: Remove from this set; on your own upload: Delete emote', async () => {
    session.me = me('OWN');
    const remove = vi.fn();
    open({ here: { id: 'S1', remove }, deletable: (e: { owner?: { id: string } }) => e.owner?.id === 'OWN' });
    const menu = screen.getByRole('menu');
    await fireEvent.click(within(menu).getByRole('menuitem', { name: 'Remove from this set' }));
    expect(remove).toHaveBeenCalledWith(['E1'], [expect.objectContaining({ id: 'E1' })]);
  });

  it('Delete emote asks first, then deletes and tells the page', async () => {
    const user = userEvent.setup();
    session.me = me('OWN');
    const ondeleted = vi.fn();
    open({ deletable: () => true, ondeleted });
    await user.click(screen.getByRole('menuitem', { name: 'Delete emote' }));
    expect(gql.mock.calls.some(([d]) => String(d).includes('DeleteEmote'))).toBe(false);
    await user.click(await screen.findByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(ondeleted).toHaveBeenCalledWith('E1'));
  });

  it('someone else’s emote on a set they can’t change: neither', () => {
    session.me = me('OTHER');
    open({ here: null, deletable: () => false });
    expect(screen.queryByRole('menuitem', { name: 'Remove from this set' })).toBeNull();
    expect(screen.queryByRole('menuitem', { name: 'Delete emote' })).toBeNull();
    // No Select where the grid has no Select mode.
    expect(screen.queryByRole('menuitem', { name: 'Select' })).toBeNull();
  });

  it('has no line at an end and never two in a row, whoever looks at whose emote', () => {
    const whole = () => {
      const rows = [...screen.getByRole('menu').children].map((c) => c.tagName === 'HR');
      expect(rows[0]).toBe(false);
      expect(rows[rows.length - 1]).toBe(false);
      expect(rows.some((r, i) => r && rows[i + 1])).toBe(false);
      cleanup();
    };
    const onselect = vi.fn();
    session.me = me('OWN'); // your own emote: no "Hide everything by"
    open({ onselect });
    whole();
    open({ onselect, deletable: () => true });
    whole();
    session.me = me('OTHER');
    open({ onselect });
    whole();
    open({ emotes: [emote('E1'), emote('E2')], onselect });
    whole();
    forgetMe();
    open({ onselect });
    whole();
  });

  it('staff with emotes.delete_any may delete anyone’s emote (deleteRule)', async () => {
    const { deleteRule } = await import('./browse/menu-extras.svelte');
    session.me = me('STAFF', ['emotes.delete_any']);
    const rule = deleteRule();
    expect(rule({ owner: { id: 'OWN', displayName: 'x' } })).toBe(true);
    session.me = me('OTHER');
    expect(rule({ owner: { id: 'OWN', displayName: 'x' } })).toBe(false);
    session.me = me('OWN');
    expect(rule({ owner: { id: 'OWN', displayName: 'x' } })).toBe(true);
    forgetMe();
    expect(rule({ owner: { id: 'OWN', displayName: 'x' } })).toBe(false);
  });

  it('opens from a right-click on a grid with a menu', async () => {
    session.me = me('OWN');
    render(EmoteGrid, { items: [emote('E1')], label: 'Emotes', menu: { deletable: () => true } });
    await fireEvent.contextMenu(document.querySelector('li[data-id="E1"] .tile')!, { clientX: 20, clientY: 20 });
    expect(screen.getByRole('menu')).toBeTruthy();
    expect(screen.getByRole('menuitem', { name: 'Delete emote' })).toBeTruthy();
  });
});

describe('compact confirm bubble', () => {
  it('holds only its one line: the action (and a note), no extra frame', async () => {
    const user = userEvent.setup();
    render(Confirm, { label: 'Delete emote', confirm: 'Click again to delete', onconfirm: vi.fn() });
    await user.click(screen.getByRole('button', { name: 'Delete emote' }));
    const bubble = await screen.findByRole('alertdialog');
    expect(within(bubble).getAllByRole('button').map((b) => b.textContent)).toEqual(['Delete']);
    expect([...bubble.children].map((c) => c.className.split(' ').find((k) => ['yes', 'tail', 'note'].includes(k)))).toEqual(['yes', 'tail']);
  });
});
