// Clicks on a queue card or row, the way file managers do it: a plain click opens it, Ctrl (⌘) picks
// or unpicks it, Shift picks everything from the last one clicked. Its links, buttons and tick keep their own clicks.

/** `toggle` picks or unpicks one; `range` picks up to it. */
export type Pick = 'toggle' | 'range';

export function cardClick(ev: MouseEvent, id: string, onopen: (id: string) => void, onpick: (id: string, how: Pick) => void) {
  if ((ev.target as HTMLElement).closest('a, button, label, input')) return;
  if (ev.shiftKey) onpick(id, 'range');
  else if (ev.ctrlKey || ev.metaKey) onpick(id, 'toggle');
  else onopen(id);
}

/** Shift+click would mark the text between the two clicks; the click itself still arrives. */
export function noTextRange(ev: MouseEvent) {
  if (ev.shiftKey && !(ev.target as HTMLElement).closest('a, button')) ev.preventDefault();
}
