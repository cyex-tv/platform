// A view-only sort for a set's emotes (the public set page and the set editor): it changes what
// is drawn, never the set's saved order. The choice is kept per device.
export type SetSort = 'default' | 'name' | 'newest' | 'oldest';

export const SET_SORTS: { value: SetSort; label: string }[] = [
  { value: 'default', label: 'Default order' },
  { value: 'name', label: 'Name, A-Z' },
  { value: 'newest', label: 'Newest added' },
  { value: 'oldest', label: 'Oldest added' },
];

export const SORT_KEY = 'cyex.sets.sort';

type Member = { name: string; addedAt?: string | null };

const time = (m: Member) => {
  const t = m.addedAt ? Date.parse(m.addedAt) : NaN;
  return Number.isNaN(t) ? 0 : t;
};

/** The members in the chosen order (a new list; ties and the default keep their loaded order). */
export function sortMembers<T extends Member>(items: readonly T[], by: SetSort): T[] {
  if (by === 'default') return [...items];
  const out = [...items];
  if (by === 'name') return out.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }));
  return out.sort((a, b) => (by === 'newest' ? time(b) - time(a) : time(a) - time(b)));
}

/** The sort that applies to a list loaded in pages: the chosen one once every member is loaded, else the loaded order. */
export function sortWhenLoaded(by: SetSort, loaded: number, total: number): SetSort {
  return loaded >= total ? by : 'default';
}

function isSort(v: unknown): v is SetSort {
  return SET_SORTS.some((s) => s.value === v);
}

/** The remembered choice, or 'default' (nothing stored, or storage is off). */
export function loadSort(): SetSort {
  try {
    const v = localStorage.getItem(SORT_KEY);
    return isSort(v) ? v : 'default';
  } catch {
    return 'default';
  }
}

export function saveSort(by: SetSort) {
  try {
    if (by === 'default') localStorage.removeItem(SORT_KEY);
    else localStorage.setItem(SORT_KEY, by);
  } catch {
    // Storage off: the choice lasts until the page closes.
  }
}
