// The shop's layout while staff arrange it: the saved layout (lib/shop/layout) with empty places to
// fill, the rest in order, and a key for each row and block, so a moved panel stays the same panel.
// Every change gives a new board; one that changes nothing gives the same one back. An item is always in
// exactly one place: nothing here can lose or repeat one (board.test.ts tries, at random).
import { arrange, evenOut, MAX_BLOCKS, MAX_COLUMNS, MAX_ITEMS, MAX_ROWS, MIN_WIDTH, tidy, type Height, type Layout, type Rest } from '$lib/shop/layout';
import { putInRest, settledRest, type KindOf } from '../shop-layout';

/** An item, or an empty place. */
export type Cell = string | null;
/** One cell: a single item. More: a group. */
export type BoardBlock = { key: string; width: number; columns: number; cells: Cell[] };
export type BoardRow = { key: string; height: Height; blocks: BoardBlock[] };
export type Board = { rest: Rest; rows: BoardRow[]; restIds: string[] };

/** What is being moved. */
export type Thing = { item: string } | { block: string } | { row: string };
/** Where it goes. A null `before` is the end; a cell's `at` counts the group as it stands now; `out` is the front of the rest. */
export type Place =
  | { to: 'row'; before: string | null }
  | { to: 'block'; row: string; before: string | null }
  | { to: 'cell' | 'slot'; block: string; at: number }
  | { to: 'pair'; block: string }
  | { to: 'rest'; before: string | null }
  | { to: 'out' };

let made = 0;
const key = (kind: 'r' | 'b') => `${kind}${++made}`;

export const ROW_FULL = `This row is full: ${MAX_BLOCKS} side by side at most`;
export const GROUP_FULL = `This group is full: ${MAX_ITEMS} items at most`;
export const ROWS_FULL = `There is room for ${MAX_ROWS} rows at most`;

/** The board for a saved layout (or the page's own first one) and the items in the shop's order. */
export function boardOf(saved: Layout | null | undefined, items: readonly { id: string }[], kindOf: KindOf): Board {
  const { layout, rest } = arrange(saved, items);
  return {
    rest: layout.rest,
    rows: layout.rows.map((r) => ({ key: key('r'), height: r.height, blocks: r.blocks.map((b) => ({ key: key('b'), width: b.width, columns: b.columns, cells: [...b.itemIds] })) })),
    restIds: settledRest(rest.map((i) => i.id), layout.rest, kindOf),
  };
}

export const idsIn = (cells: readonly Cell[]): string[] => cells.filter((c) => c !== null);
const blocksOf = (b: Board) => b.rows.flatMap((r) => r.blocks);
/** Every item once, in reading order: the rows, then the rest. */
export const orderOf = (b: Board): string[] => [...blocksOf(b).flatMap((x) => idsIn(x.cells)), ...b.restIds];
export const hasEmpty = (b: Board): boolean => blocksOf(b).some((x) => x.cells.includes(null));

/** What Save sends: no empty places, and every number within its limits. */
export function payloadOf(b: Board, version: number): Layout & { order: string[] } {
  const order = orderOf(b);
  const rows = b.rows.map((r) => ({ height: r.height, blocks: r.blocks.map((x) => ({ width: x.width, columns: x.columns, itemIds: idsIn(x.cells) })) }));
  return { ...tidy({ version, rest: b.rest, rows }, new Set(order)), order };
}
/** Two boards with the same one save the same. */
export const savedAs = (b: Board): string => JSON.stringify(payloadOf(b, 0));
/** Two boards with the same one look the same, empty places included. */
export const looksAs = (b: Board): string => JSON.stringify([b.rest, b.rows.map((r) => [r.height, r.blocks.map((x) => [x.width, x.columns, x.cells])]), b.restIds]);

/** The board for the items there are now: unknown ones go, missing ones come at the end of the rest. */
export function fitTo(b: Board, ids: readonly string[], kindOf: KindOf): Board {
  const known = new Set(ids);
  const rows = b.rows.map((r) => ({ ...r, blocks: r.blocks.map((x) => ({ ...x, cells: x.cells.filter((c) => c === null || known.has(c)) })) }));
  const have = new Set(orderOf({ ...b, rows }));
  const restIds = [...b.restIds.filter((i) => known.has(i)), ...ids.filter((i) => !have.has(i))];
  return swept({ ...b, rows, restIds: settledRest(restIds, b.rest, kindOf) });
}

