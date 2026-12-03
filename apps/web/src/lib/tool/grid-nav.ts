// Keyboard movement in a grid of tiles that wraps (the set editor's emotes). The grid is one tab
// stop; the arrows move by the grid's real columns, which the page measures from the tiles'
// positions (the number changes with the window). Pure, so it is tested.

export type NavKey = 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown' | 'Home' | 'End';

const KEYS: readonly string[] = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'];
export const isNavKey = (key: string): key is NavKey => KEYS.includes(key);

/** How many tiles share the first row, from the tiles' top edges in order (at least 1). */
export function columnsFrom(tops: readonly number[], tolerance = 2): number {
  if (tops.length === 0) return 1;
  let n = 0;
  for (const t of tops) {
    if (Math.abs(t - tops[0]) > tolerance) break;
    n += 1;
  }
  return Math.max(1, n);
}

/**
 * The tile a key moves to from `index` in a grid of `count` tiles in `cols` columns. Left and
 * Right walk the reading order (and stop at the ends); Up and Down keep the column and stop at
 * the first and last row, except that Down from the row above a short last row lands on its last
 * tile; Home and End are the first and last tile.
 */
export function nextIndex(key: NavKey, index: number, count: number, cols: number): number {
  if (count <= 0) return -1;
  const last = count - 1;
  const at = Math.min(Math.max(index, 0), last);
  const c = Math.max(1, cols);
  switch (key) {
    case 'ArrowLeft':
      return Math.max(0, at - 1);
    case 'ArrowRight':
      return Math.min(last, at + 1);
    case 'ArrowUp':
      return at - c >= 0 ? at - c : at;
    case 'ArrowDown':
      if (at + c <= last) return at + c;
      return Math.floor(at / c) < Math.floor(last / c) ? last : at;
    case 'Home':
      return 0;
    case 'End':
      return last;
  }
}

/** Where the one tab stop goes after the list changed: the same place, kept inside it. */
export const clampIndex = (index: number, count: number): number => (count <= 0 ? 0 : Math.min(Math.max(index, 0), count - 1));
