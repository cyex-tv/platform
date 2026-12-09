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
  const g = gen;
  try {
    const n = (await gql(UNREAD_COUNT, {})).unreadNotificationCount;
    if (g !== gen) return; // the inbox was forgotten meanwhile: this is the previous account's
    inbox.count = n;
    inbox.known = true;
  } catch {
    /* keep the last number */
  }
}

let flight: Promise<void> | null = null;
let loadedAt = 0;
/** Bumped when the inbox is forgotten: an answer that left before then is dropped when it lands. */
let gen = 0;
/** What was marked read while the list was on its way (its answer predates the mark), applied when it lands. */
let marked: { all: boolean; ids: Set<string> } | null = null;
/** The list holds this many at most; a full one may be only the latest of a longer inbox. */
const LIST_CAP = 100;
/** How long a loaded list counts as fresh for `prefetchInbox`. */
const FRESH = 15_000;

/** The list, newest first. The old list stays on screen while it loads again. One request at a time: a second call joins the first. */
export function loadInbox(): Promise<void> {
  if (flight) return flight;
  const g = gen;
  const mine = (marked = { all: false, ids: new Set<string>() });
  inbox.loading = true;
  inbox.error = null;
  flight = (async () => {
    try {
      let list = (await gql(MY_NOTIFICATIONS, {})).myNotifications;
      if (g !== gen) return;
      if (mine.all || mine.ids.size) list = list.map((n) => (mine.all || mine.ids.has(n.id) ? { ...n, read: true } : n));
      inbox.items = list;
      loadedAt = Date.now();
      const known = inbox.pictures;
      void loadPictures(list, known).then((p) => {
        inbox.pictures = p;
      });
      if (list.length < LIST_CAP) {
        // The whole inbox is here, so the list is the exact count.
        inbox.count = list.filter((n) => !n.read).length;
        inbox.known = true;
      } else {
        // Only the latest are here: the API's count covers the rest (the bell said 97 with 199 unread).
        await refreshCount();
      }
    } catch (e) {
      if (g === gen) inbox.error = e instanceof Error ? e.message : 'Couldn’t load notifications.';
    } finally {
      if (g === gen) {
        inbox.loading = false;
        flight = null;
        marked = null;
      }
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
  const g = gen;
  if (!ids) {
    if (inbox.marking) return false;
    inbox.marking = true;
  }
  try {
    await gql(MARK_READ, { ids: ids ?? null });
  } catch {
    return false;
  } finally {
    if (!ids && g === gen) inbox.marking = false;
  }
  if (g !== gen) return true; // signed out meanwhile: nothing of this account is shown any more
  if (flight && marked) {
    if (ids) for (const id of ids) marked.ids.add(id);
    else marked.all = true;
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
  gen++;
  flight = null;
  marked = null;
  inbox.loading = false;
  inbox.marking = false;
  inbox.count = 0;
  inbox.known = false;
  inbox.items = null;
  inbox.error = null;
  loadedAt = 0;
}
