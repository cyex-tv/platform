// The Seasonal tab's keys (/admin/review/seasonal), for the shortcut sheet and the hint line. Keep
// in step with the page's `onkeydown`.
import type { ShortcutGroup } from '$lib/shell/shortcuts.svelte';

export const SEASONAL_KEYS: ShortcutGroup = {
  id: 'seasonal-review',
  title: 'Seasonal links',
  items: [
    { keys: ['J', '→'], label: 'Next link' },
    { keys: ['K', '←'], label: 'Previous link' },
    { keys: ['A'], label: 'Approve link (or keep a reported one)' },
    { keys: ['R'], label: 'Reject link (or pull a reported one), then Enter' },
  ],
};

export type Verdict = 'approve' | 'reject' | 'keep' | 'pull';

/** What a key does on the current link: a move, a verdict, or nothing. Never with a modifier. */
export function seasonalKey(key: string, mods: { ctrl?: boolean; meta?: boolean; alt?: boolean; shift?: boolean }, reported: boolean): { move: 1 | -1 } | { verdict: Verdict } | null {
  if (mods.ctrl || mods.meta || mods.alt || mods.shift) return null;
  const k = key.toLowerCase();
  if (k === 'j' || key === 'ArrowRight') return { move: 1 };
  if (k === 'k' || key === 'ArrowLeft') return { move: -1 };
  if (k === 'a') return { verdict: reported ? 'keep' : 'approve' };
  if (k === 'r') return { verdict: reported ? 'pull' : 'reject' };
  return null;
}

/** The hint line under the toolbar. */
export function seasonalHints(reported: boolean, decided: boolean): { keys: string; label: string }[] {
  const move = [{ keys: 'J', label: 'Next' }, { keys: 'K', label: 'Previous' }];
  if (decided) return move;
  return reported ? [{ keys: 'A', label: 'Keep' }, { keys: 'R', label: 'Pull' }, ...move] : [{ keys: 'A', label: 'Approve' }, { keys: 'R', label: 'Reject' }, ...move];
}
