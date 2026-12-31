// The review queue's keys (/admin/review), for the shortcut sheet. Keep in step with the page's
// `onkeydown` and review/actions.ts.
import type { ShortcutGroup } from '$lib/shell/shortcuts.svelte';

export const REVIEW_KEYS: ShortcutGroup = {
  id: 'review',
  title: 'Review queue',
  items: [
    { keys: ['N', 'J'], label: 'Next upload' },
    { keys: ['K'], label: 'Previous upload' },
    { keys: ['Arrow keys'], label: 'Move between uploads (grid and list)' },
    { keys: ['Enter', 'Space'], label: 'Open upload in the inspector' },
    { keys: ['A'], label: 'Approve public listing (personal use in the personal queue)' },
    { keys: ['B'], label: 'Approve public listing and personal use' },
    { keys: ['D', 'R'], label: 'Deny public listing (personal use in the personal queue), then 1-9 for a ready reason or Enter for none' },
    { keys: ['Delete'], label: 'Delete an upload that breaks the rules' },
    { keys: ['P'], label: 'Approve personal use only' },
    { keys: ['Shift+P'], label: 'Deny personal use' },
    { keys: ['U'], label: 'Undo last verdict (within 5 seconds)' },
    { keys: ['X', 'Mod+Click'], label: 'Select or deselect upload; the verdict keys then decide on all selected' },
    { keys: ['Shift+Click', 'Shift+X', 'Shift+Arrow keys'], label: 'Select every upload up to here' },
    { keys: ['Mod+A'], label: 'Select all uploads on this page (up to 100)' },
    { keys: ['Esc'], label: 'Clear selection' },
  ],
};

export const REVIEW_DETAIL_KEYS: ShortcutGroup = {
  id: 'review-detail',
  title: 'Focus view and inspector',
  items: [
    { keys: ['←', '→'], label: 'Previous or next upload' },
    { keys: ['1-9'], label: 'Deny or delete with that ready reason, at once (reason dialog open)' },
    { keys: ['Mod+Enter'], label: 'Send the reason dialog' },
    { keys: ['Esc'], label: 'Close the inspector' },
  ],
};

/** Typing goes to the field, a menu, a choice group or a popover panel: the queue's keys stay out of it. */
export const TYPING = 'input, textarea, select, [contenteditable], [role="dialog"], [popover], [role="radiogroup"], [role="menu"], [role="menuitem"], [role="listbox"], [role="option"]';

/** The queue's moving keys: N and J next, K previous. Never with a modifier, never while typing. */
export function moveOfKey(key: string, mods: { ctrl?: boolean; meta?: boolean; alt?: boolean; shift?: boolean } = {}): 1 | -1 | null {
  if (mods.ctrl || mods.meta || mods.alt || mods.shift) return null;
  const k = key.toLowerCase();
  return k === 'n' || k === 'j' ? 1 : k === 'k' ? -1 : null;
}

/** The ready reason a digit stands for in the reason dialog (1 is the first), or null. */
export function reasonOfKey(key: string, presets: readonly string[]): string | null {
  if (!/^[1-9]$/.test(key)) return null;
  return presets[Number(key) - 1] ?? null;
}

/** The keys shown under the toolbar, for the queue the reviewer is in. Each is also a button on screen. */
export function keyHints(mode: 'main' | 'personal', resolved: boolean, presets: number): { keys: string; label: string }[] {
  if (resolved) return [{ keys: 'N', label: 'Next' }, { keys: 'K', label: 'Previous' }, { keys: 'Enter', label: 'Open' }];
  const to = Math.min(9, presets);
  return [
    { keys: 'A', label: 'Approve' },
    ...(mode === 'main' ? [{ keys: 'B', label: 'Approve both' }] : []),
    { keys: 'D', label: mode === 'personal' ? 'Deny' : 'Deny listing' },
    ...(to > 0 ? [{ keys: to === 1 ? '1' : `1-${to}`, label: 'Reason' }] : []),
    { keys: 'N', label: 'Next' },
    { keys: 'U', label: 'Undo' },
  ];
}
