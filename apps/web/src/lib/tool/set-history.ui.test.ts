// A set's snapshots: what a restore changes, and what of that day it leaves out.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import SetHistory from './SetHistory.svelte';

const history = (snapshot: { added: number; removed: number; unavailable: number }, actions: unknown[] = []) => ({
  setHistory: { version: '7', actions, snapshots: [{ at: '2026-12-27T23:00:00Z', total: 40, ...snapshot }] },
});
const show = () => render(SetHistory, { setId: 'S1', setName: 'Main', owner: true, onchange: async () => {} });

beforeEach(() => {
  gql.mockReset();
});
afterEach(cleanup);

describe('a snapshot', () => {
  it('says how many emotes stay out of a restore', async () => {
    gql.mockResolvedValue(history({ added: 2, removed: 1, unavailable: 3 }));
    show();
    expect(await screen.findByText(/Adds 2 and removes 1/)).toBeTruthy();
    expect(screen.getByText('3 emotes of that day stay out: they’re gone or not allowed any more.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Restore' })).toBeTruthy();
  });

  it('isn’t called the same as the set when only what is gone tells them apart', async () => {
    gql.mockResolvedValue(history({ added: 0, removed: 0, unavailable: 1 }));
    show();
    expect(await screen.findByText('1 emote of that day stays out: it’s gone or not allowed any more.')).toBeTruthy();
    expect(screen.queryByText(/matches the current set/)).toBeNull();
    expect(screen.queryByRole('button', { name: 'Restore' })).toBeNull();
  });

  it('says so when it is the same as the set', async () => {
    gql.mockResolvedValue(history({ added: 0, removed: 0, unavailable: 0 }));
    show();
    expect(await screen.findByText('This snapshot matches the current set.')).toBeTruthy();
    expect(screen.queryByText(/stay/)).toBeNull();
  });

  it('that was restored shows in the activity with what stayed out', async () => {
    gql.mockResolvedValue(history({ added: 0, removed: 0, unavailable: 0 }, [{ actorId: 'ME', actorName: 'nora_byte', action: 'restored', name: '2026-12-26T23:00:00Z', nextName: '3 left out', at: '2026-12-28T09:00:00Z' }]));
    show();
    expect((await screen.findByText(/^Snapshot · /)).textContent).toMatch(/, 3 left out$/);
  });
});
