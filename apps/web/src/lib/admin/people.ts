// The admin pickers' people (UserFilter): who to offer before anything is typed, and a pasted
// account ID or admin page link read as an ID.
import type { fetchWith as FetchWith } from '$lib/api';
import { fetchWith, gql } from '$lib/api';
import { searchPeople, type Person } from '$lib/components/user-filter';
import { ENTITLEMENT_TOP_HOLDERS, USER } from '$lib/queries';
import { looksLikeId } from './audit';

/** The 5 accounts holding the most badges, paints and roles (entitlements.view or cosmetics.grant). */
export async function topHolders(signal: AbortSignal, withSignal: typeof FetchWith): Promise<Person[]> {
  return (await gql(ENTITLEMENT_TOP_HOLDERS, { limit: 5 }, withSignal(signal))).entitlementTopHolders;
}

/**
 * The staff account search: the site's search (any display name or linked login, Twitch or Kick;
 * blocked accounts left out), and when it finds nobody, an exact login on either platform, which
 * also finds a blocked account. A login that couldn't be looked up is a failed search, not nobody.
 */
export async function searchStaffPeople(query: string, signal: AbortSignal): Promise<Person[]> {
  const found = await searchPeople(query, signal);
  if (found.length) return found;
  const login = query.trim().replace(/^@/, '').toLowerCase();
  if (!login) return [];
  const exact = await Promise.allSettled(
    (['TWITCH', 'KICK'] as const).map((platform) => gql(USER, { platform, login }, fetchWith(signal)).then((r) => r.channelByLogin)),
  );
  const out: Person[] = [];
  for (const r of exact) {
    const c = r.status === 'fulfilled' ? r.value : null;
    if (c && !out.some((p) => p.account.id === c.account.id)) out.push({ account: c.account, identities: [{ platform: c.platform, login: c.login }] });
  }
  const failed = exact.find((r) => r.status === 'rejected');
  if (!out.length && failed) throw failed.reason;
  return out;
}

/** An account ID, or the last part of an admin link (`/admin/users/<id>`), as an ID; else null. */
export function pastedAccount(text: string): string | null {
  const last = text.trim().split('/').filter(Boolean).pop() ?? '';
  return looksLikeId(last) ? last.toUpperCase() : null;
}
