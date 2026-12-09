// Whether a popover panel is open: the app's own (Popover.svelte, a manual popover with the class
// `pop`) or a browser-managed auto popover. Single-key page shortcuts stand down while one is,
// since the keys belong to the panel. The toast stacks are manual popovers without `pop`, so they
// don't count.
export function popoverOpen(doc: Pick<Document, 'querySelectorAll'> = document): boolean {
  try {
    for (const el of doc.querySelectorAll('.pop, [popover]:not([popover="manual"])')) if (el.matches(':popover-open')) return true;
    return false;
  } catch {
    return false;
  }
}
