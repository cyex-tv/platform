// Roles on the staff account page: nothing is picked to start with, giving and removing ask first,
// and what is given is the role that was picked when it was confirmed, once.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/users/A1/access'), params: { accountId: 'A1', tab: 'access' }, data: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { session } from '$lib/tool/session.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import Page from './+page.svelte';

const role = (id: string, name: string, position: number) => ({ id, name, description: null, position, permissions: [], denies: [], public: true, invisible: false, color: null, builtIn: null, locked: false, editable: true, movable: true, lockable: false, assignable: true });
const HEAD = role('R1', 'Head of staff', 90);
const HELPER = role('R2', 'Helper', 10);
const op = (doc: unknown) => /(?:query|mutation)\s+(\w+)/.exec(String(doc))?.[1] ?? '';
const calls = (name: string) => gql.mock.calls.filter(([doc]) => op(doc) === name).map(([, vars]) => vars);
/** Set: assigning waits until it is called. */
let release: (() => void) | null = null;
let hold = false;

beforeEach(() => {
  toasts.length = 0;
  hold = false;
  release = null;
  session.me = { id: 'ME', permissions: ['users.view', 'roles.assign'], identities: [{ platform: 'TWITCH', login: 'me', displayName: 'me', platformUserId: '1' }], roles: [] } as unknown as typeof session.me;
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    switch (op(doc)) {
      case 'AdminAccount':
        return { adminAccount: { id: 'A1', displayName: 'nora', avatar: null, createdAt: '2026-11-01T10:00:00Z', uploadsBlocked: false, ticketsBlocked: false, bugReportsBlocked: false, blocked: false, uploadsBlockedUntil: null, ticketsBlockedUntil: null, bugReportsBlockedUntil: null, blockedUntil: null, identities: [] } };
      case 'UserDetails':
        return { accountRoles: [HELPER] };
      case 'AllRoles':
        return { roles: [HEAD, role('R3', 'Reviewer', 50), HELPER] };
      case 'AssignRole':
        if (hold) await new Promise<void>((r) => (release = r));
        return { assignRole: true };
      case 'UnassignRole':
        return { unassignRole: true };
      default:
        return new Promise(() => {});
    }
  });
});

const pick = async () => (await screen.findByRole('combobox', { name: 'Role to assign' })) as HTMLSelectElement;
/** The button beside the list, not the one in the question it opens. */
const button = () => screen.getAllByRole('button', { name: /^Assign/ }).find((b) => b.hasAttribute('aria-haspopup')) as HTMLButtonElement;
const ask = () => screen.findByRole('alertdialog');

describe('roles on the staff account page', () => {
  it('starts with no role picked', async () => {
    render(Page);
    expect((await pick()).selectedOptions[0].textContent).toBe('Pick a role');
    expect(button().disabled).toBe(true);
  });

  it('gives the role that was picked, once, after a question that names it', async () => {
    hold = true;
    render(Page);
    const select = await pick();
    await fireEvent.change(select, { target: { value: 'R3' } });
    await fireEvent.click(button());
    expect(calls('AssignRole')).toEqual([]);
    const bubble = await ask();
    expect(bubble.textContent!.replace(/[\u2068\u2069]/g, '')).toContain('Reviewer for nora');
    await fireEvent.click(within(bubble).getByRole('button', { name: 'Assign role' }));
    // While it is on its way nothing else can be given or picked.
    await waitFor(() => expect(button().disabled).toBe(true));
    expect(select.disabled).toBe(true);
    await fireEvent.click(button());
    release!();
    await waitFor(() => expect(toasts.map((t) => t.text.replace(/[\u2068\u2069]/g, ''))).toEqual(['Reviewer assigned.']));
    expect(calls('AssignRole')).toEqual([{ accountId: 'A1', roleId: 'R3' }]);
    // The list doesn't move on to another role.
    expect(select.value).toBe('');
    expect(button().disabled).toBe(true);
  });

  it('asks before it removes one', async () => {
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: 'Remove Helper' }));
    expect(calls('UnassignRole')).toEqual([]);
    await fireEvent.click(within(await ask()).getByRole('button', { name: 'Remove' }));
    await waitFor(() => expect(calls('UnassignRole')).toEqual([{ accountId: 'A1', roleId: 'R2' }]));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Remove Helper' })).toBeNull());
  });
});
