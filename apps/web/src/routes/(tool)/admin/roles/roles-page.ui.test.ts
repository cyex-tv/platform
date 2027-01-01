import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const role = (o: Record<string, unknown>): Record<string, any> => ({ description: null, position: 10, permissions: [], denies: [], public: false, invisible: false, builtIn: null, locked: false, editable: true, movable: true, lockable: false, assignable: true, ...o });
const ROLES = [
  role({ id: 'R1', name: 'Moderator', position: 50, permissions: ['emotes.review'], color: '#3b82f6' }),
  role({ id: 'RU', name: 'User', position: 0, builtIn: 'USER', permissions: ['emotes.upload'] }),
];
let LIMITS: { key: string; group: string; default: number; max: number; windowSeconds: number | null; value: number | null }[] = [];
/** Operations whose next answer doesn't come: the limits aren't saved then, a role is. */
const lost = new Set<string>();
/** The roles the signed-in account holds. */
let mineToo: string[] = [];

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
    const at = ROLES.findIndex((r) => r.id === vars?.id);
    if (op === 'UpdateRole') ROLES[at] = role({ ...ROLES[at], ...vars.input });
    if (op === 'SetRoleLocked' && !lost.has(op)) ROLES[at] = role({ ...ROLES[at], locked: vars.locked });
    if (lost.delete(op)) throw new Error('No answer');
    switch (op) {
      case 'Roles': return { roles: ROLES, permissions: ['emotes.upload', 'emotes.review', 'users.block'] };
      case 'AccountRoles': return { accountRoles: mineToo.map((id) => ({ id })) };
      case 'RoleLimits': case 'LimitDefaults': return { roleLimits: LIMITS, limitDefaults: LIMITS };
      case 'UpdateRole': return { updateRole: ROLES[at] };
      case 'SetRoleLocked': return { setRoleLocked: ROLES[at] };
      case 'DeleteRole': ROLES.splice(0, 1); return { deleteRole: true };
      case 'CreateRole': return { createRole: role({ id: 'NEW', ...vars.input }) };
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
  LIMITS = [];
  lost.clear();
  mineToo = [];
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
    expect(sent('UpdateRole').input).toEqual({ permissions: [], denies: ['emotes.review'] });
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

describe('saving a role someone else may be editing too', () => {
  const edit = async () => {
    const user = userEvent.setup();
    state.url = new URL('http://localhost/admin/roles?role=R1');
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit' }));
    return { user, dialog: await screen.findByRole('dialog', { name: /Edit .*Moderator/ }) };
  };
  const save = (dialog: HTMLElement) => within(dialog).getByRole('button', { name: 'Save' });
  /** Until a save that failed is over and the button works again. */
  const over = (dialog: HTMLElement) => waitFor(() => expect((save(dialog) as HTMLButtonElement).disabled).toBe(false));
  const times = (op: string) => calls.filter((c) => c.op === op).length;
  const setLimit = async (user: ReturnType<typeof userEvent.setup>, dialog: HTMLElement) => {
    const box = await within(dialog).findByLabelText(/Emote uploads/);
    await user.clear(box);
    await user.type(box, '50');
  };

  it('sends only the field that was changed, so a colleague’s change to the rest stays', async () => {
    const { user, dialog } = await edit();
    ROLES[0] = role({ id: 'R1', name: 'Head moderator', position: 50, permissions: [], color: '#3b82f6' });
    await user.click(within(dialog).getByRole('button', { name: 'Red' }));
    await user.click(save(dialog));
    await waitFor(() => expect(sent('UpdateRole')).toEqual({ id: 'R1', input: { color: '#e5484d' } }));
  });

  it('saves nothing and says so when someone else changed the permissions meanwhile', async () => {
    const { user, dialog } = await edit();
    ROLES[0] = role({ id: 'R1', name: 'Moderator', position: 50, permissions: [], color: '#3b82f6' });
    await user.click(within(within(dialog).getByRole('radiogroup', { name: 'Upload emotes' })).getByRole('radio', { name: 'Allow' }));
    await user.click(save(dialog));
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/Someone else changed the permissions of this role/);
    expect(sent('UpdateRole')).toBeUndefined();
    expect(dialog.hasAttribute('open')).toBe(true);
  });

  it('takes visibility as the one choice it is', async () => {
    const { user, dialog } = await edit();
    const now = (o: object = {}) => role({ id: 'R1', name: 'Moderator', position: 50, permissions: ['emotes.review'], color: '#3b82f6', ...o });
    // Opened as "Not on profiles"; made invisible by someone else since.
    ROLES[0] = now({ invisible: true });
    await user.click(within(dialog).getByRole('radio', { name: /^On profiles/ }));
    await user.click(save(dialog));
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/Someone else changed the visibility of this role/);
    expect(sent('UpdateRole')).toBeUndefined();
    ROLES[0] = now();
    await user.click(save(dialog));
    await waitFor(() => expect(sent('UpdateRole')).toEqual({ id: 'R1', input: { public: true, invisible: false } }));
  });

  it('holds the limits to the same rule', async () => {
    LIMITS = [{ key: 'uploads_per_hour', group: 'UPLOADS', default: 20, max: 1000, windowSeconds: 3600, value: 40 }];
    const { user, dialog } = await edit();
    const box = await within(dialog).findByLabelText(/Emote uploads/);
    await user.clear(box);
    await user.type(box, '50');
    LIMITS = [{ ...LIMITS[0], value: 30 }];
    await user.click(save(dialog));
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/Someone else changed the limits of this role/);
    expect(sent('SetRoleLimits')).toBeUndefined();
    LIMITS = [{ ...LIMITS[0], value: 40 }];
    await user.click(save(dialog));
    await waitFor(() => expect(sent('SetRoleLimits')).toEqual({ id: 'R1', limits: [{ key: 'uploads_per_hour', value: 50 }] }));
    // Nothing else was changed, so the role itself isn't sent.
    expect(sent('UpdateRole')).toBeUndefined();
  });

  it('never takes its own first save for someone else’s: only what failed is sent again', async () => {
    LIMITS = [{ key: 'uploads_per_hour', group: 'UPLOADS', default: 20, max: 1000, windowSeconds: 3600, value: 40 }];
    const { user, dialog } = await edit();
    const name = within(dialog).getByLabelText('Name');
    await user.clear(name);
    await user.type(name, 'Head moderator');
    await setLimit(user, dialog);
    lost.add('SetRoleLimits');
    await user.click(save(dialog));
    await waitFor(() => expect(times('SetRoleLimits')).toBe(1));
    await over(dialog);
    await user.click(save(dialog));
    await waitFor(() => expect(times('SetRoleLimits')).toBe(2));
    expect(times('UpdateRole')).toBe(1);
  });

  it('nor one whose answer was lost', async () => {
    const { user, dialog } = await edit();
    await user.click(within(dialog).getByRole('button', { name: 'Red' }));
    lost.add('UpdateRole');
    await user.click(save(dialog));
    await waitFor(() => expect(times('UpdateRole')).toBe(1));
    await over(dialog);
    await user.click(save(dialog));
    await waitFor(() => expect(times('UpdateRole')).toBe(2));
  });

  it('makes a new role once, though its limits failed', async () => {
    LIMITS = [{ key: 'uploads_per_hour', group: 'UPLOADS', default: 20, max: 1000, windowSeconds: 3600, value: null }];
    const user = userEvent.setup();
    render(Page);
    await screen.findByRole('list', { name: 'Roles' });
    await user.click(screen.getByRole('button', { name: /New role/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New role' });
    await user.type(within(dialog).getByLabelText('Name'), 'Helper');
    await setLimit(user, dialog);
    lost.add('SetRoleLimits');
    await user.click(save(dialog));
    await waitFor(() => expect(times('SetRoleLimits')).toBe(1));
    await over(dialog);
    await user.click(save(dialog));
    await waitFor(() => expect(times('SetRoleLimits')).toBe(2));
    expect(sent('SetRoleLimits')).toEqual({ id: 'NEW', limits: [{ key: 'uploads_per_hour', value: 50 }] });
    expect(times('CreateRole')).toBe(1);
  });
});

describe('roles you hold, and locked ones', () => {
  const open = (o: object) => {
    ROLES[0] = role({ id: 'R1', name: 'Moderator', position: 50, permissions: ['emotes.review'], ...o });
    state.url = new URL('http://localhost/admin/roles?role=R1');
    render(Page);
  };

  it('a role you hold is edited like any other', async () => {
    const user = userEvent.setup();
    mineToo = ['R1'];
    open({});
    await user.click(await screen.findByRole('button', { name: 'Edit' }));
    const dialog = await screen.findByRole('dialog', { name: /Edit .*Moderator/ });
    expect((within(dialog).getByLabelText('Position') as HTMLInputElement).disabled).toBe(false);
    expect(screen.queryByText(/higher-ranked staff member/)).toBeNull();
    // Only the owner gets the switch.
    expect(screen.queryByRole('switch')).toBeNull();
  });

  it('your highest role can’t be moved or deleted, and says so', async () => {
    const user = userEvent.setup();
    mineToo = ['R1'];
    open({ movable: false });
    await user.click(await screen.findByRole('button', { name: 'Edit' }));
    expect(screen.queryByRole('button', { name: 'Delete Moderator' })).toBeNull();
    const dialog = await screen.findByRole('dialog', { name: /Edit .*Moderator/ });
    expect((within(dialog).getByLabelText('Position') as HTMLInputElement).disabled).toBe(true);
    expect(within(dialog).getByText(/This is your highest role/)).toBeTruthy();
  });

  it('a locked role offers others nothing and says why', async () => {
    perms.has = ['roles.manage', 'roles.limits'];
    open({ locked: true, editable: false, movable: false });
    expect(await screen.findByText('The owner has locked this role. Only they can change it.')).toBeTruthy();
    for (const name of ['Edit', 'Edit limits', 'Delete Moderator']) expect(screen.queryByRole('button', { name })).toBeNull();
    expect(screen.queryByRole('switch')).toBeNull();
    expect(screen.getAllByText('Locked')).toHaveLength(2);
  });

  it('nor does it offer the limits to someone who may only set limits', async () => {
    perms.has = ['roles.limits'];
    open({ locked: true, editable: false, movable: false });
    expect(await screen.findByText(/The owner has locked this role/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Edit limits/ })).toBeNull();
  });

  it('the owner locks and unlocks with the switch, and keeps Edit', async () => {
    const user = userEvent.setup();
    open({ lockable: true });
    const on = () => (screen.getByRole('switch', { name: 'Only I can change this role' }) as HTMLInputElement).checked;
    await user.click(await screen.findByRole('switch'));
    await waitFor(() => expect(on()).toBe(true));
    expect(sent('SetRoleLocked')).toEqual({ id: 'R1', locked: true });
    expect(screen.getByRole('button', { name: 'Edit' })).toBeTruthy();
    await waitFor(() => expect((screen.getByRole('switch') as HTMLInputElement).disabled).toBe(false));
    await user.click(screen.getByRole('switch'));
    await waitFor(() => expect(on()).toBe(false));
    expect(sent('SetRoleLocked')).toEqual({ id: 'R1', locked: false });
  });

  it('a lock that failed never looks set', async () => {
    const user = userEvent.setup();
    open({ lockable: true });
    lost.add('SetRoleLocked');
    await user.click(await screen.findByRole('switch'));
    await waitFor(() => expect(calls.some((c) => c.op === 'SetRoleLocked')).toBe(true));
    await waitFor(() => expect((screen.getByRole('switch') as HTMLInputElement).disabled).toBe(false));
    expect((screen.getByRole('switch') as HTMLInputElement).checked).toBe(false);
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
