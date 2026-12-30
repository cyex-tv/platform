import { tick } from 'svelte';
import { stillNow } from '$lib/media.svelte';
import { parseCount } from '$lib/shop/shop';

export type Kind = 'days' | 'cosmetics' | 'item' | 'events';
export const KINDS: { kind: Kind; label: string; icon: 'calendar' | 'palette' | 'shopping-bag' | 'ticket' }[] = [
  { kind: 'days', label: 'Subscription days', icon: 'calendar' },
  { kind: 'cosmetics', label: 'Badges and paints', icon: 'palette' },
  { kind: 'item', label: 'Shop item', icon: 'shopping-bag' },
  { kind: 'events', label: 'Event sets', icon: 'ticket' },
];

export const num = parseCount;
export const opt = (s: string) => (s.trim() ? num(s) : null);

/** Whether the form makes one code: an own code, or one generated. */
export const isSingle = (own: boolean, amount: string) => own || num(amount) === 1;

export const fold = () => ({ duration: stillNow() ? 0 : 200 });

/** A tick box that reveals a field: focuses the field once it shows. */
export async function reveal(e: Event, id: string) {
  if (!(e.currentTarget as HTMLInputElement).checked) return;
  await tick();
  document.getElementById(id)?.focus();
}
