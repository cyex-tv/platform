// The moves a menu offers and the arrow keys make, for an item, a group or a row: only ones that do
// something, asked of the board itself (`attempt`), so a row at the bottom is never offered a way down. Pure.
import type { IconName } from '$lib/components/Icon.svelte';
import { restShelves, type KindOf } from '../shop-layout';
import { attempt, blockAt, spotOf, type Board, type BoardBlock, type Place, type Thing } from './board';

export type How = 'left' | 'right' | 'up' | 'down' | 'start' | 'end' | 'above' | 'below' | 'share-up' | 'share-down' | 'join-left' | 'join-right' | 'leave' | 'fill' | 'top' | 'out';
export type Move = { how: How; label: string; icon: IconName; what: Thing; to: Place };
type Draft = Move | false | null | undefined;

const mv = (how: How, label: string, icon: IconName, what: Thing, to: Place): Move => ({ how, label, icon, what, to });
const only = (b: Board, list: Draft[], kindOf: KindOf): Move[] => list.filter((m): m is Move => !!m && attempt(b, m.what, m.to, kindOf).board !== b);

const OUT: Place = { to: 'out' };

/** Into the block beside: the group there, a new group with the item there, or the empty place. */
function join(how: 'join-left' | 'join-right', what: Thing, x: BoardBlock | undefined): Draft {
  if (!x) return null;
  const side = how === 'join-left' ? 'left' : 'right';
  const empty = x.cells.indexOf(null);
  if (empty >= 0) return mv(how, `Fill the place on the ${side}`, 'enter', what, { to: 'slot', block: x.key, at: empty });
  if (x.cells.length > 1) return mv(how, `Into the group on the ${side}`, 'enter', what, { to: 'cell', block: x.key, at: how === 'join-left' ? x.cells.length : 0 });
  return mv(how, `Group with the item on the ${side}`, 'grid', what, { to: 'pair', block: x.key });
}

export function rowMoves(b: Board, k: string, kindOf: KindOf): Move[] {
  const i = b.rows.findIndex((r) => r.key === k);
  const what = { row: k };
  return only(b, [
    i > 0 && mv('up', 'Move up', 'arrow-up', what, { to: 'row', before: b.rows[i - 1].key }),
    i >= 0 && i < b.rows.length - 1 && mv('down', 'Move down', 'arrow-down', what, { to: 'row', before: b.rows[i + 2]?.key ?? null }),
  ], kindOf);
}

/** A block as a whole: a group, or an item alone in its place (`item` then also gets the ways into a group). */
export function blockMoves(b: Board, k: string, kindOf: KindOf, item: string | null = null): Move[] {
  const s = blockAt(b, k);
  if (!s) return [];
  const row = b.rows[s.row];
  const up = b.rows[s.row - 1];
  const down = b.rows[s.row + 1];
  const alone = row.blocks.length === 1;
  const what: Thing = item ? { item } : { block: k };
  /** Into a row above or below, at about the same place in it. */
  const into = (r: typeof row): Place => ({ to: 'block', row: r.key, before: r.blocks[s.block]?.key ?? null });
  return only(b, [
    s.block > 0 && mv('left', 'Move left', 'arrow-left', what, { to: 'block', row: row.key, before: row.blocks[s.block - 1].key }),
    !alone && s.block < row.blocks.length - 1 && mv('right', 'Move right', 'arrow-right', what, { to: 'block', row: row.key, before: row.blocks[s.block + 2]?.key ?? null }),
    up && mv('up', 'Move up', 'arrow-up', alone ? { row: row.key } : what, alone ? { to: 'row', before: up.key } : into(up)),
    down && mv('down', 'Move down', 'arrow-down', alone ? { row: row.key } : what, alone ? { to: 'row', before: b.rows[s.row + 2]?.key ?? null } : into(down)),
    up && alone && mv('share-up', 'Beside the row above', 'chevrons-right', what, { to: 'block', row: up.key, before: null }),
    down && alone && mv('share-down', 'Beside the row below', 'chevrons-right', what, { to: 'block', row: down.key, before: null }),
    !alone && mv('above', 'New row above', 'plus', what, { to: 'row', before: row.key }),
    !alone && mv('below', 'New row below', 'plus', what, { to: 'row', before: down?.key ?? null }),
    !!item && join('join-left', what, row.blocks[s.block - 1]),
    !!item && join('join-right', what, row.blocks[s.block + 1]),
    mv('out', 'Take out', 'x', what, OUT),
  ], kindOf);
}

