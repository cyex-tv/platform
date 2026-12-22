// Staff with only accounts.view_private on someone else's /editors: read-only (who, and what each may
// do; no controls). Managing them is ManageEditors (manage-editors.ui.test.ts).
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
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

describe('staff Editors tab', () => {
  it('is read-only without the manage permission', async () => {
    render(StaffEditors, { accountId: 'A1', name: 'quietoak' });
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
    render(StaffEditors, { accountId: 'A2', name: 'quietoak' });
    expect(await screen.findByText('helper_one')).toBeTruthy();
    expect(screen.queryByText('Edit set emotes')).toBeNull();
    refuse.list = false;
  });
});
