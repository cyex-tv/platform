import { describe, expect, it } from 'vitest';
import { batches, mergeLooks, toAsk } from './merge';

const badge = { id: 'b1', name: 'Founder', tooltip: null, image: null } as never;
const paint = { id: 'p1', name: 'Dusk' } as never;

describe('toAsk', () => {
  it('drops known, empty and repeated ids, keeping order', () => {
    expect(toAsk(['a', 'b', null, undefined, 'a', '', 'c'], new Set(['b']))).toEqual(['a', 'c']);
  });
});

describe('batches', () => {
  it('splits at 100', () => {
    const ids = Array.from({ length: 250 }, (_, i) => String(i));
    expect(batches(ids).map((b) => b.length)).toEqual([100, 100, 50]);
    expect(batches([])).toEqual([]);
  });
});

describe('mergeLooks', () => {
  it('gives every asked id a look and the rest an empty one', () => {
    const got = mergeLooks(['a', 'b'], [{ accountId: 'a', badge, paint }]);
    expect(got.a).toEqual({ badge, paint, fontId: null, nameColor: null });
    expect(got.b).toEqual({ badge: null, paint: null, fontId: null, nameColor: null });
  });
  it('ignores rows nobody asked for', () => {
    const got = mergeLooks(['a'], [{ accountId: 'x', badge }]);
    expect(Object.keys(got)).toEqual(['a']);
  });
  it('treats a missing badge or paint as none', () => {
    expect(mergeLooks(['a'], [{ accountId: 'a', paint }]).a).toEqual({ badge: null, paint, fontId: null, nameColor: null });
  });
  it('keeps the role colour, for plain users too', () => {
    expect(mergeLooks(['a'], [{ accountId: 'a', badge: null, paint: null, nameColor: '#e0484e' }]).a).toEqual({ badge: null, paint: null, fontId: null, nameColor: '#e0484e' });
  });
  it('keeps the name font', () => {
    expect(mergeLooks(['a'], [{ accountId: 'a', fontId: 'retro' }]).a.fontId).toBe('retro');
    expect(mergeLooks(['me'], [], new Set(['me']), { me: { badge: null, paint: null, fontId: 'slab' } }).me.fontId).toBe('slab');
  });
  it('takes only the role colour for an account whose own selection is known', () => {
    const got = mergeLooks(['me', 'new'], [{ accountId: 'me', badge, nameColor: '#2f9e5b' }], new Set(['me', 'new']), { me: { badge: null, paint } });
    expect(got.me).toEqual({ badge: null, paint, fontId: null, nameColor: '#2f9e5b' });
    expect(got.new).toEqual({ badge: null, paint: null, fontId: null, nameColor: null });
  });
});
