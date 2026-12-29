// The login a page showed for a person someone picked, sent along with their account's ID: a login
// can move to someone else, and with both the API acts only while it is still that account's.
import type { Platform } from '$lib/gql/graphql';

export type ShownLogin = { platform: Platform; login: string };

/** Null when there is none to check: a Discord name isn't one, and an old stored cart may lack it. */
export function shownLogin(p: { platform?: string | null; login?: string | null } | null | undefined): ShownLogin | null {
  const login = p?.login?.trim();
  return login && (p?.platform === 'TWITCH' || p?.platform === 'KICK') ? { platform: p.platform, login } : null;
}

/** As the gift checkouts take it; empty when there is none. */
export function recipientLogin(p: Parameters<typeof shownLogin>[0]): { recipientPlatform?: Platform; recipientLogin?: string } {
  const shown = shownLogin(p);
  return shown ? { recipientPlatform: shown.platform, recipientLogin: shown.login } : {};
}
