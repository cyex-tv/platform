// The consent page of app sign-in: Allow works only once the card was in front of the person for a
// moment and only for the account it names, Deny at once; an app cyex.tv didn't make has a plain icon.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { gql, answer, state } = vi.hoisted(() => ({ gql: vi.fn(), answer: vi.fn(), state: { builtIn: false } }));
const ME = { id: 'X', displayPlatform: 'TWITCH', identities: [{ platform: 'TWITCH', login: 'lumen_fox', displayName: 'lumen_fox', avatar: null }] };
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({
  page: { url: new URL('https://cyex.tv/authorize?client_id=cyex_app_a&redirect_uri=https%3A%2F%2Fbot.example.com%2Fcb&code_challenge=abc&code_challenge_method=S256&state=xyz') },
}));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), loadMe: async () => ME }));
vi.mock('$lib/app-auth', async (orig) => ({
  ...(await orig<typeof import('$lib/app-auth')>()),
  appClient: async () => ({ clientId: 'cyex_app_a', name: 'Stream helper', scopes: [{ id: 'sets.emotes', description: 'Manage emotes in sets you can edit' }], builtIn: state.builtIn, ownerName: 'dev', description: null, homepage: null }),
  answer: (...a: unknown[]) => answer(...a),
}));

import { timing } from '$lib/tool/read-first.svelte';
import { again } from '$lib/tool/same-account';
import Page from './+page.svelte';

beforeEach(() => {
  state.builtIn = false;
  timing.read = 300;
  gql.mockReset().mockResolvedValue({ me: ME });
  // Where the browser goes: an address on this page, so the test page stays.
  answer.mockReset().mockResolvedValue('#back');
  vi.spyOn(document, 'hasFocus').mockReturnValue(true);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const allow = () => screen.getByRole('button', { name: 'Allow' }) as HTMLButtonElement;
const deny = () => screen.getByRole('button', { name: 'Deny' }) as HTMLButtonElement;
const card = () => screen.findByText('Manage emotes in sets you can edit');

describe('the consent page', () => {
  it('takes Deny at once, and Allow only after the card was there to read', async () => {
    render(Page);
    await card();
    expect(deny().disabled).toBe(false);
    expect(allow().disabled).toBe(true);
    await waitFor(() => expect(allow().disabled).toBe(false));
    await fireEvent.click(allow());
    await waitFor(() => expect(answer).toHaveBeenCalledTimes(1));
    expect(answer.mock.calls[0].slice(1)).toEqual([['sets.emotes'], true]);
  });

  it('counts again when the window comes back to the front', async () => {
    render(Page);
    await card();
    await waitFor(() => expect(allow().disabled).toBe(false));
    window.dispatchEvent(new Event('focus'));
    await waitFor(() => expect(allow().disabled).toBe(true));
    await waitFor(() => expect(allow().disabled).toBe(false));
  });

  it('gives nothing in the name of an account that isn’t signed in any more', async () => {
    const load = vi.spyOn(again, 'load').mockImplementation(() => {});
    gql.mockResolvedValue({ me: { ...ME, id: 'Y' } });
    render(Page);
    await card();
    window.dispatchEvent(new Event('focus'));
    await waitFor(() => expect(allow().disabled).toBe(false));
    await fireEvent.click(allow());
    await waitFor(() => expect(load).toHaveBeenCalled());
    expect(answer).not.toHaveBeenCalled();
  });

  it('says what every app can read, and shows cyex.tv’s mark only for cyex.tv’s own', async () => {
    const page = render(Page);
    await card();
    expect(screen.getByText(/Every app you allow can also read your account, including the platforms you linked, all your emotes and sets/)).toBeTruthy();
    expect(document.querySelector('.tile .mark')).toBeNull();
    expect(document.querySelector('.tile svg')).not.toBeNull();
    page.unmount();
    state.builtIn = true;
    render(Page);
    await card();
    expect(document.querySelector('.tile .mark')).not.toBeNull();
  });
});
