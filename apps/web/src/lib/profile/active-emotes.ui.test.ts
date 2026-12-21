import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import ActiveEmotes from './sections/ActiveEmotes.svelte';
import type { ProfileChannels } from './active';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('https://example.org/users/u/active') } }));

function show(...platforms: ProfileChannels['identities'][number]['platform'][]) {
  const identities = platforms.map((platform) => ({ platform, login: 'fox' }));
  return render(ActiveEmotes, { accountId: 'u', name: 'fox', mine: true, profile: { identities, activeSets: [] } });
}

it('shows a single Kick logo and label without a redundant channel switch', () => {
  const { container } = show('DISCORD', 'KICK');
  expect(screen.queryByRole('radio')).toBeNull();
  expect(screen.getByText('Kick').querySelector('svg')).toBeTruthy();
  expect(container.textContent).not.toMatch(/Discord|Twitch/);
});

it('switches between Twitch and Kick with distinct icons', async () => {
  const user = userEvent.setup();
  show('DISCORD', 'KICK', 'TWITCH');
  expect(screen.getAllByRole('radio')).toHaveLength(2);
  const twitch = screen.getByRole('radio', { name: 'Twitch', checked: true });
  const kick = screen.getByRole('radio', { name: 'Kick' });
  expect(kick.querySelector('svg')?.innerHTML).not.toEqual(twitch.querySelector('svg')?.innerHTML);
  await user.click(kick);
  expect(goto).toHaveBeenCalledWith('/users/u/active?c=kick', expect.anything());
});
