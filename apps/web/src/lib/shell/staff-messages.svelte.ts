// Messages staff wrote to you (ADR 0123) that still show as a pop-up or a banner. Asked by the
// browser only, once the account is known and the page is idle, and again when the tab comes back
// after ten minutes or more; never for a signed-out visitor, never polled. A failed read or close is
// silent: the API still has it, so it shows again on the next visit. Never written to on the server.
import { gql } from '$lib/api';
import { refreshCount } from '$lib/account/inbox.svelte';
import { describe } from '$lib/account/notifications';
import type { Note } from '$lib/account/inbox.svelte';
import type { AnnouncementType, MyStaffMessagesQuery } from '$lib/gql/graphql';
import { CLOSE_STAFF_MESSAGE, MY_STAFF_MESSAGES } from '$lib/queries/staff-messages';

export type StaffMessage = MyStaffMessagesQuery['myStaffMessages'][number];

/** Away at least this long, the tab asks again when it comes back. */
export const AWAY_MS = 10 * 60_000;
/** Read by the root layout's server load, so the banner's place is held from the first paint. */
export const STAFF_BAR_COOKIE = 'cyexStaffBar';

function holdCookie(on: boolean) {
  try {
    document.cookie = `${STAFF_BAR_COOKIE}=${on ? '1' : ''}; Path=/; Max-Age=${on ? 30 * 24 * 3600 : 0}; SameSite=Lax${location.protocol === 'https:' ? '; Secure' : ''}`;
  } catch {
    /* the bar is then not held for */
  }
}

/** A message from the inbox, in the dialog's shape: nothing left to close. Null for another kind. */
export function fromNote(n: Note): StaffMessage | null {
  const m = n.kind === 'staff.message' ? describe(n.kind, n.payload).message : undefined;
  return m ? { id: n.id, tone: m.tone, title: m.title, text: m.text, senderName: m.from, open: [], createdAt: n.createdAt } : null;
}

class StaffMessages {
  /** Whose messages these are; null: signed out. */
  account = $state<string | null>(null);
  /** The first answer (or failure) for this account is in. */
  settled = $state(false);
  /** The one opened with "Read" or from the inbox. */
  reading = $state.raw<StaffMessage | null>(null);
  private list = $state.raw<StaffMessage[]>([]);
  /** `id:place` closed in this page load: never sent or shown again, whatever a read says. */
  private done = $state.raw(new Set<string>());
  private gen = 0;

  private open(m: StaffMessage, place: AnnouncementType) {
    return m.open.includes(place) && !this.done.has(`${m.id}:${place}`);
  }
  /** Pop-ups still to show, oldest first. */
  get popups(): StaffMessage[] {
    return this.list.filter((m) => this.open(m, 'POPUP')).sort((a, b) => a.createdAt.localeCompare(b.createdAt));
  }
  /** The newest banner (the API answers newest first). */
  get banner(): StaffMessage | null {
    return this.list.find((m) => this.open(m, 'BANNER')) ?? null;
  }

  /** The signed-in account, or null. Another one forgets everything and asks anew. */
  follow(id: string | null) {
    if (id === this.account) return;
    if (this.account !== null) holdCookie(false);
    this.forget();
    this.account = id;
    if (id === null) return;
    const g = this.gen;
    const ask = () => {
      if (g === this.gen) void this.load();
    };
    if (typeof requestIdleCallback === 'function') requestIdleCallback(ask, { timeout: 1000 });
    else setTimeout(ask, 200);
  }

  forget() {
    this.gen++;
    this.account = null;
    this.settled = false;
    this.reading = null;
    this.list = [];
    this.done = new Set();
  }

  async load() {
    const g = this.gen;
    try {
      const r = await gql(MY_STAFF_MESSAGES, {});
      if (g !== this.gen) return; // signed out or another account meanwhile
      this.list = r.myStaffMessages;
      holdCookie(!!this.banner);
    } catch {
      /* silent: what was there stays */
    }
    if (g === this.gen) this.settled = true;
  }

  /** Puts it away at once and tells the API, one call per message and place. */
  close(id: string, place: AnnouncementType) {
    const key = `${id}:${place}`;
    if (this.done.has(key)) return;
    this.done = new Set(this.done).add(key);
    holdCookie(!!this.banner);
    const g = this.gen;
    gql(CLOSE_STAFF_MESSAGE, { id, place })
      // The inbox item of it is read now.
      .then(() => {
        if (g === this.gen) void refreshCount();
      })
      .catch(() => {});
  }

  /** Read in full: every place it still shows in is closed. */
  closeAll(m: StaffMessage) {
    for (const place of m.open) this.close(m.id, place);
  }

  /** Asks again when the tab comes back after a while; returns the undo. */
  watch(): () => void {
    let hidden = 0;
    const change = () => {
      if (document.visibilityState === 'hidden') hidden = Date.now();
      else {
        if (hidden && Date.now() - hidden >= AWAY_MS && this.account !== null) void this.load();
        hidden = 0;
      }
    };
    document.addEventListener('visibilitychange', change);
    return () => document.removeEventListener('visibilitychange', change);
  }
}

export const staffMessages = new StaffMessages();
