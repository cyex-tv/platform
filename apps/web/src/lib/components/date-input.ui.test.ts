import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import DateInputHarness from '../test/DateInputHarness.svelte';

const value = () => screen.getByTestId('value').textContent;
const field = () => screen.getByLabelText('When') as HTMLInputElement;
const day = (iso: string) => screen.getByRole('gridcell', { name: new RegExp(iso.replaceAll('-', '/')) });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 11, 22, 10, 15));
});
afterEach(() => vi.useRealTimers());

describe('DateInput', () => {
  it('shows the value in the cyex format and keeps the label on the text field', () => {
    render(DateInputHarness, { value: '2026-12-05' });
    expect(field().tagName).toBe('INPUT');
    expect(field().value).toBe('2026/12/05');
    expect(field().getAttribute('aria-expanded')).toBe('false');
  });

  it('opens on a click, leaves the caret in the field, and picks a day', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { value: '2026-12-05' });
    await user.click(field());
    const panel = await screen.findByRole('dialog', { name: 'Choose date' });
    expect(field().getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(field());
    // The view opens on the value's month, Monday first, the value picked and today ringed.
    expect(within(panel).getByRole('combobox', { name: 'Month' })).toHaveProperty('value', '12');
    expect(within(panel).getAllByRole('columnheader').map((c) => c.textContent)).toEqual(['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su']);
    expect(within(panel).getAllByRole('gridcell')).toHaveLength(42);
    expect(day('2026-12-05').getAttribute('aria-selected')).toBe('true');
    expect(day('2026-12-22').getAttribute('aria-current')).toBe('date');
    expect(day('2026-11-30').classList.contains('out')).toBe(true);

    await user.click(day('2026-12-24'));
    expect(value()).toBe('2026-12-24');
    expect(field().value).toBe('2026/12/24');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(field());
  });

  it('moves through the grid with the keyboard and picks with Enter', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { value: '2026-12-31' });
    field().focus();
    await user.keyboard('{ArrowDown}');
    await screen.findByRole('dialog');
    await vi.waitFor(() => expect(document.activeElement).toBe(day('2026-12-31')));
    await user.keyboard('{ArrowRight}'); // into January: the view follows
    await vi.waitFor(() => expect(document.activeElement).toBe(day('2027-01-01')));
    expect(screen.getByRole('combobox', { name: 'Year' })).toHaveProperty('value', '2027');
    await user.keyboard('{ArrowUp}');
    expect(document.activeElement).toBe(day('2026-12-25'));
    await user.keyboard('{Home}');
    expect(document.activeElement).toBe(day('2026-12-21'));
    await user.keyboard('{End}');
    expect(document.activeElement).toBe(day('2026-12-27'));
    await user.keyboard('{PageUp}');
    expect(document.activeElement).toBe(day('2026-11-27'));
    expect(screen.getByRole('combobox', { name: 'Month' })).toHaveProperty('value', '11');
    // One Tab stop: only the roving day is tabbable.
    expect(screen.getAllByRole('gridcell').filter((c) => c.tabIndex === 0)).toHaveLength(1);
    await user.keyboard('{Enter}');
    expect(value()).toBe('2026-11-27');
  });

  it('Escape closes the calendar and puts focus back in the field', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { value: '2026-12-05' });
    field().focus();
    await user.keyboard('{ArrowDown}');
    await vi.waitFor(() => expect(document.activeElement).toBe(day('2026-12-05')));
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(field());
    expect(value()).toBe('2026-12-05');
  });

  it('steps months with the arrows and jumps with the selects', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { value: '2026-12-05' });
    await user.click(field());
    await user.click(await screen.findByRole('button', { name: 'Next month' }));
    expect(screen.getByRole('combobox', { name: 'Month' })).toHaveProperty('value', '1');
    expect(screen.getByRole('combobox', { name: 'Year' })).toHaveProperty('value', '2027');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Month' }), 'March');
    await user.click(day('2027-03-09'));
    expect(value()).toBe('2027-03-09');
  });

  it('reads a typed date on Enter or blur, in any of the three forms, and drops an unreadable one', async () => {
    const user = userEvent.setup();
    const onchange = vi.fn();
    render(DateInputHarness, { value: '2026-12-05', onchange });
    await user.tripleClick(field());
    await user.keyboard('2027/01/15{Enter}');
    expect(value()).toBe('2027-01-15');
    expect(onchange).toHaveBeenCalledTimes(1);

    await user.clear(field());
    await user.type(field(), '3.2.2027');
    await user.click(screen.getByRole('button', { name: 'Outside' }));
    expect(value()).toBe('2027-02-03');
    expect(field().value).toBe('2027/02/03');

    await fireEvent.change(field(), { target: { value: '2027-04-30' } });
    expect(value()).toBe('2027-04-30');

    await fireEvent.change(field(), { target: { value: '2027/02/30' } });
    expect(value()).toBe('2027-04-30');
    expect(field().value).toBe('2027/04/30');
  });

  it('clears with the ×, which a required field does not have', async () => {
    const user = userEvent.setup();
    const { unmount } = render(DateInputHarness, { value: '2026-12-05' });
    await user.click(screen.getByRole('button', { name: 'Clear' }));
    expect(value()).toBe('');
    expect(field().value).toBe('');
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
    unmount();

    render(DateInputHarness, { value: '2026-12-05', required: true });
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
  });

  it('disables the days outside min and max and flags a typed date outside them', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { value: '2026-12-15', min: '2026-12-10', max: '2026-12-20' });
    await user.click(field());
    await screen.findByRole('dialog');
    expect(day('2026-12-09').getAttribute('aria-disabled')).toBe('true');
    expect(day('2026-12-21').getAttribute('aria-disabled')).toBe('true');
    expect(day('2026-12-10').getAttribute('aria-disabled')).toBeNull();
    expect(screen.getByRole('button', { name: 'Previous month' })).toHaveProperty('disabled', true);
    await user.click(day('2026-12-09'));
    expect(value()).toBe('2026-12-15');
    await user.click(day('2026-12-20'));
    expect(value()).toBe('2026-12-20');

    await fireEvent.change(field(), { target: { value: '2026/12/01' } });
    expect(value()).toBe('2026-12-01');
    expect(field().validationMessage).toBe('Pick 2026/12/10 or later.');
  });
});

