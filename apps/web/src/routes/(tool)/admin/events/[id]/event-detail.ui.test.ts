import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { beforeNavigate } from '$app/navigation';

// The claim window is typed and shown in the reader's time zone; fix it so the UTC instants are known.
process.env.TZ = 'Europe/Berlin';

const calls: { op: string; vars: any }[] = [];
const IMAGE = { id: 'IMG1', kind: 'PAINT', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 800, height: 200, files: [{ name: '1x.webp', width: 800, height: 200, isStatic: false }] };
const CATALOG = vi.hoisted(() => ({ value: { badges: new Map(), paints: new Map() } as { badges: Map<string, unknown>; paints: Map<string, unknown> } }));
const perms = vi.hoisted(() => ({ has: new Set<string>() }));
const EVENT: Record<string, any> = {
  id: 'E1', slug: 'winter-fest', title: 'Winter fest', description: 'x', state: 'LIVE', claimFrom: null, claimUntil: null, claimRoleId: null, claimRoleName: null, claimOpen: false,
  holderCount: 2, createdAt: '2026-11-20T10:00:00Z', updatedAt: '2026-11-20T10:00:00Z', banner: null,
  set: { id: 'S1', name: 'Winter fest', capacity: 20, slotsUsed: 1, emotes: [{ name: 'Snow', emote: { id: 'EM1', name: 'Snow' } }] },
  badges: [{ id: 'B1', name: 'Frost' }], paints: [{ id: 'P1', name: 'Aurora' }],
};
const HOLDERS = [
  { account: { id: 'A1', displayName: 'nora_byte' }, source: 'GRANT', reason: null, grantedBy: { id: 'A9', displayName: 'staff' }, grantedAt: '2026-11-26T09:00:00Z', badgeIds: ['B1'], paintIds: ['P1'] },
  { account: { id: 'A2', displayName: 'quietoak' }, source: 'CLAIM', reason: null, grantedBy: null, grantedAt: '2026-11-27T09:00:00Z', badgeIds: [], paintIds: [] },
];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/events/E1?s=grant') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: { id: 'E1' }, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => CATALOG.value }));
vi.mock('$lib/cosmetics/limits', async () => ({ loadPictureRules: async () => (await import('$lib/cosmetics/upload')).PICTURE_RULES }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'AdminEvent': return { event: EVENT };
      case 'AllRoles': return { roles: [] };
      case 'GrantEventSetList': return { grantEventSetList: { granted: ['nora'], already: ['quietoak'], notFound: ['ghost_9'], refused: ['me_myself'] } };
      case 'EventHolders': return { eventHolders: { total: HOLDERS.length, items: HOLDERS } };
      case 'RevokeEventSet': return { revokeEventSet: true };
      case 'RevokeCosmetic': return { revokeCosmetic: true };
      case 'RevokeEventEverything': return { revokeEventEverything: { set: true, badgeIds: ['B1'], paintIds: ['P1'] } };
      case 'UpdateEvent': return { updateEvent: { ...EVENT, ...vars.input } };
      default: return {};
    }
  }),
}));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: [] } },
  can: (k: string) => perms.has.size === 0 || perms.has.has(k),
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  calls.length = 0;
  perms.has.clear();
  EVENT.banner = null;
  CATALOG.value = { badges: new Map([['B1', { id: 'B1', name: 'Frost', tooltip: '', image: IMAGE }]]), paints: new Map() };
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('the Grant tab', () => {
  it('sends the pasted list with its platform and shows who got it, who had it and who has no account', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=grant');
    const user = userEvent.setup();
    render(Page);
    const form = await screen.findByRole('form', { name: 'Grant to a list' });
    await user.selectOptions(within(form).getByLabelText('Platform'), 'KICK');
    await user.type(within(form).getByLabelText(/Logins or IDs/), 'nora, quietoak ghost_9 nora');
    await user.click(within(form).getByRole('button', { name: /Grant to 3/ }));
    await waitFor(() => expect(sent('GrantEventSetList')).toBeTruthy());
    expect(sent('GrantEventSetList')).toMatchObject({ eventId: 'E1', input: { platform: 'KICK', users: ['nora', 'quietoak', 'ghost_9'] } });
    const box = (await screen.findByText('Result')).closest('section')!;
    expect(within(box).getByText('Already held it', { selector: 'dt' }).nextElementSibling?.textContent).toBe('1');
    expect(box.textContent).toContain('ghost_9');
    expect(within(box).getByText('You can’t give it to yourself').nextElementSibling?.textContent).toBe('me_myself');
    expect(screen.getByRole('link', { name: /Make a code batch/ }).getAttribute('href')).toBe('/admin/shop/codes?event=E1');
  });
});

