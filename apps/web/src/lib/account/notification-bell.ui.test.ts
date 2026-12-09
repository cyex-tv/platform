import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import NotificationBell from './NotificationBell.svelte';
import { inbox } from './inbox.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
afterEach(() => cleanup());

describe('Mark all read', () => {
  it('is disabled with nothing unread and enabled with some', async () => {
    inbox.count = 0;
    inbox.items = [];
    inbox.known = true;
    render(NotificationBell);
    await userEvent.setup().click(screen.getByRole('button', { name: 'Notifications' }));
    const btn = await screen.findByText('Mark all read');
    expect(btn.getAttribute('aria-disabled')).toBe('true');
    inbox.count = 2;
    await vi.waitFor(() => expect(btn.getAttribute('aria-disabled')).toBe('false'));
  });
});
