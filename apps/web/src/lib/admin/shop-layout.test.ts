import { describe, expect, it } from 'vitest';
import { boxAt, layoutOf, moveOnShelf, moveShelf, onTop, putOnTop, settledOrder } from './shop-layout';

const base = { visible: true, deleted: false, activeFrom: null, activeTo: null, stockLeft: null };
const b = (id: string, over = {}) => ({ id, badges: [1], paints: [], ...base, ...over });
const p = (id: string, over = {}) => ({ id, badges: [], paints: [1], ...base, ...over });
const x = (id: string, over = {}) => ({ id, badges: [1], paints: [1], ...base, ...over });
const ids = (l: { id: string }[]) => l.map((i) => i.id).join(' ');
const list = [x('X1'), p('P1'), b('B1'), p('P2'), x('X2'), b('B2')];

describe('the shop’s arrangement', () => {
  it('the first leads, the rest stand on shelves, and the order is written out shelf by shelf', () => {
    expect(layoutOf(list).lead?.id).toBe('X1');
    expect(layoutOf(list).shelves.map((s) => `${s.kind}: ${ids(s.items)}`)).toEqual(['paints: P1 P2', 'badges: B1 B2', 'bundles: X2']);
    expect(ids(settledOrder(list))).toBe('X1 P1 P2 B1 B2 X2');
    expect(settledOrder([])).toEqual([]);
  });
  it('moves an item on its shelf only, and a whole shelf', () => {
    expect(ids(moveOnShelf(list, 'badges', 0, 1))).toBe('X1 P1 P2 B2 B1 X2');
    expect(ids(moveOnShelf(list, 'badges', 0, 99))).toBe('X1 P1 P2 B2 B1 X2');
    expect(ids(moveShelf(list, 2, 0))).toBe('X1 X2 P1 P2 B1 B2');
  });
  it('puts an item on top, and the old one back at the front of its shelf', () => {
    expect(ids(putOnTop(list, 'B2'))).toBe('B2 P1 P2 B1 X1 X2');
    // Its shelf was empty: it gets one of its own, first. A shelf left empty goes.
    expect(ids(putOnTop([x('X1'), b('B1')], 'B1'))).toBe('B1 X1');
    expect(ids(putOnTop(list, 'X1'))).toBe('X1 P1 P2 B1 B2 X2');
    expect(ids(putOnTop(list, 'nope'))).toBe('X1 P1 P2 B1 B2 X2');
  });
  it('never loses or doubles an item, whatever is moved', () => {
    let l = list;
    for (let n = 0; n < 200; n++) {
      l = n % 3 === 0 ? putOnTop(l, l[(n * 7) % l.length].id) : n % 3 === 1 ? moveShelf(l, n % 4, (n * 5) % 3) : moveOnShelf(l, (['paints', 'badges', 'bundles'] as const)[n % 3], n % 2, (n * 3) % 2);
      expect([...l].map((i) => i.id).sort()).toEqual(['B1', 'B2', 'P1', 'P2', 'X1', 'X2']);
    }
  });
  it('visitors see the first item that is listed now, and three more', () => {
    const now = Date.parse('2027-01-01T00:00:00Z');
    const l = [x('A', { visible: false }), x('B', { activeFrom: '2027-06-01T00:00:00Z' }), x('C'), x('D', { stockLeft: 0 }), x('E'), x('F'), x('G')];
    expect(onTop(l, now)).toEqual({ lead: 'C', next: ['D', 'E', 'F'] });
    expect(onTop([], now)).toEqual({ lead: null, next: [] });
  });
  it('finds the card under the pointer', () => {
    const boxes = [{ left: 0, top: 0, width: 10, height: 10 }, { left: 20, top: 0, width: 10, height: 10 }];
    expect([boxAt(5, 5, boxes), boxAt(25, 9, boxes), boxAt(15, 5, boxes), boxAt(5, 50, boxes)]).toEqual([0, 1, -1, -1]);
  });
});
