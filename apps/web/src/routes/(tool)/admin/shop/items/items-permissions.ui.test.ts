// The shop items page by permission: any item permission opens it, and each button needs its own
// (New item and Edit: shop.items_edit, Delete: shop.items_delete).
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql, only, url } = vi.hoisted(() => ({ gql: vi.fn(), only: { has: new Set<string>() }, url: { value: new URL('http://localhost/admin/shop/items?item=I1') } }));
const ITEM = {
  id: 'I1', name: 'Starter pack', description: '', priceCents: 500, currency: 'EUR', polarProductId: 'pp', badges: [], paints: [],
  activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: 1, available: true, owned: false, deleted: false,
};
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {}, replaceState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { get url() { return url.value; } } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => only.has.has(p) }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map(), paints: new Map() }) }));

beforeEach(() => {
  gql.mockReset().mockResolvedValue({ shopItems: [ITEM] });
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('shop items by permission', () => {
  it('shop.items_view lists and inspects an item with no buttons to change it', async () => {
    only.has = new Set(['shop.items_view']);
    render(Page);
    await screen.findAllByText('Starter pack');
    expect(await screen.findByRole('link', { name: 'View in shop' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /New item/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });

  it('shows a provider’s own ID only when the item has one', async () => {
    only.has = new Set(['shop.items_view']);
    render(Page);
    expect(await screen.findByText('Polar product')).toBeTruthy();
    expect(screen.queryByText('Made at checkout')).toBeNull();
  });

  it('shop.items_edit edits and creates but cannot delete', async () => {
    only.has = new Set(['shop.items_edit']);
    render(Page);
    expect(await screen.findByRole('button', { name: 'Edit' })).toBeTruthy();
    expect(screen.getAllByRole('button', { name: /New item/ }).length).toBeGreaterThan(0);
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });

  it('shop.items_delete deletes but cannot edit', async () => {
    only.has = new Set(['shop.items_delete']);
    render(Page);
    expect(await screen.findByRole('button', { name: 'Delete' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('button', { name: /New item/ })).toBeNull();
  });

  it('subscription days, and the price of an item that has some, need subscriptions.grant', async () => {
    gql.mockResolvedValue({ shopItems: [{ ...ITEM, subscriptionDays: 30 }] });
    only.has = new Set(['shop.items_edit']);
    const first = render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    expect((await screen.findByLabelText(/Subscription days/) as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByLabelText(/^Price/) as HTMLInputElement).disabled).toBe(true);
    first.unmount();

    only.has = new Set(['shop.items_edit', 'subscriptions.grant']);
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Edit' }));
    const days = await screen.findByLabelText(/Subscription days/) as HTMLInputElement;
    expect(days.disabled).toBe(false);
    expect(days.value).toBe('30');
    await fireEvent.input(days, { target: { value: '3651' } });
    gql.mockClear();
    await fireEvent.click(screen.getByRole('button', { name: /^Save/ }));
    expect(await screen.findByText(/Enter 1 to 3\.650 days/)).toBeTruthy();
    expect(gql).not.toHaveBeenCalled();
  });
});
