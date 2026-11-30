// Staff on someone else's profile → Editors: read-only (who, and what each may do; no controls)
// with accounts.view_private; with editors.manage_any, the manage panel (add, edit, remove).
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import StaffEditors from './sections/StaffEditors.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const editors = [{ id: 'E1', displayName: 'helper_one', avatar: null }];
const { refuse } = vi.hoisted(() => ({ refuse: { list: false } }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn((doc: unknown) => {
    const text = String(doc);
    if (text.includes('accountEditors') && refuse.list) return Promise.reject(new Error('forbidden'));
    if (text.includes('accountEditors')) return Promise.resolve({ accountEditors: [{ account: { id: 'E1', displayName: 'helper_one', avatar: null }, permissions: ['EMOTES'] }] });
    return Promise.resolve({ accountProfile: { account: { id: 'A1', displayName: 'quietoak', avatar: null }, identities: [], roles: [], activeSets: [], editors, createdAt: '2026-11-08T10:00:00.000Z' } });
  }),
}));

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
});

describe('staff Editors tab', () => {
  it('is read-only without the manage permission', async () => {
    render(StaffEditors, { accountId: 'A1', name: 'quietoak', canManage: false });
    expect(await screen.findByText('helper_one')).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.getByText(/look but not change/)).toBeTruthy();
    // What each editor may do, as the API gives it to accounts.view_private.
    expect(screen.getByText('Edit set emotes')).toBeTruthy();
  });
  it('falls back to the public names when the API refuses the full list', async () => {
    refuse.list = true;
    const { forgetProfile } = await import('./data.svelte');
    forgetProfile();
    render(StaffEditors, { accountId: 'A2', name: 'quietoak', canManage: false });
    expect(await screen.findByText('helper_one')).toBeTruthy();
    expect(screen.queryByText('Edit set emotes')).toBeNull();
    refuse.list = false;
  });
  it('shows the manage controls with it', async () => {
    render(StaffEditors, { accountId: 'A1', name: 'quietoak', canManage: true });
    expect(await screen.findByText('helper_one')).toBeTruthy();
    expect(screen.getAllByRole('button').length).toBeGreaterThan(0);
  });
  it('the pencil opens the permissions dialog filled in; no inline tickboxes, and adding starts with a search', async () => {
    const user = userEvent.setup();
    render(StaffEditors, { accountId: 'A1', name: 'quietoak', canManage: true });
    await screen.findByText('helper_one');
    const dialog = document.querySelector('dialog.perms-dialog') as HTMLDialogElement;
    expect(screen.queryAllByRole('checkbox', { hidden: true }).filter((b) => !dialog.contains(b))).toHaveLength(0);
    expect(screen.getByRole('combobox', { name: 'Add an editor' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /^Edit permissions for \W?helper_one\W?$/ }));
    expect(dialog.hasAttribute('open')).toBe(true);
    expect((within(dialog).getByRole('checkbox', { name: 'Edit set emotes' }) as HTMLInputElement).checked).toBe(true);
    expect((within(dialog).getByRole('checkbox', { name: 'Upload' }) as HTMLInputElement).checked).toBe(false);
    // Staff can't pick sets here: their sets stay as they are.
    expect(within(dialog).queryByRole('button', { name: /Sets they can edit/ })).toBeNull();
  });
});
