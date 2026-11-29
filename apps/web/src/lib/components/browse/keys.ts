// The emote grid's keys (BrowseGrid, TileMenu, the /search page's Select mode), for the shortcut sheet.
// Keep in step with the handlers: BrowseGrid `onkeydowncapture` and `oncontextmenu`, the page's `onkeydown`.
import type { ShortcutGroup } from '$lib/shell/shortcuts.svelte';
import { CAP } from './selection';

export const BROWSE_KEYS: ShortcutGroup = {
  id: 'browse',
  title: 'Emotes',
  items: [
    { keys: ['Tab'], label: 'Move between emotes' },
    { keys: ['Shift+F10', 'Menu'], label: 'Open the focused emote’s menu' },
    { keys: ['↓', '↑'], label: 'Move through an open menu' },
    { keys: ['→', '←'], label: 'Open or close the “Add to…” submenu' },
  ],
};

export const SELECT_KEYS: ShortcutGroup = {
  id: 'select',
  title: 'Select mode',
  items: [
    { keys: ['Space'], label: 'Select or deselect the focused emote' },
    { keys: ['Shift+Space'], label: 'Select or deselect a range from the last selected emote' },
    { keys: ['Mod+A'], label: `Select every emote shown, up to ${CAP}` },
    { keys: ['Esc'], label: 'Clear selection, then exit Select mode' },
  ],
};
