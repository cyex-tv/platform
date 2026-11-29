// What a Confirm bubble says, from the `confirm` text callers already pass.

/**
 * The bubble's action and optional note: "Click again to delete" is the action "Delete",
 * "Click again: 3 owners" the note "3 owners" under the button's own label, and a bare
 * "Click again" the button's label.
 */
export function bubbleText(confirm: string, label: string): { action: string; note: string } {
  const text = confirm.trim();
  const to = /^click again to\s+(.+)$/i.exec(text);
  if (to) return { action: to[1][0].toUpperCase() + to[1].slice(1), note: '' };
  const colon = /^click again:\s*(.+)$/i.exec(text);
  if (colon) return { action: label, note: colon[1][0].toUpperCase() + colon[1].slice(1) };
  return { action: !text || /^click again\.?$/i.test(text) ? label : text, note: '' };
}
