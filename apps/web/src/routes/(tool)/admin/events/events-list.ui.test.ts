import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// The claim window is typed and read in the reader's time zone; fix it so the UTC instants are known.
process.env.TZ = 'Europe/Berlin';

const calls: { op: string; vars: any }[] = [];
const IMAGE = { id: 'IMG1', kind: 'PAINT', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 800, height: 200, files: [{ name: '1x.webp', width: 800, height: 200, isStatic: false }] };
const ev = (o: Record<string, unknown>) => ({
  description: '', state: 'LIVE', claimFrom: null, claimUntil: null, claimRoleId: null, claimRoleName: null, claimOpen: false, holderCount: 0, createdAt: '2026-11-20T10:00:00Z', updatedAt: '2026-11-20T10:00:00Z',
  set: { id: 'S1', name: 'x', capacity: 20, slotsUsed: 0, emotes: [] }, banner: null, badges: [], paints: [], ...o,
});
const EVENTS = [ev({ id: 'E1', slug: 'winter-fest', title: 'Winter fest', holderCount: 1234, set: { id: 'S1', name: 'Winter fest', capacity: 20, slotsUsed: 3, emotes: [] } }), ev({ id: 'E2', slug: 'spring', title: 'Spring', state: 'DRAFT' })];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const nav = vi.hoisted(() => ({ goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
const state = vi.hoisted(() => ({ url: new URL('http://localhost/admin/events') }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map([['B1', { id: 'B1', name: 'Frost', tooltip: '', image: IMAGE }]]), paints: new Map() }) }));
vi.mock('$lib/cosmetics/limits', async () => ({ loadPictureRules: async () => (await import('$lib/cosmetics/upload')).PICTURE_RULES }));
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
const perms = vi.hoisted(() => ({ has: new Set<string>() }));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: ['events.manage'] } },
  can: (k: string) => perms.has.has(k),
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  perms.has = new Set(['events.manage']);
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

describe('the finer event permissions', () => {
  it('events.view shows the list without New event', async () => {
    perms.has = new Set(['events.view']);
    render(Page);
    await screen.findAllByRole('row');
    expect(screen.queryByRole('button', { name: /New event/ })).toBeNull();
  });

  it('events.edit makes New event available', async () => {
    perms.has = new Set(['events.edit']);
    render(Page);
    expect(await screen.findByRole('button', { name: /New event/ })).toBeTruthy();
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
    expect(sent('CreateEvent').input).toMatchObject({ title: 'Winter Fest 2026!', slug: 'winter-fest-2026', capacity: 30, claimFrom: null, claimUntil: null, claimRoleId: null, bannerImageId: null, badgeIds: [], paintIds: [] });
    await waitFor(() => expect(nav.goto).toHaveBeenCalledWith('/admin/events/NEW'));
  });

  it('sends a picked banner and the claim window as UTC instants', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New event/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New event' });
    await user.type(within(dialog).getByLabelText('Title'), 'Winter');
    expect(within(dialog).getByText(/Times are in your time zone \(Europe\/Berlin\)/)).toBeTruthy();
    await fireEvent.input(within(dialog).getByLabelText(/Opens/), { target: { value: '2026-12-24T18:30' } });
    await fireEvent.input(within(dialog).getByLabelText(/Closes/), { target: { value: '2027-01-02T08:05' } });
    await user.click(await within(dialog).findByRole('radio', { name: 'Frost' }));
    await user.click(within(dialog).getByRole('button', { name: 'Create draft' }));
    await waitFor(() => expect(sent('CreateEvent')).toBeTruthy());
    expect(sent('CreateEvent').input).toMatchObject({ bannerImageId: 'IMG1', claimFrom: '2026-12-24T17:30:00.000Z', claimUntil: '2027-01-02T07:05:00.000Z' });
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
