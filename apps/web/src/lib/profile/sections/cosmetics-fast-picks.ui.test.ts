// Trying out many cosmetics quickly: the API lets only so many changes through (ADR 0111), so the
// picker waits for its turn and saves the newest pick, instead of showing an error.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const paint = (id: string, name: string) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });
const h = vi.hoisted(() => ({ sent: [] as string[], answer: (_id: string): string | null => null }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('./deck', async (orig) => ({ ...(await orig<typeof import('./deck')>()), deckAvailable: async () => false }));
vi.mock('$lib/api', async (orig) => {
  const api = await orig<typeof import('$lib/api')>();
  return {
    ...api,
    gql: vi.fn(async (_doc: unknown, vars: { paintId?: string }) => {
      if (vars.paintId === undefined) return {};
      h.sent.push(vars.paintId);
      const code = h.answer(vars.paintId);
      if (code) throw new api.ApiError(`refused: ${code}`, code);
      return {};
    }),
  };
});
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => ({
    account: { id: 'A', displayName: 'me', avatar: null }, badgeId: null, paintId: 'P1', fontId: null, subscribed: true, subscriptionEndsAt: null,
    badges: [], paints: [paint('P1', 'Sunset'), paint('P2', 'Aurora'), paint('P3', 'Ember')], lockedBadgeIds: [], lockedPaintIds: [], rewardBadgeIds: [], rewardPaintIds: [],
  }),
  loadCatalog: async () => ({ badges: new Map(), paints: new Map(), fonts: [] }),
  picked: (_id: string, o: object, pick: object) => ({ ...o, ...pick }),
}));

import CosmeticsPicker from './CosmeticsPicker.svelte';
import { toasts } from '$lib/tool/notices.svelte';

const radio = (name: RegExp) => screen.getByRole('radio', { name }) as HTMLInputElement;
const start = async () => {
  render(CosmeticsPicker, { accountId: 'A', mine: true, name: 'me' });
  await vi.waitFor(() => radio(/Sunset/));
};
const pick = async (name: RegExp) => {
  await fireEvent.click(radio(name));
  await vi.advanceTimersByTimeAsync(10);
};

describe('picking faster than the API lets changes through', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    h.sent.length = 0;
    toasts.length = 0;
  });
  afterEach(() => vi.useRealTimers());

  it('waits, stays usable, and saves only the newest pick', async () => {
    let full = true;
    h.answer = () => (full ? 'rate_limited' : null);
    await start();
    await pick(/Aurora/);
    expect(h.sent).toEqual(['P2']);
    expect(radio(/Aurora/).checked).toBe(true);
    expect(radio(/Ember/).getAttribute('aria-disabled')).toBeNull();
    await pick(/Ember/);
    full = false;
    await vi.advanceTimersByTimeAsync(3000);
    expect(h.sent).toEqual(['P2', 'P3']);
    expect(radio(/Ember/).checked).toBe(true);
    expect(toasts).toHaveLength(0);
  });

  it('sends nothing more when the newest pick is the saved one', async () => {
    h.answer = () => 'rate_limited';
    await start();
    await pick(/Aurora/);
    await pick(/Sunset/);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(h.sent).toEqual(['P2']);
    expect(radio(/Sunset/).checked).toBe(true);
    expect(toasts).toHaveLength(0);
  });

  it('gives up after a few turns, says so, and shows what is saved', async () => {
    h.answer = () => 'rate_limited';
    await start();
    await pick(/Aurora/);
    await pick(/Ember/);
    await vi.advanceTimersByTimeAsync(11_100);
    expect(h.sent).toEqual(['P2', 'P3', 'P3', 'P3', 'P3', 'P3']);
    expect(radio(/Sunset/).checked).toBe(true);
    expect(toasts).toHaveLength(1);
  });

  it('does not wait on any other refusal', async () => {
    h.answer = () => 'subscription_required';
    await start();
    await pick(/Aurora/);
    expect(h.sent).toEqual(['P2']);
    expect(radio(/Sunset/).checked).toBe(true);
    expect(toasts).toHaveLength(1);
  });
});
