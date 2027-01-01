// Arranging the shop: moving along a shelf, putting an item on top, moving a shelf, and what Save sends; only for staff who may.
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ARRANGE_SHOP_ITEMS } from '$lib/queries';
import Page from './+page.svelte';

const { gql, only } = vi.hoisted(() => ({ gql: vi.fn(), only: { has: new Set<string>() } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: vi.fn(), goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => only.has.has(p) }));

const badge = { id: 'b', name: 'Star', tooltip: '', image: { id: 'i', kind: 'BADGE', host: 'https://cdn.test/b', animated: false, ready: true, width: 18, height: 18, files: [] } };
const item = (id: string, over = {}) => ({ id, name: id, description: null, priceCents: 100, currency: 'EUR', badges: [badge], paints: [], activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: Number(id.slice(1)), available: true, owned: false, deleted: false, subscriptionDays: null, ...over });
const ITEMS = [item('B1'), item('B2'), item('B3'), item('X4', { subscriptionDays: 7 }), item('X5', { subscriptionDays: 7, visible: false })];

const shown = (shelf: string) => within(screen.getByRole('region', { name: shelf })).getAllByRole('listitem').map((l) => l.getAttribute('data-id'));
const sent = () => gql.mock.calls.filter((c) => c[0] === ARRANGE_SHOP_ITEMS).map((c) => c[1].ids);

beforeEach(() => {
  only.has = new Set(['shop.items_arrange']);
  gql.mockReset().mockImplementation(async (q: unknown, v: { ids?: string[] }) =>
    q === ARRANGE_SHOP_ITEMS ? { arrangeShopItems: v.ids!.map((id, n) => ({ ...ITEMS.find((i) => i.id === id)!, sortOrder: n })) } : { shopItems: ITEMS });
});

describe('arranging the shop', () => {
  it('needs the permission of its own or Manage shop items', async () => {
    only.has = new Set(['shop.items_edit']);
    render(Page);
    expect(await screen.findByText('Access denied')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  });

  it('shows the large item, a shelf per kind, and what isn’t listed', async () => {
    render(Page);
    expect(await screen.findByRole('region', { name: 'Large on top' })).toBeTruthy();
    expect(shown('Badges')).toEqual(['B2', 'B3']);
    expect(shown('Bundles')).toEqual(['X4', 'X5']);
    expect(screen.getByText('Hidden')).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('the arrow keys on the handle, the menu and the shelf arrows move things, and Save sends it all once', async () => {
    render(Page);
    await fireEvent.keyDown(await screen.findByRole('button', { name: /^Move B2/ }), { key: 'ArrowRight' });
    expect(shown('Badges')).toEqual(['B3', 'B2']);
    await fireEvent.click(screen.getByRole('button', { name: 'Move Bundles up' }));
    await fireEvent.click(screen.getByRole('button', { name: 'More for X4' }));
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Put on top' }));
    expect(within(screen.getByRole('region', { name: 'Large on top' })).getByText('X4')).toBeTruthy();
    expect(shown('Badges')).toEqual(['B1', 'B3', 'B2']);
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await vi.waitFor(() => expect((screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(true));
    expect(sent()).toEqual([['X4', 'X5', 'B1', 'B3', 'B2']]);
  });

  it('Discard goes back, and a failed save keeps what was arranged', async () => {
    render(Page);
    const grip = await screen.findByRole('button', { name: /^Move B2/ });
    await fireEvent.keyDown(grip, { key: 'End' });
    await fireEvent.click(screen.getByRole('button', { name: 'Discard changes' }));
    expect(shown('Badges')).toEqual(['B2', 'B3']);
    await fireEvent.keyDown(screen.getByRole('button', { name: /^Move B2/ }), { key: 'End' });
    gql.mockRejectedValueOnce(new Error('down'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await vi.waitFor(() => expect((screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(false));
    expect(shown('Badges')).toEqual(['B3', 'B2']);
  });
});
