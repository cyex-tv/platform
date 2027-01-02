// "Message" on the users list and on one account's page: there with users.message only, opening
// the same form with the people filled in.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
const goto = vi.hoisted(() => vi.fn());
const at = vi.hoisted(() => ({ url: new URL('http://localhost/admin/users?name=oak'), params: {} as Record<string, string> }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto, beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { get url() { return at.url; }, get params() { return at.params; }, data: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import Account from '../../../routes/(tool)/admin/users/[accountId]/[[tab]]/+page.svelte';
import Users from '../../../routes/(tool)/admin/users/+page.svelte';
import { session } from '$lib/tool/session.svelte';

const op = (doc: unknown) => /(?:query|mutation)\s+(\w+)/.exec(String(doc))?.[1] ?? '';
const calls = (name: string) => gql.mock.calls.filter(([doc]) => op(doc) === name).map(([, vars]) => vars);
const as = (...permissions: string[]) => {
  session.me = { id: 'ME', permissions, identities: [] } as unknown as typeof session.me;
};
const people = [
  { account: { id: 'A1', displayName: 'Oak', avatar: null }, identities: [] },
  { account: { id: 'A2', displayName: 'Oakley', avatar: null }, identities: [] },
];

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    switch (op(doc)) {
      case 'FindPeople':
        return { searchAccounts: { items: people, total: 2 } };
      case 'PublicAccount':
        return { account: { id: 'A1', displayName: 'Oak', avatar: null } };
      case 'AdminAccount':
        return { adminAccount: { id: 'A1', displayName: 'Oak', avatar: null, createdAt: '2026-11-01T10:00:00Z', uploadsBlocked: false, ticketsBlocked: false, bugReportsBlocked: false, blocked: false, uploadsBlockedUntil: null, ticketsBlockedUntil: null, bugReportsBlockedUntil: null, blockedUntil: null, identities: [] } };
      case 'UserDetails':
        return { accountRoles: [] };
      case 'StaffMessages':
        return { staffMessages: [] };
      default:
        return new Promise(() => {});
    }
  });
});

describe('message the ticked accounts', () => {
  beforeEach(() => {
    at.url = new URL('http://localhost/admin/users?name=oak');
    at.params = {};
  });

  it('fills the form with who is ticked', async () => {
    as('users.message');
    render(Users);
    await fireEvent.click(await screen.findByRole('checkbox', { name: 'Select Oak' }));
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Select Oakley' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Message' }));
    const to = within(await screen.findByRole('dialog', { name: 'New message' })).getByRole('list', { name: 'Recipients' });
    expect([...to.querySelectorAll('bdi')].map((b) => b.textContent)).toEqual(['Oak', 'Oakley']);
  });

  it('lists every match on Enter when nobody was picked', async () => {
    as('users.message');
    at.url = new URL('http://localhost/admin/users');
    render(Users);
    const field = screen.getByRole('combobox', { name: 'Find an account' });
    field.focus();
    await fireEvent.input(field, { target: { value: 'oa k' } });
    await fireEvent.keyDown(field, { key: 'Enter' });
    expect(goto).toHaveBeenCalledWith('/admin/users?name=oa%20k', { keepFocus: true });
  });

  it('has no ticks without the permission', async () => {
    as('users.view', 'users.messages_view');
    render(Users);
    await screen.findByRole('list', { name: 'Accounts' });
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.queryByRole('dialog', { hidden: true })).toBeNull();
  });
});

describe('the account page', () => {
  beforeEach(() => {
    at.url = new URL('http://localhost/admin/users/A1/moderation');
    at.params = { accountId: 'A1', tab: 'moderation' };
  });

  it('with only send: a Message button that fills them in, and no list', async () => {
    as('users.message');
    at.url = new URL('http://localhost/admin/users/A1');
    render(Account);
    await fireEvent.click(await screen.findByRole('button', { name: 'Message' }));
    const to = within(screen.getByRole('dialog', { name: 'New message' })).getByRole('list', { name: 'Recipients' });
    expect(to.textContent).toContain('Oak');
    expect(calls('StaffMessages')).toEqual([]);
  });

  it('with only view: what they were sent, and no Message button', async () => {
    as('users.messages_view');
    render(Account);
    await screen.findByText('No messages sent to them.');
    await waitFor(() => expect(calls('StaffMessages')).toEqual([{ before: null, accountId: 'A1' }]));
    expect(screen.queryByRole('button', { name: 'Message' })).toBeNull();
  });
});
