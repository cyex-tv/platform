import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const role = (o: Record<string, unknown>) => ({ description: null, position: 10, permissions: [], denies: [], public: false, invisible: false, builtIn: null, editable: true, assignable: true, ...o });
const ROLES = [
  role({ id: 'R1', name: 'Moderator', position: 50, permissions: ['emotes.review'], color: '#3b82f6' }),
  role({ id: 'RU', name: 'User', position: 0, builtIn: 'USER', permissions: ['emotes.upload'] }),
];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/roles') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'Roles': return { roles: ROLES, permissions: ['emotes.upload', 'emotes.review', 'users.block'] };
      case 'AccountRoles': return { accountRoles: [] };
      case 'RoleLimits': case 'LimitDefaults': return { roleLimits: [], limitDefaults: [] };
      case 'UpdateRole': return { updateRole: { id: vars.id } };
      case 'DeleteRole': ROLES.splice(0, 1); return { deleteRole: true };
      case 'CreateRole': return { createRole: { id: 'NEW' } };
      default: return { entitlementHolders: [] };
    }
  }),
}));
const perms = vi.hoisted(() => ({ has: [] as string[] }));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', identities: [], permissions: ['emotes.upload', 'emotes.review', 'users.block', 'roles.manage'] } },
  can: (k: string) => perms.has.includes(k),
}));

