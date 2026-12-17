// The live site announcement and which ones this device closed. The root layout's server load
// reads both (the API's answer and the closed-list cookie), so the page arrives with the bar in
// place or without it and nothing moves. In the browser this keeps what changed since: a
// staff edit asks again (`load(true)`), closing one writes the cookie and localStorage. A failed
// read shows nothing: the bar must never complain. Never written to on the server (it is shared
// by every request there).
import { gqlPublic } from '$lib/api';
import type { AnnouncementFieldsFragment } from '$lib/gql/graphql';
import { ACTIVE_ANNOUNCEMENT, ACTIVE_POPUPS } from '$lib/queries';
import { CLOSED_COOKIE, DISMISS_KEY, POPUP_CLOSED_COOKIE, POPUP_DISMISS_KEY, SEEN_KEY, announcementKey, closedCookie, mergeClosed, readClosed, readClosedCookie, running, withClosed } from './announcement';

export type Announcement = AnnouncementFieldsFragment;

/** A year, in seconds: how long the closed list is kept. */
const KEEP_S = 365 * 24 * 3600;

function writeCookie(list: readonly string[], name = CLOSED_COOKIE) {
  try {
    document.cookie = `${name}=${closedCookie(list)}; Path=/; Max-Age=${KEEP_S}; SameSite=Lax${location.protocol === 'https:' ? '; Secure' : ''}`;
  } catch {
    /* the server shows it again next visit; the browser still hides it */
  }
}

class Banner {
  /** Undefined until the browser asked for itself (then the server's answer is old). */
  current = $state<Announcement | null | undefined>(undefined);
  /** Undefined until the browser read its own list. */
  closed = $state<string[] | undefined>(undefined);

  /**
   * Reads this device's closed list (localStorage and the cookie, the server's copy) and keeps the
   * cookie complete; with `force` (or on a prerendered page, which can't know), asks the API too.
   * Call from an effect (the browser only).
   */
  load(force = false) {
    let stored: string[] = [];
    try {
      stored = readClosed(localStorage.getItem(DISMISS_KEY));
    } catch {
      /* no storage: the cookie alone */
    }
    const fromCookie = readClosedCookie(document.cookie.match(new RegExp(`(?:^|;\\s*)${CLOSED_COOKIE}=([^;]*)`))?.[1]);
    const all = mergeClosed(fromCookie, stored);
    // Closed before the cookie existed: the server learns it from the next visit on.
    if (all.length !== fromCookie.length) writeCookie(all);
    this.closed = all;
    if (!force) return;
    gqlPublic(ACTIVE_ANNOUNCEMENT, {})
      .then((r) => (this.current = r.activeAnnouncement ?? null))
      .catch(() => {});
  }

  /** Remembers which one is live (or that none is), for app.html's hint on prerendered pages. */
  remember(a: Announcement | null) {
    try {
      if (a) localStorage.setItem(SEEN_KEY, announcementKey(a));
      else localStorage.removeItem(SEEN_KEY);
    } catch {
      /* no hint next time */
    }
  }

  /** Shown: there is one and this device hasn't closed it. `server` is the layout's answer. */
  shown(server: { announcement?: Announcement | null; announceClosed?: string[] }): Announcement | null {
    const a = this.current !== undefined ? this.current : (server.announcement ?? null);
    // The server's list (from the cookie) and this browser's (cookie and localStorage) together.
    const closed = [...(server.announceClosed ?? []), ...(this.closed ?? [])];
    // A plain ID is a close from before versions: it holds for that announcement as it was.
    return a && !closed.includes(announcementKey(a)) && !closed.includes(a.id) ? a : null;
  }

  /** Closes the announcement with this key (`announcementKey`). */
  close(key: string) {
    const next = withClosed(this.closed ?? [], key);
    this.closed = next;
    writeCookie(next);
    try {
      localStorage.setItem(DISMISS_KEY, JSON.stringify(next));
    } catch {
      /* the cookie still remembers it */
    }
  }
}

export const banner = new Banner();

/**
 * The pop-ups: asked for by the browser when a page opens (newest first), and which ones this
 * device closed (a cookie and localStorage of `id~version` keys, signed in or not). One shows at
 * a time; closing it lets the next one come. Never written to on the server.
 */
class Popups {
  list = $state<Announcement[] | undefined>(undefined);
  closed = $state<string[]>([]);
  private asked = false;

  /** Reads the closed list and asks for the live pop-ups, once per page load. Browser only. */
  load() {
    if (this.asked) return;
    this.asked = true;
    let stored: string[] = [];
    try {
      stored = readClosed(localStorage.getItem(POPUP_DISMISS_KEY));
    } catch {
      /* the cookie alone */
    }
    const fromCookie = readClosedCookie(document.cookie.match(new RegExp(`(?:^|;\\s*)${POPUP_CLOSED_COOKIE}=([^;]*)`))?.[1]);
    this.closed = mergeClosed(fromCookie, stored);
    gqlPublic(ACTIVE_POPUPS, {})
      .then((r) => (this.list = r.activePopups))
      .catch(() => (this.list = []));
  }

  /** Forgets everything read, as a fresh page load does (for tests). */
  reset() {
    this.asked = false;
    this.list = undefined;
    this.closed = [];
  }

  /** The one to show now: the newest that is running and not closed on this device. */
  get next(): Announcement | null {
    return this.list?.find((a) => running(a, Date.now()) && !this.closed.includes(announcementKey(a))) ?? null;
  }

  close(key: string) {
    const next = withClosed(this.closed, key);
    this.closed = next;
    writeCookie(next, POPUP_CLOSED_COOKIE);
    try {
      localStorage.setItem(POPUP_DISMISS_KEY, JSON.stringify(next));
    } catch {
      /* the cookie still remembers it */
    }
  }
}

export const popups = new Popups();
