// Settings → Account (back in Settings from the profile, owner rule 2026/12/15): the name, connections,
// Sign out everywhere (every browser and app, this one too) and, above it, Connected apps (2026/12/22):
// the app sessions only, each signed out on its own. Browsers aren't listed to revoke one by one.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

const EXPIRES = new Date(2026, 10, 26, 14, 5).toISOString();
const gql = vi.hoisted(() =>
  vi.fn(async (doc: unknown): Promise<Record<string, unknown>> => (String(doc).includes('signOutEverywhere') ? { signOutEverywhere: 3 } : {})),
);
const makeToken = vi.hoisted(() => vi.fn(async () => ({ token: 'tok_new_one', expiresAt: new Date(2026, 10, 29, 9, 30).toISOString(), sessionId: 'S9' })));
const goto = vi.hoisted(() => vi.fn(async () => {}));

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto, invalidateAll: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql, onSignedOut: () => () => {} }));
vi.mock('$lib/account/console-token', async (orig) => ({ ...(await orig<typeof import('$lib/account/console-token')>()), makeToken }));

import { ApiError } from '$lib/api';
import { toasts } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';
import AccountSection from './AccountSection.svelte';

const me = {
  id: 'A1',
  createdAt: '2026-11-10T12:00:00.000Z',
  permissions: [],
  roles: [],
  identities: [{ platform: 'TWITCH', login: 'lumen_fox', displayName: 'lumen_fox', avatar: null, platformUserId: '141981764' }],
};

const base = { current: false, expiresAt: '2027-01-16T12:00:00.000Z', appClientId: null };
const SITE = { ...base, id: 'S1', kind: 'SITE', device: 'Firefox on Windows', createdAt: '2026-11-10T12:00:00.000Z', lastSeenAt: '2026-11-17T12:00:00.000Z', current: true };
const APP_DECK = { ...base, id: 'S2', kind: 'APP', device: 'cyex deck', createdAt: '2026-11-11T12:00:00.000Z', lastSeenAt: '2026-11-17T12:00:00.000Z' };
const APP_HELPER = { ...base, id: 'S3', kind: 'APP', device: 'Stream helper', createdAt: '2026-12-01T12:00:00.000Z', lastSeenAt: '2026-12-20T12:00:00.000Z' };

afterEach(() => {
  vi.clearAllMocks();
  session.me = null;
});

