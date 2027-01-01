// Where a dragged panel would land for a place of the pointer: between two rows, beside a block, in a
// group, on an empty place, on an item (the two make a group) or in the rest. Works on measured boxes
// only, so it is tested; `drag.svelte.ts` measures the page and draws the answer.
import type { Place, Thing } from './board';

export type Box = { left: number; top: number; width: number; height: number };
export type GeoBlock = { key: string; box: Box; columns: number; cells: { id: string | null; box: Box }[] };
export type GeoRow = { key: string; box: Box; blocks: GeoBlock[] };
/** `kind` null: the one grid, which takes every item. */
export type GeoShelf = { kind: string | null; box: Box; items: { id: string; box: Box }[] };
export type Geo = {
  rows: GeoRow[];
  /** The top of the arranged part. */
  top: number;
  rest: { box: Box; shelves: GeoShelf[] };
  /** Phones: the blocks of a row stand under each other. */
  stacked: boolean;
};
export type Hit = { to: Place; box: Box; label: string };

const right = (b: Box) => b.left + b.width;
const bottom = (b: Box) => b.top + b.height;
const clamp = (n: number, min: number, max: number) => Math.min(Math.max(n, min), Math.max(min, max));
/** How far the point is from the box, 0 inside it. */
const away = (x: number, y: number, b: Box) => Math.hypot(Math.max(b.left - x, 0, x - right(b)), Math.max(b.top - y, 0, y - bottom(b)));
const nearest = <T extends { box: Box }>(x: number, y: number, list: readonly T[]): T | undefined =>
  list.reduce<T | undefined>((best, t) => (!best || away(x, y, t.box) < away(x, y, best.box) ? t : best), undefined);

/** A filled slab along one side of a box: the place a panel would push open there. */
function slab(b: Box, side: 'left' | 'right' | 'top' | 'bottom', share: number, min: number, max: number): Box {
  if (side === 'left' || side === 'right') {
    const width = Math.min(b.width, clamp(b.width * share, min, max));
    return { ...b, width, left: side === 'left' ? b.left : right(b) - width };
  }
  const height = Math.min(b.height, clamp(b.height * share, min, max));
  return { ...b, height, top: side === 'top' ? b.top : bottom(b) - height };
}

/** The height of the strip that shows a new row. */
const STRIP = 28;

export function hit(x: number, y: number, geo: Geo, what: Thing, home: { kind: string; inRest: boolean }): Hit | null {
  if (y >= geo.rest.box.top) return inRest(x, y, geo, what, home);
  /** In the gap above row i, or under the last one; the whole area while there is no row. */
  const newRow = (i: number): Hit => {
    const near = geo.rows[i] ?? geo.rows[i - 1];
    const { left, width } = near?.box ?? geo.rest.box;
    const box = near
      ? { left, width, height: STRIP, top: i === 0 ? geo.top : bottom(geo.rows[i - 1].box) + 4 }
      : { left, width, top: geo.top, height: Math.max(STRIP, geo.rest.box.top - geo.top - 24) };
    return { to: { to: 'row', before: geo.rows[i]?.key ?? null }, box, label: 'row' in what ? 'Move here' : 'New row' };
  };
  for (const [i, r] of geo.rows.entries()) {
    if ('row' in what) {
      if (y < r.box.top + r.box.height / 2) return newRow(i);
      continue;
    }
    const edge = Math.min(18, r.box.height * 0.12);
    if (y < r.box.top + edge) return newRow(i);
    if (y < bottom(r.box) - edge) return inRow(x, y, geo, r, what);
  }
  return newRow(geo.rows.length);
}

function inRow(x: number, y: number, geo: Geo, r: GeoRow, what: Thing): Hit | null {
  const b = nearest(x, y, r.blocks);
  if (!b) return null;
  const only = b.cells.length === 1 ? b.cells[0] : null;
  const item = 'item' in what ? what.item : null;
  if ((item && only?.id === item) || ('block' in what && what.block === b.key)) return null; // over itself
  const size = geo.stacked ? b.box.height : b.box.width;
  const at = clamp(geo.stacked ? y - b.box.top : x - b.box.left, 0, size);
  // The sides of a block mean "beside it". A whole group only ever goes beside; an item can also go in.
  const edge = !item ? size / 2 : !only ? Math.min(size * 0.12, 30) : only.id === null ? Math.min(size * 0.16, 48) : Math.min(size * 0.28, 120);
  const beside = at < edge ? 'before' : at >= size - edge ? 'after' : null;
  if (beside) {
    const before = beside === 'before' ? b.key : (r.blocks[r.blocks.indexOf(b) + 1]?.key ?? null);
    const side = geo.stacked ? (beside === 'before' ? 'top' : 'bottom') : beside === 'before' ? 'left' : 'right';
    return { to: { to: 'block', row: r.key, before }, box: slab(b.box, side, 0.3, 36, 220), label: 'Beside it' };
  }
  if (only) return only.id === null ? { to: { to: 'slot', block: b.key, at: 0 }, box: only.box, label: 'Put it here' } : { to: { to: 'pair', block: b.key }, box: b.box, label: 'Make a group' };
  const c = nearest(x, y, b.cells);
  if (!c || c.id === item) return null;
  const i = b.cells.indexOf(c);
  if (c.id === null) return { to: { to: 'slot', block: b.key, at: i }, box: c.box, label: 'Put it here' };
  const down = b.columns === 1;
  const after = down ? y >= c.box.top + c.box.height / 2 : x >= c.box.left + c.box.width / 2;
  const side = down ? (after ? 'bottom' : 'top') : after ? 'right' : 'left';
  return { to: { to: 'cell', block: b.key, at: i + (after ? 1 : 0) }, box: slab(c.box, side, 0.4, 24, 140), label: 'In the group' };
}

function inRest(x: number, y: number, geo: Geo, what: Thing, home: { kind: string; inRest: boolean }): Hit | null {
  const shelf = geo.rest.shelves.find((s) => s.kind === null || s.kind === home.kind);
  const over = !!shelf && y >= shelf.box.top && y < bottom(shelf.box);
  if (!('item' in what) || !over) return home.inRest ? null : { to: { to: 'out' }, box: geo.rest.box, label: 'Take out' };
  const c = nearest(x, y, shelf.items);
  if (!c || c.id === what.item) return null;
  const after = x >= c.box.left + c.box.width / 2;
  const before = after ? (shelf.items[shelf.items.indexOf(c) + 1]?.id ?? null) : c.id;
  return { to: { to: 'rest', before }, box: slab(c.box, after ? 'right' : 'left', 0.4, 24, 140), label: 'Move here' };
}
