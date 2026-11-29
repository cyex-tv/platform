// The review queue's keys (/admin/review and its detail dialog, ReviewDetail), for the shortcut
// sheet. Keep in step with the page's `onkeydown` and ReviewDetail's.
import type { ShortcutGroup } from '$lib/shell/shortcuts.svelte';

export const REVIEW_KEYS: ShortcutGroup = {
  id: 'review',
  title: 'Review queue',
  items: [
    { keys: ['Arrow keys'], label: 'Move between uploads' },
    { keys: ['Enter', 'Space'], label: 'Open upload' },
    { keys: ['A'], label: 'Approve public listing and personal use (personal use only in the personal queue)' },
    { keys: ['L'], label: 'Approve public listing only' },
    { keys: ['P'], label: 'Approve personal use only' },
    { keys: ['D'], label: 'Deny public listing with a reason (personal use in the personal queue)' },
    { keys: ['N'], label: 'Deny personal use with a reason' },
    { keys: ['R'], label: 'Reject upload with a reason' },
    { keys: ['S'], label: 'Skip to next upload without a verdict' },
    { keys: ['X'], label: 'Select or deselect upload for bulk action' },
    { keys: ['Shift+X', 'Shift+Click'], label: 'Select or deselect range from last selected upload' },
    { keys: ['Mod+A'], label: 'Select all uploads on this page (up to 100)' },
    { keys: ['Z'], label: 'Undo last approval while the toast is visible' },
    { keys: ['Esc'], label: 'Clear selection' },
  ],
};

export const REVIEW_DETAIL_KEYS: ShortcutGroup = {
  id: 'review-detail',
  title: 'Upload detail',
  items: [
    { keys: ['←', '→'], label: 'Previous or next upload' },
    { keys: ['A', 'L', 'P'], label: 'Approve both, public listing only, or personal use only' },
    { keys: ['D', 'N', 'R'], label: 'Deny public listing, deny personal use, or reject' },
    { keys: ['S'], label: 'Skip to next upload without a verdict' },
    { keys: ['Esc'], label: 'Back to queue' },
  ],
};
