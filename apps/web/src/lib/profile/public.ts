// What the public part of a profile shows, as pure helpers (tested).
import type { Platform } from '$lib/gql/graphql';

/** The platform's own page for a login, to open in a new tab. Null for a login that is not a safe path piece. */
export function connectionUrl(platform: Platform, login: string): string | null {
  if (platform === 'DISCORD') return null; // Discord has no page for a handle
  const l = login.trim();
  if (!/^[A-Za-z0-9_.-]{1,64}$/.test(l)) return null;
  return platform === 'KICK' ? `https://kick.com/${encodeURIComponent(l.toLowerCase())}` : `https://www.twitch.tv/${encodeURIComponent(l.toLowerCase())}`;
}

/** The order connections always show in (owner, 2026/12/22): Twitch, Kick, Discord. */
export const PLATFORM_ORDER: readonly Platform[] = ['TWITCH', 'KICK', 'DISCORD'];
const rank = (p: Platform) => PLATFORM_ORDER.indexOf(p);

/** `items` in Twitch, Kick, Discord order; the order within a platform is kept. */
export function inPlatformOrder<T extends { platform: Platform }>(items: readonly T[]): T[] {
  return [...items].sort((a, b) => rank(a.platform) - rank(b.platform));
}

/** The platforms not linked yet, in the same order: the "Link <platform>" rows on your own profile. */
export function missingPlatforms(linked: readonly { platform: Platform }[]): Platform[] {
  return PLATFORM_ORDER.filter((p) => !linked.some((l) => l.platform === p));
}
