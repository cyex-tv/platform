import { describe, expect, it } from 'vitest';
import type { Layout } from '$lib/shop/layout';
import { addPattern, attempt, boardOf, equalWidths, evenPair, fitTo, GROUP_FULL, hasEmpty, looksAs, move, nudge, orderOf, PATTERNS, payloadOf, removeSlot, resize, ROW_FULL, savedAs, setColumns, setHeight, setRest, setRestOrder, split, type Board, type Place, type Thing } from './board';
import { begin, mapped, push, redo, undo } from './history';
import { blockMoves, itemMoves, keyMove, rowMoves, whereText, type How } from './moves';
import { moveShelf } from '../shop-layout';

const kind = (id: string) => id[0];
const items = (ids: string) => ids.split(' ').map((id) => ({ id }));
const layout = (rows: [string, number, number?][][], rest: Layout['rest'] = 'GRID'): Layout => ({ version: 3, rest, rows: rows.map((r) => ({ height: 'MEDIUM', blocks: r.map(([ids, width, columns = 1]) => ({ width, columns, itemIds: ids.split(' ') })) })) });
/** "a | b c" per row: blocks by bars, a dot for an empty place. */
const draw = (b: Board) => b.rows.map((r) => r.blocks.map((x) => x.cells.map((c) => c ?? '.').join(' ')).join(' | '));
const widths = (b: Board) => b.rows.map((r) => r.blocks.map((x) => x.width));

const B = () => boardOf(layout([[['a', 100]], [['b', 60], ['c d e f', 40, 2]], [['g', 100]]]), items('a b c d e f g h i'), kind);
const row = (b: Board, i: number) => b.rows[i].key;
const block = (b: Board, r: number, i: number) => b.rows[r].blocks[i].key;
const go = (b: Board, what: Thing, to: Place) => move(b, what, to, kind);

describe('moving', () => {
  it('puts an item beside another, on a row of its own, and the widths fill their rows', () => {
    const b = B();
    const beside = go(b, { item: 'g' }, { to: 'block', row: row(b, 0), before: null });
    expect(draw(beside)).toEqual(['a | g', 'b | c d e f']);
    expect(widths(beside)[0]).toEqual([50, 50]);
    const own = go(b, { item: 'b' }, { to: 'row', before: row(b, 0) });
    expect(draw(own)).toEqual(['b', 'a', 'c d e f', 'g']);
    expect(widths(own)).toEqual([[100], [100], [100], [100]]);
    expect(go(b, { item: 'h' }, { to: 'row', before: null }).rows).toHaveLength(4);
  });

  it('moves an item and a whole group within a row with their widths', () => {
    const b = B();
    const next = go(b, { block: block(b, 1, 1) }, { to: 'block', row: row(b, 1), before: block(b, 1, 0) });
    expect(draw(next)[1]).toBe('c d e f | b');
    expect(widths(next)[1]).toEqual([40, 60]);
    expect(next.rows[1].blocks[0].key).toBe(block(b, 1, 1)); // the same panel
  });

  it('makes groups, orders them, and lets items out again', () => {
    const b = B();
    expect(draw(go(b, { item: 'h' }, { to: 'pair', block: block(b, 0, 0) }))[0]).toBe('a h');
    const g = block(b, 1, 1);
    expect(draw(go(b, { item: 'c' }, { to: 'cell', block: g, at: 4 }))[1]).toBe('b | d e f c');
    expect(draw(go(b, { item: 'f' }, { to: 'cell', block: g, at: 0 }))[1]).toBe('b | f c d e');
    expect(draw(go(b, { item: 'b' }, { to: 'cell', block: g, at: 1 }))[1]).toBe('c b d e f');
    expect(go(b, { item: 'c' }, { to: 'cell', block: g, at: 1 })).toBe(b);
    const out = go(b, { item: 'd' }, { to: 'out' });
    expect(draw(out)[1]).toBe('b | c e f');
    expect(out.restIds).toEqual(['d', 'h', 'i']);
    expect(go(b, { row: row(b, 1) }, { to: 'out' }).restIds).toEqual(['b', 'c', 'd', 'e', 'f', 'h', 'i']);
  });

  it('gives the same board when nothing changes, and says why a limit refuses', () => {
    const b = B();
    expect(go(b, { item: 'a' }, { to: 'row', before: row(b, 1) })).toBe(b);
    expect(go(b, { row: row(b, 0) }, { to: 'row', before: row(b, 1) })).toBe(b);
    expect(go(b, { item: 'a' }, { to: 'pair', block: block(b, 0, 0) })).toBe(b);
    expect(go(b, { item: 'nope' }, { to: 'row', before: null })).toBe(b);
    const four = boardOf(layout([[['a', 25], ['b', 25], ['c', 25], ['d', 25]], [['e f g h i j k l m n o p', 100, 4]]]), items('a b c d e f g h i j k l m n o p q'), kind);
    expect(attempt(four, { item: 'q' }, { to: 'block', row: row(four, 0), before: null }, kind)).toEqual({ board: four, why: ROW_FULL });
    expect(attempt(four, { item: 'q' }, { to: 'cell', block: block(four, 1, 0), at: 0 }, kind)).toEqual({ board: four, why: GROUP_FULL });
    // Within a full row or group things still move.
    expect(draw(go(four, { item: 'a' }, { to: 'block', row: row(four, 0), before: null }))[0]).toBe('b | c | d | a');
    expect(draw(go(four, { item: 'e' }, { to: 'cell', block: block(four, 1, 0), at: 12 }))[1].endsWith('p e')).toBe(true);
  });
});

