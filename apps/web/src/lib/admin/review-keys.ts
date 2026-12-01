// The review queue's keys (/admin/review), for the shortcut sheet. Keep in step with the page's
// `onkeydown` and review/actions.ts.
import type { ShortcutGroup } from '$lib/shell/shortcuts.svelte';

export const REVIEW_KEYS: ShortcutGroup = {
  id: 'review',
  title: 'Review queue',
  items: [
    { keys: ['J', 'K'], label: 'Next or previous upload' },
    { keys: ['Arrow keys'], label: 'Move between uploads (grid and list)' },
    { keys: ['Enter', 'Space'], label: 'Open upload in the inspector' },
    { keys: ['A'], label: 'Approve public listing (personal use in the personal queue)' },
    { keys: ['B'], label: 'Approve public listing and personal use' },
    { keys: ['R'], label: 'Reject upload, reason optional' },
    { keys: ['P'], label: 'Approve personal use only' },
    { keys: ['D'], label: 'Deny public listing (personal use in the personal queue)' },
    { keys: ['N'], label: 'Deny personal use' },
    { keys: ['U'], label: 'Undo last verdict while its toast is visible' },
    { keys: ['X'], label: 'Select or deselect upload for bulk action' },
    { keys: ['Shift+X', 'Shift+Click'], label: 'Select or deselect range from last selected upload' },
    { keys: ['Mod+A'], label: 'Select all uploads on this page (up to 100)' },
    { keys: ['Esc'], label: 'Clear selection' },
  ],
};

export const REVIEW_DETAIL_KEYS: ShortcutGroup = {
  id: 'review-detail',
  title: 'Focus view and inspector',
  items: [
    { keys: ['←', '→'], label: 'Previous or next upload' },
    { keys: ['1-9'], label: 'Pick a ready reason in the reject dialog' },
    { keys: ['Mod+Enter'], label: 'Send the reject dialog' },
    { keys: ['Esc'], label: 'Close the inspector' },
  ],
};