describe('DateInput with a time', () => {
  it('picks a day and keeps the calendar open for the time, then Done', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { type: 'datetime-local', value: '2026-12-05T14:30' });
    expect(field().value).toBe('2026/12/05 14:30');
    await user.click(field());
    const panel = await screen.findByRole('dialog', { name: 'Choose date and time' });
    await user.click(day('2026-12-24'));
    expect(value()).toBe('2026-12-24T14:30');
    expect(screen.queryByRole('dialog')).not.toBeNull();

    const hour = within(panel).getByRole('textbox', { name: 'Hour' }) as HTMLInputElement;
    const minute = within(panel).getByRole('textbox', { name: 'Minute' }) as HTMLInputElement;
    expect(hour.value).toBe('14');
    await user.click(hour);
    await user.keyboard('09');
    expect(value()).toBe('2026-12-24T09:30');
    expect(document.activeElement).toBe(minute);
    await user.keyboard('5{Enter}');
    expect(value()).toBe('2026-12-24T09:05');
    await user.keyboard('{ArrowUp}');
    expect(value()).toBe('2026-12-24T09:06');
    await user.click(hour);
    await user.keyboard('{ArrowDown}');
    expect(value()).toBe('2026-12-24T08:06');

    await user.click(within(panel).getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(field().value).toBe('2026/12/24 08:06');
  });

  it('Now sets today and the current time; a typed date keeps the time unless one is typed', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { type: 'datetime-local', value: '2026-12-05T14:30' });
    await user.click(field());
    await user.click(await screen.findByRole('button', { name: 'Now' }));
    expect(value()).toBe('2026-12-22T10:15');

    await fireEvent.change(field(), { target: { value: '2027-01-02' } });
    expect(value()).toBe('2027-01-02T10:15');
    await fireEvent.change(field(), { target: { value: '22.12.2027 18:45' } });
    expect(value()).toBe('2027-12-22T18:45');
    await fireEvent.change(field(), { target: { value: '2027-12-24T07:05' } });
    expect(value()).toBe('2027-12-24T07:05');
  });

  it('a time set before a day is used when the day is picked, and min keeps the time inside it', async () => {
    const user = userEvent.setup();
    render(DateInputHarness, { type: 'datetime-local', min: '2026-12-22T12:00' });
    await user.click(field());
    const panel = await screen.findByRole('dialog');
    await user.click(within(panel).getByRole('textbox', { name: 'Hour' }));
    await user.keyboard('08');
    expect(value()).toBe('');
    await user.click(day('2026-12-23'));
    expect(value()).toBe('2026-12-23T08:00');
    await user.click(day('2026-12-22'));
    expect(value()).toBe('2026-12-22T12:00');
    expect(day('2026-12-21').getAttribute('aria-disabled')).toBe('true');
  });
});
