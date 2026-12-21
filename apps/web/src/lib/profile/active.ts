// A profile's channels and what each shows in chat now, from the public profile (owner rule
// 2026/12/02): the Active emotes tab and the active-set button in the profile's header read the
// same list. A channel is a linked Twitch or Kick account (`identities`); its set, if it shows
// one, is in `activeSets`. Twitch first. `?c=kick` picks the channel when there are two. Pure, so
// it is tested.
import type { Platform } from '$lib/gql/graphql';

export type ProfileChannels = {
  identities: readonly { platform: Platform; login: string }[];
  activeSets: readonly { platform: Platform; login: string; setId: string; setName: string }[];
};

type ChannelPlatform = Extract<Platform, 'TWITCH' | 'KICK'>;
export const isChannel = <T extends { platform: Platform }>(c: T): c is T & { platform: ChannelPlatform } =>
  c.platform === 'TWITCH' || c.platform === 'KICK';

export type ProfileChannel = { platform: ChannelPlatform; login: string; set: { id: string; name: string } | null };

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

export function channelsOf(p: ProfileChannels | null | undefined): ProfileChannel[] {
  if (!p) return [];
  const out: ProfileChannel[] = [];
  for (const i of p.identities) {
    if (!isChannel(i)) continue;
    const a = p.activeSets.find((s) => s.platform === i.platform && same(s.login, i.login));
    out.push({ platform: i.platform, login: i.login, set: a ? { id: a.setId, name: a.setName } : null });
  }
  // A set shown on a channel the identities don't list (an older link) still counts.
  for (const a of p.activeSets) {
    if (!isChannel(a)) continue;
    if (!out.some((c) => c.platform === a.platform && same(c.login, a.login))) out.push({ platform: a.platform, login: a.login, set: { id: a.setId, name: a.setName } });
  }
  return out.sort((a, b) => (a.platform === b.platform ? 0 : a.platform === 'TWITCH' ? -1 : 1));
}

/** `?c=kick` or `?c=twitch`. */
export const platformParam = (p: ChannelPlatform) => (p === 'KICK' ? 'kick' : 'twitch');

/** The channel the address picks (`c`), else the first. */
export function pickChannel(list: readonly ProfileChannel[], search: URLSearchParams): ProfileChannel | null {
  const want = search.get('c')?.toLowerCase();
  return list.find((c) => platformParam(c.platform) === want) ?? list[0] ?? null;
}

/** `/users/<id>/active`, with `?c=kick` for a Kick channel. */
export function activeHref(accountId: string, platform?: Platform | null): string {
  const base = `/users/${encodeURIComponent(accountId)}/active`;
  return platform === 'KICK' ? `${base}?c=kick` : base;
}
