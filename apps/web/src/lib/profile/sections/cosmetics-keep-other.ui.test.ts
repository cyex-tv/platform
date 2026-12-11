import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }] };
const badge = (id: string, name: string) => ({ id, name, tooltip: name, requiresSubscription: false, image: IMAGE });
const paint = (id: string, name: string) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });

const calls = vi.hoisted(() => [] as { doc: string; vars: Record<string, unknown> }[]);
vi.mock('$env/dynamic/public', () => ({ env: {} }));
// The cyex deck side (ADR 0064) is off here: its own test is deck-cosmetics.ui.test.ts.
vi.mock('./deck', async (orig) => ({ ...(await orig<typeof import('./deck')>()), deckAvailable: async () => false }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: vi.fn(async (doc: { toString(): string }, vars: Record<string, unknown>) => {
    calls.push({ doc: doc.toString(), vars });
    return {};
  }),
}));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => ({
    account: { id: 'A', displayName: 'me', avatar: null },
    badgeId: null,
    paintId: 'P1',
    subscribed: true,
    subscriptionEndsAt: null,
    badges: [badge('B1', 'Early')],
    paints: [paint('P1', 'Sunset')],
    lockedBadgeIds: [],
    lockedPaintIds: [],
    rewardBadgeIds: [],
    rewardPaintIds: [],
  }),
}));

import CosmeticsPicker from './CosmeticsPicker.svelte';

describe('picking one cosmetic keeps the other', () => {
  // The API reads a declared variable that isn't sent as null: an operation that names the paint
  // while only the badge changes would clear the paint.
  it('a badge pick sends an operation that never names the paint', async () => {
    render(CosmeticsPicker, { accountId: 'A', mine: true, name: 'me' });
    await fireEvent.click(await screen.findByRole('radio', { name: /Early/ }));
    await vi.waitFor(() => expect(calls.length).toBe(1));
    expect(calls[0].vars).toMatchObject({ badgeId: 'B1' });
    expect(calls[0].doc).not.toMatch(/\$paintId|paintId:/);
    expect((screen.getByRole('radio', { name: /Sunset/ }) as HTMLInputElement).checked).toBe(true);
  });

  it('a paint pick sends an operation that never names the badge', async () => {
    calls.length = 0;
    render(CosmeticsPicker, { accountId: 'A', mine: true, name: 'me' });
    const nones = await screen.findAllByRole('radio', { name: /None/ });
    await fireEvent.click(nones[nones.length - 1]);
    await vi.waitFor(() => expect(calls.length).toBeGreaterThan(0));
    const sent = calls.find((c) => 'paintId' in c.vars);
    expect(sent?.doc).not.toMatch(/\$badgeId|badgeId:/);
  });
});
