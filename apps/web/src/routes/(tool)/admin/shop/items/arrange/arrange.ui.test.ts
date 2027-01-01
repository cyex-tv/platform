// Arranging the shop: moves from the menus and the keys, the divider, filling empty places, a drag, undo, what
// Save sends, a layout someone else saved meanwhile; only for staff who may.
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { SAVE_SHOP_LAYOUT, SHOP_ITEMS, SHOP_LAYOUT } from '$lib/queries';
import Page from './+page.svelte';

const { gql, only } = vi.hoisted(() => ({ gql: vi.fn(), only: { has: new Set<string>() } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: vi.fn(), goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => only.has.has(p) }));

const badge = { id: 'b', name: 'Star', tooltip: '', image: { id: 'i', kind: 'BADGE', host: 'https://cdn.test/b', animated: false, ready: true, width: 18, height: 18, files: [] } };
const item = (id: string, over = {}) => ({ id, name: id, description: null, priceCents: 100, currency: 'EUR', badges: [badge], paints: [], activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: Number(id.slice(1)), available: true, owned: false, deleted: false, subscriptionDays: null, ...over });
const ITEMS = [item('B1'), item('B2'), item('B3'), item('B4'), item('B5'), item('B6'), item('X7', { subscriptionDays: 7 }), item('X8', { subscriptionDays: 7, visible: false })];
type Saved = { version: number; rest: string; rows: unknown[] } | null;
let saved: Saved;
let answer: () => unknown;

/** The rows as they stand: blocks by bars, a dot for an empty place. */
const rows = () => [...document.querySelectorAll('[data-row]')].map((r) => [...r.querySelectorAll('[data-block]')].map((b) => [...b.querySelectorAll<HTMLElement>('[data-cell]')].map((c) => c.dataset.cell || '.').join(' ')).join(' | '));
const rest = () => [...document.querySelectorAll<HTMLElement>('[data-rest] [data-item]')].map((i) => i.dataset.item);
const panel = (id: string) => document.querySelector<HTMLElement>(`[data-item="${id}"] [data-face]`)!;
const key = (el: Element, k: string, more = {}) => fireEvent.keyDown(el, { key: k, ...more });
const button = (name: string | RegExp) => screen.getByRole('button', { name }) as HTMLButtonElement;
const pick = async (of: string, label: string) => {
  await fireEvent.click(button(`Moves for ${of}`));
  await fireEvent.click(await screen.findByRole('menuitem', { name: label }));
};
const sent = () => gql.mock.calls.filter((c) => c[0] === SAVE_SHOP_LAYOUT).map((c) => c[1].input);
const open = async () => {
  render(Page);
  await screen.findByRole('region', { name: 'Row 1' });
};

beforeEach(() => {
  only.has = new Set(['shop.items_arrange']);
  saved = null;
  answer = () => ({ saveShopLayout: { version: 1, rest: 'SHELVES', rows: [] } });
  gql.mockReset().mockImplementation(async (q: unknown) => (q === SHOP_ITEMS ? { shopItems: ITEMS } : q === SHOP_LAYOUT ? { shopLayout: saved } : answer()));
});

