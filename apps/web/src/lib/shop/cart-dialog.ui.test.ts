// The cart sheet: the empty state, a flagged item left out of the total and of the payment, remove,
// the sign-in prompt, and an error from checkout shown with the list asked for again.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
import CartDialog from './CartDialog.svelte';
import { addToCart, bindCart, cart, clearCart } from './cart.svelte';
import { PAUSED_KEY } from './status';

const { buy, gql } = vi.hoisted(() => ({ buy: vi.fn(), gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));
vi.mock('./checkout.svelte', () => ({ buy: (...a: unknown[]) => buy(...a), flow: { phase: 'idle', purchase: null } }));

const item = (id: string, over: Partial<ShopItemFieldsFragment> = {}) =>
  ({ id, name: `Item ${id}`, description: null, priceCents: 499, currency: 'EUR', badges: [], paints: [], stockLeft: null, available: true, owned: false, visible: true, deleted: false, sortOrder: 0, ...over }) as unknown as ShopItemFieldsFragment;

const items = [item('a'), item('b', { priceCents: 301 }), item('sold', { stockLeft: 0, priceCents: 9900 }), item('mine', { owned: true }), item('off', { available: false })];

function open(props: Partial<{ items: ShopItemFieldsFragment[]; loaded: boolean; signedIn: boolean }> = {}, paused = false) {
  const onrefresh = vi.fn();
  const r = render(CartDialog, { props: { items, loaded: true, signedIn: true, onrefresh, ...props }, context: new Map([[PAUSED_KEY, () => paused]]) });
  (r.component as unknown as { open: () => void }).open();
  return { onrefresh, ...r };
}

beforeEach(() => {
  buy.mockReset().mockResolvedValue(null);
  gql.mockReset().mockResolvedValue({ cartGiftCheck: [] });
  const data = new Map<string, string>();
  vi.stubGlobal('localStorage', { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), removeItem: (k: string) => void data.delete(k) });
  bindCart('acc');
  clearCart();
});

