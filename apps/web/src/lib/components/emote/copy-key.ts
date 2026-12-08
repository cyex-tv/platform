/** Whether a key press is the emote page's "C" (copy link): a bare C, outside fields and dialogs. */
export function copyKey(e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'repeat' | 'defaultPrevented'>, typing: boolean, dialog: boolean): boolean {
  if (e.key.toLowerCase() !== 'c' || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.repeat || e.defaultPrevented) return false;
  return !typing && !dialog;
}
