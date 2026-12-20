import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import ChannelSchedules from './ChannelSchedules.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const sets = [{ id: 'm', name: 'Main' }, { id: 'n', name: 'Night' }];
const empty = { schedules: [], activeSetId: 'm', activeSetName: 'Main', runningId: null, next: null };
const night = { id: 's1', setId: 'n', setName: 'Night', kind: 'WEEKLY', timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone, startsAt: null, endsAt: null, days: [1, 2, 3, 4, 5, 6, 7], startTime: '23:00', endTime: '07:00' };
const withNight = { ...empty, schedules: [night], next: { at: new Date(Date.now() + 3_600_000).toISOString(), starts: true, setId: 'n', setName: 'Night' } };

const name = (q: unknown) => String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];

function mount(onactive = vi.fn()) {
  // jsdom has no <dialog> methods.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.open = false; };
  return render(ChannelSchedules, { platform: 'TWITCH', id: 'c1', key: 'twitch-c1', sets, activeSetId: 'm', onactive });
}

afterEach(() => gql.mockReset());

describe('the Schedule block', () => {
  it('switches a scheduled set on now without removing the schedule', async () => {
    const onactive = vi.fn();
    gql.mockResolvedValueOnce({channelSetSchedules: withNight})
       .mockResolvedValueOnce({updateChannelSettings: {activeSetId: 'n'}})
       .mockResolvedValue({channelSetSchedules: {...withNight, activeSetId:'n', activeSetName:'Night'}});
    const page = mount(onactive);
    await fireEvent.click(await screen.findByRole('button',{name:/Activate .*Night.* now/}));
    await page.rerender({activeSetId:'n'});
    expect(onactive).toHaveBeenCalledWith('n');
    expect(gql.mock.calls[1][1].input).toEqual({activeSetId:'n'});
    expect(await screen.findByRole('button',{name:/Disable .*Night.* now/})).toBeTruthy();
    expect(gql.mock.calls.some(([q]) => name(q) === 'RemoveSetSchedule')).toBe(false);
  });
  it('shows one line when empty, adds a nightly schedule and then says what happens next', async () => {
    gql.mockImplementation(async (q: unknown) => (name(q) === 'AddSetSchedule' ? { addSetSchedule: withNight } : { channelSetSchedules: empty }));
    mount();
    expect(await screen.findByText('No schedules yet.')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Add schedule' }));
    const dialog = screen.getByRole('dialog', { hidden: true });
    // Defaults: the set that isn't active, every day, 23:00 to 07:00.
    expect((dialog.querySelector('select') as HTMLSelectElement).value).toBe('n');
    expect(dialog.textContent).toContain('Ends the next morning.');
    await fireEvent.submit(dialog.querySelector('form')!);
    await vi.waitFor(() => expect(gql).toHaveBeenCalledTimes(2));
    const vars = gql.mock.calls[1][1];
    expect(vars.input).toMatchObject({ setId: 'n', kind: 'WEEKLY', days: [1, 2, 3, 4, 5, 6, 7], startTime: '23:00', endTime: '07:00' });
    expect(typeof vars.input.timeZone).toBe('string');
    expect(await screen.findByText('Night, every day 23:00–07:00')).toBeTruthy();
    expect(screen.getByRole('status').textContent).toMatch(/^Now: Main\. Night starts (today|tomorrow) at \d\d:\d\d\.$/);
  });

  it('shows the server’s clash message in the dialog and keeps it open', async () => {
    const { ApiError } = await import('$lib/api');
    gql.mockImplementation(async (q: unknown) => {
      if (name(q) === 'AddSetSchedule') throw new ApiError('This overlaps “Night, every day 23:00-07:00” on 2026/12/18 23:00. Change the times or remove that schedule first.', 'schedule_overlap');
      return { channelSetSchedules: withNight };
    });
    mount();
    await screen.findByText('Night, every day 23:00–07:00');
    await fireEvent.click(screen.getByRole('button', { name: 'Add schedule' }));
    const dialog = screen.getByRole('dialog', { hidden: true }) as HTMLDialogElement;
    await fireEvent.submit(dialog.querySelector('form')!);
    expect((await screen.findByRole('alert')).textContent).toContain('This overlaps “Night, every day 23:00-07:00”');
    expect(dialog.open).toBe(true);
  });

  it('refuses a weekly schedule without days before sending', async () => {
    gql.mockResolvedValue({ channelSetSchedules: empty });
    mount();
    await screen.findByText(/No schedules/);
    await fireEvent.click(screen.getByRole('button', { name: 'Add schedule' }));
    const dialog = screen.getByRole('dialog', { hidden: true });
    for (const box of dialog.querySelectorAll<HTMLInputElement>('.chips input')) await fireEvent.click(box);
    await fireEvent.submit(dialog.querySelector('form')!);
    expect((await screen.findByRole('alert')).textContent).toBe('Pick at least one day.');
    expect(gql).toHaveBeenCalledTimes(1);
  });

  it('tells the page when a schedule changed the active set', async () => {
    gql.mockResolvedValue({ channelSetSchedules: { ...withNight, activeSetId: 'n', activeSetName: 'Night', runningId: 's1' } });
    const onactive = vi.fn();
    mount(onactive);
    expect(await screen.findByText('Running')).toBeTruthy();
    expect(onactive).toHaveBeenCalledWith('n');
  });
});
