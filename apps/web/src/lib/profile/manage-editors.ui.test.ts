// /users/<id>/editors (owner rule 2026/12/22): an editor holding EDITORS manages the account's
// editors within what they hold, staff with editors.manage_any with everything but billing, staff with only
// accounts.view_private read them, the owner is sent to Settings → Editors, and anyone else gets a
// missing-permissions banner and nothing more.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Manage from './sections/ManageEditors.svelte';
import { forgetProfile } from './data.svelte';
import { NOBODY, type Relation } from './rows';
import { session } from '$lib/tool/session.svelte';

const { gql, goto } = vi.hoisted(() => ({ gql: vi.fn(), goto: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/A1/editors') } }));
vi.mock('$app/navigation', () => ({ goto, invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const acc = (id: string, displayName: string) => ({ id, displayName, avatar: null });
const NORA = { account: acc('E1', 'nora'), permissions: ['SETS'], allSets: true, setIds: [], grantedBy: acc('A1', 'quietoak'), grantedAt: '2026-11-20T10:00:00Z' };
const ME = { account: acc('ME', 'me'), permissions: ['EDITORS', 'SETS'], allSets: false, setIds: ['S1'], grantedBy: acc('A1', 'quietoak'), grantedAt: '2026-11-20T10:00:00Z' };
const SET = { id: 'S1', name: 'Main', kind: 'NORMAL', owner: { id: 'A1' } };
const signIn = (permissions: string[] = []) => {
  session.me = { id: 'ME', identities: [{ displayName: 'me' }], permissions, roles: [] } as unknown as typeof session.me;
  session.known = true;
};
const props = (relation: Relation) => ({ accountId: 'A1', name: 'quietoak', relation, known: true });

beforeEach(() => {
  forgetProfile();
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  gql.mockImplementation(async (doc: unknown) => {
    const text = String(doc);
    if (text.includes('query EditorOf')) return { editorOf: [{ account: acc('A1', 'quietoak'), permissions: ['EDITORS', 'SETS'], allSets: false }] };
    if (text.includes('editorSets')) return { editorChannels: [], editorSets: [SET] };
    if (text.includes('accountEditors')) return { accountEditors: [NORA, ME] };
    return { accountProfile: null };
  });
});
afterEach(() => {
  cleanup();
  gql.mockReset();
  goto.mockReset();
  session.me = null;
});

describe('Manage editors', () => {
  it('shows a missing-permissions banner and nothing else to someone without the permission', async () => {
    signIn();
    render(Manage, props({ mine: false, perms: new Set(['EMOTES']) }));
    expect(screen.getByRole('alert').textContent).toMatch(/Missing permissions/);
    expect(screen.queryByText('nora')).toBeNull();
    expect(screen.queryByRole('combobox')).toBeNull();
    expect(gql.mock.calls.some(([d]) => String(d).includes('accountEditors'))).toBe(false);
  });

  it('asks the signed out to sign in, and shows them nothing', () => {
    session.known = true;
    render(Manage, props(NOBODY));
    expect(screen.getByRole('alert').textContent).toMatch(/Missing permissions/);
    expect(screen.getByRole('link', { name: 'Sign in' })).toBeTruthy();
    expect(gql).not.toHaveBeenCalled();
  });

  it('waits for the session and grants before deciding, so an editor never sees the banner', () => {
    signIn();
    render(Manage, { ...props({ mine: false, perms: new Set() }), known: false });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('status').textContent).toMatch(/Loading/);
  });

  it('says your permissions couldn’t be read, with Try again, instead of that you have none', async () => {
    signIn();
    const onretry = vi.fn();
    render(Manage, { ...props({ mine: false, perms: new Set() }), unread: true, onretry });
    expect(screen.getByRole('alert').textContent).toMatch(/Couldn’t load your permissions/);
    expect(screen.queryByText(/Missing permissions/)).toBeNull();
    await userEvent.setup().click(screen.getByRole('button', { name: 'Try again' }));
    expect(onretry).toHaveBeenCalledTimes(1);
  });

  it('sends the owner to Settings → Editors', async () => {
    signIn();
    render(Manage, props({ mine: true, perms: new Set(['EDITORS']) }));
    await waitFor(() => expect(goto).toHaveBeenCalledWith('/me/settings/editors', { replaceState: true }));
  });

  it('lets an editor holding EDITORS manage them, within their own permissions and sets', async () => {
    signIn();
    const user = userEvent.setup();
    render(Manage, props({ mine: false, perms: new Set(['EDITORS', 'SETS']) }));
    expect(await screen.findByText('nora')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Manage editors' })).toBeTruthy();
    // No Editing for column: this is someone else's account.
    expect(screen.queryByText('Editing for')).toBeNull();
    expect(gql.mock.calls.find(([d]) => String(d).includes('accountEditors'))?.[1]).toEqual({ accountId: 'A1' });
    await user.click(screen.getByRole('button', { name: /^Edit permissions for \W?nora\W?$/ }));
    const dialog = document.querySelector('dialog.perms-dialog') as HTMLDialogElement;
    expect(dialog.hasAttribute('open')).toBe(true);
    // Only the permissions the editor holds can be ticked; the rest show, disabled.
    const box = (name: string | RegExp) => within(dialog).getByRole('checkbox', { name, hidden: true }) as HTMLInputElement;
    expect(box(/^Channel settings/).disabled).toBe(true);
    expect(box(/^Create and manage sets/).disabled).toBe(false);
    expect(within(dialog).getByText('Every permission you can grant')).toBeTruthy();
  });

  it('gives staff with editors.manage_any the same page with every permission but the billing ones, and view_private a read-only list', async () => {
    signIn(['editors.manage_any']);
    render(Manage, props({ mine: false, perms: new Set(), staff: { view: false, editors: true } }));
    expect(await screen.findByText('nora')).toBeTruthy();
    expect(screen.getByText(/each change is audited/)).toBeTruthy();
    await userEvent.setup().click(screen.getByRole('button', { name: /^Edit permissions for \W?nora\W?$/ }));
    const boxes = within(document.querySelector('dialog.perms-dialog') as HTMLElement).getAllByRole('checkbox', { hidden: true }) as HTMLInputElement[];
    expect(boxes.every((b) => !b.disabled)).toBe(true);
    const names = boxes.map((b) => b.closest('label')?.textContent?.trim() ?? '');
    expect(names).toContain('Manage editors');
    expect(names.filter((n) => /billing|payment|subscription/i.test(n))).toEqual([]);
    cleanup();
    forgetProfile();
    signIn(['accounts.view_private']);
    render(Manage, props({ mine: false, perms: new Set(), staff: { view: true, editors: false } }));
    expect(await screen.findByText('nora')).toBeTruthy();
    expect(screen.getByText(/look but not change/)).toBeTruthy();
    expect(screen.queryByRole('combobox')).toBeNull();
  });
});