describe('the Grant tab limit', () => {
  it('says at once when a pasted list is over the limit, and holds the button', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=grant');
    render(Page);
    const form = await screen.findByRole('form', { name: 'Grant to a list' });
    const box = within(form).getByLabelText(/Logins or IDs/) as HTMLTextAreaElement;
    await fireEvent.input(box, { target: { value: Array.from({ length: 1003 }, (_, i) => `user${i}`).join('\n') } });
    expect((await within(form).findByRole('alert')).textContent).toBe('3 over the 1.000 a grant takes. Remove them to go on.');
    expect(box.getAttribute('aria-invalid')).toBe('true');
    expect((within(form).getByRole('button', { name: /Grant to/ }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('the Holders tab', () => {
  it('lists holders and revokes one after a confirm dialog', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=holders');
    const user = userEvent.setup();
    render(Page);
    const row = (await screen.findByText('nora_byte')).closest('tr')!;
    expect(within(row).getByText('Granted')).toBeTruthy();
    await user.click(within(row).getByRole('button', { name: 'Revoke' }));
    const dialog = await screen.findByRole('dialog', { name: 'Revoke event set' });
    expect(sent('RevokeEventSet')).toBeUndefined();
    await user.click(within(dialog).getByRole('button', { name: 'Revoke' }));
    await waitFor(() => expect(sent('RevokeEventSet')).toEqual({ eventId: 'E1', accountId: 'A1', reason: null }));
  });
});

describe('taking back what an event gave', () => {
  const rowOf = async (name: string) => (await screen.findByText(name)).closest('tr')!;

  it('takes back one badge or paint with revokeCosmetic, and asks the list again', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=holders');
    const user = userEvent.setup();
    render(Page);
    const row = await rowOf('nora_byte');
    expect(within(row).getByText('Frost')).toBeTruthy();
    expect(within(row).getByText('Aurora')).toBeTruthy();
    const before = calls.filter((c) => c.op === 'EventHolders').length;
    await user.click(within(row).getByRole('button', { name: 'Take back badge Frost' }));
    await waitFor(() => expect(sent('RevokeCosmetic')).toEqual({ accountId: 'A1', kind: 'BADGE', cosmeticId: 'B1', reason: null }));
    await waitFor(() => expect(calls.filter((c) => c.op === 'EventHolders').length).toBeGreaterThan(before));
    await user.click(within(await rowOf('nora_byte')).getByRole('button', { name: 'Take back paint Aurora' }));
    await waitFor(() => expect(sent('RevokeCosmetic')).toEqual({ accountId: 'A1', kind: 'PAINT', cosmeticId: 'P1', reason: null }));
    expect(sent('RevokeEventSet')).toBeUndefined();
  });

  it('confirms Take back everything, listing what goes, then sends it with the reason', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=holders');
    const user = userEvent.setup();
    render(Page);
    const row = await rowOf('nora_byte');
    await user.click(within(row).getByRole('button', { name: 'Take back everything' }));
    const dialog = await screen.findByRole('dialog', { name: 'Take back everything' });
    expect(sent('RevokeEventEverything')).toBeUndefined();
    const goes = within(dialog).getByRole('list', { name: 'What goes' });
    expect(goes.textContent).toContain('The event set');
    expect(goes.textContent).toContain('Frost');
    expect(goes.textContent).toContain('Aurora');
    await user.type(within(dialog).getByLabelText(/Reason/), 'Cheated');
    await user.click(within(dialog).getByRole('button', { name: 'Take back everything' }));
    await waitFor(() => expect(sent('RevokeEventEverything')).toEqual({ eventId: 'E1', accountId: 'A1', reason: 'Cheated' }));
    expect(sent('RevokeEventSet')).toBeUndefined();
  });

  it('disables Take back everything without cosmetics.grant while cosmetics remain, and hides the per-item buttons', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=holders');
    perms.has.add('events.revoke');
    render(Page);
    const holding = await rowOf('nora_byte');
    const none = await rowOf('quietoak');
    expect((within(holding).getByRole('button', { name: 'Take back everything' }) as HTMLButtonElement).disabled).toBe(true);
    expect((within(none).getByRole('button', { name: 'Take back everything' }) as HTMLButtonElement).disabled).toBe(false);
    expect((within(holding).getByRole('button', { name: 'Revoke' }) as HTMLButtonElement).disabled).toBe(false);
    expect(within(holding).queryByRole('button', { name: /Take back badge/ })).toBeNull();
    expect(screen.getByText(/needs the cosmetics.grant permission/)).toBeTruthy();
  });
});

describe('the Details tab: banner and claim window', () => {
  it('asks before leaving with unsaved edits, and lets a clean form go', async () => {
    state.url = new URL('http://localhost/admin/events/E1');
    const user = userEvent.setup();
    render(Page);
    const title = await screen.findByRole('textbox', { name: /Title/ });
    const guard = () => (vi.mocked(beforeNavigate).mock.calls.at(-1)![0] as (n: unknown) => void);
    const go = () => {
      const cancel = vi.fn();
      guard()({ cancel, willUnload: false, to: { url: new URL('http://localhost/admin/events') } });
      return cancel;
    };
    expect(go()).not.toHaveBeenCalled();
    await user.type(title, ' 2');
    expect(go()).toHaveBeenCalled();
  });

  it('picks an existing picture as the banner and sends its ID', async () => {
    state.url = new URL('http://localhost/admin/events/E1');
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('radio', { name: 'Frost' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateEvent')).toBeTruthy());
    expect(sent('UpdateEvent')).toMatchObject({ id: 'E1', input: { bannerImageId: 'IMG1' } });
  });

  it('No banner clears it with an empty string', async () => {
    EVENT.banner = IMAGE;
    state.url = new URL('http://localhost/admin/events/E1');
    const user = userEvent.setup();
    render(Page);
    expect(((await screen.findByRole('radio', { name: 'Frost' })) as HTMLInputElement).checked).toBe(true);
    await user.click(screen.getByRole('radio', { name: 'No banner' }));
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateEvent')).toBeTruthy());
    expect(sent('UpdateEvent').input.bannerImageId).toBe('');
  });

  it('sends the claim window to the minute as UTC, read in the reader’s time zone', async () => {
    state.url = new URL('http://localhost/admin/events/E1');
    const user = userEvent.setup();
    render(Page);
    expect(await screen.findByText(/Times are in \S+ time\./)).toBeTruthy();
    await fireEvent.change(screen.getByLabelText(/Opens/), { target: { value: '2026-12-24T18:30' } });
    await fireEvent.change(screen.getByLabelText(/Closes/), { target: { value: '2026-12-31T23:59' } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateEvent')).toBeTruthy());
    // Berlin is UTC+1 in winter.
    expect(sent('UpdateEvent').input).toMatchObject({ claimFrom: '2026-12-24T17:30:00.000Z', claimUntil: '2026-12-31T22:59:00.000Z' });
  });

  it('refuses a window that ends before it starts', async () => {
    state.url = new URL('http://localhost/admin/events/E1');
    const user = userEvent.setup();
    render(Page);
    await fireEvent.change(await screen.findByLabelText(/Opens/), { target: { value: '2026-12-24T18:30' } });
    await fireEvent.change(screen.getByLabelText(/Closes/), { target: { value: '2026-12-24T18:30' } });
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('The claim must end after it starts.')).toBeTruthy();
    expect(sent('UpdateEvent')).toBeUndefined();
  });
});

describe('the finer event permissions on the Details tab', () => {
  it('events.edit saves and publishes but cannot delete', async () => {
    perms.has.add('events.edit');
    state.url = new URL('http://localhost/admin/events/E1');
    EVENT.holderCount = 0;
    render(Page);
    expect(await screen.findByRole('button', { name: 'Save' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
    EVENT.holderCount = 2;
  });

  it('events.delete deletes but cannot edit', async () => {
    perms.has.add('events.delete');
    state.url = new URL('http://localhost/admin/events/E1');
    EVENT.holderCount = 0;
    render(Page);
    expect(await screen.findByRole('button', { name: 'Delete' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    EVENT.holderCount = 2;
  });

  it('events.view reads the event with no buttons', async () => {
    perms.has.add('events.view');
    state.url = new URL('http://localhost/admin/events/E1');
    render(Page);
    await screen.findByRole('textbox', { name: /Title/ });
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });
});

describe('the Set tab', () => {
  it('warns that holders see changes, and links to the set’s page', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=set');
    render(Page);
    expect(await screen.findByText(/2 people hold this set; changes show in their chat/)).toBeTruthy();
    expect(screen.getByRole('link', { name: /Open set/ }).getAttribute('href')).toBe('/sets/S1');
  });
});
