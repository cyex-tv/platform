// Staff forms send only what was changed in them, so a colleague's change to anything else stays.
// What can only be sent whole (a list of permissions, a campaign) is read again first: if someone
// else changed it since the form was opened, nothing is sent.

type Fields = Record<string, unknown>;

/** Lists count as the same in any order. */
const same = (a: unknown, b: unknown): boolean =>
  Array.isArray(a) && Array.isArray(b) ? a.length === b.length && JSON.stringify([...a].sort()) === JSON.stringify([...b].sort()) : (a ?? null) === (b ?? null);

/** The fields of `after` that say something else than in `before`. */
export function onlyChanged<T extends Fields>(before: T, after: T): Partial<T> {
  return Object.fromEntries(Object.entries(after).filter(([k, v]) => !same(before[k], v))) as Partial<T>;
}

/**
 * Which of `keys` someone else changed: they read differently now than when the form was opened. What
 * reads as `wanted`, which the form is about to send, isn't counted: an own save whose answer was lost.
 */
export function changedSince<T extends Fields>(opened: T, now: T, keys: readonly (keyof T)[], wanted: Partial<T> = {}): (keyof T)[] {
  return keys.filter((k) => !same(opened[k], now[k]) && !(k in wanted && same(wanted[k], now[k])));
}