export function spotOf(b: Board, id: string): { row: number; block: number; cell: number } | null {
  for (const [row, r] of b.rows.entries()) for (const [block, x] of r.blocks.entries()) {
    const cell = x.cells.indexOf(id);
    if (cell >= 0) return { row, block, cell };
  }
  return null;
}
export function blockAt(b: Board, k: string): { row: number; block: number } | null {
  for (const [row, r] of b.rows.entries()) {
    const block = r.blocks.findIndex((x) => x.key === k);
    if (block >= 0) return { row, block };
  }
  return null;
}
export const blockBy = (b: Board, k: string): BoardBlock | undefined => blocksOf(b).find((x) => x.key === k);

/** An item alone in its block moves as that block, so its panel stays the same one. */
export function asBlock(b: Board, what: Thing): Thing {
  const s = 'item' in what ? spotOf(b, what.item) : null;
  const home = s && b.rows[s.row].blocks[s.block];
  return home?.cells.length === 1 ? { block: home.key } : what;
}

/** Without blocks and rows that have nothing in them; no more columns than cells, and every row full again. */
function swept(b: Board): Board {
  const rows = b.rows.flatMap((r): BoardRow[] => {
    const blocks = r.blocks.filter((x) => x.cells.length);
    const widths = evenOut(blocks.map((x) => x.width));
    return blocks.length ? [{ ...r, blocks: blocks.map((x, i) => ({ ...x, width: widths[i], columns: Math.min(x.columns, x.cells.length, MAX_COLUMNS) })) }] : [];
  });
  return { ...b, rows };
}

const limit = (b: Board): string | null => {
  if (b.rows.length > MAX_ROWS) return ROWS_FULL;
  if (b.rows.some((r) => r.blocks.length > MAX_BLOCKS)) return ROW_FULL;
  return blocksOf(b).some((x) => x.cells.length > MAX_ITEMS) ? GROUP_FULL : null;
};

export type Tried = { board: Board; why: string | null };
/** The change if it does something and the limits allow it; else the same board, and why when a limit is the reason. */
function settle(was: Board, next: Board): Tried {
  // Limits first: evening out the widths of more blocks than a row can hold has no answer.
  const why = limit({ ...next, rows: next.rows.map((r) => ({ ...r, blocks: r.blocks.filter((x) => x.cells.length) })).filter((r) => r.blocks.length) });
  if (why) return { board: was, why };
  const clean = swept(next);
  return { board: looksAs(clean) === looksAs(was) ? was : clean, why: null };
}

/** The list with `add` put in at `i` (past it, or -1: at the end). */
const insert = <T>(list: readonly T[], i: number, add: T): T[] => (i < 0 ? [...list, add] : [...list.slice(0, i), add, ...list.slice(i)]);

/** Something moved to a place: the one way anything moves, whether dragged, picked in a menu or by key. */
export function attempt(b: Board, what: Thing, to: Place, kindOf: KindOf): Tried {
  const moving = to.to === 'row' || to.to === 'block' ? asBlock(b, what) : what;
  if ('row' in moving) return moveRow(b, moving.row, to, kindOf);
  return 'block' in moving ? moveBlock(b, moving.block, to, kindOf) : moveItem(b, moving.item, to, kindOf);
}
export const move = (b: Board, what: Thing, to: Place, kindOf: KindOf): Board => attempt(b, what, to, kindOf).board;

const toRest = (b: Board, ids: string[], to: Extract<Place, { to: 'rest' | 'out' }>, kindOf: KindOf) =>
  putInRest(b.restIds, ids, to.to === 'out' ? 'front' : to.before === null ? 'end' : { id: to.before }, b.rest, kindOf);

function moveRow(b: Board, k: string, to: Place, kindOf: KindOf): Tried {
  const r = b.rows.find((x) => x.key === k);
  if (!r) return { board: b, why: null };
  const others = b.rows.filter((x) => x !== r);
  if (to.to === 'row' && to.before !== k) return settle(b, { ...b, rows: insert(others, others.findIndex((x) => x.key === to.before), r) });
  if (to.to === 'rest' || to.to === 'out') return settle(b, { ...b, rows: others, restIds: toRest(b, r.blocks.flatMap((x) => idsIn(x.cells)), to, kindOf) });
  return { board: b, why: null };
}