import { goto } from '$app/navigation';
import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  perms.has = ['emotes.upload', 'emotes.review', 'users.block', 'roles.manage'];
  ROLES[0] = role({ id: 'R1', name: 'Moderator', position: 50, permissions: ['emotes.review'], color: '#3b82f6' });
  calls.length = 0;
  state.url = new URL('http://localhost/admin/roles');
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('the role editor sends allows, denies and invisible', () => {
  it('Deny puts the permission in denies and not in permissions', async () => {
    const user = userEvent.setup();
    render(Page);
    await screen.findByRole('list', { name: 'Roles' });
    await user.click(screen.getByRole('button', { name: /New role/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New role' });
    await user.type(within(dialog).getByLabelText('Name'), 'Muted');
    await user.click(within(within(dialog).getByRole('radiogroup', { name: 'Upload emotes' })).getByRole('radio', { name: 'Deny' }));
    await user.click(within(within(dialog).getByRole('radiogroup', { name: 'Review uploads' })).getByRole('radio', { name: 'Allow' }));
    expect(within(dialog).getByText(/1 allowed · 1 denied/)).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('CreateRole')).toBeTruthy());
    const input = sent('CreateRole').input;
    expect(input.denies).toEqual(['emotes.upload']);
    expect(input.permissions).toEqual(['emotes.review']);
    expect(input.invisible).toBe(false);
  });

  it('a new role shows on profiles; the Visibility choice sends public and invisible together', async () => {
    const user = userEvent.setup();
    render(Page);
    await screen.findByRole('list', { name: 'Roles' });
    await user.click(screen.getByRole('button', { name: /New role/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New role' });
    await user.type(within(dialog).getByLabelText('Name'), 'Quiet');
    const vis = within(dialog).getByRole('group', { name: 'Visibility' });
    expect((within(vis).getByRole('radio', { name: /On profiles/ }) as HTMLInputElement).checked).toBe(true);
    await user.click(within(vis).getByRole('radio', { name: /Invisible/ }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('CreateRole')).toBeTruthy());
    expect(sent('CreateRole').input).toMatchObject({ invisible: true, public: false });
  });

  it('editing a role sends both lists, moving an allow to a deny', async () => {
    const user = userEvent.setup();
    state.url = new URL('http://localhost/admin/roles?role=R1');
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit' }));
    const dialog = await screen.findByRole('dialog', { name: /Edit .*Moderator/ });
    const review = within(dialog).getByRole('radiogroup', { name: 'Review uploads' });
    expect(within(review).getByRole('radio', { name: 'Allow' }).getAttribute('aria-checked')).toBe('true');
    await user.click(within(review).getByRole('radio', { name: 'Deny' }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateRole')).toBeTruthy());
    expect(sent('UpdateRole').input).toMatchObject({ permissions: [], denies: ['emotes.review'], invisible: false });
  });

  it('the User role offers no Deny', async () => {
    const user = userEvent.setup();
    state.url = new URL('http://localhost/admin/roles?role=RU');
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit' }));
    const dialog = await screen.findByRole('dialog', { name: /Edit .*User/ });
    expect(within(dialog).queryByRole('radio', { name: 'Deny' })).toBeNull();
    expect(within(dialog).getByText(/Deny isn’t available here/)).toBeTruthy();
  });

  it('deleting the picked role names it in the confirm, clears ?role and focuses the next role', async () => {
    const user = userEvent.setup();
    state.url = new URL('http://localhost/admin/roles?role=R1');
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Delete Moderator' }));
    await user.click(await screen.findByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(sent('DeleteRole')).toEqual({ id: 'R1' }));
    await waitFor(() => expect(goto).toHaveBeenCalledWith('/admin/roles', expect.anything()));
    await waitFor(() => expect(document.activeElement).toBe(document.querySelector('[data-item="RU"]')));
  });
});

describe('the role editor sets the colour', () => {
  it('a preset or typed hex is sent as #rrggbb; clearing it sends an empty string on update', async () => {
    const user = userEvent.setup();
    render(Page);
    await screen.findByRole('list', { name: 'Roles' });
    await user.click(screen.getByRole('button', { name: /New role/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New role' });
    await user.type(within(dialog).getByLabelText('Name'), 'Tinted');
    expect(within(dialog).getByText(/Optional/)).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Blue' }));
    expect((within(dialog).getByLabelText('Hex color') as HTMLInputElement).value).toBe('#3b82f6');
    expect(within(dialog).getByText(/Readable on both themes/)).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('CreateRole')).toBeTruthy());
    expect(sent('CreateRole').input.color).toBe('#3b82f6');
  });

  it('warns about a colour that is faint on one theme and refuses a malformed one', async () => {
    const user = userEvent.setup();
    render(Page);
    await screen.findByRole('list', { name: 'Roles' });
    await user.click(screen.getByRole('button', { name: /New role/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New role' });
    await user.type(within(dialog).getByLabelText('Name'), 'Pale');
    const hex = within(dialog).getByLabelText('Hex color');
    await user.type(hex, 'FFFFFF');
    expect(within(dialog).getByText(/Low contrast on light theme/)).toBeTruthy();
    await user.clear(hex);
    await user.type(hex, '#12');
    expect(within(dialog).getByText('Use a hex color like #3b82f6.')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    expect(sent('CreateRole')).toBeUndefined();
  });

  it('editing shows the current colour and Clear sends an empty string', async () => {
    const user = userEvent.setup();
    state.url = new URL('http://localhost/admin/roles?role=R1');
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit' }));
    const dialog = await screen.findByRole('dialog', { name: /Edit .*Moderator/ });
    expect((within(dialog).getByLabelText('Hex color') as HTMLInputElement).value).toBe('#3b82f6');
    await user.click(within(dialog).getByRole('button', { name: 'Clear' }));
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateRole')).toBeTruthy());
    expect(sent('UpdateRole').input.color).toBe('');
  });
});

describe('roles.limits without roles.manage', () => {
  it('opens a limits-only editor and offers no New role or role edit', async () => {
    perms.has = ['roles.limits'];
    ROLES[0] = role({ id: 'R1', name: 'Moderator', position: 50, permissions: ['emotes.review'], editable: false });
    const user = userEvent.setup();
    state.url = new URL('http://localhost/admin/roles?role=R1');
    render(Page);
    await screen.findByRole('list', { name: 'Roles' });
    expect(screen.queryByRole('button', { name: /New role/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    await user.click(await screen.findByRole('button', { name: /Edit limits/ }));
    const dialog = await screen.findByRole('dialog', { name: /Edit limits of .*Moderator/ });
    expect(within(dialog).queryByLabelText('Name')).toBeNull();
    expect(within(dialog).queryByRole('radiogroup', { name: 'Review uploads' })).toBeNull();
    expect(within(dialog).getByText('Limits')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateRole')).toBeUndefined());
  });
});
