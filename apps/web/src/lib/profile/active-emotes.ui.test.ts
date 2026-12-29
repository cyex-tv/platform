import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import ActiveEmotes from './sections/ActiveEmotes.svelte';
import type { ProfileChannels } from './active';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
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

const slot = (i: number) => ({ name: `emote${i}`, zeroWidth: false, addedAt: '2026-11-01T00:00:00Z',
  emote: { id: `E${i}`, name: `emote${i}`, host: `https://cdn.example/${i}`, animated: false, files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }], owner: null, flags: 0, state: 'APPROVED' } });
/** The profile of a channel that shows a set of `size`; `hold` keeps every page after the first back. */
function active(size: number, hold?: Promise<void>) {
  const all = Array.from({ length: size }, (_, i) => slot(i));
  gql.mockReset();
  gql.mockImplementation(async (doc: string, v: { id: string; page: number; perPage: number; emotesUpTo: number }) => {
    if (doc.includes('query PublicSet')) return { set: { id: v.id, version: 1, name: 'Main', capacity: 10000, slotsUsed: size, emotes: size > v.emotesUpTo ? [] : all } };
    if (!doc.includes('query SetEmotes')) return {};
    if (v.page > 1) await hold;
    return { setEmotes: { total: size, items: all.slice((v.page - 1) * v.perPage, v.page * v.perPage) } };
  });
  const profile = { identities: [{ platform: 'TWITCH' as const, login: 'fox' }], activeSets: [{ platform: 'TWITCH' as const, login: 'fox', setId: `S${size}`, setName: 'Main' }] };
  return render(ActiveEmotes, { accountId: 'u', name: 'fox', mine: false, profile });
}

it('reads a normal set in one request', async () => {
  active(30);
  await waitFor(() => expect(screen.getByRole('list', { name: 'Active emotes' }).querySelectorAll('.tile')).toHaveLength(30));
  expect(gql).toHaveBeenCalledTimes(1);
  expect(screen.queryByText(/So far/)).toBeNull();
});

it('shows the first emotes of a very big set at once, with the set’s own number, and says the rest is loading', async () => {
  let go = () => {};
  const { container } = active(2600, new Promise((r) => (go = r)));
  await waitFor(() => expect(screen.getByText('Loading all 2.600 emotes. So far: 200')).toBeTruthy());
  expect(screen.getByRole('list', { name: 'Active emotes' }).querySelectorAll('.tile')).toHaveLength(120);
  expect(container.textContent).toContain('2.600 / 10.000');
  expect(screen.getByText('Showing 120 of 2.600')).toBeTruthy();
  await userEvent.type(screen.getByRole('searchbox'), 'emote2599');
  expect(screen.queryByText('No emote matches.')).toBeNull();
  expect(screen.getByText('Searching the set…')).toBeTruthy();
  go();
  await waitFor(() => expect(screen.getByRole('list', { name: 'Active emotes' }).querySelectorAll('.tile')).toHaveLength(1));
  await waitFor(() => expect(screen.queryByText(/So far/)).toBeNull());
});
