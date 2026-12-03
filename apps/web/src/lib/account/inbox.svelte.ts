// Your notifications, shared by the bell in the header, the phone menu and your profile's Notifications tab:
// how many are unread (cheap, asked often) and the list itself (latest 100, asked when opened).
// Reads and marks go through the API; a failed mark leaves things as they were.
import { gql } from '$lib/api';
import { MARK_READ, MY_NOTIFICATIONS, UNREAD_COUNT } from '$lib/queries';
import { session } from '$lib/tool/session.svelte';
import { loadPictures, type NotePictures } from './note-pictures';

export type Note = { id: string; kind: string; payload: string; createdAt: string; read: boolean };

export const inbox = $state<{ count: number; known: boolean; items: Note[] | null; loading: boolean; error: string | null; marking: boolean; pictures: NotePictures }>({
  /** What the rows show instead of their icon (emote pictures, avatars), looked up after the list. */
  pictures: { emotes: {}, people: {} },
  count: 0,
  /** The count came from the API at least once (until then 0 means "not asked yet"). */
  known: false,
  items: null,
  loading: false,
  error: null,
  /** "Mark all read" is on its way: the button waits, a second press sends nothing. */
  marking: false,
});

/** The unread count. A failure keeps the number it had: a bell must never complain. */
export async function refreshCount(): Promise<void> {
  try {
    inbox.count = (await gql(UNREAD_COUNT, {})).unreadNotificationCount;
    inbox.known = true;
  } catch {
    /* keep the last number */
  }
}

let flight: Promise<void> | null = null;
let loadedAt = 0;
/** The list holds this many at most; a full one may be only the latest of a longer inbox. */
const LIST_CAP = 100;
/** How long a loaded list counts as fresh for `prefetchInbox`. */
const FRESH = 15_000;

/** The list, newest first. The old list stays on screen while it loads again. One request at a time: a second call joins the first. */
export function loadInbox(): Promise<void> {
  if (flight) return flight;
  inbox.loading = true;
  inbox.error = null;
  flight = (async () => {
    try {
      const list = (await gql(MY_NOTIFICATIONS, {})).myNotifications;
      inbox.items = list;
      loadedAt = Date.now();
      void loadPictures(list, inbox.pictures).then((p) => (inbox.pictures = p));
      if (list.length < LIST_CAP) {
        // The whole inbox is here, so the list is the exact count.
        inbox.count = list.filter((n) => !n.read).length;
        inbox.known = true;
      } else {
        // Only the latest are here: the API's count covers the rest (the bell said 97 with 199 unread).
        await refreshCount();
      }
    } catch (e) {
      inbox.error = e instanceof Error ? e.message : 'Couldn’t load notifications.';
    } finally {
      inbox.loading = false;
      flight = null;
    }
  })();
  return flight;
}

/**
 * Loads the list ahead of the panel opening (the bell calls it on hover, focus and press), so the
 * panel usually opens with its rows already there. Nothing is asked while a list this fresh is held.
 */
export function prefetchInbox(): void {
  if (inbox.items && Date.now() - loadedAt < FRESH) return;
  void loadInbox();
}

/** Marks some (up to 100) or all of them read; true when it worked. */
export async function markRead(ids?: string[]): Promise<boolean> {
  if (!ids) {
    if (inbox.marking) return false;
    inbox.marking = true;
  }
  try {
    await gql(MARK_READ, { ids: ids ?? null });
  } catch {
    return false;
  } finally {
    if (!ids) inbox.marking = false;
  }
  if (inbox.items) {
    const set = ids ? new Set(ids) : null;
    const now = inbox.items.filter((n) => !n.read && (!set || set.has(n.id))).length;
    inbox.items = inbox.items.map((n) => (!set || set.has(n.id) ? { ...n, read: true } : n));
    // Take off what this marked rather than recount the list, which may hold only the latest.
    inbox.count = set ? Math.max(0, inbox.count - now) : 0;
  } else {
    await refreshCount();
  }
  return true;
}

/** Keeps the count fresh while signed in: now, every minute, and when the tab comes back. */
export function watchInbox(): () => void {
  void refreshCount();
  const tick = () => {
    if (document.visibilityState === 'visible' && session.me) void refreshCount();
  };
  const timer = setInterval(tick, 60_000);
  document.addEventListener('visibilitychange', tick);
  return () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', tick);
  };
}

/** Forgets everything (signing out or deleting the account). */
export function forgetInbox(): void {
  inbox.count = 0;
  inbox.known = false;
  inbox.items = null;
  inbox.error = null;
  loadedAt = 0;
}