describe('arranging the shop', () => {
  it('needs the permission of its own or Manage shop items', async () => {
    only.has = new Set(['shop.items_edit']);
    render(Page);
    expect(await screen.findByText('Access denied')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  });

  it('starts from the page’s own layout, with what isn’t on sale marked', async () => {
    await open();
    expect(rows()).toEqual(['B1 | B2 B3 B4 B5']);
    expect(rest()).toEqual(['B6', 'X7', 'X8']);
    expect(screen.getByText('Hidden')).toBeTruthy();
    expect(button('Save').disabled).toBe(true);
    // The only row has nowhere to go.
    expect(button('Move row 1 up').disabled && button('Move row 1 down').disabled).toBe(true);
  });

  it('a menu offers only moves that do something, and the focus stays on what moved', async () => {
    await open();
    await pick('B1', 'New row below');
    expect(rows()).toEqual(['B2 B3 B4 B5', 'B1']);
    await vi.waitFor(() => expect(document.activeElement).toBe(panel('B1')));
    await fireEvent.click(button('Moves for B1'));
    expect(screen.queryByRole('menuitem', { name: 'Move down' })).toBeNull();
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Move up' }));
    expect(rows()).toEqual(['B1', 'B2 B3 B4 B5']);
    expect(button('Move row 2 down').disabled).toBe(true);
    await pick('B1', 'Beside the row below');
    expect(rows()).toEqual(['B2 B3 B4 B5 | B1']);
    await pick('B3', 'Take out');
    expect(rest()).toEqual(['B3', 'B6', 'X7', 'X8']);
    await pick('B6', 'New row at the top');
    expect(rows()[0]).toBe('B6');
  });

  it('the arrow keys move a panel and say where it is', async () => {
    await open();
    await key(panel('B2'), 'ArrowRight');
    expect(rows()).toEqual(['B1 | B3 B2 B4 B5']);
    expect(screen.getByText('B2 is in row 1 of 1, number 2 of 4 in its group.')).toBeTruthy();
    await key(panel('B2'), 'ArrowDown');
    expect(rows()).toEqual(['B1 | B3 B4 B5 B2']);
    await key(screen.getByRole('button', { name: /^Group of 4/ }), 'ArrowLeft');
    expect(rows()).toEqual(['B3 B4 B5 B2 | B1']);
    await key(panel('B1'), 'ArrowDown');
    expect(rows()).toEqual(['B3 B4 B5 B2 | B1']);
  });

  it('the divider takes the arrow keys, in 5 or with Shift 1 percent, as one undo step', async () => {
    await open();
    const bar = screen.getByRole('separator');
    expect([bar.getAttribute('aria-valuenow'), bar.getAttribute('aria-valuemin'), bar.getAttribute('aria-valuemax')]).toEqual(['60', '20', '80']);
    await key(bar, 'ArrowRight');
    await key(bar, 'ArrowRight');
    await key(bar, 'ArrowLeft', { shiftKey: true });
    expect(bar.getAttribute('aria-valuetext')).toBe('69 / 31');
    await key(bar, 'End');
    expect(bar.getAttribute('aria-valuetext')).toBe('80 / 20');
    await fireEvent.dblClick(bar);
    expect(bar.getAttribute('aria-valuetext')).toBe('50 / 50');
    await fireEvent.click(button('Undo'));
    await key(window as never, 'z', { ctrlKey: true });
    expect(screen.getByRole('separator').getAttribute('aria-valuetext')).toBe('60 / 40');
    await key(window as never, 'z', { ctrlKey: true, shiftKey: true });
    expect(screen.getByRole('separator').getAttribute('aria-valuetext')).toBe('80 / 20');
  });

  it('fills the empty places of a pattern, and saves the layout without the ones left', async () => {
    saved = { version: 4, rest: 'GRID', rows: [{ height: 'LARGE', blocks: [{ width: 100, columns: 1, itemIds: ['B1'] }] }] };
    await open();
    await fireEvent.click(button(/^Add/));
    await fireEvent.click(await screen.findByRole('menuitem', { name: 'Row of four' }));
    expect(rows()).toEqual(['B1', '. | . | . | .']);
    expect(screen.getByText('Empty places aren’t saved.')).toBeTruthy();
    expect(button('Save').disabled).toBe(true); // nothing to save yet
    await fireEvent.click(screen.getAllByRole('button', { name: 'Pick or drop an item' })[1]);
    await fireEvent.click(within(await screen.findByRole('dialog', { name: 'Pick an item for this place' })).getByRole('button', { name: 'X7' }));
    expect(rows()).toEqual(['B1', '. | X7 | . | .']);
    await pick('B6', 'Fill the first empty place');
    await fireEvent.click(screen.getAllByRole('button', { name: 'Small' })[0]);
    await fireEvent.click(button('Save'));
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toEqual({
      version: 4, rest: 'GRID', order: ['B1', 'B6', 'X7', 'B2', 'B3', 'B4', 'B5', 'X8'],
      rows: [{ height: 'SMALL', blocks: [{ width: 100, columns: 1, itemIds: ['B1'] }] }, { height: 'SMALL', blocks: [{ width: 50, columns: 1, itemIds: ['B6'] }, { width: 50, columns: 1, itemIds: ['X7'] }] }],
    });
    await vi.waitFor(() => expect(button('Save').disabled).toBe(true));
  });

  it('shows the rest by category or in one grid, and orders the categories', async () => {
    await open();
    expect(button('Move Badges up').disabled).toBe(true);
    await fireEvent.click(button('Move Bundles up'));
    expect(rest()).toEqual(['X7', 'X8', 'B6']);
    await fireEvent.click(button('One grid'));
    expect(screen.queryByRole('button', { name: 'Move Badges up' })).toBeNull();
    await key(panel('B6'), 'ArrowLeft');
    expect(rest()).toEqual(['X7', 'B6', 'X8']);
  });

  it('splits a group, changes its columns, and Discard goes back with one undo', async () => {
    await open();
    await fireEvent.click(within(screen.getByRole('group', { name: 'Columns' })).getByRole('button', { name: '4' }));
    expect(document.querySelector('[data-group]')?.getAttribute('data-columns')).toBe('4');
    await fireEvent.click(button('Split up'));
    expect(rows()).toEqual(['B1', 'B2 | B3 | B4 | B5']);
    await fireEvent.click(button('Discard changes'));
    expect(rows()).toEqual(['B1 | B2 B3 B4 B5']);
    await fireEvent.click(button('Undo'));
    expect(rows()).toEqual(['B1', 'B2 | B3 | B4 | B5']);
  });

  it('drags a panel from anywhere on it, and Escape puts it back', async () => {
    await open();
    const box = (sel: string, left: number, top: number, width: number, height: number) => {
      document.querySelector(sel)!.getBoundingClientRect = () => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top }) as DOMRect;
    };
    box('[data-rows]', 0, 200, 1000, 340);
    box('[data-area]', 0, 240, 1000, 300);
    box('[data-rest]', 0, 600, 1000, 300);
    // jsdom has no PointerEvent: a mouse event with its fields does.
    const point = (type: string, x: number, y: number) => Object.assign(new MouseEvent(type, { clientX: x, clientY: y, button: 0, buttons: 1, bubbles: true, cancelable: true }), { pointerId: 1, isPrimary: true, pointerType: 'mouse' });
    const grab = async () => {
      panel('B6').querySelector('.nm')!.dispatchEvent(point('pointerdown', 50, 650));
      window.dispatchEvent(point('pointermove', 60, 640));
      window.dispatchEvent(point('pointermove', 60, 210));
    };
    await grab();
    await key(window as never, 'Escape');
    window.dispatchEvent(point('pointerup', 60, 210));
    expect(rows()).toEqual(['B1 | B2 B3 B4 B5']);
    await grab();
    window.dispatchEvent(point('pointerup', 60, 210));
    await vi.waitFor(() => expect(rows()).toEqual(['B6', 'B1 | B2 B3 B4 B5']));
  });

  it('keeps the work when someone else saved meanwhile, and loads theirs with one undo back', async () => {
    await open();
    await key(panel('B2'), 'ArrowRight');
    answer = () => { throw new ApiError('changed', 'layout_changed'); };
    await fireEvent.click(button('Save'));
    await screen.findByText('Someone else arranged the shop');
    expect(rows()).toEqual(['B1 | B3 B2 B4 B5']);
    saved = { version: 9, rest: 'SHELVES', rows: [{ height: 'SMALL', blocks: [{ width: 100, columns: 1, itemIds: ['B6'] }] }] };
    await fireEvent.click(screen.getByRole('button', { name: 'Load the new layout', hidden: true }));
    await vi.waitFor(() => expect(rows()).toEqual(['B6']));
    expect(button('Save').disabled).toBe(true);
    await fireEvent.click(button('Undo'));
    expect(rows()).toEqual(['B1 | B3 B2 B4 B5']);
    answer = () => ({ saveShopLayout: { version: 10 } });
    await fireEvent.click(button('Save'));
    await vi.waitFor(() => expect(sent()).toHaveLength(2));
    expect(sent()[1].version).toBe(9);
  });

  it('a save that fails keeps everything as it was arranged', async () => {
    await open();
    await key(panel('B2'), 'ArrowRight');
    answer = () => { throw new Error('down'); };
    await fireEvent.click(button('Save'));
    await vi.waitFor(() => expect(button('Save').disabled).toBe(false));
    expect(rows()).toEqual(['B1 | B3 B2 B4 B5']);
  });
});
