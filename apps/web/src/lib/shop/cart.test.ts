import { beforeEach, describe, expect, it, vi } from 'vitest';

// A tiny localStorage and a window that keeps the storage listener, loaded fresh for every test.
function setup() {
  const data = new Map<string, string>();
  const handlers: ((e: { key: string | null }) => void)[] = [];
  vi.stubGlobal('localStorage', { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), removeItem: (k: string) => void data.delete(k) });
  vi.stubGlobal('window', { addEventListener: (_: string, h: (e: { key: string | null }) => void) => handlers.push(h) });
  return { data, handlers };
}
const load = async () => import('./cart.svelte');

describe('the cart store', () => {
  beforeEach(() => {
    vi.resetModules();
  });

  it('keeps ids per account, without duplicates, and survives a reload', async () => {
    const { data } = setup();
    const c = await load();
    c.bindCart('a1');
    expect(c.addToCart('x')).toBe('added');
    expect(c.addToCart('x')).toBe('exists');
    c.addToCart('y');
    expect(c.cart.ids).toEqual(['x', 'y']);
    expect(JSON.parse(data.get('cyex-shop-cart:a1')!)).toEqual(['x', 'y']);

    vi.resetModules();
    const again = await load(); // a reload
    again.bindCart('a1');
    expect(again.cart.ids).toEqual(['x', 'y']);
    again.bindCart('a2');
    expect(again.cart.ids).toEqual([]);
  });

  it('holds at most 25 items', async () => {
    setup();
    const c = await load();
    c.bindCart('a1');
    for (let i = 0; i < c.CART_MAX; i++) expect(c.addToCart(`i${i}`)).toBe('added');
    expect(c.addToCart('one-more')).toBe('full');
    expect(c.cart.ids).toHaveLength(25);
    expect(c.toggleCart('one-more')).toBe('full');
    expect(c.toggleCart('i0')).toBe('removed');
    expect(c.toggleCart('one-more')).toBe('added');
  });

  it('removes some, and clears', async () => {
    const { data } = setup();
    const c = await load();
    c.bindCart('a1');
    ['a', 'b', 'c'].forEach((id) => c.addToCart(id));
    c.removeFromCart('a', 'c', 'nope');
    expect(c.cart.ids).toEqual(['b']);
    c.clearCart();
    expect(c.cart.ids).toEqual([]);
    expect(data.has('cyex-shop-cart:a1')).toBe(false);
  });

  it('a guest cart is adopted when signing in, and not left behind', async () => {
    const { data } = setup();
    const c = await load();
    c.bindCart(null);
    c.addToCart('g1');
    c.addToCart('shared');
    expect(data.has('cyex-shop-cart:guest')).toBe(true);
    data.set('cyex-shop-cart:a1', JSON.stringify(['shared', 'mine']));
    c.bindCart('a1');
    expect(c.cart.ids).toEqual(['shared', 'mine', 'g1']);
    expect(data.has('cyex-shop-cart:guest')).toBe(false);
    c.bindCart(null); // signed out: the account's cart is not shown to the next visitor
    expect(c.cart.ids).toEqual([]);
  });

  it('ignores a broken or oversized stored list', async () => {
    const { data } = setup();
    data.set('cyex-shop-cart:a1', 'not json');
    data.set('cyex-shop-cart:a2', JSON.stringify([1, 'ok', 'ok', null, ...Array.from({ length: 40 }, (_, i) => `n${i}`)]));
    const c = await load();
    c.bindCart('a1');
    expect(c.cart.ids).toEqual([]);
    c.bindCart('a2');
    expect(c.cart.ids).toHaveLength(25);
    expect(c.cart.ids[0]).toBe('ok');
  });

  it('holds gifts: the same item once per person, stored beside the old id-only lines', async () => {
    const { data } = setup();
    data.set('cyex-shop-cart:a1', JSON.stringify(['x', { itemId: 'x', to: { id: 'p1', displayName: 'Ann', login: 'ann', platform: 'TWITCH', avatar: null } }, { itemId: 'bad' }, 7]));
    const c = await load();
    c.bindCart('a1');
    expect(c.cart.lines.map(c.lineKey)).toEqual(['x', 'x:p1']);
    expect(c.cart.ids).toEqual(['x']);
    const bo = { id: 'p2', displayName: 'Bo', login: 'bo', platform: 'KICK', avatar: null };
    expect(c.addToCart('x', bo)).toBe('added');
    expect(c.addToCart('x', bo)).toBe('exists');
    expect(c.giftInCart('x', 'p2')).toBe(true);
    // Your own line goes on its own; the gifts stay.
    expect(c.toggleCart('x')).toBe('removed');
    expect(c.cart.lines.map(c.lineKey)).toEqual(['x:p1', 'x:p2']);
    c.removeLines('x:p1');
    expect(JSON.parse(data.get('cyex-shop-cart:a1')!)).toEqual([{ itemId: 'x', to: bo }]);
  });

  it('follows another tab through the storage event', async () => {
    const { data, handlers } = setup();
    const c = await load();
    c.bindCart('a1');
    data.set('cyex-shop-cart:a1', JSON.stringify(['from-other-tab']));
    handlers.forEach((h) => h({ key: 'cyex-shop-cart:other' }));
    expect(c.cart.ids).toEqual([]);
    handlers.forEach((h) => h({ key: 'cyex-shop-cart:a1' }));
    expect(c.cart.ids).toEqual(['from-other-tab']);
    expect(handlers).toHaveLength(1);
  });

  it('still works with storage off', async () => {
    vi.stubGlobal('localStorage', { getItem: () => { throw new Error('off'); }, setItem: () => { throw new Error('off'); }, removeItem: () => { throw new Error('off'); } });
    vi.stubGlobal('window', { addEventListener: () => {} });
    const c = await load();
    c.bindCart('a1');
    expect(c.addToCart('x')).toBe('added');
    expect(c.cart.ids).toEqual(['x']);
  });
});
