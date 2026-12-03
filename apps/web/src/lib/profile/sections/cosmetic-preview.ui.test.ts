import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }, { name: 'original.webp', width: 72, height: 72, isStatic: false }] };
const badge = (id: string, name: string) => ({ id, name, tooltip: name, requiresSubscription: false, image: IMAGE });
const paint = (id: string, name: string) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });

const owned = vi.hoisted(() => ({ value: null as any }));
const gqlMock = vi.hoisted(() => ({ fn: vi.fn(async () => ({})) }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: gqlMock.fn }));
vi.mock('$lib/cosmetics/shop-lookup.svelte', () => ({
  shop: { items: [{ id: 'S1', name: 'Winter pack', available: true, priceCents: 499, currency: 'EUR', badges: [], paints: [{ id: 'P1' }] }], failed: false },
  loadShop: async () => {},
}));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => owned.value,
  picked: (_id: string, o: any, b: string | null, p: string | null) => ({ ...o, badgeId: b, paintId: p }),
}));

import CosmeticsPicker from './CosmeticsPicker.svelte';
import ShownCosmetics from './ShownCosmetics.svelte';

const base = { account: { id: 'A', displayName: 'lumen_fox', avatar: null }, badgeId: null, paintId: null, subscribed: false, subscriptionEndsAt: null, rewardBadgeIds: [], rewardPaintIds: [] };
const fresh = (over = {}) => {
  owned.value = { ...base, badges: [badge('B1', 'Early')], paints: [paint('P1', 'Sunset'), paint('P2', 'Aurora')], lockedBadgeIds: [], lockedPaintIds: ['P2'], ...over };
};
const selects = () => gqlMock.fn.mock.calls.filter((c: any[]) => /selectCosmetics/.test(String(c[0]))).length;
const radio = (name: RegExp) => screen.findByRole('radio', { name }) as Promise<HTMLInputElement>;
const hold = async (el: Element) => {
  el.dispatchEvent(Object.assign(new MouseEvent('pointerdown', { bubbles: true, button: 0 }), { isPrimary: true }));
  await new Promise((r) => setTimeout(r, 520));
  el.dispatchEvent(new MouseEvent('pointerup', { bubbles: true }));
  el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
};

beforeEach(() => gqlMock.fn.mockClear());

describe('the picker on your own profile', () => {
  it('equips on a click, with no question', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own1', mine: true, name: 'lumen_fox' });
    await user.click(await radio(/Sunset/));
    await waitFor(() => expect(selects()).toBe(1));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it('opens the preview on a press and hold, and does not equip', async () => {
    fresh();
    render(CosmeticsPicker, { accountId: 'own2', mine: true, name: 'lumen_fox' });
    await hold(await radio(/Sunset/));
    const panel = await screen.findByRole('dialog', { name: 'Paint preview' });
    expect(panel.textContent).toMatch(/Sunset/);
    expect(panel.textContent).toMatch(/Winter pack/);
    expect(selects()).toBe(0);
  });
  it('opens the preview on Shift+Enter and from the eye button', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own3', mine: true, name: 'lumen_fox' });
    (await radio(/Sunset/)).focus();
    await user.keyboard('{Shift>}{Enter}{/Shift}');
    await screen.findByRole('dialog', { name: 'Paint preview' });
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(document.activeElement).toBe(await radio(/Sunset/));
    await user.click(screen.getByRole('button', { name: 'Preview Early' }));
    await screen.findByRole('dialog', { name: 'Badge preview' });
    expect(selects()).toBe(0);
  });
  it('previews a locked one on a click and never equips it', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own4', mine: true, name: 'lumen_fox' });
    const aurora = await radio(/Aurora/);
    expect(aurora.disabled).toBe(true);
    await user.click(aurora.closest('label')!);
    const panel = await screen.findByRole('dialog', { name: 'Paint preview' });
    expect(panel.textContent).toMatch(/Locked/);
    expect(selects()).toBe(0);
  });
});

describe('the picker on an account you edit', () => {
  it('asks first, naming whose paint changes, and equips only after the answer', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'oth1', mine: false, name: 'quietoak' });
    await user.click(await radio(/Sunset/));
    const ask = await screen.findByRole('alertdialog');
    expect(ask.textContent?.replace(/[⁨⁩]/g, '')).toMatch(/Set quietoak’s paint to Sunset\?/);
    expect(selects()).toBe(0);
    await user.click(screen.getByRole('button', { name: 'Set paint' }));
    await waitFor(() => expect(selects()).toBe(1));
  });
  it('cancels with Escape and leaves everything as it was', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'oth2', mine: false, name: 'quietoak' });
    await user.click(await radio(/Early/));
    await screen.findByRole('alertdialog');
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
    expect(selects()).toBe(0);
    expect((await radio(/Early/)).checked).toBe(false);
  });
  it('opens the preview, not the question, on a hold; the arrow keys only move focus', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'oth3', mine: false, name: 'quietoak' });
    await hold(await radio(/Sunset/));
    await screen.findByRole('dialog', { name: 'Paint preview' });
    expect(screen.queryByRole('alertdialog')).toBeNull();
    await user.keyboard('{Escape}');
    (await screen.findAllByRole('radio', { name: /None/ }))[1].focus();
    await user.keyboard('{ArrowDown}');
    expect(selects()).toBe(0);
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });
});

describe('the Cosmetics tab as seen by someone who is not an editor', () => {
  it('opens the preview of the paint and of the badge', async () => {
    const user = userEvent.setup();
    render(ShownCosmetics, { accountId: 'pub1', name: 'quietoak', seed: { paint: paint('P1', 'Sunset'), badge: badge('B1', 'Early'), nameColor: null } as any });
    await user.click(await screen.findByRole('button', { name: 'Preview paint: Sunset' }));
    const panel = await screen.findByRole('dialog', { name: 'Paint preview' });
    expect(panel.textContent).toMatch(/wears it in chat/);
    expect(panel.textContent).not.toMatch(/Owned/);
    await user.keyboard('{Escape}');
    await user.click(screen.getByRole('button', { name: 'Preview badge: Early' }));
    await screen.findByRole('dialog', { name: 'Badge preview' });
  });
});
