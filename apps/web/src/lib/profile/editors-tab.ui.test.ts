// Your profile → Editors (owner, 2026/11/30): adding starts with the person (suggestions as you
// type, the site's person search), picking one opens the permissions dialog; the pencil on an
// editor opens the same dialog, filled in. No inline tickboxes under the list.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Section from './sections/EditorsSection.svelte';
import { session } from '$lib/tool/session.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/ME/editors') } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const acc = (id: string, displayName: string) => ({ id, displayName, avatar: null });
const NORA = { account: acc('E1', 'nora'), permissions: ['SETS', 'CHANNELS'], allSets: true, setIds: [], grantedBy: acc('ME', 'me'), grantedAt: '2026-11-20T10:00:00Z' };
const person = (id: string, name: string) => ({ account: acc(id, name), identities: [{ platform: 'TWITCH', login: name }] });

beforeEach(() => {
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
    return { accountEditors: [NORA], editorOf: [], mySets: [] };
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
    expect(add[1]).toEqual({ input: { accountId: 'E2', permissions: ['EMOTES', 'CHANNELS', 'SCHEDULES'], setIds: [] } });
    await waitFor(() => expect(dialog().hasAttribute('open')).toBe(false));
    expect(await screen.findByText('lumen_fox')).toBeTruthy();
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
});
