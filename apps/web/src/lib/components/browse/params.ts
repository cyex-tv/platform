// The browse page's whole state lives in the URL: q, sort, t (the trending window), kind, zw, wide, personal,
// tag (repeated, one per tag), exact, deleted (staff with emotes.view_deleted: deleted emotes too), select (multi-select on) and page (the page shown). A reload
// or a shared link gives the same view. Every filter is the API's, so the total is always the real
// one. Pure, so it is unit tested. NSFW emotes aren't allowed, so there is no NSFW filter (an old
// `nsfw=1` in a link is ignored and dropped).

import { cleanTag } from '$lib/rules';

export type Sort = 'relevance' | 'trending' | 'top' | 'new';
export type Kind = 'all' | 'animated' | 'still';
/** How far back Trending counts the channels that added an emote. */
export type Window = 'day' | 'week' | 'month';
export type Flag = 'zeroWidth' | 'wide' | 'personal';

// Emotes only: people are found from the header search (an old ?tab=users address reads as this).
export type Browse = {
  q: string;
  sort: Sort;
  /** Only used by the Trending sort; `week` unless the URL says otherwise. */
  window: Window;
  kind: Kind;
  zeroWidth: boolean;
  wide: boolean;
  /** Only emotes approved for personal use (ADR 0039). */
  personal: boolean;
  /** Tags the emotes must all carry (lower case, no #), at most MAX_TAGS. */
  tags: string[];
  /** The emote's name must equal the query (any case), not just contain it. */
  exact: boolean;
  /** Deleted emotes are listed too (staff with `emotes.view_deleted` only; off by default). */
  deleted: boolean;
  /** Multi-select is on. */
  select: boolean;
  /** The page shown (1 to MAX_PAGES; numbered pages, 2026/11/30). */
  page: number;
};

/** Rows of tiles on every page: the last row of a page is always whole. */
export const ROWS = 15;
/** The API's largest search page (`Paged::SearchEmotes`), so the grid shows at most 300 / ROWS columns. */
export const MAX_PER_PAGE = 300;
export const MAX_COLUMNS = MAX_PER_PAGE / ROWS;
/** The columns assumed where the width is not known (the server, before the grid is measured). */
export const DEFAULT_COLUMNS = 8;

/** The grid's smallest column and its gap, as the CSS has them (BrowseGrid): phones differ from the rest. */
export function tileSpec(viewport: number, tileMin = 150): { min: number; gap: number } {
  return viewport < 640 ? { min: 140, gap: 8 } : { min: tileMin, gap: 16 };
}

/** The columns `repeat(auto-fill, minmax(min, 1fr))` makes in `width` px: floor((width + gap) / (min + gap)), at least 1. */
export function columnsFor(width: number, tileMin: number, gap: number): number {
  if (!Number.isFinite(width) || width <= 0) return 1;
  return Math.max(1, Math.floor((width + gap) / (tileMin + gap)));
}

/** Emotes a page holds for `columns` columns: ROWS whole rows, never more than the API's page. */
export function perPageFor(columns: number): number {
  const c = Number.isFinite(columns) ? Math.floor(columns) : 1;
  return Math.min(MAX_COLUMNS, Math.max(1, c)) * ROWS;
}

/** A first guess of the columns from the window alone (page padding, and the rail from 900px), for a load before the grid is measured. */
export function estimateColumns(viewport?: number): number {
  if (!viewport) return DEFAULT_COLUMNS;
  const { min, gap } = tileSpec(viewport);
  const room = viewport - 48 - (viewport >= 900 ? 272 : 0) - (viewport >= 1100 ? 320 : 0);
  return Math.min(MAX_COLUMNS, columnsFor(room, min, gap));
}

/** The page (from 1) of `perPage` emotes that holds the emote at `index` (from 0), to stay at the same emote when the page size changes. */
export function pageHolding(index: number, perPage: number): number {
  return Math.min(MAX_PAGES, Math.floor(Math.max(0, index) / Math.max(1, perPage)) + 1);
}

/** What the grid measured: the load asks for `perPageFor` this many columns. Set in the browser only. */
let measured: number | null = null;
export const gridColumns = {
  get: () => measured,
  set: (n: number | null) => {
    measured = n;
  },
};
/** The deepest numbered page the API serves (`paging::MAX_PAGE`). */
export const MAX_PAGES = 1000;
/** The API looks at ten tags at most. */
export const MAX_TAGS = 10;

export const WINDOWS: { value: Window; label: string; short: string }[] = [
  { value: 'day', label: 'Last day', short: 'Day' },
  { value: 'week', label: 'Last 7 days', short: '7 days' },
  { value: 'month', label: 'Last 30 days', short: '30 days' },
];

/** The API's name for a sort. Relevance only counts with a query. */
export function apiSort(s: Sort): 'RELEVANCE' | 'TRENDING' | 'TOP' | 'NEW' {
  return s === 'new' ? 'NEW' : s === 'top' ? 'TOP' : s === 'trending' ? 'TRENDING' : 'RELEVANCE';
}

export function apiWindow(w: Window): 'DAY' | 'WEEK' | 'MONTH' {
  return w === 'day' ? 'DAY' : w === 'month' ? 'MONTH' : 'WEEK';
}

export function defaultSort(q: string): Sort {
  return q ? 'relevance' : 'top';
}

const SORTS: Sort[] = ['top', 'new', 'trending'];

