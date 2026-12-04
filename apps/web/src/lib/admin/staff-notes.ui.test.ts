// Staff notes on an account: reading needs a notes permission, adding users.notes_add and deleting
// users.notes_delete (or the broad users.notes for all three).
import { render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import StaffNotes from './StaffNotes.svelte';

const { gql, perms } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  can: (p: string) => perms.has(p),
  session: { me: { id: 'ME', permissions: [] } },
}));

const NOTE = { id: 'N1', authorId: 'ME', body: 'Asked to be watched.', createdAt: '2026-12-01T10:00:00Z' };

beforeEach(() => {
  gql.mockReset();
  gql.mockResolvedValue({ staffNotes: [NOTE] });
  perms.clear();
});

describe('staff notes by permission', () => {
  it('users.notes_view reads the notes without the field or Delete', async () => {
    perms.add('users.notes_view');
    render(StaffNotes, { accountId: 'A1' });
    await screen.findByText('Asked to be watched.');
    expect(screen.queryByRole('button', { name: 'Add note' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });

  it('users.notes_add shows the field but not Delete', async () => {
    perms.add('users.notes_add');
    render(StaffNotes, { accountId: 'A1' });
    await screen.findByText('Asked to be watched.');
    expect(screen.getByRole('button', { name: 'Add note' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });

  it('users.notes_delete shows Delete on your own note but not the field', async () => {
    perms.add('users.notes_delete');
    render(StaffNotes, { accountId: 'A1' });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Delete' })).toBeTruthy());
    expect(screen.queryByRole('button', { name: 'Add note' })).toBeNull();
  });

  it('the broad users.notes keeps both', async () => {
    perms.add('users.notes');
    render(StaffNotes, { accountId: 'A1' });
    await screen.findByText('Asked to be watched.');
    expect(screen.getByRole('button', { name: 'Add note' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete' })).toBeTruthy();
  });
});