/** `columns`: how many items stand side by side in the rest right now, for the up and down keys there. */
export function itemMoves(b: Board, id: string, kindOf: KindOf, columns = 0): Move[] {
  const s = spotOf(b, id);
  const what = { item: id };
  if (!s) return restMoves(b, id, kindOf, columns);
  const row = b.rows[s.row];
  const g = row.blocks[s.block];
  if (g.cells.length === 1) return blockMoves(b, g.key, kindOf, id);
  const n = g.cells.length;
  const i = s.cell;
  const cell = (at: number): Place => ({ to: 'cell', block: g.key, at });
  return only(b, [
    i > 0 && mv('left', 'Move left', 'arrow-left', what, cell(i - 1)),
    i < n - 1 && mv('right', 'Move right', 'arrow-right', what, cell(i + 2)),
    g.columns > 1 && i - g.columns >= 0 && mv('up', 'Move up', 'arrow-up', what, cell(i - g.columns)),
    g.columns > 1 && i + g.columns < n && mv('down', 'Move down', 'arrow-down', what, cell(i + g.columns + 1)),
    i > 1 && mv('start', 'To the start of the group', 'chevrons-left', what, cell(0)),
    i < n - 2 && mv('end', 'To the end of the group', 'chevrons-right', what, cell(n)),
    mv('leave', 'Out of the group, beside it', 'enter', what, { to: 'block', row: row.key, before: row.blocks[s.block + 1]?.key ?? null }),
    mv('above', 'New row above', 'plus', what, { to: 'row', before: row.key }),
    mv('below', 'New row below', 'plus', what, { to: 'row', before: b.rows[s.row + 1]?.key ?? null }),
    mv('out', 'Take out', 'x', what, OUT),
  ], kindOf);
}

function restMoves(b: Board, id: string, kindOf: KindOf, columns: number): Move[] {
  const what = { item: id };
  const shelf = (b.rest === 'SHELVES' ? restShelves(b.restIds, kindOf).find((x) => x.ids.includes(id))?.ids : b.restIds) ?? [];
  const i = shelf.indexOf(id);
  if (i < 0) return [];
  const to = (at: number): Place => ({ to: 'rest', before: shelf[at] ?? null });
  const last = b.rows.at(-1);
  const gap = b.rows.flatMap((r) => r.blocks).find((x) => x.cells.includes(null));
  return only(b, [
    i > 0 && mv('left', 'Move left', 'arrow-left', what, to(i - 1)),
    i < shelf.length - 1 && mv('right', 'Move right', 'arrow-right', what, to(i + 2)),
    columns > 0 && i - columns >= 0 && mv('up', 'Move up', 'arrow-up', what, to(i - columns)),
    columns > 0 && i + columns < shelf.length && mv('down', 'Move down', 'arrow-down', what, to(i + columns + 1)),
    i > 1 && mv('start', 'To the start', 'chevrons-left', what, to(0)),
    i < shelf.length - 2 && mv('end', 'To the end', 'chevrons-right', what, to(shelf.length)),
    gap && mv('fill', 'Fill the first empty place', 'enter', what, { to: 'slot', block: gap.key, at: gap.cells.indexOf(null) }),
    last && mv('share-up', 'Beside the last row', 'chevrons-right', what, { to: 'block', row: last.key, before: null }),
    last && mv('top', 'New row at the top', 'arrow-up', what, { to: 'row', before: b.rows[0].key }),
    mv('above', last ? 'New row under the others' : 'New row', 'plus', what, { to: 'row', before: null }),
  ], kindOf);
}

const KEYS: Record<string, How> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'start', End: 'end' };
/** The move a key makes, if there is one; null when the key isn't ours. */
export const keyMove = (key: string, moves: readonly Move[]): Move | undefined | null => (key in KEYS ? moves.find((m) => m.how === KEYS[key]) : null);

/** Where something is now, for the line a screen reader hears after a move. */
export function whereText(b: Board, what: Thing, name: string, kindOf: KindOf): string {
  if ('row' in what) return `${name} is row ${b.rows.findIndex((r) => r.key === what.row) + 1} of ${b.rows.length} now.`;
  const own = 'item' in what ? spotOf(b, what.item) : null;
  const s = own ?? ('block' in what ? blockAt(b, what.block) : null);
  if (!s) {
    const ids = 'item' in what ? (b.rest === 'SHELVES' ? restShelves(b.restIds, kindOf).find((x) => x.ids.includes(what.item))?.ids : b.restIds) ?? [] : [];
    return 'item' in what && ids.length ? `${name} is number ${ids.indexOf(what.item) + 1} of ${ids.length} in the rest.` : `${name} is in the rest.`;
  }
  const r = b.rows[s.row];
  const g = r.blocks[s.block];
  const side = r.blocks.length > 1 ? `, ${s.block + 1} of ${r.blocks.length} side by side` : ', on its own';
  const inGroup = own && g.cells.length > 1 ? `, number ${own.cell + 1} of ${g.cells.length} in its group` : '';
  return `${name} is in row ${s.row + 1} of ${b.rows.length}${inGroup || side}.`;
}
