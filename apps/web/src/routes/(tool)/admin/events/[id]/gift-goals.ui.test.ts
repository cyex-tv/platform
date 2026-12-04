// The Gift goals tab (ADR 0053): the list, its empty, loading, error and no-permission states, the
// window a new goal starts with, the checks before saving, editing, and deleting with the Confirm bubble.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

process.env.TZ = 'Europe/Berlin';

const calls: { op: string; vars: any }[] = [];
const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 72, height: 72, isStatic: false }] };
const BADGE = { id: 'B1', name: 'Frost', tooltip: '', image: IMAGE };
const perms = vi.hoisted(() => ({ has: new Set<string>() }));
const mode = vi.hoisted(() => ({ goals: [] as any[], fail: false, wait: false, release: () => {} }));
const EVENT: Record<string, any> = {
  id: 'E1', slug: 'winter-fest', title: 'Winter fest', description: 'x', state: 'LIVE', claimFrom: '2026-11-25T00:00:00Z', claimUntil: '2026-12-20T00:00:00Z', claimRoleId: null, claimRoleName: null, claimOpen: false,
  holderCount: 2, createdAt: '2026-11-20T10:00:00Z', updatedAt: '2026-11-20T10:00:00Z', banner: null,
  set: { id: 'S1', name: 'Winter fest', capacity: 20, slotsUsed: 0, emotes: [] }, badges: [], paints: [],
};
const goal = (id: string, needed: number, over: Record<string, unknown> = {}) => ({
  id, eventId: 'E1', giftsNeeded: needed, countsFrom: '2026-11-25T00:00:00Z', countsUntil: '2026-12-20T00:00:00Z', note: null, reached: 0, createdAt: '2026-11-20T10:00:00Z', updatedAt: '2026-11-20T10:00:00Z',
  items: [{ kind: 'BADGE', id: 'B1', name: 'Frost', badge: { id: 'B1', name: 'Frost', tooltip: '', image: IMAGE }, paint: null }], ...over,
});

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/events/E1?s=goals'), params: { id: 'E1' }, route: { id: '/' } } }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map([['B1', BADGE]]), paints: new Map() }), forgetCatalog: () => {} }));
vi.mock('$lib/api', async (orig) => {
  const real = await orig<typeof import('$lib/api')>();
  return {
    ...real,
    onSignedOut: () => () => {},
    gql: vi.fn(async (doc: unknown, vars: any) => {
      const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
      calls.push({ op, vars });
      switch (op) {
        case 'EventGiftGoals':
          if (mode.wait) await new Promise<void>((r) => (mode.release = r));
          if (mode.fail) throw new real.ApiError('boom', 'internal');
          return { eventGiftGoals: mode.goals };
        case 'UpdateEventGiftGoal': return { updateEventGiftGoal: goal(vars.id, vars.input.giftsNeeded) };
        case 'CreateEventGiftGoal':
          if (vars.input.giftsNeeded === 3) throw new real.ApiError('taken', 'goal_taken');
          return { createEventGiftGoal: goal('G9', vars.input.giftsNeeded) };
        case 'DeleteEventGiftGoal': mode.goals = mode.goals.filter((g) => g.id !== vars.id); return { deleteEventGiftGoal: true };
        default: return {};
      }
    }),
  };
});
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: [] } },
  can: (k: string) => perms.has.size === 0 || perms.has.has(k),
}));