describe('Settings → Account', () => {
  it('has Sign out everywhere, Connected apps above it, and no browser sessions list', async () => {
    session.me = me as unknown as typeof session.me;
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('mySessions') ? { mySessions: [SITE, APP_DECK] } : {}));
    render(AccountSection);
    await screen.findByText('cyex deck');
    expect(screen.getAllByRole('button', { name: /sign out/i }).map((b) => b.textContent?.trim())).toEqual([expect.stringMatching(/^Sign out/), expect.stringMatching(/^Sign out everywhere/)]);
    expect(screen.queryByRole('heading', { name: /sessions/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /revoke/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /everywhere else/i })).toBeNull();
    // The rest of the old Settings → Account is here.
    expect(screen.getByRole('heading', { name: /display name/i })).toBeTruthy();
    expect(screen.getByRole('heading', { name: /connections/i })).toBeTruthy();
  });

  it('lists app sessions only, with when they signed in, were last used and end', async () => {
    session.me = me as unknown as typeof session.me;
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('mySessions') ? { mySessions: [SITE, APP_DECK, APP_HELPER] } : {}));
    render(AccountSection);
    const heading = await screen.findByRole('heading', { name: /connected apps/i });
    expect(heading.id).toBe('connected-apps');
    expect(await screen.findByText('cyex deck')).toBeTruthy();
    expect(screen.getByText('Stream helper')).toBeTruthy();
    expect(screen.queryByText('Firefox on Windows')).toBeNull();
    expect(screen.getByText('Signed in 2026/11/11 · Last used 2026/11/17 · Access ends 2027/01/16')).toBeTruthy();
    // The heading comes before Sign out everywhere.
    const order = screen.getByRole('heading', { name: /sign out/i }).compareDocumentPosition(heading);
    expect(order & Node.DOCUMENT_POSITION_PRECEDING).toBeTruthy();
  });

  it('signs one app out from the confirm bubble and removes its row', async () => {
    session.me = me as unknown as typeof session.me;
    gql.mockImplementation(async (doc: unknown) => {
      const q = String(doc);
      if (q.includes('mySessions')) return { mySessions: [APP_DECK, APP_HELPER] };
      if (q.includes('revokeSession')) return { revokeSession: true };
      return {};
    });
    const user = userEvent.setup();
    render(AccountSection);
    await screen.findByText('Stream helper');
    await user.click(screen.getByRole('button', { name: 'Sign out Stream helper' }));
    expect(gql.mock.calls.some((c) => /revokeSession/.test(String((c as unknown[])[0])))).toBe(false);
    await user.click(await screen.findByRole('button', { name: /^Sign out$/ }));
    await waitFor(() => expect(screen.queryByText('Stream helper')).toBeNull());
    const call = gql.mock.calls.find((c) => /revokeSession/.test(String((c as unknown[])[0]))) as unknown[];
    expect(call[1]).toEqual({ id: APP_HELPER.id });
    expect(screen.getByText('cyex deck')).toBeTruthy();
  });

  it('says under a login why it can’t be disconnected, in the words of the API', async () => {
    session.me = { ...me, identities: [me.identities[0], { platform: 'KICK', login: 'lumen_k', displayName: 'lumen_k', avatar: null, platformUserId: '77' }] } as unknown as typeof session.me;
    let refuse = true;
    gql.mockImplementation(async (doc: unknown) => {
      const q = String(doc);
      if (q.includes('unlinkIdentity')) {
        if (refuse) throw new ApiError('Sign in with Twitch first to disconnect it.', 'older_login');
        return { unlinkIdentity: { id: 'A1' } };
      }
      return q.includes('mySessions') ? { mySessions: [] } : {};
    });
    toasts.length = 0;
    const user = userEvent.setup();
    render(AccountSection);
    const press = async () => {
      await user.click(screen.getAllByRole('button', { name: 'Disconnect' })[0]);
      await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Disconnect' }));
    };
    await press();
    const why = await screen.findByText('Sign in with Twitch first to disconnect it.');
    expect(why.getAttribute('role')).toBe('alert');
    // Right after the row of the login it is about, not in a corner of the page.
    expect(why.previousElementSibling?.textContent).toContain('lumen_fox');
    expect(why.previousElementSibling?.textContent).not.toContain('lumen_k');
    expect(toasts).toEqual([]);
    // Trying again clears it.
    refuse = false;
    await press();
    await waitFor(() => expect(screen.queryByText('Sign in with Twitch first to disconnect it.')).toBeNull());
  });

  it('says so when no app is signed in', async () => {
    session.me = me as unknown as typeof session.me;
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('mySessions') ? { mySessions: [SITE] } : {}));
    render(AccountSection);
    expect(await screen.findByText('No apps are signed in.')).toBeTruthy();
  });

  it('signs out every session from the confirm bubble, then leaves', async () => {
    session.me = me as unknown as typeof session.me;
    const user = userEvent.setup();
    render(AccountSection);
    const btn = screen.getByRole('button', { name: /sign out everywhere/i });
    await user.click(btn);
    // Asked, not yet sent (the API token section reads its expiry on its own).
    expect(gql.mock.calls.some((c) => /signOutEverywhere/.test(String((c as unknown[])[0])))).toBe(false);
    await user.click(await screen.findByRole('button', { name: 'Sign out' }));
    expect(gql.mock.calls.map((c) => String((c as unknown[])[0])).filter((q) => /signOutEverywhere/.test(q))).toHaveLength(1);
    expect(goto).toHaveBeenCalledWith('/', { invalidateAll: true });
  });

  it('shows the API token’s expiry, and a new token with Copy once made', async () => {
    session.me = me as unknown as typeof session.me;
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('myConsoleToken') ? { myConsoleToken: { id: 'S1', createdAt: EXPIRES, expiresAt: EXPIRES } } : {}));
    const user = userEvent.setup();
    render(AccountSection);
    expect(screen.getByRole('heading', { name: /api token/i })).toBeTruthy();
    await waitFor(() => expect(screen.getByText('Expires 2026/11/26, 14:05')).toBeTruthy());
    expect(screen.queryByRole('textbox', { name: /api token/i })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'New token' }));
    expect(makeToken).toHaveBeenCalledTimes(1);
    await waitFor(() => expect((screen.getByRole('textbox', { name: /api token/i }) as HTMLInputElement).value).toBe('tok_new_one'));
    expect(screen.getByText('Expires 2026/11/29, 09:30')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Copy' })).toBeTruthy();
  });

  it('says None when there is no live token', async () => {
    session.me = me as unknown as typeof session.me;
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('myConsoleToken') ? { myConsoleToken: null } : {}));
    render(AccountSection);
    await waitFor(() => expect(screen.getByText('None')).toBeTruthy());
    expect(screen.getByRole('button', { name: 'Create token' })).toBeTruthy();
  });
});
