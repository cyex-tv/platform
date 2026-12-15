import { describe, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import { cartLineState, cartLines, cartSummary, giftKey, shopMessage, type CartItem } from './shop';

const item = (id: string, over: Partial<CartItem> = {}): CartItem => ({ id, name: id, priceCents: 500, currency: 'EUR', available: true, owned: false, stockLeft: null, ...over });

describe('cart lines against the shop list', () => {
  it('flags what can not be bought, with the reason', () => {
    expect(cartLineState(item('a'))).toBe('ok');
    expect(cartLineState(item('a', { owned: true }))).toBe('owned');
    expect(cartLineState(item('a', { stockLeft: 0 }))).toBe('sold_out');
    expect(cartLineState(item('a', { available: false }))).toBe('gone');
    expect(cartLineState(null)).toBe('gone');
    // Yours beats sold out: there is nothing to buy either way, and "you own this" is the truth.
    expect(cartLineState(item('a', { owned: true, stockLeft: 0 }))).toBe('owned');
  });

  it('keeps the cart order and finds each item by id', () => {
    const l = cartLines(['b', 'gone', 'a'], [item('a'), item('b', { owned: true })]);
    expect(l.map((x) => [x.id, x.state])).toEqual([['b', 'owned'], ['gone', 'gone'], ['a', 'ok']]);
  });

  it('judges a gift line by its recipient, not by what you own', () => {
    const to = (id: string) => ({ id });
    const checks = new Map([
      [giftKey('a', 'p1'), { itemId: 'a', recipientId: 'p1', canReceive: true, owned: true }],
      [giftKey('b', 'p2'), { itemId: 'b', recipientId: 'p2', canReceive: false, owned: false }],
    ]);
    const l = cartLines([{ itemId: 'a', to: to('p1') }, { itemId: 'b', to: to('p2') }, { itemId: 'b', to: to('p3') }, { itemId: 's', to: to('p3') }], [item('a'), item('b', { owned: true }), item('s', { stockLeft: 0 })], checks);
    expect(l.map((x) => [x.id, x.state])).toEqual([['a:p1', 'theirs'], ['b:p2', 'cant_receive'], ['b:p3', 'ok'], ['s:p3', 'sold_out']]);
    expect(l[2]).toMatchObject({ itemId: 'b', to: 'p3' });
  });

  it('totals only the buyable lines, and notices mixed currencies', () => {
    const items = [item('a', { priceCents: 499 }), item('b', { priceCents: 301 }), item('c', { stockLeft: 0, priceCents: 9999 })];
    const s = cartSummary(cartLines(['a', 'b', 'c', 'zzz'], items));
    expect(s).toMatchObject({ count: 2, total: 800, currency: 'EUR', mixed: false });
    const mixed = cartSummary(cartLines(['a', 'u'], [item('a'), item('u', { currency: 'USD' })]));
    expect(mixed.mixed).toBe(true);
    // A flagged line in another currency doesn't count.
    expect(cartSummary(cartLines(['a', 'u'], [item('a'), item('u', { currency: 'USD', owned: true })])).mixed).toBe(false);
    expect(cartSummary([])).toMatchObject({ count: 0, total: 0, mixed: false });
  });
});

describe('shopMessage for carts', () => {
  const e = (code: string, message = 'API sentence') => new ApiError(message, code);
  it('words the cart codes', () => {
    expect(shopMessage(e('cart_empty'))).toMatch(/empty/);
    expect(shopMessage(e('cart_too_large'))).toMatch(/25/);
    expect(shopMessage(e('cart_duplicate'))).toMatch(/twice/);
    expect(shopMessage(e('cart_mixed_currency'))).toMatch(/currenc/);
  });
  it('keeps the API sentence that names the item for a cart, the usual one for a single purchase', () => {
    expect(shopMessage(e('sold_out', 'Gold badge just sold out.'), false, true)).toBe('Gold badge just sold out.');
    expect(shopMessage(e('already_owned', 'You already own Gold badge.'), false, true)).toBe('You already own Gold badge.');
    expect(shopMessage(e('sold_out', 'x'), false, false)).toBe('This item just sold out.');
    expect(shopMessage(e('checkout_busy'), false, true)).toMatch(/still starting/);
  });
});
