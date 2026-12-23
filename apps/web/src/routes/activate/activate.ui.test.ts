// The code page once answered: Close this window closes the tab, or says so when the browser
// keeps it open; Enter another code goes back to the field.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('https://cyex.tv/activate?code=BCDF-GHJK') } }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  loadMe: async () => ({ id: 'A1', displayPlatform: 'TWITCH', identities: [{ platform: 'TWITCH', login: 'lumen_fox', displayName: 'lumen_fox', avatar: null }] }),
}));
vi.mock('$lib/device-auth', async (orig) => ({
  ...(await orig<typeof import('$lib/device-auth')>()),
  lookupCode: async () => ({ userCode: 'BCDF-GHJK', client: { name: 'Stream helper', builtIn: false, ownerName: 'dev', description: null, homepage: null }, scopes: [{ id: 'editors.read', description: 'See what editors may do in channels you manage' }] }),
  approveCode: async () => 'Stream helper',
}));

import Page from './+page.svelte';

afterEach(() => vi.restoreAllMocks());

describe('the code page, answered', () => {
  it('closes the window, and says so when the browser keeps it', async () => {
    const close = vi.spyOn(window, 'close').mockImplementation(() => {});
    const user = userEvent.setup();
    render(Page);
    expect(await screen.findByText('See what editors may do in channels you manage')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /^Allow/ }));
    await user.click(await screen.findByRole('button', { name: 'Close this window' }));
    expect(close).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(screen.getByText(/kept this tab open/)).toBeTruthy());
    await user.click(screen.getByRole('button', { name: 'Enter another code' }));
    expect(screen.queryByText(/kept this tab open/)).toBeNull();
    expect(screen.getByRole('textbox')).toBeTruthy();
  });
});
