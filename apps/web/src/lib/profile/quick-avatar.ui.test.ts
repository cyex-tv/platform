// The camera button on your own profile picture (ADR 0051): only on your own profile; it opens the
// file picker at once for a subscriber, and the Profile picture tab for anyone who can't upload now.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { avatars } from './avatars.svelte';
import ProfileHeader from './ProfileHeader.svelte';
import QuickAvatar from './QuickAvatar.svelte';
import { NOBODY } from './rows';

const { gql, goto } = vi.hoisted(() => ({ gql: vi.fn(), goto: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: (...a: unknown[]) => goto(...a), invalidateAll: async () => {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const LIMITS = { maxBytes: 8 * 1024 * 1024, maxSide: 2048, maxFrames: 250, maxDurationMs: 15000, history: 5, uploadsPerHour: 10 };
const mine = (over: Record<string, unknown> = {}) => ({
  subscribed: true, currentId: null, animated: true, pictures: [], fallbackPlatform: 'TWITCH', fallbackAvatar: null, blocked: null, limits: LIMITS, ...over,
});

beforeEach(() => {
  gql.mockReset();
  goto.mockReset();
  avatars.mine = null;
  avatars.loading = false;
  avatars.upload = null;
  avatars.shown = undefined;
});
afterEach(() => vi.restoreAllMocks());

describe('the quick picture button', () => {
  it('is on your own profile only', async () => {
    gql.mockResolvedValue({ accountCosmetics: [], myAvatars: mine() });
    const props = { account: { id: 'ME', displayName: 'lumen_fox' }, profile: null };
    const other = render(ProfileHeader, { props: { ...props, relation: NOBODY } });
    expect(screen.queryByRole('button', { name: 'Change profile picture' })).toBeNull();
    other.unmount();
    render(ProfileHeader, { props: { ...props, relation: { mine: true, perms: new Set<never>() } } });
    expect(await screen.findByRole('button', { name: 'Change profile picture' })).toBeTruthy();
  });

  it('opens the file picker at once for a subscriber', async () => {
    gql.mockResolvedValue({ myAvatars: mine() });
    const click = vi.spyOn(HTMLInputElement.prototype, 'click').mockImplementation(() => {});
    render(QuickAvatar, { accountId: 'ME', src: null, name: 'lumen_fox' });
    await waitFor(() => expect(avatars.mine).not.toBeNull());
    await fireEvent.click(screen.getByRole('button', { name: 'Change profile picture' }));
    expect(click).toHaveBeenCalledOnce();
    expect(goto).not.toHaveBeenCalled();
  });

  it('takes anyone who can’t upload now to the Profile picture tab', async () => {
    gql.mockResolvedValue({ myAvatars: mine({ subscribed: false }) });
    const click = vi.spyOn(HTMLInputElement.prototype, 'click').mockImplementation(() => {});
    render(QuickAvatar, { accountId: 'ME', src: null, name: 'lumen_fox' });
    const button = await screen.findByRole('button', { name: 'Profile picture settings' });
    await fireEvent.click(button);
    expect(click).not.toHaveBeenCalled();
    expect(goto).toHaveBeenCalledWith(expect.stringContaining('s=avatar'));
  });

  it('shows the upload on the picture', async () => {
    avatars.mine = mine() as never;
    avatars.upload = { share: 0.42, processing: false };
    render(QuickAvatar, { accountId: 'ME', src: null, name: 'lumen_fox' });
    expect(screen.getByText('42%')).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Uploading your picture, 42%' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
