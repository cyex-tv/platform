// How a staff member works the review queue, remembered per staff member on this device:
//   focus  one upload at a time, big, with its details beside it
//   list   dense rows, inline Approve and Reject, selectable
//   grid   cards with quick actions, selectable
// Stored in localStorage under the account's id; storage that is blocked or full just means the
// default (grid) next time.

export type View = 'focus' | 'list' | 'grid';
export const VIEWS: readonly View[] = ['focus', 'list', 'grid'];
export const DEFAULT_VIEW: View = 'grid';

const key = (who: string | null | undefined) => `cyex.review.view${who ? `.${who}` : ''}`;
const isView = (v: unknown): v is View => typeof v === 'string' && (VIEWS as readonly string[]).includes(v);

export function loadView(who: string | null | undefined, store: Pick<Storage, 'getItem'> | null = safeStorage()): View {
  try {
    const v = store?.getItem(key(who));
    return isView(v) ? v : DEFAULT_VIEW;
  } catch {
    return DEFAULT_VIEW;
  }
}

export function saveView(who: string | null | undefined, v: View, store: Pick<Storage, 'setItem'> | null = safeStorage()): void {
  try {
    store?.setItem(key(who), v);
  } catch {
    // Private mode or full storage: the choice holds for this visit only.
  }
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}
