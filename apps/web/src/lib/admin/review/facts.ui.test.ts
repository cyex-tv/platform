// What the review detail says about an upload's picture: how many frames an animated one has.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EmoteFieldsFragment } from '$lib/gql/graphql';
import Facts from './Facts.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: async () => ({ accountCosmetics: [] }), onSignedOut: () => () => {} }));

const upload = (over: object) =>
  ({
    id: 'E1', name: 'pupHmm', state: 'PENDING', processing: 'READY', animated: true, tags: [], host: 'https://cdn.example/1', createdAt: '2026-12-01T12:00:00Z', channelCount: 0, visibility: 'UNLISTED',
    approvals: { publicListing: 'PENDING', personalUse: 'PENDING', listingRequested: true }, flags: { zeroWidth: false, private: false, wide: false }, deleted: null, owner: null, files: [], ...over,
  }) as unknown as EmoteFieldsFragment & { frameCount?: number | null };

afterEach(cleanup);

describe('an upload’s frames', () => {
  it('are counted for an animated one', () => {
    render(Facts, { emote: upload({ frameCount: 1200 }) });
    expect(screen.getByRole('list', { name: 'Flags' }).textContent!.trim()).toBe('1.200 frames');
  });
  it('are left out for a still one, and where the API doesn’t say', () => {
    render(Facts, { emote: upload({ animated: false, frameCount: 1 }) });
    expect(screen.queryByText(/frame/)).toBeNull();
    cleanup();
    render(Facts, { emote: upload({}) });
    expect(screen.queryByText(/frame/)).toBeNull();
  });
});
