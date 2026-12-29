// Uploading as an account you edit (owner, 2026/11/30): your own account is not labelled "(you)";
// the field marks it with the accent star, whose tooltip says "Your account". An upload that will
// belong to someone else says so in plain sight, with that account's logins.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import UploadDropHarness from '../test/UploadDropHarness.svelte';
import { session } from '$lib/tool/session.svelte';
import { upload } from './upload.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/search') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: () => new Promise(() => {}), onSignedOut: () => () => {} }));
const other = vi.hoisted(() => ({ name: 'quietoak', down: false }));
vi.mock('$lib/profile/data.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/profile/data.svelte')>()),
  editorOf: async () => [{ account: { id: 'O1', displayName: other.name, avatar: null }, permissions: ['EMOTE_UPLOAD'], allSets: true, setIds: [] }],
  profileOf: async () => {
    if (other.down) throw new Error('Too many requests.');
    return { identities: [{ platform: 'TWITCH', login: 'quiet_oak_tv', displayName: other.name }, { platform: 'KICK', login: 'oak', displayName: other.name }] };
  },
}));
HTMLDialogElement.prototype.showModal = function () {
  this.setAttribute('open', '');
};

afterEach(() => {
  session.me = null;
  upload.for = null;
  other.name = 'quietoak';
  other.down = false;
});

describe('the Uploading as field', () => {
  it('names your account plainly and marks it with the star, not "(you)"', async () => {
    session.me = { id: 'ME', identities: [{ displayName: 'mira' }], permissions: [], roles: [] } as unknown as typeof session.me;
    const user = userEvent.setup();
    render(UploadDropHarness);
    const select = (await screen.findByRole('combobox', { name: 'Uploading as' })) as HTMLSelectElement;
    expect([...select.options].map((o) => o.textContent)).toEqual(['mira', 'quietoak']);
    expect(document.body.textContent).not.toMatch(/\(you\)/);
    const mark = screen.getByTestId('own-account');
    expect(mark.querySelector('svg')).not.toBeNull();
    expect(mark.textContent).toBe('Your account');
    expect(document.getElementById(select.getAttribute('aria-describedby')!)!.textContent).toMatch(/Your account/);
    await user.selectOptions(select, 'O1');
    await waitFor(() => expect(screen.queryByTestId('own-account')).toBeNull());
  });

  it('says who will own the emote, by login and platform, when it isn’t you', async () => {
    session.me = { id: 'ME', identities: [{ displayName: 'mira' }], permissions: [], roles: [] } as unknown as typeof session.me;
    // Opened by a link for an account that goes by your own name.
    other.name = 'mira';
    upload.for = 'O1';
    render(UploadDropHarness);
    const line = await screen.findByTestId('upload-owner');
    await waitFor(() => expect(line.textContent!.replace(/[\u2068\u2069]/g, '')).toBe('mira (quiet_oak_tv on Twitch and oak on Kick) will own this emote, not you. It counts toward both of your hourly upload limits.'));
    expect(line.closest('.sr-only')).toBeNull();
    // Back to your own account: nothing to say.
    await userEvent.setup().selectOptions(screen.getByRole('combobox', { name: 'Uploading as' }), 'ME');
    expect(screen.queryByTestId('upload-owner')).toBeNull();
  });

  it('says when the login couldn’t be read, and reads it again', async () => {
    session.me = { id: 'ME', identities: [{ displayName: 'mira' }], permissions: [], roles: [] } as unknown as typeof session.me;
    other.down = true;
    upload.for = 'O1';
    render(UploadDropHarness);
    expect(await screen.findByText(/Couldn’t load this account’s login/)).toBeTruthy();
    other.down = false;
    await userEvent.setup().click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(screen.getByTestId('upload-owner').textContent).toContain('quiet_oak_tv'));
    expect(screen.queryByText(/Couldn’t load this account’s login/)).toBeNull();
  });
});