import GiftGoalsTab from './GiftGoalsTab.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  calls.length = 0;
  perms.has.clear();
  Object.assign(mode, { goals: [goal('G1', 3), goal('G2', 10, { note: 'Big one', reached: 7, items: [] })], fail: false, wait: false });
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('the Gift goals tab', () => {
  it('lists the goals with their window, how many reached them and what they give', async () => {
    render(GiftGoalsTab, { event: EVENT as never });
    const list = await screen.findByRole('list', { name: 'Gift goals' });
    const rows = [...list.querySelectorAll<HTMLElement>(':scope > li')];
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain('3 gifts');
    expect(rows[0].textContent).toContain('2026/11/25 to 2026/12/20');
    expect(rows[0].textContent).toContain('Frost');
    expect(rows[1].textContent).toContain('7 accounts have it');
    expect(rows[1].textContent).toContain('Big one');
    expect(rows[1].textContent).toContain('Gives nothing yet');
  });

  it('shows a loading state, then an error with Try again', async () => {
    mode.wait = true;
    mode.fail = true;
    render(GiftGoalsTab, { event: EVENT as never });
    expect(screen.getByLabelText('Loading gift goals')).toBeTruthy();
    mode.release();
    expect(await screen.findByRole('button', { name: /try again/i })).toBeTruthy();
  });

  it('shows an empty state that leads to the first goal', async () => {
    mode.goals = [];
    const user = userEvent.setup();
    render(GiftGoalsTab, { event: EVENT as never });
    await user.click(await screen.findByRole('button', { name: /Add the first goal/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New gift goal', hidden: true });
    // The window starts from the event's claim window, in the reader's time zone.
    expect((within(dialog).getByLabelText('From') as HTMLInputElement).value).toBe('2026-11-25T01:00');
    expect((within(dialog).getByLabelText('Until') as HTMLInputElement).value).toBe('2026-12-20T01:00');
  });

  it('says what is missing without sending anything, and shows the server’s answer for a taken number', async () => {
    mode.goals = [];
    const user = userEvent.setup();
    render(GiftGoalsTab, { event: EVENT as never });
    await user.click(await screen.findByRole('button', { name: /Add the first goal/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New gift goal', hidden: true });
    await user.click(within(dialog).getByRole('button', { name: 'Create goal' }));
    expect(within(dialog).getAllByRole('alert').map((a) => a.textContent).join(' ')).toContain('Enter 1 to 1.000 gifts.');
    expect(within(dialog).getByText('Pick at least one cosmetic.')).toBeTruthy();
    expect(sent('CreateEventGiftGoal')).toBeUndefined();
  });

  it('the dialog is pinned by its top edge, so validation lines never re-centre it', async () => {
    mode.goals = [];
    const user = userEvent.setup();
    render(GiftGoalsTab, { event: EVENT as never });
    await user.click(await screen.findByRole('button', { name: /Add the first goal/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New gift goal', hidden: true });
    expect(dialog.classList.contains('gg-dialog')).toBe(true);
  });

  it('edits a goal and sends the whole thing', async () => {
    const user = userEvent.setup();
    render(GiftGoalsTab, { event: EVENT as never });
    const first = (await screen.findAllByRole('button', { name: /Edit/ }))[0];
    await user.click(first);
    const dialog = await screen.findByRole('dialog', { name: /Edit the 3 gifts goal/, hidden: true });
    const needed = within(dialog).getByRole('textbox', { name: 'Gifts needed' });
    await user.clear(needed);
    await user.type(needed, '5');
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateEventGiftGoal')).toBeTruthy());
    expect(sent('UpdateEventGiftGoal')).toEqual({
      id: 'G1',
      input: { giftsNeeded: 5, countsFrom: '2026-11-25T00:00:00.000Z', countsUntil: '2026-12-20T00:00:00.000Z', note: null, items: [{ kind: 'BADGE', id: 'B1' }] },
    });
  });

  it('refuses a number another goal has before asking the server', async () => {
    const user = userEvent.setup();
    render(GiftGoalsTab, { event: EVENT as never });
    await user.click((await screen.findAllByRole('button', { name: /Edit/ }))[0]);
    const dialog = await screen.findByRole('dialog', { name: /Edit/, hidden: true });
    const needed = within(dialog).getByRole('textbox', { name: 'Gifts needed' });
    await user.clear(needed);
    await user.type(needed, '10');
    expect(within(dialog).getByText(/There is a 10 gifts goal already/)).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    expect(sent('UpdateEventGiftGoal')).toBeUndefined();
  });

  it('deletes with a confirm bubble and then lists what is left', async () => {
    const user = userEvent.setup();
    render(GiftGoalsTab, { event: EVENT as never });
    const rows = [...(await screen.findByRole('list', { name: 'Gift goals' })).querySelectorAll<HTMLElement>(':scope > li')];
    await user.click(within(rows[1]).getByRole('button', { name: 'Delete' }));
    expect(sent('DeleteEventGiftGoal')).toBeUndefined();
    await user.click(screen.getAllByRole('button', { name: 'Delete', hidden: true }).at(-1)!);
    await waitFor(() => expect(sent('DeleteEventGiftGoal')).toEqual({ id: 'G2' }));
    await waitFor(() => expect(screen.getByRole('list', { name: 'Gift goals' }).querySelectorAll(':scope > li')).toHaveLength(1));
  });

  it('events.gift_goals alone is enough to set goals up', async () => {
    perms.has.add('events.gift_goals');
    render(GiftGoalsTab, { event: EVENT as never });
    await waitFor(() => expect(calls.some((c) => c.op === 'EventGiftGoals')).toBe(true));
    expect(screen.queryByText(/need the events.gift_goals permission/)).toBeNull();
  });

  it('says it needs events.gift_goals instead of failing', async () => {
    perms.has.add('events.grant');
    render(GiftGoalsTab, { event: EVENT as never });
    expect(await screen.findByText(/need the events.gift_goals permission/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Add/ })).toBeNull();
    expect(calls.some((c) => c.op === 'EventGiftGoals')).toBe(false);
  });
});
