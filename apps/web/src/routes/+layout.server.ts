// The site announcement for the bar under the header, read on the server so the page arrives with
// the bar in place (or without it) and nothing moves after the first paint. The closed list comes
// from this device's cookie. Quick or nothing: a slow or failed answer renders no bar. Pages
// prerendered at build time (help, guidelines, changelog, download, developers) can't know it:
// `undefined` tells the bar to ask from the browser, where app.html's hint holds its place.
import { building } from '$app/environment';
import { gqlPublic } from '$lib/api';
import { COLS_COOKIE, parseCols } from '$lib/components/browse/params';
import { LATEST } from '$lib/changelog/entries';
import { ACTIVE_ANNOUNCEMENT } from '$lib/queries';
import { CLOSED_COOKIE, readClosedCookie } from '$lib/shell/announcement';
import { cachedAnnouncement } from '$lib/shell/announcement-cache';
import type { Announcement } from '$lib/shell/announcement.svelte';
import { STAFF_BAR_COOKIE } from '$lib/shell/staff-messages.svelte';
import type { LayoutServerLoad } from './$types';

/** The site session cookie the API sets (crates/auth/src/cookies.rs). */
const SESSION_COOKIE = 'cyex_tv_session';

/** How long the page waits for the announcement before it renders without one. */
const ANNOUNCE_WAIT_MS = 1500;

// Remembered by the server for a few seconds, so a page waits on the API only when it has nothing to show.
const announcementNow = cachedAnnouncement(
  async () => (await gqlPublic(ACTIVE_ANNOUNCEMENT, {})).activeAnnouncement ?? null,
  ANNOUNCE_WAIT_MS,
);

export const load: LayoutServerLoad = async ({ cookies }) => {
  // `searchColumns`: the columns the browse grid measured on this device's last visit (a cookie), so /search renders its exact page on the server.
  // `latestChange`: the newest changelog entry, for the "What's new" dot.
  const latestChange = LATEST.id;
  if (building) return { latestChange, announcement: undefined, announceClosed: [] as string[], searchColumns: null as number | null, signedIn: false, staffHold: false };
  // Whether the visitor carries a session: the server's reads never send it, so a pending or private emote, set or event
  // answers as nothing to it. Without a session that is a real 404; with one, the page asks again from the browser.
  const signedIn = cookies.get(SESSION_COOKIE) !== undefined;
  const searchColumns = parseCols(cookies.get(COLS_COOKIE));
  const announceClosed = readClosedCookie(cookies.get(CLOSED_COOKIE));
  const announcement: Announcement | null = await announcementNow();
  // This device showed a staff message's banner last time: its place is held while the browser asks.
  const staffHold = signedIn && cookies.get(STAFF_BAR_COOKIE) === '1';
  return { latestChange, announcement, announceClosed, searchColumns, signedIn, staffHold };
};
