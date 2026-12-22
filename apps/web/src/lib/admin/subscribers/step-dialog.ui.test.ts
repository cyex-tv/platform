// The new-step dialog: its top is pinned (a validation line or the Schedule row grows it
// downwards, it never re-centres), its choices are the 40px size of the fields beside them, and
// the staff note stops at the 200 characters its message says.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { gql } from '$lib/api';
import StepDialog from './StepDialog.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(), onSignedOut: () => () => {} }));

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); };
});

describe('step dialog', () => {
  it('has the pinned-top class and 200-character note', async () => {
    const { component } = render(StepDialog, { rewards: [], catalog: null, onsaved: () => {} });
    component.start(null);
    const dialog = document.querySelector('dialog')!;
    expect(dialog.classList.contains('step-dialog')).toBe(true);
    const note = dialog.querySelector<HTMLInputElement>('.ui-field input')!;
    expect(note.maxLength).toBe(200);
  });

  it('uses the medium segmented size and a full-height Pick button', async () => {
    const { component } = render(StepDialog, { rewards: [], catalog: null, onsaved: () => {} });
    component.start(null);
    const dialog = document.querySelector('dialog')!;
    expect(dialog.querySelectorAll('.seg.m').length).toBe(3);
    expect(dialog.querySelector('.seg.s')).toBeNull();
    const pick = screen.getByRole('button', { name: /Pick cosmetics/ });
    expect(pick.classList.contains('small')).toBe(false);
    await fireEvent.click(screen.getByRole('radio', { name: 'Schedule' }));
    expect(screen.getByLabelText('Launch date and time')).toBeTruthy();
  });

  it('shows the Ends block after When, with end of this month as the default for a new step', async () => {
    const { component } = render(StepDialog, { rewards: [], catalog: null, onsaved: () => {} });
    component.start(null);
    const when = screen.getByRole('heading', { name: 'When' });
    const ends = screen.getByRole('heading', { name: 'Ends' });
    expect(when.compareDocumentPosition(ends) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole('radio', { name: 'End of this month' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByText(/Europe\/Berlin time/)).toBeTruthy();
    await fireEvent.click(screen.getByRole('radio', { name: 'Custom date and time' }));
    expect(screen.getByLabelText('End date and time')).toBeTruthy();
    await fireEvent.click(screen.getByRole('radio', { name: 'No end' }));
    expect(screen.queryByLabelText('End date and time')).toBeNull();
  });

  it('asks for an end in the future and after the start', async () => {
    const { component } = render(StepDialog, { rewards: [], catalog: null, onsaved: () => {} });
    component.start(null);
    await fireEvent.click(screen.getByRole('radio', { name: 'Schedule' }));
    await fireEvent.change(screen.getByLabelText('Launch date and time'), { target: { value: '2099-06-10T12:00' } });
    await fireEvent.click(screen.getByRole('radio', { name: 'Custom date and time' }));
    await fireEvent.change(screen.getByLabelText('End date and time'), { target: { value: '2020-01-01T12:00' } });
    expect(screen.getByText('Pick a time in the future.', { selector: '#sd-end-err' })).toBeTruthy();
    await fireEvent.change(screen.getByLabelText('End date and time'), { target: { value: '2099-06-09T12:00' } });
    expect(screen.getByText('Choose an end time after the start.')).toBeTruthy();
    await fireEvent.change(screen.getByLabelText('End date and time'), { target: { value: '2099-06-11T12:00' } });
    expect(document.querySelector('#sd-end-err')).toBeNull();
  });

  it('only counts steps with no end as taking their months', async () => {
    const rewards = [{ id: 'A', minMonths: 3, state: 'LIVE', endsAt: null, launchedAt: '2026-12-01T00:00:00Z', items: [] }] as never[];
    const { component } = render(StepDialog, { rewards, catalog: null, onsaved: () => {} });
    component.start(null);
    await fireEvent.input(screen.getByPlaceholderText('Months'), { target: { value: '3' } });
    expect(document.querySelector('#sd-months-err')).toBeNull();
    await fireEvent.click(screen.getByRole('radio', { name: 'No end' }));
    expect(document.querySelector('#sd-months-err')?.textContent).toMatch(/no end already/);
    await fireEvent.click(screen.getByRole('radio', { name: 'End of this month' }));
    expect(document.querySelector('#sd-months-err')).toBeNull();
  });

  it('offers to end the running step of the same months, for a launch now or later but not a draft', async () => {
    const rewards = [{ id: 'D', minMonths: 1, state: 'LIVE', note: 'December set', endsAt: '2099-01-01T00:00:00Z', launchedAt: '2026-12-01T00:00:00Z', items: [] }] as never[];
    const { component } = render(StepDialog, { rewards, catalog: null, onsaved: () => {} });
    component.start(null);
    await fireEvent.input(screen.getByPlaceholderText('Months'), { target: { value: '1' } });
    expect(screen.queryByRole('checkbox', { name: /when this one starts/ })).toBeNull();
    await fireEvent.click(screen.getByRole('radio', { name: 'Launch now' }));
    const box = screen.getByRole('checkbox', { name: /End .December set. when this one starts/ }) as HTMLInputElement;
    expect(box.checked).toBe(true);
    await fireEvent.click(screen.getByRole('radio', { name: 'Draft' }));
    expect(screen.queryByRole('checkbox', { name: /when this one starts/ })).toBeNull();
    // Another number of months has nothing to replace.
    await fireEvent.click(screen.getByRole('radio', { name: 'Launch now' }));
    await fireEvent.input(screen.getByPlaceholderText('Months'), { target: { value: '6' } });
    expect(screen.queryByRole('checkbox', { name: /when this one starts/ })).toBeNull();
  });

  it('opens an edit with its end and sends the end only when it changed', async () => {
    const reward = { id: 'E', minMonths: 1, state: 'LIVE', note: null, launchAt: null, launchedAt: '2026-12-01T00:00:00Z', endsAt: '2099-01-01T11:00:00Z', items: [{ kind: 'BADGE', id: 'B1', name: 'Early', badge: null, paint: null }] } as never;
    vi.mocked(gql).mockResolvedValue({ updateSubscriberReward: reward, subscriberRewardPreview: { accounts: 1, cosmetics: 1 } } as never);
    const onsaved = vi.fn();
    const { component } = render(StepDialog, { rewards: [reward], catalog: null, onsaved });
    component.start(reward);
    await waitFor(() => expect(screen.getByRole('radio', { name: 'Custom date and time' }).getAttribute('aria-checked')).toBe('true'));
    expect((screen.getByLabelText('End date and time') as HTMLInputElement).value).toBe('2099/01/01 12:00');
    const updates = () => vi.mocked(gql).mock.calls.filter((c) => String(c[0]).includes('UpdateSubscriberReward'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(updates().length).toBe(1));
    expect(updates()[0][1]).toMatchObject({ id: 'E' });
    expect(Object.keys((updates()[0][1] as { input: object }).input)).not.toContain('end');
    component.start(reward);
    await waitFor(() => expect(screen.getByRole('radio', { name: 'No end' })).toBeTruthy());
    await fireEvent.click(screen.getByRole('radio', { name: 'No end' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(updates().length).toBe(2));
    expect((updates()[1][1] as { input: object }).input).toMatchObject({ end: 'NONE' });
  });
});
