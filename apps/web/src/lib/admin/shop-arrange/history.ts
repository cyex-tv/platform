// Undo and redo: the states before this one and the ones undone. A change with the same `tag` as the
// one before it (the next press on the same divider) is one step, not many. Pure.
export type History<T> = { past: readonly T[]; now: T; future: readonly T[]; tag: string | null };
const KEEP = 100;

export const begin = <T>(now: T): History<T> => ({ past: [], now, future: [], tag: null });
export function push<T>(h: History<T>, now: T, tag: string | null = null): History<T> {
  if (now === h.now) return h;
  const same = tag !== null && tag === h.tag && h.past.length > 0;
  return { past: same ? h.past : [...h.past, h.now].slice(-KEEP), now, future: [], tag };
}
export const undo = <T>(h: History<T>): History<T> =>
  h.past.length ? { past: h.past.slice(0, -1), now: h.past.at(-1)!, future: [h.now, ...h.future], tag: null } : h;
export const redo = <T>(h: History<T>): History<T> =>
  h.future.length ? { past: [...h.past, h.now], now: h.future[0], future: h.future.slice(1), tag: null } : h;
/** Every state changed the same way (the items there are changed). */
export const mapped = <T>(h: History<T>, fn: (t: T) => T): History<T> => ({ past: h.past.map(fn), now: fn(h.now), future: h.future.map(fn), tag: null });
