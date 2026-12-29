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
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), ApiError: FakeApiError, onSignedOut: () => () => {} }));
vi.mock('$lib/queries', () => ({ ORDER: 'ORDER', START_CHECKOUT: 'START', START_CART_CHECKOUT: 'CART' }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: vi.fn(), fail: vi.fn() }));
vi.mock('./polar', () => ({
  takesTab: () => false,
  openPayment: (url: string, onevent: (e: { name: 'success' | 'close' }) => void) => {
    polarEvent = onevent;
    return polarOpen(url);
  },
}));

import { addToCart, bindCart, cart, clearCart } from './cart.svelte';
import { buy, dismiss, flow, resume, retry } from './checkout.svelte';

const me = { id: 'me', displayName: 'Me', avatar: null };
const pal = { id: 'p1', displayName: 'Pal', login: 'pal', platform: 'TWITCH', avatar: null };
const lines = ['a', 'b'].map((id) => ({ id: `l-${id}`, itemId: id, itemName: id, amountCents: 300, status: 'PENDING', gift: false, recipient: me }));
const order = (status: string, with_ = lines) => ({ id: 'o1', status, cart: true, gift: false, buyer: me, recipient: me, itemId: 'a', itemName: 'a + 1 more', currency: 'EUR', amountCents: 600, lines: with_ });
const mine = (...ids: string[]) => ids.map((itemId) => ({ itemId, recipientId: null }));
const started = () => ({ startCartCheckout: { order: order('PENDING'), transactionId: 't', environment: 'production', checkoutUrl: 'https://buy.polar.sh/polar_c_x', provider: 'polar' } });