function moveBlock(b: Board, k: string, to: Place, kindOf: KindOf): Tried {
  const s = blockAt(b, k);
  if (!s) return { board: b, why: null };
  const home = b.rows[s.row];
  const block = home.blocks[s.block];
  // An empty shell stays where it was, so the places in `to` still count; `settle` sweeps it out.
  const rows = b.rows.map((r) => (r === home ? { ...r, blocks: r.blocks.map((x) => (x === block ? { ...x, cells: [] } : x)) } : r));
  if (to.to === 'row') {
    const alone = home.blocks.length === 1;
    const own: BoardRow = { key: alone ? home.key : key('r'), height: alone ? home.height : 'MEDIUM', blocks: [{ ...block, width: 100 }] };
    return settle(b, { ...b, rows: insert(rows, rows.findIndex((r) => r.key === to.before), own) });
  }
  if (to.to === 'block') return settle(b, { ...b, rows: putBlock(rows, to, block, home.key === to.row ? block.width : null) });
  if (to.to === 'rest' || to.to === 'out') return settle(b, { ...b, rows, restIds: toRest(b, idsIn(block.cells), to, kindOf) });
  return { board: b, why: null };
}

/** A block put into a row; with no width of its own it takes an equal share. */
const putBlock = (rows: BoardRow[], to: Extract<Place, { to: 'block' }>, block: BoardBlock, width: number | null): BoardRow[] =>
  rows.map((r) => (r.key !== to.row ? r : {
    ...r,
    blocks: insert(r.blocks, r.blocks.findIndex((x) => x.key === to.before), { ...block, width: width ?? 100 / Math.max(1, r.blocks.filter((x) => x.cells.length).length) }),
  }));

function moveItem(b: Board, id: string, to: Place, kindOf: KindOf): Tried {
  const none: Tried = { board: b, why: null };
  if (!spotOf(b, id) && !b.restIds.includes(id)) return none;
  // The item is gone from where it was; an emptied block stays as a shell for the places in `to`.
  const rows = b.rows.map((r) => ({ ...r, blocks: r.blocks.map((x) => (x.cells.includes(id) ? { ...x, cells: x.cells.filter((c) => c !== id) } : x)) }));
  const next = { ...b, rows, restIds: b.restIds.filter((i) => i !== id) };
  const own = (width: number): BoardBlock => ({ key: key('b'), width, columns: 1, cells: [id] });
  if (to.to === 'row') return settle(b, { ...next, rows: insert(rows, rows.findIndex((r) => r.key === to.before), { key: key('r'), height: 'MEDIUM', blocks: [own(100)] }) });
  if (to.to === 'block') return settle(b, { ...next, rows: putBlock(rows, to, own(0), null) });
  if (to.to === 'rest' || to.to === 'out') return settle(b, { ...next, restIds: toRest(b, [id], to, kindOf) });

  const goal = blockBy(b, to.block);
  if (!goal) return none;
  const edit = (fn: (x: BoardBlock) => BoardBlock) => settle(b, { ...next, rows: rows.map((r) => ({ ...r, blocks: r.blocks.map((x) => (x.key === to.block ? fn(x) : x)) })) });
  if (to.to === 'pair') {
    if (goal.cells.length !== 1 || goal.cells[0] === null || goal.cells[0] === id) return none;
    return edit((x) => ({ ...x, columns: x.width >= 40 ? 2 : 1, cells: [...x.cells, id] }));
  }
  // `at` counts the group with the item still in it.
  const was = goal.cells.indexOf(id);
  const at = Math.max(0, Math.min(to.at, goal.cells.length)) - (was >= 0 && was < to.at ? 1 : 0);
  if (to.to === 'slot') return goal.cells[to.at] === null ? edit((x) => ({ ...x, cells: x.cells.map((c, i) => (i === at ? id : c)) })) : none;
  return goal.cells.length > 1 ? edit((x) => ({ ...x, cells: insert(x.cells, at, id), columns: goal.columns })) : none;
}

const changed = (b: Board, next: Board): Board => settle(b, next).board;
const editRow = (b: Board, k: string, fn: (r: BoardRow) => BoardRow) => changed(b, { ...b, rows: b.rows.map((r) => (r.key === k ? fn(r) : r)) });
const editBlock = (b: Board, k: string, fn: (x: BoardBlock) => BoardBlock) => changed(b, { ...b, rows: b.rows.map((r) => ({ ...r, blocks: r.blocks.map((x) => (x.key === k ? fn(x) : x)) })) });

export const setHeight = (b: Board, row: string, height: Height) => editRow(b, row, (r) => ({ ...r, height }));
export const setColumns = (b: Board, block: string, n: number) => editBlock(b, block, (x) => ({ ...x, columns: Math.max(1, Math.min(MAX_COLUMNS, Math.round(n) || 1)) }));
export const equalWidths = (b: Board, row: string) => editRow(b, row, (r) => ({ ...r, blocks: r.blocks.map((x) => ({ ...x, width: 1 })) }));
export const removeSlot = (b: Board, block: string, cell: number) => editBlock(b, block, (x) => ({ ...x, cells: x.cells.filter((c, i) => i !== cell || c !== null) }));
export const setRest = (b: Board, rest: Rest, kindOf: KindOf) => changed(b, { ...b, rest, restIds: settledRest(b.restIds, rest, kindOf) });
export const setRestOrder = (b: Board, restIds: string[]) => changed(b, { ...b, restIds });

