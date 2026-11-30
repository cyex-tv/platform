import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const EVENT = {
  id: 'E1', slug: 'winter-fest', title: 'Winter fest', description: 'x', state: 'LIVE', claimFrom: null, claimUntil: null, claimRoleId: null, claimRoleName: null, claimOpen: false,
  holderCount: 2, createdAt: '2026-11-20T10:00:00Z', updatedAt: '2026-11-20T10:00:00Z',
  set: { id: 'S1', name: 'Winter fest', capacity: 20, slotsUsed: 1, emotes: [{ name: 'Snow', emote: { id: 'EM1', name: 'Snow' } }] }, badges: [], paints: [],
};
const HOLDERS = [
  { account: { id: 'A1', displayName: 'nora_byte' }, source: 'GRANT', reason: null, grantedBy: { id: 'A9', displayName: 'staff' }, grantedAt: '2026-11-26T09:00:00Z' },
  { account: { id: 'A2', displayName: 'quietoak' }, source: 'CLAIM', reason: null, grantedBy: null, grantedAt: '2026-11-27T09:00:00Z' },
];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/events/E1?s=grant') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: { id: 'E1' }, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map(), paints: new Map() }) }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'AdminEvent': return { event: EVENT };
      case 'AllRoles': return { roles: [] };
      case 'GrantEventSetList': return { grantEventSetList: { granted: ['nora'], already: ['quietoak'], notFound: ['ghost_9'] } };
      case 'EventHolders': return { eventHolders: { total: HOLDERS.length, items: HOLDERS } };
      case 'RevokeEventSet': return { revokeEventSet: true };
      default: return {};
    }
  }),
}));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: [] } },
  can: () => true,
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  calls.length = 0;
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
    expect(screen.getByRole('link', { name: /Make a code batch/ }).getAttribute('href')).toBe('/admin/shop/codes?event=E1');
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

describe('the Set tab', () => {
  it('warns that holders see changes, and links to the set editor', async () => {
    state.url = new URL('http://localhost/admin/events/E1?s=set');
    render(Page);
    expect(await screen.findByText(/2 people hold this set; changes show in their chat/)).toBeTruthy();
    expect(screen.getByRole('link', { name: /Edit set/ }).getAttribute('href')).toBe('/me/sets/S1');
  });
});
