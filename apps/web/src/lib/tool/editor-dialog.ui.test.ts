import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import EditorDialog from './EditorDialog.svelte';

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

describe('editor dialog while a save is on its way', () => {
  it('ignores Esc, Close and Cancel until the answer is in', async () => {
    let finish!: () => void;
    const onsave = vi.fn(() => new Promise<void>((r) => (finish = r)));
    const r = render(EditorDialog, { held: new Set(['SETS', 'CHANNELS', 'EMOTES']) as never, sets: [], onsave, describe: () => 'no' });
    (r.component as unknown as { open: (...a: unknown[]) => void }).open({ id: 'U', displayName: 'Ana' }, { permissions: ['EMOTES'], scope: { all: true, ids: [] } }, 'add');
    const d = document.querySelector('dialog')!;
    await fireEvent.submit(d.querySelector('form')!);
    expect(onsave).toHaveBeenCalled();
    await screen.findByText('Saving…');
    const esc = new Event('cancel', { cancelable: true });
    d.dispatchEvent(esc);
    expect(esc.defaultPrevented).toBe(true);
    expect((screen.getByRole('button', { name: 'Close' }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled).toBe(true);
    finish();
    await vi.waitFor(() => expect(d.hasAttribute('open')).toBe(false));
  });

  it('closes on Esc when nothing is saving', async () => {
    const r = render(EditorDialog, { held: new Set(['EMOTES']) as never, sets: [], onsave: async () => {}, describe: () => 'no' });
    (r.component as unknown as { open: (...a: unknown[]) => void }).open({ id: 'U', displayName: 'Ana' }, { permissions: ['EMOTES'], scope: { all: true, ids: [] } }, 'add');
    const esc = new Event('cancel', { cancelable: true });
    document.querySelector('dialog')!.dispatchEvent(esc);
    expect(esc.defaultPrevented).toBe(false);
  });
});

const SETS = [
  { id: 's1', name: 'Main' },
  { id: 's2', name: 'Subs' },
  { id: 's3', name: 'Seasonal' },
];
const ALL = ['EMOTES', 'SETS', 'CHANNELS', 'SCHEDULES', 'EMOTE_UPLOAD', 'EMOTE_MANAGE', 'PROFILE', 'BILLING_PAYMENT', 'BILLING_SUBSCRIPTION', 'EDITORS'];

function openDialog(props: Record<string, unknown> = {}, start: Record<string, unknown> = {}) {
  const r = render(EditorDialog, { held: new Set(ALL) as never, sets: SETS, onsave: async () => {}, describe: () => 'no', ...props });
  (r.component as unknown as { open: (...a: unknown[]) => void }).open(
    { id: 'U', displayName: 'Ana' },
    { permissions: ['EMOTES'], scope: { all: true }, ...start },
    'edit',
  );
  return r;
}
const trigger = () => screen.getByRole('button', { name: /Sets they can edit/ });
const panel = () => screen.queryByRole('dialog', { name: 'Sets they can edit' });
const setBox = (name: string) => screen.getByRole('checkbox', { name }) as HTMLInputElement;

describe('the sets dropdown', () => {
  it('stays open while ticking two sets, and the trigger reads "2 sets"', async () => {
    openDialog();
    await fireEvent.click(trigger());
    expect(panel()).not.toBeNull();
    await fireEvent.click(setBox('Main'));
    await fireEvent.click(setBox('Subs'));
    expect(panel()).not.toBeNull();
    expect(setBox('Main').checked).toBe(true);
    expect(setBox('Subs').checked).toBe(true);
    expect(trigger().textContent).toContain('2 sets');
  });

  it('closes on Confirm, focus back on the trigger, dialog still open', async () => {
    openDialog();
    await fireEvent.click(trigger());
    await fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    await vi.waitFor(() => expect(panel()).toBeNull());
    expect(document.activeElement).toBe(trigger());
    expect(document.querySelector('dialog')!.hasAttribute('open')).toBe(true);
  });

  it('closes on a pointerdown outside it', async () => {
    openDialog();
    await fireEvent.click(trigger());
    expect(panel()).not.toBeNull();
    await fireEvent.pointerDown(screen.getByText('Admin'));
    await vi.waitFor(() => expect(panel()).toBeNull());
    expect(document.querySelector('dialog')!.hasAttribute('open')).toBe(true);
  });

  it('closes on Esc without closing the dialog, and focus goes back to the trigger', async () => {
    openDialog();
    await fireEvent.click(trigger());
    const filter = screen.getByRole('searchbox', { name: 'Filter sets' });
    const esc = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    filter.dispatchEvent(esc);
    // A cancelled Esc keydown is what keeps the browser from closing the dialog.
    expect(esc.defaultPrevented).toBe(true);
    await vi.waitFor(() => expect(panel()).toBeNull());
    expect(document.activeElement).toBe(trigger());
    const cancel = new Event('cancel', { cancelable: true });
    document.querySelector('dialog')!.dispatchEvent(cancel);
    expect(document.querySelector('dialog')!.hasAttribute('open')).toBe(true);
  });

  it('opens with ArrowDown, focuses the filter, and the filter narrows the rows', async () => {
    openDialog();
    await fireEvent.keyDown(trigger(), { key: 'ArrowDown' });
    const filter = (await screen.findByRole('searchbox', { name: 'Filter sets' })) as HTMLInputElement;
    await vi.waitFor(() => expect(document.activeElement).toBe(filter));
    expect(screen.getAllByRole('checkbox', { name: /Main|Subs|Seasonal/ })).toHaveLength(3);
    await fireEvent.input(filter, { target: { value: 'su' } });
    expect(screen.queryByRole('checkbox', { name: 'Main' })).toBeNull();
    expect(screen.getByRole('checkbox', { name: 'Subs' })).toBeTruthy();
    // ↓ moves from the filter to the first row.
    await fireEvent.keyDown(filter, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(screen.getByRole('checkbox', { name: /^All sets/ }));
  });

  it('a manager limited to some sets sees only theirs, never All sets', async () => {
    openDialog({ mine: { all: false, ids: ['s2'] } }, { scope: { all: false, ids: ['s2'] } });
    await fireEvent.click(trigger());
    expect(screen.queryByRole('checkbox', { name: /^All sets/ })).toBeNull();
    expect(screen.queryByRole('checkbox', { name: 'Main' })).toBeNull();
    await fireEvent.click(setBox('Subs'));
    expect(trigger().textContent).toContain('Select sets');
  });
});

describe('the permissions', () => {
  const box = (name: string) => screen.getByRole('checkbox', { name }) as HTMLInputElement;

  it('ticks Sets and Channel settings independently', async () => {
    openDialog({}, { permissions: [] });
    await fireEvent.click(box('Create and manage sets'));
    expect(box('Create and manage sets').checked).toBe(true);
    expect(box('Channel settings').checked).toBe(false);
    await fireEvent.click(box('Channel settings'));
    expect(box('Channel settings').checked).toBe(true);
    expect(box('Channel settings').disabled).toBe(false);
    await fireEvent.click(box('Channel settings'));
    expect(box('Channel settings').checked).toBe(false);
    expect(box('Create and manage sets').checked).toBe(true);
  });

  it('ticks Set schedules apart from Channel settings, and saves it', async () => {
    const onsave = vi.fn(async () => {});
    openDialog({ onsave }, { permissions: ['CHANNELS'] });
    await tick();
    expect(box('Channel settings').checked).toBe(true);
    expect(box('Set schedules').checked).toBe(false);
    await fireEvent.click(box('Set schedules'));
    expect(box('Set schedules').checked).toBe(true);
    await fireEvent.click(box('Channel settings'));
    expect(box('Channel settings').checked).toBe(false);
    expect(box('Set schedules').checked).toBe(true);
    const [line, tip] = box('Set schedules').getAttribute('aria-describedby')!.split(' ').map((id) => document.getElementById(id)!);
    expect(line.textContent).toMatch(/set schedules/);
    expect(tip.textContent).toMatch(/needs Create and manage sets/);
    expect(document.getElementById(box('Channel settings').getAttribute('aria-describedby')!.split(' ')[1])!.textContent).not.toMatch(/schedule/);
    await fireEvent.submit(document.querySelector('dialog form')!);
    expect(onsave).toHaveBeenCalled();
    expect((onsave.mock.calls[0] as unknown[])[1]).toEqual(['SCHEDULES']);
  });

  it('a manager without Set schedules can’t tick it', () => {
    openDialog({ held: new Set(['CHANNELS', 'EDITORS']) }, { permissions: [] });
    expect(box('Channel settings').disabled).toBe(false);
    expect(screen.queryByRole('checkbox', { name: 'Set schedules' }) === null || box('Set schedules').disabled).toBe(true);
  });

  it('never says channel settings come with sets, and describes each box by its line and its tooltip', () => {
    openDialog({}, { permissions: ['SETS'] });
    expect(document.body.textContent).not.toMatch(/Comes with managing sets/);
    const sets = box('Create and manage sets');
    const [line, tip] = sets.getAttribute('aria-describedby')!.split(' ').map((id) => document.getElementById(id)!);
    expect(line.textContent).toMatch(/resize/);
    expect(tip.getAttribute('role')).toBe('tooltip');
    expect(tip.textContent).toMatch(/active set/);
  });

  it('no longer says billing waits for subscriptions', () => {
    openDialog();
    expect(document.body.textContent).not.toMatch(/once subscriptions launch/);
    expect(box('Manage payment methods').disabled).toBe(false);
    expect(box('Manage subscription').disabled).toBe(false);
  });

  it('shows a tooltip on hover or tap of the help mark, at once on keyboard focus, and Esc puts it away first', async () => {
    openDialog();
    const row = () => box('Manage editors').closest('.perm')!;
    const help = row().querySelector<HTMLButtonElement>('.help')!;
    // Out of the tab order and hidden from screen readers: the box itself is described by the tip.
    expect(help.tabIndex).toBe(-1);
    expect(help.getAttribute('aria-hidden')).toBe('true');
    await fireEvent.pointerEnter(help);
    expect(row().classList.contains('tip-up')).toBe(true);
    expect(row().classList.contains('tip-now')).toBe(false);
    await fireEvent.pointerLeave(help);
    expect(row().classList.contains('tip-up')).toBe(false);
    await fireEvent.click(help);
    expect(row().classList.contains('tip-now')).toBe(true);
    const esc = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    row().dispatchEvent(esc);
    expect(esc.defaultPrevented).toBe(true);
    await tick();
    expect(row().classList.contains('tip-up')).toBe(false);
    expect(document.querySelector('dialog')!.hasAttribute('open')).toBe(true);
  });

  it('counts what is ticked in the footer', async () => {
    openDialog({}, { permissions: ['EMOTES', 'SETS'] });
    const summary = () => document.querySelector('footer .summary')!.textContent!.replace(/\s+/g, ' ').trim();
    await tick();
    expect(summary()).toBe('2 of 10 permissions');
    await fireEvent.click(box('Manage editors'));
    expect(summary()).toBe('3 of 10 permissions');
    await fireEvent.click(screen.getByRole('checkbox', { name: /^Admin/ }));
    expect(summary()).toBe('10 of 10 permissions');
  });
});

describe('Admin and the group headings', () => {
  const box = (name: string) => screen.getByRole('checkbox', { name }) as HTMLInputElement;
  const admin = () => screen.getByRole('checkbox', { name: /^Admin/ }) as HTMLInputElement;

  it('a group heading ticks every permission in its group, and is tri-state', async () => {
    openDialog({}, { permissions: [] });
    const emotes = box('Emotes');
    expect(emotes.checked).toBe(false);
    expect(emotes.indeterminate).toBe(false);
    await fireEvent.click(box('Upload'));
    expect(emotes.checked).toBe(false);
    expect(emotes.indeterminate).toBe(true);
    await fireEvent.click(emotes);
    expect(box('Upload').checked).toBe(true);
    expect(box('Manage').checked).toBe(true);
    expect(emotes.checked).toBe(true);
    expect(emotes.indeterminate).toBe(false);
    // Other groups are left as they were.
    expect(box('Edit set emotes').checked).toBe(false);
    await fireEvent.click(emotes);
    expect(box('Upload').checked).toBe(false);
    expect(box('Manage').checked).toBe(false);
  });

  it('Admin ticks everything, unticks everything, and shows a dash when only some are ticked', async () => {
    openDialog({}, { permissions: ['EMOTES'] });
    await tick();
    expect(admin().checked).toBe(false);
    expect(admin().indeterminate).toBe(true);
    await fireEvent.click(admin());
    expect(screen.getAllByRole('checkbox', { name: /^(?!Admin)/ }).filter((b) => !(b as HTMLInputElement).closest('.sets')).every((b) => (b as HTMLInputElement).checked)).toBe(true);
    expect(box('Billing and subscription').checked).toBe(true);
    expect(admin().indeterminate).toBe(false);
    await fireEvent.click(admin());
    expect(box('Edit set emotes').checked).toBe(false);
    expect(admin().checked).toBe(false);
    expect(admin().indeterminate).toBe(false);
    expect((screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('with only some permissions held, the heading and Admin count only those', async () => {
    openDialog({ held: new Set(['EMOTES', 'EMOTE_UPLOAD']) }, { permissions: [] });
    expect(box('Channels').disabled).toBe(true);
    await fireEvent.click(box('Emotes'));
    expect(box('Upload').checked).toBe(true);
    expect(box('Manage').checked).toBe(false);
    expect(box('Emotes').checked).toBe(true);
    await fireEvent.click(admin());
    expect(box('Edit set emotes').checked).toBe(true);
    expect(admin().checked).toBe(true);
  });

  it('opens pre-filled for an editor, and leaves the sets out when there are none to pick', async () => {
    openDialog({ sets: null }, { permissions: ['SETS', 'CHANNELS'] });
    await tick();
    expect(box('Create and manage sets').checked).toBe(true);
    expect(box('Channel settings').checked).toBe(true);
    expect(box('Edit set emotes').checked).toBe(false);
    expect(box('Emote sets').indeterminate).toBe(true);
    // Set schedules is its own box (owner, 2026/12/22): Channel settings alone ticks the group halfway.
    expect(box('Set schedules').checked).toBe(false);
    expect(box('Channels').indeterminate).toBe(true);
    expect(screen.queryByRole('button', { name: /Sets they can edit/ })).toBeNull();
  });
});
