import { describe, expect, it } from 'vitest';
import { hit, type Box, type Geo } from './hit';

const box = (left: number, top: number, width: number, height: number): Box => ({ left, top, width, height });
// Row 1: a 600px single and a 400px group of four; row 2: one empty place. The rest starts at 800.
const geo: Geo = {
  top: 60, stacked: false,
  rows: [
    { key: 'r1', box: box(0, 100, 1000, 300), blocks: [
      { key: 'one', box: box(0, 100, 590, 300), columns: 1, cells: [{ id: 'a', box: box(0, 100, 590, 300) }] },
      { key: 'group', box: box(610, 100, 390, 300), columns: 2, cells: [['b', 620, 140], ['c', 810, 140], ['d', 620, 270], [null, 810, 270]].map(([id, l, t]) => ({ id: id as string | null, box: box(l as number, t as number, 180, 120) })) },
    ] },
    { key: 'r2', box: box(0, 460, 1000, 200), blocks: [{ key: 'gap', box: box(0, 460, 1000, 200), columns: 1, cells: [{ id: null, box: box(0, 460, 1000, 200) }] }] },
  ],
  rest: { box: box(0, 800, 1000, 500), shelves: [{ kind: 'x', box: box(0, 850, 1000, 150), items: [{ id: 'x1', box: box(0, 880, 200, 120) }, { id: 'x2', box: box(210, 880, 200, 120) }] }, { kind: 'y', box: box(0, 1010, 1000, 150), items: [{ id: 'y1', box: box(0, 1040, 200, 120) }] }] },
};
const from = (kind: string, inRest = false) => ({ kind, inRest });
const at = (x: number, y: number, what: Parameters<typeof hit>[3] = { item: 'z' }, home = from('x')) => hit(x, y, geo, what, home)?.to ?? null;

describe('where a drag lands', () => {
  it('between rows, and above and under them all, is a new row', () => {
    expect(at(300, 70)).toEqual({ to: 'row', before: 'r1' });
    expect(at(300, 430)).toEqual({ to: 'row', before: 'r2' });
    expect(at(300, 720)).toEqual({ to: 'row', before: null });
  });
  it('at the sides of a block is beside it, in its middle a group', () => {
    expect(at(20, 250)).toEqual({ to: 'block', row: 'r1', before: 'one' });
    expect(at(570, 250)).toEqual({ to: 'block', row: 'r1', before: 'group' });
    expect(at(995, 250)).toEqual({ to: 'block', row: 'r1', before: null });
    expect(at(300, 250)).toEqual({ to: 'pair', block: 'one' });
    expect(at(300, 250, { item: 'a' })).toBeNull();
  });
  it('in a group is a place among its items, or its empty place', () => {
    expect(at(650, 200)).toEqual({ to: 'cell', block: 'group', at: 0 });
    expect(at(780, 200)).toEqual({ to: 'cell', block: 'group', at: 1 });
    expect(at(900, 330)).toEqual({ to: 'slot', block: 'group', at: 3 });
    expect(at(500, 560)).toEqual({ to: 'slot', block: 'gap', at: 0 });
  });
  it('a group goes beside blocks, a row between rows', () => {
    expect(at(200, 250, { block: 'group' })).toEqual({ to: 'block', row: 'r1', before: 'one' });
    expect(at(700, 250, { block: 'group' })).toBeNull();
    expect(at(200, 180, { row: 'r2' })).toEqual({ to: 'row', before: 'r1' });
    expect(at(200, 350, { row: 'r1' })).toEqual({ to: 'row', before: 'r2' });
  });
  it('in the rest is a place on its own shelf, or out of the rows', () => {
    expect(at(150, 930)).toEqual({ to: 'rest', before: 'x2' });
    expect(at(900, 930)).toEqual({ to: 'rest', before: null });
    expect(at(150, 1100)).toEqual({ to: 'out' });
    expect(at(150, 1100, { item: 'x1' }, from('x', true))).toBeNull();
    expect(at(150, 930, { row: 'r1' })).toEqual({ to: 'out' });
  });
  it('on a phone, above and below stand for beside', () => {
    const tall: Geo = { ...geo, stacked: true };
    expect(hit(300, 125, tall, { item: 'z' }, from('x'))?.to).toEqual({ to: 'block', row: 'r1', before: 'one' });
  });
  it('without rows the whole area takes the first one', () => {
    const h = hit(300, 120, { ...geo, rows: [], top: 60 }, { item: 'x1' }, from('x', true));
    expect(h?.to).toEqual({ to: 'row', before: null });
    expect(h?.box.height).toBeGreaterThan(600);
  });
});
