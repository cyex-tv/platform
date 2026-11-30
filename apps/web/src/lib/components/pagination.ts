// Numbered pages for the emote grids (2026/11/30): the first and last page, a few around the
// current one, and a gap where pages are left out. Pure, so it is unit tested.

export type PageItem = number | 'gap';

/** A creator's uploads: 50 emotes a page (the main emote grid has 100, browse/params). */
export const UPLOADS_PER_PAGE = 50;

/** How many pages `total` items fill at `perPage` (at least 1). */
export const pageCount = (total: number, perPage: number) => Math.max(1, Math.ceil(Math.max(0, total) / Math.max(1, perPage)));

/** A page number from the address (`?page=`), clamped to 1 to `last`; anything unreadable is 1. */
export function readPage(raw: string | null | undefined, last = Number.POSITIVE_INFINITY): number {
  const n = Number.parseInt(raw ?? '', 10);
  if (!Number.isFinite(n) || n < 1) return 1;
  return Math.min(n, Math.max(1, last));
}

/**
 * The page buttons: 1, the pages `around` either side of `current`, and `last`, with a gap for
 * each run left out. A gap of a single page shows that page instead (a gap saves nothing then).
 */
export function pageItems(current: number, last: number, around = 1): PageItem[] {
  if (last <= 1) return [1];
  // Few enough pages to show them all in the room the gaps would take.
  if (last <= 2 * around + 5) return Array.from({ length: last }, (_, i) => i + 1);
  const c = Math.min(Math.max(1, current), last);
  const want = new Set<number>([1, last]);
  for (let p = c - around; p <= c + around; p++) if (p >= 1 && p <= last) want.add(p);
  const sorted = [...want].sort((a, b) => a - b);
  const out: PageItem[] = [];
  for (const p of sorted) {
    const prev = out.at(-1);
    if (typeof prev === 'number' && p - prev === 2) out.push(prev + 1);
    else if (typeof prev === 'number' && p - prev > 2) out.push('gap');
    out.push(p);
  }
  return out;
}

/** "1–100 of 1.234": the rows a page shows. */
export function rowsShown(page: number, perPage: number, total: number): [number, number] {
  if (total <= 0) return [0, 0];
  const from = (page - 1) * perPage + 1;
  return [Math.min(from, total), Math.min(page * perPage, total)];
}
