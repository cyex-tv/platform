// How a staff member works the review queue, remembered per staff member on this device:
//   focus  one upload at a time, big, with its details beside it
//   list   dense rows, inline Approve and Reject, selectable
//   grid   cards with quick actions, selectable
// Stored in localStorage under the account's id; storage that is blocked or full just means the
// default (grid) next time. The sort and origin filters are kept the same way and come back only
// when the address names none.

export type View = 'focus' | 'list' | 'grid';
export const VIEWS: readonly View[] = ['focus', 'list', 'grid'];
export const DEFAULT_VIEW: View = 'grid';

const key = (who: string | null | undefined) => `cyex.review.view${who ? `.${who}` : ''}`;
const isView = (v: unknown): v is View => typeof v === 'string' && (VIEWS as readonly string[]).includes(v);

export function loadView(who: string | null | undefined, store: Pick<Storage, 'getItem'> | null = safeStorage()): View {
  try {
    const v = store?.getItem(key(who));
    return isView(v) ? v : DEFAULT_VIEW;
  } catch {
    return DEFAULT_VIEW;
  }
}

export function saveView(who: string | null | undefined, v: View, store: Pick<Storage, 'setItem'> | null = safeStorage()): void {
  try {
    store?.setItem(key(who), v);
  } catch {
    // Private mode or full storage: the choice holds for this visit only.
  }
}

/** The sort and filters worth keeping between visits (not the tab, search, uploader or page). */
export type QueueFilters = Partial<Record<'sort' | 'order' | 'region' | 'country' | 'script', string>>;
const FILTER_KEYS = ['sort', 'order', 'region', 'country', 'script'] as const;
const SORTS = ['uploaded', 'reviewed', 'uploader', 'name'];
const WORD = /^[A-Za-z_]{1,32}$/;
const filtersKey = (who: string | null | undefined) => `cyex.review.filters${who ? `.${who}` : ''}`;

/** The kept filters among what `read` returns by name, each checked: a stale or odd value is dropped. */
export function keptFilters(read: (key: string) => unknown): QueueFilters {
  const get = (k: string): string | null => {
    const v = read(k);
    return typeof v === 'string' ? v : null;
  };
  const out: QueueFilters = {};
  const sort = get('sort');
  if (sort && SORTS.includes(sort)) out.sort = sort;
  const order = get('order');
  if (order === 'asc' || order === 'desc') out.order = order;
  for (const k of ['region', 'country', 'script'] as const) {
    const v = get(k);
    if (v && WORD.test(v)) out[k] = v;
  }
  return out;
}

/** Whether the address already says how to sort or filter (so what was kept stays out of the way). */
export const hasExplicitFilters = (p: Pick<URLSearchParams, 'has'>): boolean => [...FILTER_KEYS, 'uploader', 'q'].some((k) => p.has(k));

export function loadFilters(who: string | null | undefined, store: Pick<Storage, 'getItem'> | null = safeStorage()): QueueFilters {
  try {
    const raw = store?.getItem(filtersKey(who));
    const saved = raw ? (JSON.parse(raw) as Record<string, unknown> | null) : null;
    return saved ? keptFilters((k) => saved[k]) : {};
  } catch {
    return {};
  }
}

export function saveFilters(who: string | null | undefined, f: QueueFilters, store: Pick<Storage, 'setItem' | 'removeItem'> | null = safeStorage()): void {
  try {
    const kept = keptFilters((k) => (f as Record<string, unknown>)[k]);
    if (Object.keys(kept).length) store?.setItem(filtersKey(who), JSON.stringify(kept));
    else store?.removeItem(filtersKey(who));
  } catch {
    // Private mode or full storage: the choice holds for this visit only.
  }
}

/** What to put in the address on load: the kept filters, none when the address names its own or one doesn't fit this tab. */
export function restoredFilters(p: Pick<URLSearchParams, 'has'>, kept: QueueFilters, resolved: boolean): QueueFilters | null {
  if (hasExplicitFilters(p)) return null;
  const f = { ...kept };
  if (f.sort === 'reviewed' && !resolved) delete f.sort;
  return Object.keys(f).length ? f : null;
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}
