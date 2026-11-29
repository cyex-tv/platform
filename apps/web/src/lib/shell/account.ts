// The signed-in destinations, in one place: the AccountMenu popover, the phone menu sheet and
// the profile rail all read these, so the same places have the same names and icons everywhere.
import type { IconName } from '$lib/components/Icon.svelte';

export type ShellLink = { href: string; label: string; icon: IconName; match: (path: string, search?: URLSearchParams) => boolean };

const under = (base: string) => (p: string) => p === base || p.startsWith(`${base}/`);

/** Your profile is your dashboard (/users/<id>): its sections are ?s= tabs. */
const profile = (id: string, s = '') => `/users/${encodeURIComponent(id)}${s ? `?s=${s}` : ''}`;
const on = (id: string, s: string | null) => (p: string, q?: URLSearchParams) =>
  p === profile(id) && (q?.get('s') ?? null) === s;

/** Your profile's dashboard (Overview): the account menu's name row opens it. */
export function profileLink(id: string): ShellLink {
  return { href: profile(id, 'overview'), label: 'Profile', icon: 'circle-user', match: (p, q) => on(id, 'overview')(p, q) || on(id, null)(p, q) };
}

/**
 * Where Active emotes goes: the set page when all your channels show the same one (or only one
 * shows a set), otherwise your Emote sets tab (several different sets, none, or not known yet).
 */
export function activeEmotesHref(id: string, activeSetIds?: readonly (string | null | undefined)[] | null): string {
  const sets = new Set((activeSetIds ?? []).filter((x): x is string => !!x));
  return sets.size === 1 ? `/sets/${encodeURIComponent([...sets][0])}` : profile(id, 'sets');
}

/**
 * The account menu's list after Profile: your cosmetics, your active emotes and your account (with Editors), all on the profile.
 * `activeSetIds` are the sets your channels show; leave it out until they are loaded.
 */
export function menuLinks(id: string, activeSetIds?: readonly (string | null | undefined)[] | null): ShellLink[] {
  const href = activeEmotesHref(id, activeSetIds);
  return [
    { href: profile(id, 'cosmetics'), label: 'Cosmetics', icon: 'brush', match: on(id, 'cosmetics') },
    {
      href,
      label: 'Active emotes',
      icon: 'smile',
      match: (p, q) => (href.startsWith('/sets/') ? p === href : on(id, 'sets')(p, q)),
    },
    { href: profile(id, 'account'), label: 'Account', icon: 'user', match: (p, q) => on(id, 'account')(p, q) || on(id, 'editors')(p, q) },
  ];
}


/** Settings (Appearance, Notifications, Hidden, Billing); Account and Editors are on your profile. */
export const SETTINGS: ShellLink = {
  href: '/me/settings',
  label: 'Settings',
  icon: 'settings',
  match: under('/me/settings'),
};
export const ADMIN: ShellLink = { href: '/admin', label: 'Admin', icon: 'shield', match: under('/admin') };
export const EMOTES: ShellLink = {
  href: '/search',
  label: 'Emotes',
  icon: 'grid',
  match: (p) => p.startsWith('/search') || p.startsWith('/emotes'),
};

/** "TWITCH" → "Twitch". */
export function platformName(p: string | null | undefined): string | null {
  return p ? `${p.charAt(0)}${p.slice(1).toLowerCase()}` : null;
}
