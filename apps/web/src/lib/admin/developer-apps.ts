// The admin page for developer apps (ADR 0100): its filters in the address, and the words for an
// app's state and scopes. Pure, so it is tested alone.
import { APP_SCOPES } from '$lib/account/developers';
import type { DeveloperAppSort, DeveloperAppStatus, StaffDeveloperAppFieldsFragment } from '$lib/gql/graphql';

export type StaffApp = StaffDeveloperAppFieldsFragment;

/** The state filter: the API's three states, and the apps staff took scopes off. */
export const STATES = [
  { value: '', label: 'Any status' },
  { value: 'active', label: 'Active' },
  { value: 'paused', label: 'Paused' },
  { value: 'revoked', label: 'Revoked' },
  { value: 'limited', label: 'Scopes removed' },
] as const;
export const SORTS: { value: string; api: DeveloperAppSort; label: string }[] = [
  { value: '', api: 'NEWEST' as DeveloperAppSort, label: 'Newest first' },
  { value: 'used', api: 'LAST_USED' as DeveloperAppSort, label: 'Last used' },
  { value: 'users', api: 'USERS' as DeveloperAppSort, label: 'Most people' },
  { value: 'name', api: 'NAME' as DeveloperAppSort, label: 'Name' },
];

/** The scopes in two words for a list row and the filter; the consent page's full words are in `APP_SCOPES`. */
const SHORT: Record<string, string> = {
  'sets.emotes': 'Set emotes',
  'channels.active_set': 'Active set',
  'editors.read': 'Editor checks',
  'cosmetics.select': 'Cosmetics',
};
export const scopeShort = (id: string): string => SHORT[id] ?? id;

export const statusLabel = (s: DeveloperAppStatus): string => (s === 'REVOKED' ? 'Revoked' : s === 'PAUSED' ? 'Paused' : 'Active');

/** What a state means, where the word alone doesn't say it. */
export function statusHint(s: DeveloperAppStatus): string {
  return s === 'REVOKED' ? 'Nobody can sign in with it.' : s === 'PAUSED' ? 'Its owner is blocked or deleted their account, so nobody can sign in with it.' : '';
}

export type AppFilters = { q: string; state: string; scope: string; sort: string; page: number };

export function appFilters(sp: URLSearchParams): AppFilters {
  const p = Number(sp.get('page'));
  const one = (key: string, of: readonly { value: string }[]) => of.find((x) => x.value === sp.get(key))?.value ?? '';
  return {
    q: (sp.get('q') ?? '').slice(0, 100),
    state: one('status', STATES),
    scope: APP_SCOPES.some((s) => s.id === sp.get('scope')) ? sp.get('scope')! : '',
    sort: one('sort', SORTS),
    page: Number.isInteger(p) && p >= 1 && p <= 100000 ? p : 1,
  };
}

/** The `filter` and `sort` of `developerApps` for these filters. */
export function appQuery(f: AppFilters) {
  const limited = f.state === 'limited';
  return {
    filter: { search: f.q.trim() || null, status: f.state && !limited ? (f.state.toUpperCase() as DeveloperAppStatus) : null, scope: f.scope || null, limited: limited || null },
    sort: (SORTS.find((s) => s.value === f.sort) ?? SORTS[0]).api,
  };
}

/** The address with `patch` applied; empty values go. A change to the list itself goes back to page 1. The picked app stays. */
export function appsHref(url: URL, patch: Partial<Record<'q' | 'status' | 'scope' | 'sort' | 'page' | 'app', string | number | null>>): string {
  const q = new URLSearchParams(url.searchParams);
  for (const [k, v] of Object.entries(patch)) {
    if (!v || (k === 'page' && Number(v) === 1)) q.delete(k);
    else q.set(k, String(v));
  }
  if (!('page' in patch) && Object.keys(patch).some((k) => k !== 'app')) q.delete('page');
  const s = q.toString();
  return s ? `?${s}` : url.pathname;
}

/** Whether two lists hold the same scopes, in any order. */
export const sameScopes = (a: readonly string[], b: readonly string[]): boolean => a.length === b.length && a.every((s) => b.includes(s));

/** An app's homepage as a link, only when it is an https address (its developer typed it). */
export function safeHomepage(raw: string | null | undefined): string | null {
  try {
    const u = new URL(raw ?? '');
    return u.protocol === 'https:' ? u.href : null;
  } catch {
    return null;
  }
}
