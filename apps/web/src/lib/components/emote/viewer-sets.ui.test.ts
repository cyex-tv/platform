// The emote page's "Add to set" for someone whose sets hold more than one answer of the API may: the sets are
// still offered, without saying which of them have the emote.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/emotes/E1'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { ApiError } from '$lib/api';
import { closeNames, emoteNames } from '$lib/sets/names.svelte';
import EmoteActions from '../EmoteActions.svelte';
import { Viewer } from './viewer.svelte';

const owner = { id: 'ME', displayName: 'quietoak', avatar: null };
const set = (id: string, name: string) => ({ id, name, kind: 'CHANNEL', isDefault: false, visibility: 'LISTED', capacity: 1000, slotsUsed: 1000, owner });
let refused: ApiError | null = null;

beforeEach(() => {
  refused = null;
  gql.mockReset().mockImplementation(async (doc: unknown) => {
    const q = String(doc);
    if (q.includes('query MySetNames')) {
      if (refused) throw refused;
      return { mySets: [{ id: 'S1', name: 'Main', kind: 'CHANNEL', emotes: [{ name: 'fernYawn', emote: { id: 'E1' } }] }] };
    }
    if (q.includes('query MySets')) return { mySets: [set('S1', 'Main'), set('S2', 'Spare')], editorSets: [], editorOf: [] };
    if (q.includes('query MyChannels')) return { myChannels: [{ activeSetId: 'S1' }], mySets: [], editorChannels: [], editorSets: [], editorOf: [] };
    if (q.includes('mutation AddSetEmote')) throw new ApiError('Taken.', 'already_in_set');
    return {};
  });
});

const open = async () => {
  render(EmoteActions, { emoteId: 'E1', name: 'fernYawn', viewer: new Viewer('E1') });
  await fireEvent.click(screen.getByRole('button', { name: /Add to set/ }));
};

describe('your sets on the emote page', () => {
  it('say which of them have the emote', async () => {
    await open();
    expect((await screen.findByRole('button', { name: /^Main/ })).textContent).toMatch(/as\s*fernYawn/);
    expect(screen.queryByText(/Couldn’t check/)).toBeNull();
  });

  it.each(['too_many', 'too_many_fields', 'busy'])('are offered without that when they hold too much for one answer (%s)', async (code) => {
    refused = new ApiError('These sets have more than 8.000 emotes together.', code);
    await open();
    const main = await screen.findByRole('button', { name: /^Main/ });
    expect(screen.getByRole('button', { name: /^Spare/ })).toBeTruthy();
    expect(main.textContent).toContain('On your channel');
    expect(screen.getByText('Couldn’t check which sets have it already.')).toBeTruthy();
    expect(screen.queryByText(/Couldn’t reach/)).toBeNull();
    // Pressed on a set that does have it, the names it has there open instead of an error.
    await fireEvent.click(main);
    await waitFor(() => expect(emoteNames.request?.set.id).toBe('S1'));
    closeNames();
  });
});
