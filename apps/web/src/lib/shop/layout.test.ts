import { describe, expect, it } from 'vitest';
import { arrange, defaultLayout, evenOut, tidy, type Layout } from './layout';

const items = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `i${i}` }));
const one = (blocks: Layout['rows'][0]['blocks']): Layout => ({ version: 1, rest: 'GRID', rows: [{ height: 'SMALL', blocks }] });

describe('evenOut', () => {
  it('always adds up to 100 with nothing under the minimum', () => {
    for (const w of [[1], [50, 50], [70, 30], [1, 99], [33, 33, 33], [1, 1, 1, 97], [0, NaN, Infinity, -5], [1e9, 1, 1, 1]]) {
      const out = evenOut(w);
      expect(out.reduce((a, b) => a + b, 0)).toBe(100);
      expect(Math.min(...out)).toBeGreaterThanOrEqual(20);
      expect(out.every(Number.isInteger)).toBe(true);
    }
    expect(evenOut([70, 30])).toEqual([70, 30]);
  });
});

describe('tidy', () => {
  it('leaves out unknown and repeated items, and closes the gaps', () => {
    const l = tidy(one([{ width: 50, columns: 2, itemIds: ['i0', 'gone', 'i0'] }, { width: 50, columns: 1, itemIds: ['gone'] }]), new Set(['i0']));
    expect(l.rows).toEqual([{ height: 'SMALL', blocks: [{ width: 100, columns: 1, itemIds: ['i0'] }] }]);
  });
  it('holds numbers to their limits', () => {
    const l = tidy(one([{ width: -4, columns: 1e6, itemIds: ['i0', 'i1'] }]), new Set(['i0', 'i1']));
    expect(l.rows[0].blocks[0]).toMatchObject({ width: 100, columns: 2 });
  });
  it('has no row without an item', () => expect(tidy(one([{ width: 100, columns: 1, itemIds: [] }]), new Set()).rows).toEqual([]));
});

describe('arrange', () => {
  it('gives the first item 60 percent and the next ones a group beside it', () => {
    expect(defaultLayout(items(8).map((i) => i.id)).rows[0].blocks.map((b) => [b.width, b.columns, b.itemIds.length])).toEqual([[60, 1, 1], [40, 2, 4]]);
    expect(defaultLayout(['a', 'b', 'c']).rows[0].blocks.map((b) => [b.width, b.columns, b.itemIds.length])).toEqual([[60, 1, 1], [40, 1, 2]]);
  });
  it('never loses an item the layout does not name', () => {
    const { rest } = arrange(one([{ width: 100, columns: 1, itemIds: ['i1'] }]), items(3));
    expect(rest.map((i) => i.id)).toEqual(['i0', 'i2']);
  });
  it('copes with no items', () => expect(arrange(null, [])).toEqual({ layout: { version: 0, rest: 'SHELVES', rows: [] }, rest: [] }));
});
