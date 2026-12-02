// The tooltip is built when it shows and gone after: a hidden one used to take room at the window's edge and widen the page.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import IconButton from './IconButton.svelte';

describe('icon button tooltip', () => {
  it('is not in the page until the button is hovered or focused, and leaves with the pointer', async () => {
    const user = userEvent.setup();
    render(IconButton, { label: 'Refresh', icon: 'refresh' });
    const button = screen.getByRole('button', { name: 'Refresh' });
    expect(button.querySelector('.tip')).toBeNull();
    await user.hover(button);
    expect(button.querySelector('.tip')?.textContent).toBe('Refresh');
    await user.unhover(button);
    await waitFor(() => expect(button.querySelector('.tip')).toBeNull(), { timeout: 1000 });
  });

  it('keeps no resize listener per button', () => {
    const add = vi.spyOn(window, 'addEventListener');
    render(IconButton, { label: 'Refresh', icon: 'refresh' });
    expect(add.mock.calls.filter((c) => String(c[0]) === 'resize')).toHaveLength(0);
    add.mockRestore();
  });

  it('has no tooltip at all with tip="none"', async () => {
    const user = userEvent.setup();
    render(IconButton, { label: 'Close', icon: 'x', tip: 'none' });
    const button = screen.getByRole('button', { name: 'Close' });
    await user.hover(button);
    expect(button.querySelector('.tip')).toBeNull();
  });
});