describe('the cart sheet', () => {
  it('keeps the cart but turns checkout off while the shop is paused', async () => {
    addToCart('a');
    addToCart('b');
    open({}, true);
    expect(screen.getByText(/The shop is paused, so checkout is off for now\. Your cart is kept\./)).toBeTruthy();
    const pay = screen.getByRole('button', { name: 'Checkout' }) as HTMLButtonElement;
    expect(pay.disabled).toBe(true);
    await fireEvent.click(pay);
    expect(buy).not.toHaveBeenCalled();
    // Taking an item out still works.
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Item b from cart' }));
    expect(cart.ids).toEqual(['a']);
  });

  it('says so when it is empty, with no total or checkout', () => {
    open();
    expect(screen.getByText('Your cart is empty')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Checkout' })).toBeNull();
  });

  it('lists the items with prices from the shop list and totals them', () => {
    addToCart('a');
    addToCart('b');
    open();
    const list = screen.getByRole('list', { name: 'For you' });
    expect(within(list).getAllByRole('listitem')).toHaveLength(2);
    expect(within(list).getByText('4,99 €')).toBeTruthy();
    expect(screen.getByText('8,00 €')).toBeTruthy(); // 499 + 301
    expect(screen.getByText(/Prices in EUR\. Tax is added at checkout where it applies\./)).toBeTruthy();
  });

  it('flags sold out, owned and gone items with a reason, and leaves them out of the total and the payment', async () => {
    ['a', 'sold', 'mine', 'off', 'missing'].forEach((id) => addToCart(id));
    open();
    expect(screen.getByText(/Sold out\. Not included/)).toBeTruthy();
    expect(screen.getByText(/You own this\. Not included/)).toBeTruthy();
    expect(screen.getAllByText(/No longer on sale\. Not included/)).toHaveLength(2); // off, and one missing from the list
    expect(screen.getByText('4,99 €', { selector: '.sum' })).toBeTruthy(); // only 'a'
    await fireEvent.click(screen.getByRole('button', { name: 'Checkout' }));
    await waitFor(() => expect(buy).toHaveBeenCalledTimes(1));
    expect(buy).toHaveBeenCalledWith(expect.objectContaining({ cart: [{ itemId: 'a', recipientId: null }], itemId: 'a', gift: null }));
  });

  it('removes one item, or all the unavailable ones', async () => {
    ['a', 'b', 'sold', 'off'].forEach((id) => addToCart(id));
    open();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Item b from cart' }));
    expect(cart.ids).toEqual(['a', 'sold', 'off']);
    await fireEvent.click(screen.getByRole('button', { name: 'Remove 2 unavailable items' }));
    expect(cart.ids).toEqual(['a']);
  });

  it('groups gifts by person, flags what they own or can’t receive, and pays for the rest with recipients', async () => {
    const ann = { id: 'p1', displayName: 'Ann', login: 'ann', platform: 'TWITCH', avatar: null };
    const bo = { id: 'p2', displayName: 'Bo', login: 'bo', platform: 'KICK', avatar: null };
    addToCart('a');
    addToCart('a', ann);
    addToCart('b', ann);
    addToCart('mine', bo); // owned by you, but a gift: fine for Bo
    addToCart('a', bo);
    gql.mockResolvedValue({ cartGiftCheck: [
      { itemId: 'a', recipientId: 'p1', canReceive: true, owned: false, recipient: { id: 'p1', displayName: 'Ann', avatar: null } },
      { itemId: 'b', recipientId: 'p1', canReceive: true, owned: true, recipient: { id: 'p1', displayName: 'Ann', avatar: null } },
      { itemId: 'mine', recipientId: 'p2', canReceive: false, owned: false, recipient: null },
      { itemId: 'a', recipientId: 'p2', canReceive: false, owned: false, recipient: null },
    ] });
    open();
    expect(within(screen.getByRole('list', { name: 'For you' })).getAllByRole('listitem')).toHaveLength(1);
    expect(within(screen.getByRole('list', { name: 'Gift for Ann' })).getAllByRole('listitem')).toHaveLength(2);
    expect(within(screen.getByRole('list', { name: 'Gift for Bo' })).getAllByRole('listitem')).toHaveLength(2);
    expect(await screen.findByText(/They own this already\. Not included/)).toBeTruthy();
    expect(screen.getAllByText(/They can’t receive gifts\. Not included/)).toHaveLength(2);
    expect(screen.getByText('9,98 €', { selector: '.sum' })).toBeTruthy(); // a for you, a for Ann
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Item a for Ann from cart' }));
    expect(cart.lines.map((l) => `${l.itemId}:${l.to?.id ?? ''}`)).toEqual(['a:', 'b:p1', 'mine:p2', 'a:p2']);
    addToCart('a', ann);
    await fireEvent.click(screen.getByRole('button', { name: 'Checkout' }));
    await waitFor(() => expect(buy).toHaveBeenCalledTimes(1));
    expect(buy).toHaveBeenCalledWith(expect.objectContaining({ cart: [{ itemId: 'a', recipientId: null }, { itemId: 'a', recipientId: 'p1', platform: 'TWITCH', login: 'ann' }] }));
  });

  it('blocks checkout when the items are in different currencies', () => {
    addToCart('a');
    addToCart('usd');
    open({ items: [...items, item('usd', { currency: 'USD' })] });
    expect(screen.getByRole('alert').textContent).toMatch(/different currencies/);
    expect((screen.getByRole('button', { name: 'Checkout' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('shows the API sentence when checkout fails, and asks for the shop list again', async () => {
    addToCart('a');
    buy.mockResolvedValue('Item a just sold out.');
    const { onrefresh } = open();
    onrefresh.mockClear();
    await fireEvent.click(screen.getByRole('button', { name: 'Checkout' }));
    expect((await screen.findByText('Item a just sold out.')).getAttribute('role')).toBe('alert');
    expect(onrefresh).toHaveBeenCalled();
    expect(cart.ids).toEqual(['a']); // nothing was paid: the cart stays
  });

  it('signed out, Checkout becomes a sign-in link that comes back to the shop', () => {
    addToCart('a');
    open({ signedIn: false });
    const link = screen.getByRole('link', { name: 'Sign in to check out' });
    expect(link.getAttribute('href')).toBe('/signin?back=%2Fshop');
    expect(screen.queryByRole('button', { name: 'Checkout' })).toBeNull();
  });
});
