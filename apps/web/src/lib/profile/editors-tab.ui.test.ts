// Your profile → Editors (owner, 2026/11/30): adding starts with the person (suggestions as you
// type, the site's person search), picking one opens the permissions dialog; the pencil on an
// editor opens the same dialog, filled in. No inline tickboxes under the list.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import AccountEditorsPanel from '$lib/admin/AccountEditorsPanel.svelte';
import { ApiError } from '$lib/api';
import { toasts } from '$lib/tool/notices.svelte';
import Section from './sections/EditorsSection.svelte';
import { session } from '$lib/tool/session.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/ME/editors') } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const acc = (id: string, displayName: string) => ({ id, displayName, avatar: null });
const NORA = { account: acc('E1', 'nora'), permissions: ['SETS', 'CHANNELS'], allSets: true, setIds: [], grantedBy: acc('ME', 'me'), grantedAt: '2026-11-20T10:00:00Z' };
const OWNER = { account: acc('O1', 'quietoak'), permissions: ['SETS'], allSets: true, setIds: [], grantedAt: '2026-11-20T10:00:00Z' };
const person = (id: string, name: string) => ({ account: acc(id, name), identities: [{ platform: 'TWITCH', login: name }] });

/** What `removeAccountEditor` answers: false when it removed nobody. */
let removed = true;

beforeEach(() => {
  removed = true;
  toasts.length = 0;
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
  session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions: [], roles: [] } as unknown as typeof session.me;
  gql.mockImplementation(async (doc: unknown, vars: Record<string, unknown>) => {
    const text = String(doc);
    if (text.includes('searchAccounts')) return { searchAccounts: { items: [person('ME', 'me_self'), person('E2', 'lumen_fox'), person('E1', 'nora')], total: 3 } };
    if (text.includes('addAccountEditor')) {
      const input = vars.input as { accountId: string; permissions: string[] };
      return { addAccountEditor: { ...NORA, account: acc(input.accountId, 'lumen_fox'), permissions: input.permissions } };
    }
    if (text.includes('updateAccountEditor')) return { updateAccountEditor: { ...NORA, permissions: vars.permissions } };
    if (text.includes('removeAccountEditor')) return { removeAccountEditor: removed };
    return { accountEditors: [NORA], editorOf: [OWNER], mySets: [] };
  });
});
afterEach(() => {
  cleanup();
  gql.mockReset();
  session.me = null;
});

const dialog = () => document.querySelector('dialog.perms-dialog') as HTMLDialogElement;
const box = (name: string | RegExp) => within(dialog()).getByRole('checkbox', { name, hidden: true }) as HTMLInputElement;

