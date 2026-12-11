// The sign-in choices: Twitch and Kick always; Discord only when the server says it is set up
// (`signInPlatforms`), so no button points at a sign-in that answers 503.
import { render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gqlPublic: (...a: unknown[]) => gql(...a) }));

import SignInChoices from './SignInChoices.svelte';
import { signInPlatforms } from './signin-platforms.svelte';

// A fresh page load: the store forgets what it asked.
const fresh = async () => SignInChoices;

beforeEach(() => {
  gql.mockReset();
  signInPlatforms.forget();
});

describe('the sign-in choices', () => {
  it('offers Discord, signing in through the API, when it is set up', async () => {
    gql.mockResolvedValue({ signInPlatforms: ['TWITCH', 'KICK', 'DISCORD'] });
    render(await fresh(), { back: '/me', titleId: 't' });
    const discord = await screen.findByRole('link', { name: 'Continue with Discord' });
    expect(discord.getAttribute('href')).toMatch(/\/v1\/auth\/discord\/login\?return_to=%2Fme$/);
    expect(screen.getByRole('link', { name: 'Continue with Twitch' })).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Continue with Kick' })).toBeTruthy();
  });

  it('leaves Discord out when the server has no Discord client', async () => {
    gql.mockResolvedValue({ signInPlatforms: ['TWITCH', 'KICK'] });
    render(await fresh(), { back: '/', titleId: 't' });
    await waitFor(() => expect(gql).toHaveBeenCalled());
    expect(screen.getByRole('link', { name: 'Continue with Twitch' })).toBeTruthy();
    expect(screen.queryByRole('link', { name: 'Continue with Discord' })).toBeNull();
  });

  it('shows no Discord button when the answer fails, and keeps the other two', async () => {
    gql.mockRejectedValue(new Error('offline'));
    render(await fresh(), { back: '/', titleId: 't' });
    await waitFor(() => expect(gql).toHaveBeenCalled());
    expect(screen.queryByRole('link', { name: 'Continue with Discord' })).toBeNull();
    expect(screen.getByRole('link', { name: 'Continue with Kick' })).toBeTruthy();
  });
});
