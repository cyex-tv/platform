import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const entry = (o: Record<string, unknown>) => ({ capacity: 200, active: false, createdAt: '2026-11-01T00:00:00Z', emoteCount: 10, ...o });
const state = vi.hoisted(() => ({
  data: null as any,
}));
const fresh = () => ({
  activeId: 'G1',
  sets: [entry({ id: 'G1', name: 'Global', active: true, emoteCount: 24 }), entry({ id: 'G2', name: 'Global – Winter' }), entry({ id: 'G3', name: 'Global – Halloween' })],
  schedule: null as any,
});

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/global-sets'), params: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  onSignedOut: () => () => {},
  gql: vi.fn(async (doc: unknown, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'GlobalSets': return { globalSets: state.data };
      case 'SetActiveGlobalSet':
        state.data = { ...state.data, activeId: vars.id, sets: state.data.sets.map((s: any) => ({ ...s, active: s.id === vars.id })), schedule: null };
        return { setActiveGlobalSet: state.data };
      case 'ScheduleGlobalSet':
        state.data = { ...state.data, schedule: { setId: vars.id, startsAt: vars.startsAt, endsAt: vars.endsAt, revertSetId: vars.endsAt ? state.data.activeId : null } };
        return { scheduleGlobalSet: state.data };
      case 'CancelGlobalSetSchedule':
        state.data = { ...state.data, schedule: null };
        return { cancelGlobalSetSchedule: state.data };
      case 'CreateGlobalSet': return { createGlobalSet: { id: 'G9', name: vars.name } };
      default: return {};
    }
  }),
}));
vi.mock('$lib/tool/session.svelte', () => ({
  session: { me: { id: 'ME', permissions: ['global_set.edit', 'global_set.switch'] } },
  can: (k: string) => k === 'global_set.edit' || k === 'global_set.switch',
}));

import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  calls.length = 0;
  state.data = fresh();
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); };
});

describe('the global sets page', () => {
  it('offers the scheduled return set first when ending a window early', async () => {
    state.data.returnSetId = 'G3';
    state.data.returnAt = '2099-01-01T12:00:00Z';
    render(Page);
    await fireEvent.click(await screen.findByRole('button',{name:'Disable Global now'}));
    const dialog = await screen.findByRole('dialog',{name:'Disable active set'});
    expect((within(dialog).getByRole('combobox') as HTMLSelectElement).value).toBe('G3');
    await fireEvent.click(within(dialog).getByRole('button',{name:'Set active'}));
    await vi.waitFor(() => expect(sent('SetActiveGlobalSet')).toEqual({id:'G3'}));
  });
  it('lists the sets and marks the active one', async () => {
    render(Page);
    const table = await screen.findByRole('table', { name: 'Global sets' });
    const rows = within(table).getAllByRole('row').slice(1);
    expect(rows).toHaveLength(3);
    expect(within(rows[0]).getByText('Active')).toBeTruthy();
    expect(within(rows[0]).queryByRole('button', { name: /Set .* active/ })).toBeNull();
    expect(within(rows[1]).getByText('Inactive')).toBeTruthy();
    expect(within(rows[1]).getByRole('link', { name: 'Edit Global – Winter' }).getAttribute('href')).toBe('/me/sets/G2');
  });

  it('Set active asks first, then sends the mutation', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Set Global – Winter active' }));
    const dialog = await screen.findByRole('dialog', { name: 'Set active' });
    expect(within(dialog).getByText('Every chat switches to this global set now.')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Set active' }));
    await waitFor(() => expect(sent('SetActiveGlobalSet')).toEqual({ id: 'G2' }));
  });

  it('Schedule sends startsAt and endsAt; the pending schedule shows with Cancel', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Schedule Global – Halloween' }));
    const dialog = await screen.findByRole('dialog', { name: /Schedule/ });
    const future = (days: number) => new Date(Date.now() + days * 86_400_000);
    const local = (d: Date) => new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
    const a = within(dialog).getByLabelText(/Starts at/);
    const b = within(dialog).getByLabelText(/Switch back at/);
    await user.type(a, local(future(5)));
    await user.type(b, local(future(9)));
    await user.click(within(dialog).getByRole('button', { name: 'Schedule' }));
    await waitFor(() => expect(sent('ScheduleGlobalSet')).toBeTruthy());
    const v = sent('ScheduleGlobalSet');
    expect(v.id).toBe('G3');
    expect(Date.parse(v.startsAt)).toBeGreaterThan(Date.now());
    expect(Date.parse(v.endsAt)).toBeGreaterThan(Date.parse(v.startsAt));
    const pending = await screen.findByRole('region', { name: 'Pending schedule' });
    await user.click(within(pending).getByRole('button', { name: /^Cancel schedule/ }));
    // Asks first: nothing is sent until the bubble's button is pressed.
    expect(calls.some((c) => c.op === 'CancelGlobalSetSchedule')).toBe(false);
    await user.click(await screen.findByRole('button', { name: 'Cancel the schedule' }));
    await waitFor(() => expect(calls.some((c) => c.op === 'CancelGlobalSetSchedule')).toBe(true));
    // Focus lands on the set's Schedule button, not the page body.
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Schedule Global – Halloween' })));
  });

  it('a new global set can copy the active set', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New global set/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New global set' });
    await user.type(within(dialog).getByLabelText('Name'), 'Global – Spring');
    expect((within(dialog).getByLabelText('Copy the active set’s emotes') as HTMLInputElement).checked).toBe(true);
    await user.click(within(dialog).getByRole('button', { name: 'Create' }));
    await waitFor(() => expect(sent('CreateGlobalSet')).toEqual({ name: 'Global – Spring', copyFrom: 'G1' }));
  });

  it('an empty set is made when the copy box is cleared', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New global set/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New global set' });
    await user.type(within(dialog).getByLabelText('Name'), 'Blank');
    await user.click(within(dialog).getByLabelText('Copy the active set’s emotes'));
    await user.click(within(dialog).getByRole('button', { name: 'Create' }));
    await waitFor(() => expect(sent('CreateGlobalSet')).toEqual({ name: 'Blank', copyFrom: null }));
  });
});
