// Bulk grant: two logins of one account are one recipient (counted once, granted once), the
// counts add up to the lines entered, and Check with an empty box says what is missing.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const held = vi.hoisted(() => new Set<string>());
/** Set: the next grant waits until it is called. */
let hold: { release: () => void } | null = null;
const acct = (id: string, name: string) => ({ id, displayName: name, avatar: null });

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/grants'), params: {}, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadCatalog: async () => ({ badges: new Map([['b1', { id: 'b1', name: 'Early' }]]), paints: new Map() }),
}));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'AccountsByLogin':
        return { accountsByLogin: (vars.logins as string[]).map((login) => (login.includes('ghost') ? { login, account: null, problem: 'NOT_FOUND' } : { login, account: acct(`A-${login.replace(/^\w+:/, '')}`, login.replace(/^\w+:/, '')), problem: null })) };
      case 'AllRoles': return { roles: [{ id: 'R1', name: 'Head of staff', assignable: true }, { id: 'R2', name: 'Helper', assignable: true }] };
      case 'GrantCosmetic':
        if (hold) await new Promise<void>((release) => (hold!.release = release));
        return {};
      default: return {};
    }
  }),
}));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: [] } },
  can: (k: string) => held.has(k),
}));

import { toasts } from '$lib/tool/notices.svelte';
import Page from './+page.svelte';

beforeEach(() => {
  calls.length = 0;
  hold = null;
  toasts.length = 0;
  held.clear();
  held.add('cosmetics.grant');
});

describe('bulk grant', () => {
  it('merges two logins of one account and counts every line once', async () => {
    render(Page);
    const box = await screen.findByRole('textbox', { name: /Logins/ });
    await fireEvent.input(box, { target: { value: 'nora_byte\ntwitch:nora_byte\nghost' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Check logins' }));
    await waitFor(() => expect(calls.some((c) => c.op === 'AccountsByLogin')).toBe(true));
    const panel = await screen.findByRole('complementary', { name: 'Summary' });
    await within(panel).findByText('Repeated logins');
    // 3 lines = 1 account + 1 repeat + 1 not found.
    expect(within(panel).getByText('Logins entered').nextElementSibling!.textContent).toBe('3');
    expect(within(panel).getByText('Accounts found').nextElementSibling!.textContent).toBe('1');
    expect(within(panel).getByText('Repeated logins').nextElementSibling!.textContent).toBe('1');
    expect(within(panel).getByText('Not found').nextElementSibling!.textContent).toBe('1');
    expect(within(panel).getByRole('button', { name: 'Grant to 1' })).toBeTruthy();
  });

  it('asks for a login when the box is empty', async () => {
    render(Page);
    await screen.findByRole('textbox', { name: /Logins/ });
    await fireEvent.click(screen.getByRole('button', { name: 'Check logins' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Enter at least one login.');
    expect(calls.some((c) => c.op === 'AccountsByLogin')).toBe(false);
  });

  const grantTo = async (n: number) => {
    render(Page);
    const box = await screen.findByRole('textbox', { name: /Logins/ });
    await fireEvent.input(box, { target: { value: Array.from({ length: n }, (_, i) => `user${i}`).join('\n') } });
    await fireEvent.click(screen.getByRole('button', { name: 'Check logins' }));
    const panel = await screen.findByRole('complementary', { name: 'Summary' });
    return within(panel).findByRole('button', { name: `Grant to ${n}` });
  };
  const grants = () => calls.filter((c) => c.op === 'GrantCosmetic').length;

  it('grants to ten accounts or fewer with one click', async () => {
    await fireEvent.click(await grantTo(10));
    await waitFor(() => expect(grants()).toBe(10));
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('asks once more, naming the count, above ten', async () => {
    await fireEvent.click(await grantTo(11));
    expect(grants()).toBe(0);
    const ask = await screen.findByRole('alertdialog');
    await fireEvent.click(within(ask).getByRole('button', { name: 'Grant to 11 accounts' }));
    await waitFor(() => expect(grants()).toBe(11));
  });

  it('gives every account what was picked when the run started, and the type can’t change meanwhile', async () => {
    held.add('roles.assign');
    const button = await grantTo(3);
    hold = { release: () => {} };
    await fireEvent.click(button);
    await waitFor(() => expect(grants()).toBe(1));
    const role = screen.getByRole('radio', { name: 'Role' }) as HTMLButtonElement;
    expect(role.disabled).toBe(true);
    await fireEvent.click(role);
    const { release } = hold;
    hold = null;
    release();
    await waitFor(() => expect(grants()).toBe(3));
    expect(calls.some((c) => c.op === 'AssignRole')).toBe(false);
    expect(calls.filter((c) => c.op === 'GrantCosmetic').map((c) => c.vars.input.cosmeticId)).toEqual(['b1', 'b1', 'b1']);
    await waitFor(() => expect(toasts.map((t) => t.text)).toEqual(['Granted Early to 3 accounts.']));
    expect(role.disabled).toBe(false);
  });

  it('starts a role grant with no role picked, and asks before it gives one', async () => {
    held.add('roles.assign');
    await grantTo(2);
    await fireEvent.click(screen.getByRole('radio', { name: 'Role' }));
    const pick = screen.getByRole('combobox', { name: 'Role' }) as HTMLSelectElement;
    expect(pick.selectedOptions[0].textContent).toBe('Pick a role');
    const give = () => within(screen.getByRole('complementary', { name: 'Summary' })).getByRole('button', { name: 'Grant to 2' }) as HTMLButtonElement;
    expect(give().disabled).toBe(true);
    await fireEvent.change(pick, { target: { value: 'R2' } });
    await fireEvent.click(give());
    expect(calls.some((c) => c.op === 'AssignRole')).toBe(false);
    const ask = await screen.findByRole('alertdialog');
    expect(ask.textContent!.replace(/[\u2068\u2069]/g, '')).toContain('Helper for 2 accounts');
    await fireEvent.click(within(ask).getByRole('button', { name: 'Grant to 2' }));
    await waitFor(() => expect(calls.filter((c) => c.op === 'AssignRole').map((c) => c.vars)).toEqual([{ accountId: 'A-user0', roleId: 'R2' }, { accountId: 'A-user1', roleId: 'R2' }]));
  });
});