describe('the Editors tab', () => {
  it('has no permission tickboxes before a person is picked, and no inline ones under the list', async () => {
    render(Section);
    await screen.findByText('nora');
    expect(dialog().hasAttribute('open')).toBe(false);
    const outside = screen.queryAllByRole('checkbox', { hidden: true }).filter((b) => !dialog().contains(b));
    expect(outside).toHaveLength(0);
  });

  it('suggests people as you type (not you), and picking one opens the dialog for them', async () => {
    const user = userEvent.setup();
    render(Section);
    await screen.findByText('nora');
    await user.type(screen.getByRole('combobox', { name: 'Add an editor' }), 'lu');
    const option = await screen.findByRole('option', { name: /lumen_fox/ });
    expect(screen.queryByRole('option', { name: /me_self/ })).toBeNull();
    // An existing editor is flagged in the suggestions.
    expect(screen.getByRole('option', { name: /nora/ }).textContent).toMatch(/Editor/);
    await user.click(option);
    expect(dialog().hasAttribute('open')).toBe(true);
    expect(within(dialog()).getByRole('heading').textContent).toMatch(/lumen_fox/);
    expect(box('Edit set emotes').checked).toBe(true);
    await user.click(box('Channels'));
    await user.click(within(dialog()).getByRole('button', { name: 'Add editor' }));
    await waitFor(() => expect(gql.mock.calls.some(([d]) => String(d).includes('addAccountEditor'))).toBe(true));
    const add = gql.mock.calls.find(([d]) => String(d).includes('addAccountEditor'))!;
    expect(add[1]).toEqual({ input: { accountId: 'E2', platform: 'TWITCH', login: 'lumen_fox', permissions: ['EMOTES', 'CHANNELS', 'SCHEDULES'], setIds: [] } });
    await waitFor(() => expect(dialog().hasAttribute('open')).toBe(false));
    expect(await screen.findByText('lumen_fox')).toBeTruthy();
  });

  it('staff send the login the search showed too, and a login that moved asks to pick again', async () => {
    const user = userEvent.setup();
    const base = gql.getMockImplementation()!;
    gql.mockImplementation(async (doc: unknown, vars: Record<string, unknown>) => {
      if (String(doc).includes('addAccountEditor')) throw new ApiError('Not found.', 'not_found');
      return base(doc, vars);
    });
    render(AccountEditorsPanel, { accountId: 'O1', name: 'quietoak' });
    await screen.findByText('nora');
    await user.type(screen.getByRole('combobox', { name: 'Add an editor' }), 'lu');
    await user.click(await screen.findByRole('option', { name: /lumen_fox/ }));
    await user.click(within(dialog()).getByRole('button', { name: 'Add editor' }));
    expect(await within(dialog()).findByText(/Search for them again and pick them\./)).toBeTruthy();
    const add = gql.mock.calls.find(([d]) => String(d).includes('addAccountEditor'))!;
    expect(add[1]).toEqual({ input: { ownerId: 'O1', accountId: 'E2', platform: 'TWITCH', login: 'lumen_fox', permissions: ['EMOTES'] } });
  });

  it('the pencil icon button opens the same dialog, filled in with what they hold', async () => {
    const user = userEvent.setup();
    render(Section);
    const pencil = await screen.findByRole('button', { name: /^Edit permissions for \W?nora\W?$/ });
    // An icon with its tooltip: no visible "Edit" text button any more.
    expect(pencil.querySelector('svg')).not.toBeNull();
    await user.hover(pencil); // the tooltip is built on hover or focus
    expect(pencil.querySelector('.tip')?.textContent).toBe(pencil.getAttribute('aria-label'));
    expect(screen.queryByRole('button', { name: /^Edit$/ })).toBeNull();
    await user.click(pencil);
    expect(dialog().hasAttribute('open')).toBe(true);
    expect(box('Create and manage sets').checked).toBe(true);
    expect(box('Channel settings').checked).toBe(true);
    expect(box('Edit set emotes').checked).toBe(false);
    expect(box('Emote sets').indeterminate).toBe(true);
    expect(box(/^Admin/).indeterminate).toBe(true);
    expect(within(dialog()).getByRole('button', { name: 'Save' })).toBeTruthy();
  });

  it('picking someone who is already an editor opens their filled-in dialog', async () => {
    const user = userEvent.setup();
    render(Section);
    await screen.findByText('nora');
    await user.type(screen.getByRole('combobox', { name: 'Add an editor' }), 'no');
    await user.click(await screen.findByRole('option', { name: /nora/ }));
    expect(box('Channel settings').checked).toBe(true);
    expect(within(dialog()).getByRole('button', { name: 'Save' })).toBeTruthy();
  });

  it('offers staff every permission but the billing ones, and an editor who has one keeps it', async () => {
    const user = userEvent.setup();
    const pencil = async () => user.click(await screen.findByRole('button', { name: /^Edit permissions for \W?nora\W?$/ }));
    const billing = () => within(dialog()).queryAllByRole('checkbox', { name: /billing|payment|manage subscription/i, hidden: true });
    const saved = () => gql.mock.calls.filter(([d]) => String(d).includes('updateAccountEditor')).map(([, vars]) => vars.permissions as string[]);

    const panel = render(AccountEditorsPanel, { accountId: 'O1', name: 'quietoak' });
    await pencil();
    expect(billing()).toEqual([]);
    await user.click(box(/^Admin/));
    await user.click(within(dialog()).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(saved()).toHaveLength(1));
    expect(saved()[0]).toHaveLength(8);
    expect(saved()[0].filter((p) => p.startsWith('BILLING_'))).toEqual([]);
    panel.unmount();

    const base = gql.getMockImplementation()!;
    gql.mockImplementation(async (doc: unknown, vars: Record<string, unknown>) =>
      String(doc).includes('accountEditors') ? { accountEditors: [{ ...NORA, permissions: ['SETS', 'BILLING_PAYMENT'] }] } : base(doc, vars));
    const again = render(AccountEditorsPanel, { accountId: 'O1', name: 'quietoak' });
    await pencil();
    expect(box('Manage payment methods').checked).toBe(true);
    expect(box('Manage payment methods').disabled).toBe(true);
    expect(within(dialog()).queryByRole('checkbox', { name: 'Manage subscription', hidden: true })).toBeNull();
    await user.click(box(/^Admin/));
    await user.click(within(dialog()).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(saved()).toHaveLength(2));
    expect(saved()[1].filter((p) => p.startsWith('BILLING_'))).toEqual(['BILLING_PAYMENT']);
    again.unmount();

    // The account's owner still gives them.
    gql.mockImplementation(base);
    render(Section);
    await pencil();
    expect(box('Manage payment methods').disabled).toBe(false);
    expect(box('Manage subscription').disabled).toBe(false);
  });

  const press = async (user: ReturnType<typeof userEvent.setup>, label: string) => {
    await user.click(await screen.findByRole('button', { name: label }));
    await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: label }));
  };
  const removals = () => gql.mock.calls.filter(([d]) => String(d).includes('removeAccountEditor')).map(([, vars]) => vars);

  it('Leave takes you off the owner’s account', async () => {
    const user = userEvent.setup();
    render(Section);
    await screen.findByText('quietoak');
    await press(user, 'Leave');
    await waitFor(() => expect(screen.queryByText('quietoak')).toBeNull());
    expect(removals()).toEqual([{ ownerId: 'O1', accountId: 'ME' }]);
    expect(toasts.map((t) => [t.error, t.text.replace(/[\u2068\u2069]/g, '')])).toEqual([[false, 'You no longer edit quietoak’s account.']]);
  });

  it('an answer that nobody was removed is a failure, and the row stays', async () => {
    removed = false;
    const user = userEvent.setup();
    const page = render(Section);
    await screen.findByText('quietoak');
    await press(user, 'Leave');
    await waitFor(() => expect(toasts.some((t) => t.error && /Couldn’t leave/.test(t.text))).toBe(true));
    expect(screen.getByText('quietoak')).toBeTruthy();
    await press(user, 'Remove');
    await waitFor(() => expect(toasts.some((t) => t.error && /Couldn’t remove/.test(t.text))).toBe(true));
    expect(screen.getByText('nora')).toBeTruthy();
    expect(toasts.every((t) => t.error)).toBe(true);
    page.unmount();

    // The same button on the staff account page.
    toasts.length = 0;
    render(AccountEditorsPanel, { accountId: 'O1', name: 'quietoak' });
    await screen.findByText('nora');
    await press(user, 'Remove');
    await waitFor(() => expect(toasts.map((t) => t.error)).toEqual([true]));
    expect(screen.getByText('nora')).toBeTruthy();
  });
});
