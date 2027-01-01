// The shop as staff arrange it (ADR 0118): one list of items, whose first is the large one on top
// and whose rest stand on a shelf per kind, the kind that comes first being the first shelf. Every
// move gives a new list with the shelves written out one after the other, so what is saved is what
// was seen. Pure, so it is tested; the page does the pointer and the keys.
import { moved } from './reorder';
import { itemState, shelvesOf, type Shelf, type ShopKind } from '$lib/shop/shop';

type Item = Parameters<typeof itemState>[0] & { id: string; badges: readonly unknown[]; paints: readonly unknown[]; subscriptionDays?: number | null };
export type Layout<T> = { lead: T | null; shelves: Shelf<T>[] };

export const layoutOf = <T extends Item>(list: readonly T[]): Layout<T> => ({ lead: list[0] ?? null, shelves: shelvesOf(list.slice(1)) });
const flat = <T>(l: Layout<T>): T[] => [...(l.lead ? [l.lead] : []), ...l.shelves.flatMap((s) => s.items)];
/** The list written out shelf by shelf: the order the page shows. */
export const settledOrder = <T extends Item>(list: readonly T[]): T[] => flat(layoutOf(list));

/** An item to another place on its own shelf. */
export function moveOnShelf<T extends Item>(list: readonly T[], kind: ShopKind, from: number, to: number): T[] {
  const l = layoutOf(list);
  return flat({ ...l, shelves: l.shelves.map((s) => (s.kind === kind ? { ...s, items: moved(s.items, from, to) } : s)) });
}

/** A whole shelf up or down. */
export function moveShelf<T extends Item>(list: readonly T[], from: number, to: number): T[] {
  const l = layoutOf(list);
  return flat({ ...l, shelves: moved(l.shelves, from, to) });
}

/** An item to the large place on top; the one that had it goes to the front of its own shelf (a shelf of its own comes first). */
export function putOnTop<T extends Item>(list: readonly T[], id: string): T[] {
  const l = layoutOf(list);
  const item = list.find((i) => i.id === id);
  if (!item || !l.lead || item === l.lead) return flat(l);
  const back = shelvesOf([l.lead])[0];
  const rest = l.shelves.map((s) => ({ ...s, items: s.items.filter((i) => i.id !== id) }));
  const home = rest.find((s) => s.kind === back.kind);
  if (home) home.items.unshift(l.lead);
  else rest.unshift(back);
  return flat({ lead: item, shelves: rest.filter((s) => s.items.length) });
}

/** What visitors see on top now: the first item on sale, and the three after it they can put there. */
export function onTop<T extends Item>(list: readonly T[], now = Date.now()): { lead: string | null; next: string[] } {
  const live = list.filter((i) => itemState(i, now) === 'on_sale' || itemState(i, now) === 'sold_out').slice(0, 4);
  return { lead: live[0]?.id ?? null, next: live.slice(1).map((i) => i.id) };
}

/** The place under the pointer: the box that holds it, or -1 between them. */
export const boxAt = (x: number, y: number, boxes: readonly { left: number; top: number; width: number; height: number }[]): number =>
  boxes.findIndex((b) => x >= b.left && x < b.left + b.width && y >= b.top && y < b.top + b.height);
