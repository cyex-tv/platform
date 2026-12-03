// Rejecting needs no reason: a ready reason, a typed one, or none.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import ReasonPicker from './ReasonPicker.svelte';

beforeAll(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

async function openWith(onsubmit = vi.fn()) {
  const r = render(ReasonPicker, { title: 'Reject pupHmm', action: 'Reject', presets: ['Blurry', 'Duplicate'], onsubmit });
  r.component.open();
  await Promise.resolve();
  return { ...r, onsubmit };
}

describe('ReasonPicker', () => {
  it('rejects without a reason when none is given', async () => {
    const { onsubmit } = await openWith();
    const send = screen.getByRole('button', { name: 'Reject without reason' });
    await fireEvent.click(send);
    expect(onsubmit).toHaveBeenCalledWith('');
  });

  it('sends a ready reason, picked by click or by its number key, and a second pick clears it', async () => {
    const { onsubmit, container } = await openWith();
    const blurry = screen.getByRole('button', { name: /Blurry/ });
    await fireEvent.click(blurry);
    expect(blurry.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(blurry);
    expect(blurry.getAttribute('aria-pressed')).toBe('false');
    await fireEvent.keyDown(container.querySelector('.rp')!, { key: '2' });
    expect(screen.getByRole('button', { name: /Duplicate/ }).getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(onsubmit).toHaveBeenCalledWith('Duplicate');
  });

  it('sends a typed reason, trimmed', async () => {
    const { onsubmit } = await openWith();
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: '  Not an emote  ' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(onsubmit).toHaveBeenCalledWith('Not an emote');
  });

  it('quick (the review queue): a number key sends that ready reason at once, from anywhere in the dialog', async () => {
    const onsubmit = vi.fn();
    const r = render(ReasonPicker, { title: 'Reject pupHmm', action: 'Reject', presets: ['Blurry', 'Duplicate'], quick: true, onsubmit });
    r.component.open();
    await Promise.resolve();
    // Enter is on the button: focus starts there, so Enter sends without a reason.
    await vi.waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Reject without reason' })));
    // A digit past the list does nothing; typing a digit in the field is just typing.
    await fireEvent.keyDown(document.activeElement!, { key: '3' });
    await fireEvent.keyDown(screen.getByRole('textbox'), { key: '1' });
    expect(onsubmit).not.toHaveBeenCalled();
    await fireEvent.keyDown(document.activeElement!, { key: '2' });
    await vi.waitFor(() => expect(onsubmit).toHaveBeenCalledWith('Duplicate'));
    expect(screen.getByText(/Press 1-2 to send a ready reason/)).toBeTruthy();
  });

  it('quick: a number key does nothing while the discard question is showing', async () => {
    const onsubmit = vi.fn();
    const r = render(ReasonPicker, { title: 'Reject pupHmm', action: 'Reject', presets: ['Blurry', 'Duplicate'], quick: true, onsubmit });
    r.component.open();
    await Promise.resolve();
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'typed' } });
    const dialog = document.querySelector('dialog')!;
    dialog.dispatchEvent(new Event('cancel', { cancelable: true }));
    await screen.findByText('Discard your changes?');
    await fireEvent.keyDown(screen.getByRole('button', { name: 'Keep editing', hidden: true }), { key: '1' });
    expect(onsubmit).not.toHaveBeenCalled();
  });
});
