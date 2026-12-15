// The cart's purchase through the one checkout flow: startCartCheckout instead of startCheckout, the
// same Polar window and poll, the cart emptied of what was paid (and of nothing else), kept when the
// payment fails or is closed.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
const polarOpen = vi.fn();
let polarEvent: ((e: { name: 'success' | 'close' }) => void) | null = null;
const { FakeApiError } = vi.hoisted(() => ({
  FakeApiError: class extends Error {
    constructor(message: string, readonly code: string) {
      super(message);
    }
  },
}));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), ApiError: FakeApiError }));
vi.mock('$lib/queries', () => ({ ORDER: 'ORDER', START_CHECKOUT: 'START', START_CART_CHECKOUT: 'CART' }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: vi.fn(), fail: vi.fn() }));
vi.mock('./paddle', () => ({ openPaddle: () => Promise.resolve() }));
vi.mock('./polar', () => ({
  openPolar: (url: string, onevent: (e: { name: 'success' | 'close' }) => void) => {
    polarEvent = onevent;
    return polarOpen(url);
  },
}));

import { addToCart, bindCart, cart, clearCart } from './cart.svelte';
import { buy, dismiss, flow } from './checkout.svelte';

const lines = ['a', 'b'].map((id) => ({ id: `l-${id}`, itemId: id, itemName: id, amountCents: 300, status: 'PENDING' }));
const order = (status: string) => ({ id: 'o1', status, cart: true, gift: false, itemId: 'a', itemName: 'a + 1 more', currency: 'EUR', amountCents: 600, lines });
const started = () => ({ startCartCheckout: { order: order('PENDING'), clientToken: null, transactionId: 't', environment: 'production', checkoutUrl: 'https://buy.polar.sh/polar_c_x', provider: 'polar' } });

beforeEach(() => {
  vi.useFakeTimers();
  gql.mockReset();
  polarOpen.mockReset().mockResolvedValue(undefined);
  const data = new Map<string, string>();
  vi.stubGlobal('localStorage', { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), removeItem: (k: string) => void data.delete(k) });
  vi.stubGlobal('window', { addEventListener: () => {}, location: { assign: vi.fn() } });
  bindCart('acc');
  clearCart();
  ['a', 'b', 'keep'].forEach(addToCart);
});
afterEach(() => {
  dismiss();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('a cart purchase', () => {
  it('sends the ids to startCartCheckout, opens Polar, and empties the cart of what was paid when the order is paid', async () => {
    gql.mockImplementation(async (q: string) => (q === 'CART' ? started() : { order: order('PAID') }));
    const said = await buy({ itemId: 'a', itemName: 'a + 1 more', gift: null, to: null, cart: ['a', 'b'] });
    expect(said).toBeNull();
    expect(gql).toHaveBeenCalledWith('CART', expect.objectContaining({ itemIds: ['a', 'b'], idempotencyKey: expect.any(String) }));
    expect(polarOpen).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_x');
    expect(flow.phase).toBe('paying');
    expect(cart.ids).toEqual(['a', 'b', 'keep']); // paying: the cart is untouched
    polarEvent!({ name: 'success' });
    await vi.advanceTimersByTimeAsync(3000);
    expect(flow.phase).toBe('paid');
    expect(flow.order?.lines).toHaveLength(2);
    expect(cart.ids).toEqual(['keep']);
  });

  it('keeps the cart when the checkout is closed or the order fails', async () => {
    gql.mockImplementation(async (q: string) => (q === 'CART' ? started() : { order: order('FAILED') }));
    await buy({ itemId: 'a', itemName: 'x', gift: null, to: null, cart: ['a', 'b'] });
    polarEvent!({ name: 'close' });
    expect(flow.phase).toBe('cancelled');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
    await vi.advanceTimersByTimeAsync(3000);
    expect(flow.phase).toBe('failed');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
  });

  it('answers the API sentence naming the item, and leaves the cart as it was', async () => {
    gql.mockRejectedValue(new FakeApiError('Gold badge just sold out.', 'sold_out'));
    const said = await buy({ itemId: 'a', itemName: 'x', gift: null, to: null, cart: ['a', 'b'] });
    expect(said).toBe('Gold badge just sold out.');
    expect(flow.phase).toBe('idle');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
  });

  it('uses the same idempotency key for the same cart again, whatever its order', async () => {
    gql.mockRejectedValue(new FakeApiError('x', 'timeout'));
    await buy({ itemId: 'a', itemName: 'x', gift: null, to: null, cart: ['a', 'b'] });
    await buy({ itemId: 'b', itemName: 'x', gift: null, to: null, cart: ['b', 'a'] });
    expect(gql.mock.calls[0][1].idempotencyKey).toBe(gql.mock.calls[1][1].idempotencyKey);
  });

  it('a single purchase still goes to startCheckout and takes just that item out of the cart', async () => {
    gql.mockImplementation(async (q: string) =>
      q === 'START'
        ? { startCheckout: { order: { id: 'o2', status: 'PAID', cart: false, lines: [], gift: false, itemId: 'a', itemName: 'a' }, clientToken: null, transactionId: 't', environment: 'production', checkoutUrl: null, provider: 'polar' } }
        : { order: null },
    );
    await buy({ itemId: 'a', itemName: 'a', gift: null, to: null });
    expect(gql).toHaveBeenCalledWith('START', expect.objectContaining({ itemId: 'a' }));
    expect(flow.phase).toBe('paid');
    expect(cart.ids).toEqual(['b', 'keep']);
  });
});
