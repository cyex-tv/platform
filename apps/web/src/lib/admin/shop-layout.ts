// The rest of the shop as staff order it (ADR 0119): one list of item IDs that stands on a shelf per
// kind, the kind that comes first being the first shelf, or together in one grid. Kept written out the
// way it is shown, so what is saved is what was seen. Pure; the arranged rows are in shop-arrange/board.
import { moved } from './reorder';
import { shelvesOf } from '$lib/shop/shop';
import type { Rest } from '$lib/shop/layout';

/** What kind of item an ID is: its shelf. */
export type KindOf = (id: string) => string;
export type RestShelf = { kind: string; ids: string[] };
type Item = Parameters<typeof shelvesOf>[0][number] & { id: string };

/** The kind of every item, from the shop's own shelves, so the two never disagree. */
export function kindsOf(items: readonly Item[]): KindOf {
  const kinds = new Map(shelvesOf(items).flatMap((s) => s.items.map((i) => [i.id, s.kind as string] as const)));
  return (id) => kinds.get(id) ?? '';
}

/** The IDs on their shelves, the shelf whose item comes first on top. */
export function restShelves(ids: readonly string[], kindOf: KindOf): RestShelf[] {
  const out: RestShelf[] = [];
  for (const id of ids) {
    const kind = kindOf(id);
    const shelf = out.find((s) => s.kind === kind);
    if (shelf) shelf.ids.push(id);
    else out.push({ kind, ids: [id] });
  }
  return out;
}

/** The list written out the way `rest` shows it. */
export const settledRest = (ids: readonly string[], rest: Rest, kindOf: KindOf): string[] =>
  rest === 'SHELVES' ? restShelves(ids, kindOf).flatMap((s) => s.ids) : [...ids];

/** A whole shelf up or down. */
export const moveShelf = (ids: readonly string[], kindOf: KindOf, from: number, to: number): string[] =>
  moved(restShelves(ids, kindOf), from, to).flatMap((s) => s.ids);

/**
 * Items put into the list: before the one named, at the end (null), or in front. On shelves each goes
 * to its own shelf: an item of another kind named as the place means the front of its own.
 */
export function putInRest(list: readonly string[], ids: readonly string[], before: { id: string } | 'end' | 'front', rest: Rest, kindOf: KindOf): string[] {
  const out = list.filter((i) => !ids.includes(i));
  const kind = rest === 'SHELVES' ? kindOf : () => '';
  for (const s of restShelves(ids, kind)) {
    const named = typeof before === 'object' && kind(before.id) === s.kind ? out.indexOf(before.id) : -1;
    const at = before === 'end' ? -1 : named >= 0 ? named : out.findIndex((i) => kind(i) === s.kind);
    out.splice(at < 0 ? out.length : at, 0, ...s.ids);
  }
  return settledRest(out, rest, kindOf);
}