/** What the divider after block `i` can move between: the left block's least and most. */
export function room(r: BoardRow, i: number): { now: number; min: number; max: number } {
  const both = r.blocks[i].width + r.blocks[i + 1].width;
  return { now: r.blocks[i].width, min: MIN_WIDTH, max: both - MIN_WIDTH };
}
/** The divider after block `i` moved, in steps of `step`: the left block gets `width`, its neighbour what is left. */
export function resize(b: Board, row: string, i: number, width: number, step = 1): Board {
  return editRow(b, row, (r) => {
    if (!r.blocks[i + 1] || !Number.isFinite(width)) return r;
    const { min, max } = room(r, i);
    const left = Math.max(min, Math.min(max, Math.round(width / step) * step));
    return { ...r, blocks: r.blocks.map((x, n) => (n === i ? { ...x, width: left } : n === i + 1 ? { ...x, width: min + max - left } : x)) };
  });
}
/** The two blocks beside a divider made the same. */
export function evenPair(b: Board, row: string, i: number): Board {
  const r = b.rows.find((x) => x.key === row);
  return r?.blocks[i + 1] ? resize(b, row, i, (r.blocks[i].width + r.blocks[i + 1].width) / 2) : b;
}
/** A block made wider or narrower without the divider (phones): its neighbour on the right gives or takes, or the one on the left. */
export function nudge(b: Board, block: string, by: number): Board {
  const s = blockAt(b, block);
  if (!s) return b;
  const r = b.rows[s.row];
  if (s.block < r.blocks.length - 1) return resize(b, r.key, s.block, r.blocks[s.block].width + by);
  return s.block > 0 ? resize(b, r.key, s.block - 1, r.blocks[s.block - 1].width - by) : b;
}

/** A group taken apart: side by side in its row when there is room, else in rows of their own right under it. */
export function split(b: Board, block: string): Tried {
  const s = blockAt(b, block);
  const g = s && b.rows[s.row].blocks[s.block];
  if (!g || g.cells.length < 2) return { board: b, why: null };
  const home = b.rows[s.row];
  const parts = g.cells.map((c): BoardBlock => ({ key: key('b'), width: g.width / g.cells.length, columns: 1, cells: [c] }));
  if (home.blocks.length - 1 + parts.length <= MAX_BLOCKS) {
    return settle(b, { ...b, rows: b.rows.map((r) => (r === home ? { ...r, blocks: r.blocks.flatMap((x) => (x === g ? parts : [x])) } : r)) });
  }
  const own: BoardRow[] = [];
  for (let i = 0; i < parts.length; i += MAX_BLOCKS) own.push({ key: key('r'), height: home.height, blocks: parts.slice(i, i + MAX_BLOCKS).map((p) => ({ ...p, width: 1 })) });
  return settle(b, { ...b, rows: b.rows.flatMap((r) => (r === home ? [{ ...r, blocks: r.blocks.filter((x) => x !== g) }, ...own] : [r])) });
}

/** The ready patterns of the Add menu: empty places at the widths shown. */
export type Pattern = { id: string; label: string; height: Height; blocks: readonly { width: number; cells: number; columns: number }[] };
const one = (width: number) => ({ width, cells: 1, columns: 1 });
const four = (width: number) => ({ width, cells: 4, columns: 2 });
export const PATTERNS: readonly Pattern[] = [
  { id: 'wide', label: 'One wide item', height: 'LARGE', blocks: [one(100)] },
  { id: 'half', label: 'Two, 50 / 50', height: 'MEDIUM', blocks: [one(50), one(50)] },
  { id: 'seventy', label: 'Two, 70 / 30', height: 'MEDIUM', blocks: [one(70), one(30)] },
  { id: 'large', label: 'Large and 2 by 2', height: 'LARGE', blocks: [one(60), four(40)] },
  { id: 'square', label: '2 by 2 group', height: 'LARGE', blocks: [four(100)] },
  { id: 'four', label: 'Row of four', height: 'SMALL', blocks: [one(25), one(25), one(25), one(25)] },
];
export function addPattern(b: Board, p: Pattern): Board {
  const row: BoardRow = { key: key('r'), height: p.height, blocks: p.blocks.map((x) => ({ key: key('b'), width: x.width, columns: x.columns, cells: Array<Cell>(x.cells).fill(null) })) };
  return changed(b, { ...b, rows: [...b.rows, row] });
}
