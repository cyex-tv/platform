import { describe, expect, it } from 'vitest';
import { kindsOf, moveShelf, putInRest, restShelves, settledRest } from './shop-layout';

const kind = (id: string) => id[0];
const list = ['b1', 'b2', 'p1', 'p2', 'x1'];

describe('the rest of the shop', () => {
  it('takes the kinds from the shop’s own shelves', () => {
    const badge = { id: 'b' } as never;
    const of = kindsOf([{ id: '1', badges: [badge], paints: [] }, { id: '2', badges: [badge, badge], paints: [] }, { id: '3', badges: [], paints: [{ id: 'p' } as never] }]);
    expect(['1', '2', '3', '4'].map(of)).toEqual(['badges', 'bundles', 'paints', '']);
  });

  it('stands on shelves in the order their first item comes', () => {
    expect(restShelves(['p1', 'b1', 'p2'], kind)).toEqual([{ kind: 'p', ids: ['p1', 'p2'] }, { kind: 'b', ids: ['b1'] }]);
    expect(settledRest(['p1', 'b1', 'p2'], 'SHELVES', kind)).toEqual(['p1', 'p2', 'b1']);
    expect(settledRest(['p1', 'b1', 'p2'], 'GRID', kind)).toEqual(['p1', 'b1', 'p2']);
    expect(moveShelf(list, kind, 1, 0)).toEqual(['p1', 'p2', 'b1', 'b2', 'x1']);
  });

  it('puts items in front of one, at the end, or in front of their own shelf', () => {
    expect(putInRest(list, ['b2'], { id: 'b1' }, 'SHELVES', kind)).toEqual(['b2', 'b1', 'p1', 'p2', 'x1']);
    expect(putInRest(list, ['b1'], 'end', 'SHELVES', kind)).toEqual(['b2', 'b1', 'p1', 'p2', 'x1']);
    expect(putInRest(list, ['p3', 'b3', 'p4'], 'front', 'SHELVES', kind)).toEqual(['b3', 'b1', 'b2', 'p3', 'p4', 'p1', 'p2', 'x1']);
    expect(putInRest(list, ['p3'], { id: 'b1' }, 'SHELVES', kind)).toEqual(['b1', 'b2', 'p3', 'p1', 'p2', 'x1']);
    expect(putInRest(list, ['z1'], 'front', 'SHELVES', kind).at(-1)).toBe('z1');
    expect(putInRest(list, ['p3', 'b3'], 'front', 'GRID', kind)).toEqual(['p3', 'b3', ...list]);
    expect(putInRest(list, ['b1'], 'end', 'GRID', kind).at(-1)).toBe('b1');
  });
});
