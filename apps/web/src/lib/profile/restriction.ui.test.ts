// Restrictions as people see them: a quiet flag for visitors, your own panel with a countdown, the
// notice page for a whole account and the sign-in notice.
import { cleanup, render, screen } from '@testing-library/svelte';
import { SvelteURL } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { load } from '../../routes/users/[id]/[[tab]]/+page';
import Profile from '../../routes/users/[id]/[[tab]]/+page.svelte';
import SignIn from '../../routes/signin/+page.svelte';
import RestrictionPanel from './RestrictionPanel.svelte';
import { forgetProfile } from './data.svelte';
import { session } from '$lib/tool/session.svelte';

const { gql, read, url } = vi.hoisted(() => ({ gql: vi.fn(), read: vi.fn(), url: { current: null as unknown as URL } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/gql-read', () => ({ gqlRead: (...a: unknown[]) => read(...a) }));
vi.mock('$app/state', () => ({ page: { get url() { return url.current; }, data: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const person = { identities: [], activeSets: [], editors: [], roles: [], createdAt: '2026-11-10T09:00:00Z' };
const data = (restriction: unknown) => ({
  id: 'U1', profile: person, creator: { id: 'U1', displayName: 'nora', avatar: null }, look: { badge: null, paint: null },
  items: [], total: 0, uploadsPage: 1, uploadsPerPage: 20, restriction, error: null, meta: {},
});
const me = (id: string) => ({ id, createdAt: '2026-11-10T12:00:00.000Z', permissions: [], roles: [], identities: [] }) as unknown as typeof session.me;
const asked = () => gql.mock.calls.map((c) => String(c[0]));
const inHours = (n: number) => new Date(Date.now() + n * 3_600_000).toISOString();

beforeEach(() => {
  forgetProfile();
  gql.mockReset();
  gql.mockImplementation(async () => ({}));
  read.mockReset();
  url.current = new SvelteURL('http://x/users/U1');
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
  session.me = null;
  session.known = false;
});

const loadProfile = (answers: Record<string, unknown>) => {
  read.mockImplementation(async (doc: unknown) => {
    const q = String(doc);
    const name = Object.keys(answers).find((k) => q.includes(k));
    if (name && answers[name] instanceof Error) throw answers[name];
    return name ? { [name]: answers[name] } : {};
  });
  return load({ fetch, params: { id: 'U1' }, url: url.current, untrack: <T>(f: () => T) => f() } as never) as Promise<Record<string, never>>;
};
const search = { searchEmotes: { items: [], total: 0 }, accountCosmetics: [] };
const profile = { ...person, account: { id: 'U1', displayName: 'nora', avatar: null } };

describe('loading a profile', () => {
  it('still shows it when only the restriction read fails', async () => {
    const got = await loadProfile({ ...search, accountProfile: profile, publicRestriction: new Error('no') });
    expect(got.creator).toMatchObject({ displayName: 'nora' });
    expect(got.restriction).toBeNull();
  });
  it('keeps unknown accounts a 404', async () => {
    await expect(loadProfile({ ...search, accountProfile: null, publicRestriction: null })).rejects.toMatchObject({ status: 404 });
  });
  it('a whole restricted account brings nothing of it: no emotes, no link preview', async () => {
    const got = await loadProfile({
      searchEmotes: { items: [{ id: 'E1', name: 'leftover' }], total: 1 }, accountCosmetics: [], accountProfile: null,
      publicRestriction: { wholeAccount: true, temporary: true },
    });
    expect(got).toMatchObject({ creator: null, profile: null, items: [], total: 0, meta: null });
  });
});

describe('the profile page', () => {
  it('shows visitors only that it is restricted, and never asks what or until when', () => {
    render(Profile, { data: data({ wholeAccount: false, temporary: true }) as never });
    const flag = screen.getByText('Temporarily restricted');
    expect(flag.getAttribute('title')).toBe('Some features are paused for this account for a while.');
    expect(asked().some((q) => q.includes('myRestrictions'))).toBe(false);
    expect(document.body.textContent).not.toMatch(/Bug reports|Profile pictures|Until|\d+ (day|hour|minute)s? left/);
  });
  it('shows a whole restricted account as a notice with nothing of it, not indexed', () => {
    render(Profile, { data: { ...data({ wholeAccount: true, temporary: false }), profile: null, creator: null, meta: null } as never });
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('This account is indefinitely restricted.');
    expect(screen.getByRole('link', { name: 'Browse emotes' })).toBeTruthy();
    expect(document.title).toBe('Account restricted - cyex.tv');
    expect(document.head.innerHTML + document.body.innerHTML).not.toMatch(/U1|nora/);
    expect(document.head.querySelector('meta[name="robots"]')?.getAttribute('content')).toBe('noindex');
  });
  it('shows your own profile the panel, not the visitor flag', async () => {
    session.me = me('U1');
    session.known = true;
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('myRestrictions') ? { myRestrictions: [{ kind: 'UPLOADS', endsAt: null }] } : {}));
    render(Profile, { data: data({ wholeAccount: false, temporary: false }) as never });
    expect(await screen.findByText('Until staff lift it')).toBeTruthy();
    expect(screen.queryByText('Indefinitely restricted')).toBeNull();
  });
});

describe('your own panel', () => {
  it('draws nothing for an account without restrictions, or when the read fails', async () => {
    gql.mockResolvedValueOnce({ myRestrictions: [] });
    const a = render(RestrictionPanel);
    await Promise.resolve();
    expect(a.container.textContent).toBe('');
    cleanup();
    gql.mockRejectedValueOnce(new Error('offline'));
    const b = render(RestrictionPanel);
    await Promise.resolve();
    expect(b.container.textContent).toBe('');
  });
  it('counts down, drops what ran out, asks once more and stops its timer on unmount', async () => {
    vi.useFakeTimers({ now: Date.parse('2027-01-02T12:00:00Z') });
    const soon = { kind: 'AVATARS', endsAt: inHours(3 / 3600) };
    const later = { kind: 'UPLOADS', endsAt: inHours(53.5) };
    // The API still lists the ended one for a moment: it stays gone, and nothing loops.
    gql.mockResolvedValue({ myRestrictions: [soon, later] });
    const { unmount } = render(RestrictionPanel);
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByText('3 seconds left')).toBeTruthy();
    expect(screen.getByText('2 days, 5 hours left')).toBeTruthy();
    expect(document.querySelector('[aria-live], [role="status"], [role="timer"]')).toBeNull();
    await vi.advanceTimersByTimeAsync(5000);
    expect(screen.queryByText('Profile pictures')).toBeNull();
    expect(screen.getByText('Uploads')).toBeTruthy();
    expect(gql).toHaveBeenCalledTimes(2);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
  it('runs no timer while the tab is hidden', async () => {
    vi.useFakeTimers({ now: Date.parse('2027-01-02T12:00:00Z') });
    const state = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    gql.mockResolvedValue({ myRestrictions: [{ kind: 'TICKETS', endsAt: inHours(1) }] });
    render(RestrictionPanel);
    await vi.advanceTimersByTimeAsync(0);
    expect(vi.getTimerCount()).toBe(0);
    state.mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByText('1 hour left')).toBeTruthy();
    state.mockRestore();
  });
});

describe('the sign-in notice', () => {
  const at = (query: string) => {
    url.current = new SvelteURL(`http://x/signin${query}`);
    return render(SignIn);
  };
  it('says until when and counts down, then that it ended', async () => {
    vi.useFakeTimers({ now: Date.parse('2027-01-02T12:00:00Z') });
    at('?restricted=2027-01-02T12:00:30Z');
    await vi.advanceTimersByTimeAsync(0);
    expect(document.body.textContent).toMatch(/Your account is restricted until 2027\/01\/0\d, \d\d:00\./);
    expect(screen.getByText('30 seconds left')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'support@cyex.tv' })).toBeTruthy();
    await vi.advanceTimersByTimeAsync(31_000);
    expect(screen.getByText('The restriction on your account has ended. You can sign in again.')).toBeTruthy();
  });
  it('says indefinitely', () => {
    at('?restricted=indefinite');
    expect(screen.getByText('Your account is restricted indefinitely.')).toBeTruthy();
  });
  it.each(['', '?restricted=%3Cimg%20src%3Dx%3E', '?restricted=9999-01-01T00:00:00Z', '?restricted=', '?restricted=indefinite&restricted=indefinite'])('shows nothing for %s', (query) => {
    at(query);
    expect(document.body.textContent).not.toMatch(/restrict|9999|img/);
    expect(document.querySelector('img')).toBeNull();
  });
});