describe('widths and groups', () => {
  it('resizes two neighbours in steps, never under 20 percent', () => {
    const b = B();
    const w = (n: number, step?: number) => widths(resize(b, row(b, 1), 0, n, step))[1];
    expect(w(72, 5)).toEqual([70, 30]);
    expect(w(72)).toEqual([72, 28]);
    expect(w(3)).toEqual([20, 80]);
    expect(w(400, 5)).toEqual([80, 20]);
    expect(resize(b, row(b, 1), 0, NaN)).toBe(b);
    expect(resize(b, row(b, 1), 1, 50)).toBe(b);
    expect(widths(evenPair(b, row(b, 1), 0))[1]).toEqual([50, 50]);
    expect(widths(equalWidths(b, row(b, 1)))[1]).toEqual([50, 50]);
    expect(widths(nudge(b, block(b, 1, 1), 10))[1]).toEqual([50, 50]);
    expect(nudge(b, block(b, 0, 0), 10)).toBe(b);
  });

  it('keeps columns to what the group has, and splits it', () => {
    const b = B();
    expect(setColumns(b, block(b, 1, 1), 9).rows[1].blocks[1].columns).toBe(4);
    expect(setColumns(b, block(b, 1, 1), 2)).toBe(b);
    expect(draw(split(b, block(b, 1, 1)).board)).toEqual(['a', 'b', 'c | d | e | f', 'g']);
    const two = go(b, { item: 'h' }, { to: 'pair', block: block(b, 0, 0) });
    expect(draw(split(two, block(two, 0, 0)).board)[0]).toBe('a | h');
    expect(setHeight(b, row(b, 0), 'LARGE').rows[0].height).toBe('LARGE');
  });
});

describe('empty places', () => {
  it('are filled, removed, and never saved', () => {
    let b = boardOf(null, items('a b c'), kind);
    const before = savedAs(b);
    b = addPattern(b, PATTERNS.find((p) => p.id === 'large')!);
    expect(draw(b)).toEqual(['a | b c', '. | . . . .']);
    expect(hasEmpty(b)).toBe(true);
    expect(savedAs(b)).toBe(before);
    b = go(b, { item: 'c' }, { to: 'slot', block: block(b, 1, 1), at: 2 });
    expect(draw(b)).toEqual(['a | b', '. | . . c .']);
    // Within its own group too, past itself and before.
    expect(draw(go(b, { item: 'c' }, { to: 'slot', block: block(b, 1, 1), at: 3 }))[1]).toBe('. | . . c');
    expect(draw(go(b, { item: 'c' }, { to: 'slot', block: block(b, 1, 1), at: 0 }))[1]).toBe('. | c . .');
    expect(payloadOf(b, 7).rows[1]).toEqual({ height: 'LARGE', blocks: [{ width: 100, columns: 1, itemIds: ['c'] }] });
    expect(draw(removeSlot(b, block(b, 1, 0), 0))[1]).toBe('. . c .');
    expect(removeSlot(b, block(b, 1, 1), 2)).toBe(b); // not an empty place
  });
});

describe('the moves offered', () => {
  const hows = (m: { how: How }[]) => m.map((x) => x.how);
  it('never offers a way down to the last row or up to the first', () => {
    const b = B();
    expect(hows(rowMoves(b, row(b, 0), kind))).toEqual(['down']);
    expect(hows(rowMoves(b, row(b, 2), kind))).toEqual(['up']);
    expect(hows(itemMoves(b, 'g', kind))).not.toContain('down');
    expect(hows(itemMoves(b, 'a', kind))).not.toContain('up');
    expect(hows(itemMoves(b, 'b', kind))).toEqual(['right', 'up', 'down', 'above', 'below', 'join-right', 'out']);
    expect(hows(itemMoves(b, 'c', kind))).toEqual(['right', 'down', 'end', 'leave', 'above', 'below', 'out']);
    expect(hows(itemMoves(b, 'h', kind, 1))).toEqual(['right', 'down', 'share-up', 'top', 'above']);
  });
  it('makes the move of a key and leaves other keys alone', () => {
    const b = B();
    expect(keyMove('ArrowRight', itemMoves(b, 'b', kind))?.how).toBe('right');
    expect(keyMove('ArrowDown', itemMoves(b, 'g', kind))).toBeUndefined();
    expect(keyMove('x', itemMoves(b, 'b', kind))).toBeNull();
    expect(whereText(b, { item: 'c' }, 'Fox', kind)).toBe('Fox is in row 2 of 3, number 1 of 4 in its group.');
    expect(whereText(b, { item: 'i' }, 'Fox', kind)).toBe('Fox is number 2 of 2 in the rest.');
  });
});

