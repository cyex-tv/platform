// Reordering a short list by hand (the rejection reasons): moving one entry, and where a dragged
// row lands for a pointer position. Pure, so it is tested; the page does the pointer events.

/** The list with the entry at `from` moved to `to` (both clamped); the same list when nothing moves. */
export function moved<T>(list: readonly T[], from: number, to: number): T[] {
  const n = list.length;
  if (from < 0 || from >= n) return [...list];
  const at = Math.max(0, Math.min(n - 1, to));
  if (at === from) return [...list];
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(at, 0, item);
  return next;
}

/**
 * The place a dragged row takes for a pointer at `y`: the row whose box holds the pointer, the
 * first above them all and the last below. `rows` are the rows' boxes in order.
 */
export function indexAt(y: number, rows: readonly { top: number; height: number }[]): number {
  if (!rows.length) return -1;
  for (let i = 0; i < rows.length; i++) if (y < rows[i].top + rows[i].height) return i;
  return rows.length - 1;
}

/** Where a menu's move goes: one up or down, or to an end. Null when it is already there. */
export function target(at: number, n: number, how: 'up' | 'down' | 'top' | 'bottom'): number | null {
  const to = how === 'up' ? at - 1 : how === 'down' ? at + 1 : how === 'top' ? 0 : n - 1;
  return to < 0 || to >= n || to === at ? null : to;
}

/** What a screen reader hears after a move. */
export function movedNote(what: string, to: number, n: number): string {
  return `${what} moved to ${to + 1} of ${n}.`;
}
