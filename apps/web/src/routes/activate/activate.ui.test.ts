// The code page of device sign-in. A code that came with the link is shown large and has to be confirmed
// before Allow; one typed here isn't asked about again. Allow works after a moment, Deny at once. Once
// answered: Close this window closes the tab, or says so when the browser keeps it open; Enter another
// code goes back to the field.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { state, approve } = vi.hoisted(() => ({
  state: { url: new URL('https://cyex.tv/activate'), client: {} as Record<string, unknown> },
  approve: vi.fn(),
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; } } }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  loadMe: async () => ({ id: 'A1', displayPlatform: 'TWITCH', identities: [{ platform: 'TWITCH', login: 'lumen_fox', displayName: 'lumen_fox', avatar: null }] }),
}));
vi.mock('$lib/device-auth', async (orig) => ({
  ...(await orig<typeof import('$lib/device-auth')>()),
  lookupCode: async () => ({ userCode: 'BCDF-GHJK', client: { name: 'Stream helper', builtIn: false, ownerName: 'dev', description: null, homepage: null, ...state.client }, scopes: [{ id: 'editors.read', description: 'See what editors may do in channels you manage' }] }),
  approveCode: (...a: unknown[]) => approve(...a),
}));

import { EVERY_APP_READS } from '$lib/app-auth';
import { timing } from '$lib/tool/read-first.svelte';
import Page from './+page.svelte';

beforeEach(() => {
  state.url = new URL('https://cyex.tv/activate?code=BCDF-GHJK');
  state.client = {};
  timing.read = 300;
  approve.mockReset().mockResolvedValue('Stream helper');
  vi.spyOn(document, 'hasFocus').mockReturnValue(true);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const allow = () => screen.getByRole('button', { name: /^Allow/ }) as HTMLButtonElement;
const card = () => screen.findByText('See what editors may do in channels you manage');
const question = 'Does this match the code on your device?';

describe('the code page, asking', () => {
  it('shows a link’s code large and waits for it to be confirmed before Allow', async () => {
    render(Page);
    await card();
    expect(screen.getByTestId('link-code').textContent).toBe('BCDF-GHJK');
    expect(screen.getByText(question).parentElement!.textContent).toBe(`${question} If someone sent you this link, choose Deny.`);
    // Read long enough, but not confirmed.
    await new Promise((r) => setTimeout(r, timing.read + 150));
    expect(allow().disabled).toBe(true);
    await fireEvent.click(screen.getByRole('checkbox', { name: 'It’s the code on my device' }));
    await waitFor(() => expect(allow().disabled).toBe(false));
    await fireEvent.click(allow());
    await waitFor(() => expect(approve.mock.calls).toEqual([['BCDF-GHJK', ['editors.read'], true]]));
  });

  it('takes Deny at once', async () => {
    render(Page);
    await card();
    await fireEvent.click(screen.getByRole('button', { name: 'Deny' }));
    await waitFor(() => expect(approve.mock.calls).toEqual([['BCDF-GHJK', ['editors.read'], false]]));
  });

  it('asks nothing more about a code typed here, but still gives a moment to read', async () => {
    state.url = new URL('https://cyex.tv/activate');
    render(Page);
    await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'bcdfghjk' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await card();
    expect(screen.queryByText(question)).toBeNull();
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(allow().disabled).toBe(true);
    await waitFor(() => expect(allow().disabled).toBe(false));
  });
});

describe('the code page, who is asking', () => {
  it('warns about every sign-in, cyex.tv’s own apps too', async () => {
    render(Page);
    await card();
    expect(screen.getByText('Not made by cyex.tv. Only continue if you started this sign-in and trust the app.')).toBeTruthy();
    cleanup();
    state.client = { builtIn: true };
    render(Page);
    await card();
    expect(screen.getByText('Only continue if you started this sign-in.')).toBeTruthy();
    expect(screen.getByText(EVERY_APP_READS)).toBeTruthy();
    expect(screen.getByRole('checkbox', { name: 'It’s the code on my device' })).toBeTruthy();
  });

  it('says an app held to its scopes can do nothing else', async () => {
    state.client = { builtIn: true, onlyScopes: true };
    render(Page);
    await card();
    expect(screen.queryByText(EVERY_APP_READS)).toBeNull();
    expect(screen.getByText('It can’t read or change anything else on your account.')).toBeTruthy();
  });
});

describe('the code page, answered', () => {
  it('closes the window, and says so when the browser keeps it', async () => {
    const close = vi.spyOn(window, 'close').mockImplementation(() => {});
    const user = userEvent.setup();
    render(Page);
    expect(await card()).toBeTruthy();
    await user.click(screen.getByRole('checkbox', { name: 'It’s the code on my device' }));
    await waitFor(() => expect(allow().disabled).toBe(false));
    await user.click(allow());
    await user.click(await screen.findByRole('button', { name: 'Close this window' }));
    expect(close).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(screen.getByText(/kept this tab open/)).toBeTruthy());
    await user.click(screen.getByRole('button', { name: 'Enter another code' }));
    expect(screen.queryByText(/kept this tab open/)).toBeNull();
    expect(screen.getByRole('textbox')).toBeTruthy();
  });
});
