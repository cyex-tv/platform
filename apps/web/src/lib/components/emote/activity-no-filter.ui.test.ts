// The emote page's Activity tab: only what happened to the emote itself (emoteLifecycle, owner
// request 2026/11/30), never "added to <set>" lines (those are the Channels tab's), and no filters
// (owner rule, 2026/11/22: "emote page activity doesn't need a search field").
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ActivityTab from './ActivityTab.svelte';

const { gql, state } = vi.hoisted(() => ({ gql: vi.fn(), state: { url: new URL('http://x/emotes/E1?tab=activity') } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: state }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a) }));

const ana = { id: 'A1', displayName: 'Ana', avatar: null };
const lines = [
  { id: 'L4', kind: 'VISIBILITY_CHANGED', at: '2026-11-22T10:00:00Z', detail: 'UNLISTED', previous: 'PUBLIC', actor: null },
  { id: 'L3', kind: 'RENAMED', at: '2026-11-21T10:00:00Z', detail: 'waveNew', previous: 'wave', actor: ana },
  { id: 'L2', kind: 'APPROVED', at: '2026-11-20T11:00:00Z', detail: null, previous: null, actor: null },
  { id: 'L1', kind: 'UPLOADED', at: '2026-11-20T10:00:00Z', detail: null, previous: null, actor: ana },
];

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    const text = JSON.stringify(doc);
    if (text.includes('emoteLifecycle')) return { emoteLifecycle: { entries: lines, next: null } };
    return { accountCosmetics: [], account: null };
  });
});
afterEach(() => cleanup());

const feedCalls = () => gql.mock.calls.filter((c) => JSON.stringify(c[0]).includes('emoteLifecycle'));

describe('emote Activity', () => {
  it('shows the emote’s own events, newest first, and asks for no set activity', async () => {
    render(ActivityTab, { emoteId: 'E1', name: 'wave' });
    await vi.waitFor(() => expect(screen.getByTestId('emote-activity')).toBeTruthy());
    const items = screen.getAllByRole('listitem').map((li) => li.textContent?.replace(/\s+/g, ' ').trim() ?? '');
    expect(items[0]).toMatch(/^Made unlisted/);
    expect(items[1]).toMatch(/^Renamed from wave to waveNew by Ana/);
    expect(items[2]).toMatch(/^Approved for the public listing/);
    expect(items[3]).toMatch(/^Uploaded by Ana/);
    expect(screen.queryByText(/Added to/)).toBeNull();
    expect(gql.mock.calls.some((c) => JSON.stringify(c[0]).includes('emoteActivity'))).toBe(false);
  });

  it('has no "By" field or other filter, and ignores an old ?by= in the address', async () => {
    state.url = new URL('http://x/emotes/E1?tab=activity&by=A1');
    render(ActivityTab, { emoteId: 'E1', name: 'wave' });
    await vi.waitFor(() => expect(feedCalls().length).toBe(1));
    expect(feedCalls()[0][1]).toEqual({ emoteId: 'E1', before: null, limit: 30 });
    expect(screen.queryByRole('combobox')).toBeNull();
    expect(screen.queryByText('By')).toBeNull();
    expect(gql.mock.calls.some((c) => JSON.stringify(c[0]).includes('activityTopActors'))).toBe(false);
  });
});
