import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const ev = (o: Record<string, unknown>) => ({
  description: '', state: 'LIVE', claimFrom: null, claimUntil: null, claimRoleId: null, claimRoleName: null, claimOpen: false, holderCount: 0, createdAt: '2026-11-20T10:00:00Z', updatedAt: '2026-11-20T10:00:00Z',
  set: { id: 'S1', name: 'x', capacity: 20, slotsUsed: 0, emotes: [] }, badges: [], paints: [], ...o,
});
const EVENTS = [ev({ id: 'E1', slug: 'winter-fest', title: 'Winter fest', holderCount: 1234, set: { id: 'S1', name: 'Winter fest', capacity: 20, slotsUsed: 3, emotes: [] } }), ev({ id: 'E2', slug: 'spring', title: 'Spring', state: 'DRAFT' })];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const nav = vi.hoisted(() => ({ goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/events') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map(), paints: new Map() }) }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'AdminEvents': return { events: vars.state ? EVENTS.filter((e) => e.state === vars.state) : EVENTS };
      case 'AllRoles': return { roles: [{ id: 'R1', name: 'Subscriber' }] };
      case 'CreateEvent': return { createEvent: ev({ id: 'NEW', slug: vars.input.slug, title: vars.input.title }) };
      default: return {};
    }
  }),
}));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: ['events.manage'] } },
  can: (k: string) => k === 'events.manage',
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  calls.length = 0;
  nav.goto.mockReset();
  state.url = new URL('http://localhost/admin/events');
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('the events list', () => {
  it('lists events with holders and emotes, and links a state filter', async () => {
    render(Page);
    const rows = await screen.findAllByRole('row');
    expect(within(rows[1]).getByText('Winter fest')).toBeTruthy();
    expect(within(rows[1]).getByText('1.234')).toBeTruthy();
    expect(within(rows[1]).getByText('3 of 20')).toBeTruthy();
    expect(within(rows[2]).getByText('Draft')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Draft' }).getAttribute('href')).toContain('state=DRAFT');
  });

  it('reads ?state= from the address', async () => {
    state.url = new URL('http://localhost/admin/events?state=DRAFT');
    render(Page);
    await screen.findByText('Spring');
    expect(sent('AdminEvents').state).toBe('DRAFT');
  });
});

describe('the new event form', () => {
  it('suggests the address from the title, and sends the event as typed', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New event/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New event' });
    await user.type(within(dialog).getByLabelText('Title'), 'Winter Fest 2026!');
    expect((within(dialog).getByLabelText(/Address/) as HTMLInputElement).value).toBe('winter-fest-2026');
    await user.clear(within(dialog).getByLabelText(/Set size/));
    await user.type(within(dialog).getByLabelText(/Set size/), '30');
    await user.click(within(dialog).getByRole('button', { name: 'Create draft' }));
    await waitFor(() => expect(sent('CreateEvent')).toBeTruthy());
    expect(sent('CreateEvent').input).toMatchObject({ title: 'Winter Fest 2026!', slug: 'winter-fest-2026', capacity: 30, claimFrom: null, claimUntil: null, claimRoleId: null, badgeIds: [], paintIds: [] });
    await waitFor(() => expect(nav.goto).toHaveBeenCalledWith('/admin/events/NEW'));
  });

  it('keeps an edited address and refuses a bad one', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New event/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New event' });
    await user.type(within(dialog).getByLabelText('Title'), 'Spring');
    const slug = within(dialog).getByLabelText(/Address/) as HTMLInputElement;
    await user.clear(slug);
    await user.type(slug, 'Bad Slug');
    await user.type(within(dialog).getByLabelText('Title'), ' bloom');
    expect(slug.value).toBe('Bad Slug');
    await user.click(within(dialog).getByRole('button', { name: 'Create draft' }));
    expect(await within(dialog).findByText(/lowercase letters, digits and dashes/)).toBeTruthy();
    expect(sent('CreateEvent')).toBeUndefined();
  });
});