beforeEach(() => {
  vi.useFakeTimers();
  gql.mockReset();
  polarOpen.mockReset().mockResolvedValue(undefined);
  const data = new Map<string, string>();
  vi.stubGlobal('localStorage', { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), removeItem: (k: string) => void data.delete(k) });
  vi.stubGlobal('window', { addEventListener: () => {}, location: { assign: vi.fn() } });
  bindCart('acc');
  clearCart();
  ['a', 'b', 'keep'].forEach((id) => addToCart(id));
});
afterEach(() => {
  dismiss();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('a cart purchase', () => {
  it('sends the ids to startCartCheckout, opens Polar, and empties the cart of what was paid when the order is paid', async () => {
    gql.mockImplementation(async (q: string) => (q === 'CART' ? started() : { order: order('PAID') }));
    const said = await buy({ itemId: 'a', itemName: 'a + 1 more', gift: null, to: null, cart: mine('a', 'b') });
    expect(said).toBeNull();
    expect(gql).toHaveBeenCalledWith('CART', expect.objectContaining({ lines: [{ itemId: 'a' }, { itemId: 'b' }], idempotencyKey: expect.any(String) }));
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
    await buy({ itemId: 'a', itemName: 'x', gift: null, to: null, cart: mine('a', 'b') });
    polarEvent!({ name: 'close' });
    expect(flow.phase).toBe('cancelled');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
    await vi.advanceTimersByTimeAsync(3000);
    expect(flow.phase).toBe('failed');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
  });

  it('takes only what was given out of the cart; with nothing given it is no purchase', async () => {
    const said = (a: string, b: string) => [{ ...lines[0], status: a }, { ...lines[1], status: b }];
    const pay = async (paid: ReturnType<typeof said>) => {
      gql.mockImplementation(async (q: string) => (q === 'CART' ? started() : { order: order('PAID', paid) }));
      await buy({ itemId: 'a', itemName: 'a + 1 more', gift: null, to: null, cart: mine('a', 'b') });
      await vi.advanceTimersByTimeAsync(3000);
    };
    // Both had sold out: one line's refund is done, the other's on its way.
    await pay(said('UNFULFILLED', 'REFUNDED'));
    expect(flow.phase).toBe('undelivered');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
    dismiss();
    await pay(said('GRANTED', 'UNFULFILLED'));
    expect(flow.phase).toBe('paid');
    expect(cart.ids).toEqual(['b', 'keep']);
  });

  it('answers the API sentence naming the item, and leaves the cart as it was', async () => {
    gql.mockRejectedValue(new FakeApiError('Gold badge just sold out.', 'sold_out'));
    const said = await buy({ itemId: 'a', itemName: 'x', gift: null, to: null, cart: mine('a', 'b') });
    expect(said).toBe('Gold badge just sold out.');
    expect(flow.phase).toBe('idle');
    expect(cart.ids).toEqual(['a', 'b', 'keep']);
  });

  it('uses the same idempotency key for the same cart again, whatever its order', async () => {
    gql.mockRejectedValue(new FakeApiError('x', 'timeout'));
    await buy({ itemId: 'a', itemName: 'x', gift: null, to: null, cart: mine('a', 'b') });
    await buy({ itemId: 'b', itemName: 'x', gift: null, to: null, cart: mine('b', 'a') });
    expect(gql.mock.calls[0][1].idempotencyKey).toBe(gql.mock.calls[1][1].idempotencyKey);
  });

  it('sends gift lines with their recipient and empties the cart of exactly the lines paid', async () => {
    addToCart('a', pal);
    addToCart('keep', pal);
    const paid = [lines[0], { id: 'l-g', itemId: 'a', itemName: 'a', amountCents: 300, status: 'GRANTED', gift: true, recipient: { id: 'p1', displayName: 'Pal', avatar: null } }];
    gql.mockImplementation(async (q: string) => (q === 'CART' ? { startCartCheckout: { ...started().startCartCheckout, order: order('PENDING', paid) } } : { order: order('PAID', paid) }));
    await buy({ itemId: 'a', itemName: 'a + 1 more', gift: null, to: null, cart: [{ itemId: 'a', recipientId: null }, { itemId: 'a', recipientId: 'p1', platform: 'TWITCH', login: 'pal' }] });
    expect(gql).toHaveBeenCalledWith('CART', expect.objectContaining({ lines: [{ itemId: 'a' }, { itemId: 'a', recipientId: 'p1', recipientPlatform: 'TWITCH', recipientLogin: 'pal' }] }));
    polarEvent!({ name: 'success' });
    await vi.advanceTimersByTimeAsync(3000);
    expect(flow.phase).toBe('paid');
    // Your own "a" and the gift of "a" for Pal went; "b", "keep" and the gift of "keep" stay.
    expect(cart.lines.map((l) => `${l.itemId}:${l.to?.id ?? ''}`)).toEqual(['b:', 'keep:', 'keep:p1']);
  });

  it('a single purchase still goes to startCheckout and takes just that item out of the cart', async () => {
    gql.mockImplementation(async (q: string) =>
      q === 'START'
        ? { startCheckout: { order: { id: 'o2', status: 'PAID', cart: false, lines: [], gift: false, itemId: 'a', itemName: 'a' }, transactionId: 't', environment: 'production', checkoutUrl: null, provider: 'polar' } }
        : { order: null },
    );
    await buy({ itemId: 'a', itemName: 'a', gift: null, to: null });
    expect(gql).toHaveBeenCalledWith('START', expect.objectContaining({ itemId: 'a' }));
    expect(flow.phase).toBe('paid');
    expect(cart.ids).toEqual(['b', 'keep']);
  });

  describe('a gift of one item', () => {
    const sent = [{ id: 'l-g', itemId: 'keep', itemName: 'Keep', amountCents: 300, status: 'PENDING', gift: true, recipient: { id: 'p1', displayName: 'Pal', avatar: null } }];

    it('goes to the account that was picked, by its ID', async () => {
      gql.mockImplementation(async (q: string) => (q === 'CART' ? { startCartCheckout: { ...started().startCartCheckout, order: order('PENDING', sent) } } : { order: order('PAID', sent) }));
      await buy({ itemId: 'keep', itemName: 'Keep', gift: { id: 'p1' }, to: 'Pal' });
      expect(gql.mock.calls.map(([q]) => q)).toEqual(['CART']);
      expect(gql.mock.calls[0][1].lines).toEqual([{ itemId: 'keep', recipientId: 'p1' }]);
      await vi.advanceTimersByTimeAsync(3000);
      expect(flow.phase).toBe('paid');
      // Your own "keep" stays in the cart.
      expect(cart.ids).toEqual(['a', 'b', 'keep']);
    });

    it('sends the login the page showed with the ID', async () => {
      gql.mockRejectedValue(new FakeApiError('pal belongs to a different account now.', 'recipient_not_found'));
      await buy({ itemId: 'keep', itemName: 'Keep', gift: { id: 'p1', platform: 'TWITCH', login: 'pal' }, to: 'Pal' });
      expect(gql.mock.calls[0][1].lines).toEqual([{ itemId: 'keep', recipientId: 'p1', recipientPlatform: 'TWITCH', recipientLogin: 'pal' }]);
    });

    it('is still a gift to that person after a reload', async () => {
      const kept = new Map([['cyex-shop-order', 'o1']]);
      vi.stubGlobal('sessionStorage', { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) });
      gql.mockResolvedValue({ order: { ...order('PENDING', sent), itemId: 'keep', itemName: 'Keep' } });
      await resume();
      expect(flow.purchase).toEqual({ itemId: 'keep', itemName: 'Keep', gift: { id: 'p1' }, to: 'Pal' });
    });

    describe('picked up after a reload once it failed', () => {
      beforeEach(() => {
        vi.stubGlobal('sessionStorage', { getItem: (k: string) => (k === 'cyex-shop-order' ? 'o1' : null), setItem: () => {}, removeItem: () => {} });
      });
      const nobody = { ...sent[0], recipient: null };
      const single = { ...order('FAILED', []), cart: false, gift: true, itemId: 'keep', itemName: 'Keep' };

      it.each([
        ['a gift of one item', { ...order('FAILED'), lines: [nobody] }],
        ['a cart with a gift in it', { ...order('FAILED'), lines: [lines[0], nobody] }],
        ['a gift order without lines', { ...single, recipient: null }],
      ])('is never bought again when nobody knows who it was for: %s', async (_, failed) => {
        gql.mockResolvedValue({ order: failed });
        await resume();
        expect(flow.phase).toBe('failed');
        expect(flow.purchase?.unknownRecipient).toBe(true);
        gql.mockClear();
        await retry();
        expect(gql).not.toHaveBeenCalled();
        expect(flow.phase).toBe('failed');
      });

      it('is bought again for the same person when the order names them', async () => {
        gql.mockResolvedValue({ order: { ...single, recipient: pal } });
        await resume();
        gql.mockReset().mockResolvedValue(started());
        await retry();
        expect(gql.mock.calls[0][0]).toBe('CART');
        expect(gql.mock.calls[0][1].lines).toEqual([{ itemId: 'keep', recipientId: 'p1' }]);
      });
    });
  });
});
