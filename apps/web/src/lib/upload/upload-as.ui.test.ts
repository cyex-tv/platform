// Uploading as an account you edit (owner, 2026/11/30): your own account is not labelled "(you)";
// the field marks it with the accent star, whose tooltip says "Your account".
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import UploadDropHarness from '../test/UploadDropHarness.svelte';
import { session } from '$lib/tool/session.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/search') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: () => new Promise(() => {}), onSignedOut: () => () => {} }));
vi.mock('$lib/profile/data.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/profile/data.svelte')>()),
  editorOf: async () => [{ account: { id: 'O1', displayName: 'quietoak', avatar: null }, permissions: ['EMOTE_UPLOAD'], allSets: true, setIds: [] }],
}));
HTMLDialogElement.prototype.showModal = function () {
  this.setAttribute('open', '');
};

afterEach(() => {
  session.me = null;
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
});
