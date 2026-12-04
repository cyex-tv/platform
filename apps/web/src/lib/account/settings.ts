// Settings (opened from the account menu, like 7TV's): the profile's head and tab row, with the
// tabs Overview / Appearance / Profile picture / Notifications / Hidden / Billing. Account and Editors moved to your profile (owner rule, 2026/11/22: owner-only
// tabs ?s=account and ?s=editors); their old addresses (/me/settings/account, /me/account,
// /me/editors) open those tabs (movedToProfile), and so does /me/notifications (?s=notifications). Pure, so it is tested.
import type { IconName } from '$lib/components/Icon.svelte';
import { markCurrent, type RailItem } from '$lib/shell/rail';
import { sectionHref } from '$lib/profile/rows';

export const SETTINGS = '/me/settings';
/** Settings → Profile picture (owner rule 2026/12/04: in Settings, not a tab on the profile). */
export const PICTURE = `${SETTINGS}/picture`;

/** Where /me/settings itself opens: its Overview tab. */
export const SETTINGS_HOME = SETTINGS;

const ROWS = [
  { href: SETTINGS, label: 'Overview', icon: 'gauge' },
  { href: `${SETTINGS}/appearance`, label: 'Appearance', icon: 'sun' },
  { href: PICTURE, label: 'Profile picture', icon: 'image' },
  { href: `${SETTINGS}/notifications`, label: 'Notifications', icon: 'bell' },
  { href: `${SETTINGS}/hidden`, label: 'Hidden', icon: 'eye-off' },
  { href: `${SETTINGS}/billing`, label: 'Billing', icon: 'shopping-bag' },
] as const;

const under = (path: string, base: string) => path === base || path.startsWith(`${base}/`);

/** The old addresses of what is now on your profile, and the tab each opens. */
const MOVED: { base: string; tab: 'account' | 'editors' | 'notifications' }[] = [
  { base: `${SETTINGS}/account`, tab: 'account' },
  { base: '/me/account', tab: 'account' },
  { base: '/me/editors', tab: 'editors' },
  { base: '/me/notifications', tab: 'notifications' },
];

/** Query keys an old address hands on to its tab (Notifications' filter and pick). */
const KEPT = ['f', 'n'];

/**
 * The profile tab an old address opens (`/users/<you>?s=account`, the hash kept; for
 * /me/notifications its `?f=` and `?n=` too), or null.
 */
export function movedToProfile(path: string, me: string, hash = '', search = ''): string | null {
  const hit = MOVED.find((m) => under(path, m.base));
  if (!hit) return null;
  const from = new URLSearchParams(search);
  const kept = hit.tab === 'notifications' ? KEPT.filter((k) => from.get(k)).map((k) => `&${k}=${encodeURIComponent(from.get(k)!)}`).join('') : '';
  return `${sectionHref(me, hit.tab)}${kept}${hash}`;
}

/** Whether a path is one of the Settings pages (their rail, not the profile's). */
export function isSettingsPath(path: string): boolean {
  return under(path, SETTINGS) && !MOVED.some((m) => under(path, m.base));
}

/** The Settings tabs, the current page marked (/me/settings itself is Overview). */
export function settingsTabs(path: string): RailItem[] {
  return markCurrent([{ items: ROWS.map((r) => ({ ...r })) }], path, [SETTINGS])[0].items;
}

export type SummaryInput = {
  light: boolean;
  motion: MotionPref;
  /** Notification kinds with their two switches; null until loaded. */
  prefs: readonly { notify: boolean; toast: boolean }[] | null;
  hidden: { emotes: number; creators: number } | null;
  orders: number | null;
  platforms: readonly string[];
  editors: number | null;
};
export type SummaryCard = { key: string; href: string; label: string; icon: IconName; about: string; values: { label: string; value: string }[] };

const MOTION_WORD: Record<MotionPref, string> = { system: 'System', reduce: 'On', full: 'Off' };
const NONE = '\u2014';

/** The Overview tab's cards: every other tab (and the profile's Account and Editors) with what it covers and its key values. Pure, so it is tested. */
export function settingsSummary(me: string, x: SummaryInput): SummaryCard[] {
  const p = x.prefs;
  const of = (on: number, all: number) => `${on} of ${all} on`;
  return [
    {
      key: 'appearance',
      href: `${SETTINGS}/appearance`,
      label: 'Appearance',
      icon: 'sun',
      about: 'Theme and reduced motion, saved on this device.',
      values: [
        { label: 'Theme', value: x.light ? 'Light' : 'Dark' },
        { label: 'Reduced motion', value: MOTION_WORD[x.motion] },
      ],
    },
    {
      key: 'notifications',
      href: `${SETTINGS}/notifications`,
      label: 'Notifications',
      icon: 'bell',
      about: 'Which events notify you, and which pop up.',
      values: [
        { label: 'Notify', value: p ? of(p.filter((k) => k.notify).length, p.length) : NONE },
        { label: 'Pop up', value: p ? of(p.filter((k) => k.toast).length, p.length) : NONE },
      ],
    },
    {
      key: 'hidden',
      href: `${SETTINGS}/hidden`,
      label: 'Hidden',
      icon: 'eye-off',
      about: 'Emotes and creators you hid for yourself.',
      values: [
        { label: 'Emotes', value: x.hidden ? String(x.hidden.emotes) : NONE },
        { label: 'Creators', value: x.hidden ? String(x.hidden.creators) : NONE },
      ],
    },
    {
      key: 'billing',
      href: `${SETTINGS}/billing`,
      label: 'Billing',
      icon: 'shopping-bag',
      about: 'Your shop orders, receipts and gifts.',
      values: [{ label: 'Orders', value: x.orders === null ? NONE : String(x.orders) }],
    },
    {
      key: 'account',
      href: sectionHref(me, 'account'),
      label: 'Account',
      icon: 'user',
      about: 'Your name, connections and sessions. On your profile.',
      values: [{ label: 'Connected', value: x.platforms.length ? x.platforms.join(', ') : NONE }],
    },
    {
      key: 'editors',
      href: sectionHref(me, 'editors'),
      label: 'Editors',
      icon: 'users',
      about: 'People who can manage your account. On your profile.',
      values: [{ label: 'Editors', value: x.editors === null ? NONE : String(x.editors) }],
    },
  ];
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

export function readMotion(raw: string | null | undefined): MotionPref {
  return raw === 'reduce' || raw === 'full' ? raw : 'system';
}