describe('undo', () => {
  it('goes back and forth, and takes presses on one divider as one step', () => {
    let h = push(begin(1), 2);
    h = push(push(h, 3, 'w'), 4, 'w');
    expect(undo(h).now).toBe(2);
    expect(redo(undo(h)).now).toBe(4);
    expect(push(undo(h), 9).future).toEqual([]);
    expect(undo(begin(1)).now).toBe(1);
    expect(mapped(h, (n) => n * 2)).toMatchObject({ past: [2, 4], now: 8 });
  });
  it('fits an older board to the items there are now', () => {
    const b = fitTo(B(), ['a', 'c', 'h', 'new'], kind);
    expect(draw(b)).toEqual(['a', 'c']);
    expect(b.restIds).toEqual(['h', 'new']);
  });
});

/** A small seeded generator, so a failure can be run again. */
function seeded(seed: number) {
  let s = seed;
  return (n: number) => {
    s = (Math.imul(s ^ (s >>> 15), 0x2c1b3c6d) + 0x9e3779b9) >>> 0;
    return ((s ^ (s >>> 13)) >>> 0) % n;
  };
}

describe('any run of changes', () => {
  it('keeps every item exactly once, within the limits, and offers only moves that do something', () => {
    const ids = Array.from({ length: 23 }, (_, i) => `${'pbx'[i % 3]}${i}`);
    for (let seed = 1; seed <= 40; seed++) {
      const r = seeded(seed * 7919);
      const pick = <T>(l: readonly T[]): T | undefined => l[r(Math.max(1, l.length))];
      let b = boardOf(null, ids.map((id) => ({ id })), kind);
      for (let step = 0; step < 120; step++) {
        const rw = pick(b.rows);
        const bl = pick(rw?.blocks ?? []);
        const other = pick(b.rows);
        const goal = pick(other?.blocks ?? []);
        const what: Thing = [{ item: pick(ids)! }, { item: pick(ids)! }, { block: bl?.key ?? '' }, { row: rw?.key ?? '' }][r(4)];
        const places: Place[] = [
          { to: 'row', before: r(3) ? (other?.key ?? null) : null }, { to: 'block', row: other?.key ?? '', before: r(3) ? (goal?.key ?? null) : null },
          { to: 'cell', block: goal?.key ?? '', at: r(14) }, { to: 'slot', block: goal?.key ?? '', at: r(5) }, { to: 'pair', block: goal?.key ?? '' }, { to: 'rest', before: r(3) ? pick(ids)! : null }, { to: 'out' },
        ];
        const was = b;
        switch (r(12)) {
          case 0: b = resize(b, rw?.key ?? '', r(3), r(130) - 10, 1 + r(5)); break;
          case 1: b = setColumns(b, bl?.key ?? '', r(7)); break;
          case 2: b = split(b, bl?.key ?? '').board; break;
          case 3: b = b.rows.length < 12 ? addPattern(b, pick(PATTERNS)!) : b; break;
          case 4: b = setRest(b, r(2) ? 'GRID' : 'SHELVES', kind); break;
          case 5: b = removeSlot(b, bl?.key ?? '', r(4)); break;
          case 6: b = b.rest === 'SHELVES' ? setRestOrder(b, moveShelf(b.restIds, kind, r(3), r(3))) : equalWidths(b, rw?.key ?? ''); break;
          case 7: {
            const id = pick(ids)!;
            const m = pick([...itemMoves(b, id, kind, 3), ...(bl ? blockMoves(b, bl.key, kind) : []), ...(rw ? rowMoves(b, rw.key, kind) : [])]);
            if (m) {
              b = move(b, m.what, m.to, kind);
              expect(looksAs(b), `seed ${seed}: "${m.label}" did nothing`).not.toBe(looksAs(was));
            }
            break;
          }
          default: b = move(b, what, pick(places)!, kind);
        }
        const at = `seed ${seed} step ${step}`;
        expect([...orderOf(b)].sort(), at).toEqual([...ids].sort());
        if (b !== was) expect(looksAs(b), at).not.toBe(looksAs(was));
        const keys = b.rows.flatMap((x) => [x.key, ...x.blocks.map((y) => y.key)]);
        expect(new Set(keys).size, at).toBe(keys.length);
        const sent = payloadOf(b, 0);
        expect(sent.order.slice(0, sent.rows.flatMap((x) => x.blocks.flatMap((y) => y.itemIds)).length)).toEqual(sent.rows.flatMap((x) => x.blocks.flatMap((y) => y.itemIds)));
        for (const rows of [b.rows, sent.rows]) for (const x of rows) {
          expect(x.blocks.length >= 1 && x.blocks.length <= 4, at).toBe(true);
          expect(x.blocks.reduce((n, y) => n + y.width, 0), at).toBe(100);
          expect(x.blocks.every((y) => Number.isInteger(y.width) && y.width >= 20 && y.columns >= 1 && y.columns <= 4), at).toBe(true);
        }
        expect(sent.rows.every((x) => x.blocks.every((y) => y.itemIds.length >= 1 && y.itemIds.length <= 12)), at).toBe(true);
      }
    }
  });
});
