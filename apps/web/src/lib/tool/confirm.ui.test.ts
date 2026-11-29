import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { bubbleText } from './confirm';
import Confirm from './Confirm.svelte';

describe('bubbleText', () => {
  it('reads the old confirm texts', () => {
    expect(bubbleText('Click again to delete', 'Delete')).toEqual({ action: 'Delete', note: '' });
    expect(bubbleText('Click again to disable all codes', 'Disable')).toEqual({ action: 'Disable all codes', note: '' });
    expect(bubbleText('Click again: 3 owners', 'Delete')).toEqual({ action: 'Delete', note: '3 owners' });
    expect(bubbleText('Click again', 'Delete')).toEqual({ action: 'Delete', note: '' });
    expect(bubbleText('Really?', 'Delete')).toEqual({ action: 'Really?', note: '' });
  });
});

describe('Confirm', () => {
  const props = () => ({ label: 'Delete emote', confirm: 'Click again to delete', onconfirm: vi.fn() });

  it('asks in a bubble first and confirms only from there', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    const button = screen.getByRole('button', { name: 'Delete emote' });
    await user.click(button);
    expect(p.onconfirm).not.toHaveBeenCalled();
    const bubble = await screen.findByRole('alertdialog');
    expect(bubble).toBeTruthy();
    // A second click on the same button doesn't confirm, it takes the bubble back.
    await user.click(button);
    expect(p.onconfirm).not.toHaveBeenCalled();
    expect(screen.queryByRole('alertdialog')).toBeNull();

    await user.click(button);
    await user.click(await screen.findByRole('button', { name: 'Delete' }));
    expect(p.onconfirm).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it('moves focus to the action, Enter confirms', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    await user.click(screen.getByRole('button', { name: 'Delete emote' }));
    const yes = await screen.findByRole('button', { name: 'Delete' });
    await vi.waitFor(() => expect(document.activeElement).toBe(yes));
    await user.keyboard('{Enter}');
    expect(p.onconfirm).toHaveBeenCalledTimes(1);
  });

  it('cancels on Escape (focus back) and on a click outside', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    const button = screen.getByRole('button', { name: 'Delete emote' });
    await user.click(button);
    await screen.findByRole('alertdialog');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(document.activeElement).toBe(button);

    await user.click(button);
    await screen.findByRole('alertdialog');
    await user.click(document.body);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(p.onconfirm).not.toHaveBeenCalled();
  });

  it('does not open while busy', () => {
    render(Confirm, { ...props(), busy: true });
    expect((screen.getByRole('button', { name: 'Delete emote' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
