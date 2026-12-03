import { render, screen, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }] };
const badge = (id: string, name: string, requiresSubscription = false) => ({ id, name, tooltip: name, requiresSubscription, image: IMAGE });
const paint = (id: string, name: string, requiresSubscription = false) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });

const owned = vi.hoisted(() => ({ value: null as any }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})) }));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => owned.value,
  picked: (_id: string, o: any) => o,
}));

import CosmeticsPicker from './CosmeticsPicker.svelte';

const base = { account: { id: 'A', displayName: 'me', avatar: null }, badgeId: null, paintId: null, subscribed: false, subscriptionEndsAt: null };

describe('locked cosmetics in the profile picker', () => {
  it('locks what the API lists, keeps it listed, and says why', async () => {
    owned.value = {
      ...base,
      badges: [badge('B1', 'Early'), badge('B2', 'Helper')],
      paints: [paint('P1', 'Sunset'), paint('P2', 'Aurora')],
      lockedBadgeIds: ['B2'],
      lockedPaintIds: ['P2'],
      rewardBadgeIds: ['B2'],
      rewardPaintIds: ['P2'],
    };
    render(CosmeticsPicker, { accountId: 'A', mine: true, name: 'me' });
    const helper = (await screen.findByRole('radio', { name: /Helper/ })) as HTMLInputElement;
    expect(helper.disabled).toBe(true);
    expect(helper.getAttribute('aria-label')).toMatch(/needs a running subscription/);
    expect(helper.closest('label')?.getAttribute('title')).toMatch(/Needs a running subscription/);
    expect(within(helper.closest('label')!).getByText('Needs a running subscription')).toBeTruthy();
    expect((screen.getByRole('radio', { name: /Aurora/ }) as HTMLInputElement).disabled).toBe(true);
    // The others stay pickable.
    expect((screen.getByRole('radio', { name: /Early/ }) as HTMLInputElement).disabled).toBe(false);
    expect((screen.getByRole('radio', { name: /Sunset/ }) as HTMLInputElement).disabled).toBe(false);
    expect(screen.getByText(/Locked ones show in chat only with a running subscription/)).toBeTruthy();
  });

  it('falls back to the subscriber-only rule when the lists are missing', async () => {
    owned.value = { ...base, badges: [badge('B1', 'Early'), badge('B3', 'Crest', true)], paints: [paint('P1', 'Sunset')] };
    render(CosmeticsPicker, { accountId: 'A2', mine: true, name: 'me' });
    expect(((await screen.findByRole('radio', { name: /Crest/ })) as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole('radio', { name: /Early/ }) as HTMLInputElement).disabled).toBe(false);
  });

  it('locks nothing for a subscriber', async () => {
    owned.value = { ...base, subscribed: true, badges: [badge('B3', 'Crest', true)], paints: [], lockedBadgeIds: [], lockedPaintIds: [], rewardBadgeIds: [], rewardPaintIds: [] };
    render(CosmeticsPicker, { accountId: 'A3', mine: true, name: 'me' });
    expect(((await screen.findByRole('radio', { name: /Crest/ })) as HTMLInputElement).disabled).toBe(false);
  });
});