export function parse(p: URLSearchParams): Browse {
  const q = (p.get('q') ?? '').trim().slice(0, 100);
  const s = p.get('sort') as Sort | null;
  const sort: Sort = s && (SORTS.includes(s) || (s === 'relevance' && q)) ? s : defaultSort(q);
  const k = p.get('kind');
  const t = p.get('t');
  // An old `n=` (pages loaded by Load more) is dropped: such a link opens the first page.
  const n = Number.parseInt(p.get('page') ?? '1', 10);
  return {
    q,
    sort,
    window: t === 'day' || t === 'month' ? t : 'week',
    kind: k === 'animated' || k === 'still' ? k : 'all',
    zeroWidth: p.get('zw') === '1',
    wide: p.get('wide') === '1',
    personal: p.get('personal') === '1',
    tags: cleanTags(p.getAll('tag')),
    exact: p.get('exact') === '1' && !!q,
    deleted: p.get('deleted') === '1',
    select: p.get('select') === '1',
    page: Math.min(MAX_PAGES, Math.max(1, Number.isFinite(n) ? n : 1)),
  };
}

/** The query string for a state; defaults are left out. */
export function toSearch(b: Browse): string {
  const p = new URLSearchParams();
  if (b.q) p.set('q', b.q);
  if (b.sort !== defaultSort(b.q)) p.set('sort', b.sort);
  if (b.sort === 'trending' && b.window !== 'week') p.set('t', b.window);
  if (b.kind !== 'all') p.set('kind', b.kind);
  if (b.zeroWidth) p.set('zw', '1');
  if (b.wide) p.set('wide', '1');
  if (b.personal) p.set('personal', '1');
  for (const t of b.tags) p.append('tag', t);
  if (b.exact && b.q) p.set('exact', '1');
  if (b.deleted) p.set('deleted', '1');
  if (b.select) p.set('select', '1');
  if (b.page > 1) p.set('page', String(b.page));
  const s = p.toString();
  return s ? `?${s}` : '';
}

/** A change to the view (query, sort or filters) starts again at the first page. */
export function change(b: Browse, over: Partial<Browse>): Browse {
  const next = { ...b, ...over, page: over.page ?? 1 };
  if (over.tags) next.tags = cleanTags(over.tags);
  if (next.sort === 'relevance' && !next.q) next.sort = 'top';
  if (!next.q) next.exact = false;
  // Typing a first query switches the default order to relevance (Trending and New stay).
  if (over.q !== undefined && over.sort === undefined) {
    if (!b.q && over.q && b.sort === 'top') next.sort = 'relevance';
    if (b.q && !over.q && b.sort === 'relevance') next.sort = 'top';
  }
  return next;
}

export type Active = { key: 'kind' | Flag | 'exact' | 'deleted' | `tag:${string}`; label: string };

/** The filters that are on, for chips: one per tag, so each can be removed alone. */
export function active(b: Browse): Active[] {
  const out: Active[] = [];
  if (b.kind !== 'all') out.push({ key: 'kind', label: b.kind === 'animated' ? 'Animated' : 'Still' });
  if (b.zeroWidth) out.push({ key: 'zeroWidth', label: 'Zero-width' });
  if (b.wide) out.push({ key: 'wide', label: 'Wide' });
  if (b.personal) out.push({ key: 'personal', label: 'Personal use' });
  for (const t of b.tags) out.push({ key: `tag:${t}`, label: `#${t}` });
  if (b.exact && b.q) out.push({ key: 'exact', label: 'Exact name' });
  if (b.deleted) out.push({ key: 'deleted', label: 'Including deleted' });
  return out;
}

/** The change that turns one active filter off. */
export function without(b: Browse, key: Active['key']): Partial<Browse> {
  if (key.startsWith('tag:')) return { tags: b.tags.filter((t) => t !== key.slice(4)) };
  if (key === 'kind') return { kind: 'all' };
  return { [key]: false } as Partial<Browse>;
}

export const CLEARED: Partial<Browse> = { kind: 'all', zeroWidth: false, wide: false, personal: false, tags: [], exact: false, deleted: false };

/** A tag as the URL keeps it: the one rule uploads, edits and search share (lib/rules). */
export { cleanTag };

/** Tags cleaned, without empties or repeats, MAX_TAGS at most. */
export function cleanTags(tags: readonly string[]): string[] {
  return [...new Set(tags.map(cleanTag).filter(Boolean))].slice(0, MAX_TAGS);
}

/** The variables of the SEARCH query for a state and a page. */
export function apiVars(b: Browse, page: number, perPage: number) {
  const flags = [b.zeroWidth && 'ZERO_WIDTH', b.wide && 'WIDE', b.personal && 'PERSONAL_USE'].filter(Boolean) as ('ZERO_WIDTH' | 'WIDE' | 'PERSONAL_USE')[];
  return {
    query: b.q,
    animated: b.kind === 'animated' ? true : b.kind === 'still' ? false : null,
    sort: apiSort(b.sort),
    window: b.sort === 'trending' ? apiWindow(b.window) : null,
    flags: flags.length ? flags : null,
    tags: b.tags.length ? b.tags : null,
    exact: b.exact && !!b.q ? true : null,
    includeDeleted: b.deleted ? true : null,
    page,
    perPage,
  };
}

/** The columns the table can sort by, and the sort each one stands for (the API has no other). */
export const COLUMN_SORT = { channels: 'top', added: 'new' } as const;
