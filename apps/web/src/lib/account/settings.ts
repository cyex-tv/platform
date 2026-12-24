// Settings (opened from the account menu, like 7TV's): the profile's head and tab row, with the
// tabs Dashboard / Appearance / Profile media / Account / Editors / Notifications / Hidden / Billing. Account
// is a Settings tab again (owner rule, 2026/12/15; the old /me/account and the profile's /account tab
// open it), and so is Editors (owner rule, 2026/12/22; the old /me/editors and your profile's /editors
// open it). Every Settings page also answers at /settings/<tab>. /me/notifications opens your profile's
// Notifications tab (movedToProfile). Pure, so it is tested.
import { markCurrent, type RailItem } from '$lib/shell/rail';
import { sectionHref } from '$lib/profile/rows';

export const SETTINGS = '/me/settings';
/** Settings → Profile media: your profile picture and offline screen (owner rule 2026/12/04: in Settings, not a tab on the profile). */
export const PICTURE = `${SETTINGS}/picture`;
/** Settings → Account: the name you go by, connections, sessions, API token and keys, your data. */
export const ACCOUNT = `${SETTINGS}/account`;
/** Settings → Editors: who can manage your account, and the accounts you edit. */
export const EDITORS = `${SETTINGS}/editors`;

const ROWS = [
  { href: `${SETTINGS}/dashboard`, label: 'Dashboard', icon: 'activity' },
  { href: `${SETTINGS}/appearance`, label: 'Appearance', icon: 'sun' },
  { href: PICTURE, label: 'Profile media', icon: 'image' },
  { href: ACCOUNT, label: 'Account', icon: 'user' },
  { href: EDITORS, label: 'Editors', icon: 'users' },
  { href: `${SETTINGS}/notifications`, label: 'Notifications', icon: 'bell' },
  { href: `${SETTINGS}/hidden`, label: 'Hidden', icon: 'eye-off' },
  { href: `${SETTINGS}/billing`, label: 'Billing', icon: 'shopping-bag' },
] as const;

const under = (path: string, base: string) => path === base || path.startsWith(`${base}/`);

/** The old addresses of what is now on your profile, and the tab each opens. */
const MOVED: { base: string; tab: 'notifications' }[] = [{ base: '/me/notifications', tab: 'notifications' }];

/** Query keys an old address hands on to its tab (Notifications' filter and pick). */
const KEPT = ['f', 'n'];

/**
 * The profile tab an old address opens (`/users/<you>/account`, the hash kept; for
 * /me/notifications its `?f=` and `?n=` too), or null.
 */
export function movedToProfile(path: string, me: string, hash = '', search = ''): string | null {
  const hit = MOVED.find((m) => under(path, m.base));
  if (!hit) return null;
  const from = new URLSearchParams(search);
  const kept = KEPT.filter((k) => from.get(k)).map((k) => `${k}=${encodeURIComponent(from.get(k)!)}`).join('&');
  return `${sectionHref(me, hit.tab)}${kept ? `?${kept}` : ''}${hash}`;
}

/** The Settings page a short /settings/<tab> address names (the query and hash kept by the caller). */
export function settingsAlias(rest: string): string {
  const tab = rest.replace(/^\/+|\/+$/g, '');
  return tab ? `${SETTINGS}/${tab}` : SETTINGS;
}

/** Whether a path is one of the Settings pages (their rail, not the profile's). */
export function isSettingsPath(path: string): boolean {
  return under(path, SETTINGS) && !MOVED.some((m) => under(path, m.base));
}

/** The Settings tabs, the current page marked (/me/settings itself redirects to Dashboard). */
export function settingsTabs(path: string): RailItem[] {
  return markCurrent([{ items: ROWS.map((r) => ({ ...r })) }], path)[0].items;
}

/**
 * Which connection a name comes from: the one picked, else Twitch first (the API's order). Only
 * offered when more than one is linked.
 */
export function canChooseName(identities: readonly { platform: string }[]): boolean {
  return identities.length > 1;
}

/** Whether a connection may be removed: never the last one (the API refuses it too). */
export function canDisconnect(identities: readonly { platform: string }[]): boolean {
  return identities.length > 1;
}

// Appearance → Reduced motion, per device: "system" follows the OS, "reduce" turns motion down
// everywhere, "full" keeps it on even when the OS asks for less. app.html applies it before the
// first paint: <html data-motion="reduce" | "full"> (none for System; the front page's hero reads
// the same attribute), and a prefers-reduced-motion answer from matchMedia that follows it. The
// global CSS rules honour both values; a few component rules still follow the OS query.
export type MotionPref = 'system' | 'reduce' | 'full';
export const MOTION_KEY = 'cyexMotion';

/** Appearance → Pause animated emotes, per device: separate from reduced motion; "1" when on. */
export const PAUSE_EMOTES_KEY = 'cyexPauseEmotes';

export function readPauseEmotes(raw: string | null | undefined): boolean {
  return raw === '1';
}

export function readMotion(raw: string | null | undefined): MotionPref {
  return raw === 'reduce' || raw === 'full' ? raw : 'system';
}
