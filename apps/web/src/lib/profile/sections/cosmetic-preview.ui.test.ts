import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }, { name: 'original.webp', width: 72, height: 72, isStatic: false }] };
const badge = (id: string, name: string) => ({ id, name, tooltip: name, requiresSubscription: false, image: IMAGE });
const paint = (id: string, name: string) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });

const owned = vi.hoisted(() => ({ value: null as any }));
const gqlMock = vi.hoisted(() => ({ fn: vi.fn(async () => ({})) }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
// The cyex deck side (ADR 0064) is off here: its own test is deck-cosmetics.ui.test.ts.
vi.mock('./deck', async (orig) => ({ ...(await orig<typeof import('./deck')>()), deckAvailable: async () => false }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: gqlMock.fn }));
vi.mock('$lib/cosmetics/shop-lookup.svelte', () => ({
  shop: { items: [{ id: 'S1', name: 'Winter pack', available: true, priceCents: 499, currency: 'EUR', badges: [], paints: [{ id: 'P1' }] }], failed: false },
  loadShop: async () => {},
}));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => owned.value,
  // No name fonts here (font-picker.ui.test.ts): asking for them would take a test's answer to the pick.
  loadCatalog: async () => ({ badges: new Map(), paints: new Map(), fonts: [] }),
  picked: (_id: string, o: any, pick: object) => ({ ...o, ...pick }),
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

beforeEach(() => {
  gqlMock.fn.mockReset();
  gqlMock.fn.mockImplementation(async () => ({}));
});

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
    const panel = await screen.findByRole('dialog', { name: /^Paint preview/ });
    expect(panel.textContent).toMatch(/Sunset/);
    expect(panel.textContent).toMatch(/Winter pack/);
    expect(selects()).toBe(0);
  });
  it('opens the preview on Shift+Enter, and has no preview button on any tile', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own3', mine: true, name: 'lumen_fox' });
    (await radio(/Sunset/)).focus();
    await user.keyboard('{Shift>}{Enter}{/Shift}');
    await screen.findByRole('dialog', { name: /^Paint preview/ });
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(document.activeElement).toBe(await radio(/Sunset/));
    expect(screen.queryAllByRole('button', { name: /^Preview/ })).toHaveLength(0);
    expect(selects()).toBe(0);
  });
  it('keeps focus on the tile that is now current after an arrow key, also while it saves', async () => {
    fresh();
    let done: () => void = () => {};
    gqlMock.fn.mockImplementationOnce(() => new Promise((r) => (done = () => r({}))));
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own5', mine: true, name: 'lumen_fox' });
    const none = (await screen.findAllByRole('radio', { name: /None/ }))[1] as HTMLInputElement;
    none.focus();
    await user.keyboard('{ArrowRight}');
    const sunset = await radio(/Sunset/);
    await waitFor(() => expect(selects()).toBe(1));
    expect(sunset.checked).toBe(true);
    // Saving: the radio is not disabled (that would drop focus to the page), it only ignores input.
    expect(sunset.disabled).toBe(false);
    expect(sunset.getAttribute('aria-disabled')).toBe('true');
    expect(document.activeElement).toBe(sunset);
    await user.keyboard('{ArrowRight}');
    expect(document.activeElement).toBe(sunset);
    expect(selects()).toBe(1);
    done();
    await waitFor(() => expect(sunset.getAttribute('aria-disabled')).toBeNull());
    expect(document.activeElement).toBe(sunset);
    await user.keyboard('{ArrowLeft}');
    await waitFor(() => expect(selects()).toBe(2));
    expect(document.activeElement).not.toBe(document.body);
    expect((document.activeElement as HTMLElement).getAttribute('type')).toBe('radio');
  });
  it('previews a locked one on a click and never equips it', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own4', mine: true, name: 'lumen_fox' });
    const aurora = await radio(/Aurora/);
    expect(aurora.disabled).toBe(true);
    await user.click(aurora.closest('label')!);
    const panel = await screen.findByRole('dialog', { name: /^Paint preview/ });
    expect(panel.textContent).toMatch(/Needs a running subscription/);
    expect(selects()).toBe(0);
  });
  it('previews a locked one from the keyboard: the tile is a button that Enter opens', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'own6', mine: true, name: 'lumen_fox' });
    await radio(/Aurora/);
    const tile = screen.getByRole('button', { name: /^Aurora, .*Opens a preview\.$/ });
    tile.focus();
    await user.keyboard('{Enter}');
    await screen.findByRole('dialog', { name: /^Paint preview/ });
    expect(selects()).toBe(0);
  });
});

describe('the picker on an account you edit', () => {
  it('asks first inside the tile (its name says whose paint changes), and equips only after the answer', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'oth1', mine: false, name: 'quietoak' });
    await user.click(await radio(/Sunset/));
    const ask = await screen.findByRole('alertdialog');
    expect(ask.getAttribute('aria-label')?.replace(/[⁨⁩]/g, '')).toBe('Set quietoak’s paint to Sunset?');
    expect(ask.textContent?.trim()).toBe('Set');
    expect(selects()).toBe(0);
    await user.click(screen.getByRole('button', { name: 'Set paint' }));
    await waitFor(() => expect(selects()).toBe(1));
  });
  it('keeps focus on the tile after the answer, and after Escape, also while it saves', async () => {
    fresh();
    let done: () => void = () => {};
    gqlMock.fn.mockImplementationOnce(() => new Promise((r) => (done = () => r({}))));
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'oth4', mine: false, name: 'quietoak' });
    const sunset = await radio(/Sunset/);
    sunset.focus();
    await user.keyboard('{Enter}');
    await screen.findByRole('alertdialog');
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
    expect(document.activeElement).toBe(sunset);
    await user.keyboard('{Enter}');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(selects()).toBe(1));
    expect(sunset.disabled).toBe(false);
    expect(document.activeElement).toBe(sunset);
    done();
    await waitFor(() => expect(sunset.getAttribute('aria-disabled')).toBeNull());
    expect(document.activeElement).toBe(sunset);
  });
  it('cancels with the cross or a click elsewhere, and never asks about the one worn', async () => {
    fresh();
    const user = userEvent.setup();
    render(CosmeticsPicker, { accountId: 'oth5', mine: false, name: 'quietoak' });
    await user.click(await radio(/Sunset/));
    await user.click(await screen.findByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
    await user.click(await radio(/Sunset/));
    await screen.findByRole('alertdialog');
    await user.click(screen.getByRole('heading', { name: 'Paint' }));
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
    await user.click((await screen.findAllByRole('radio', { name: /None/ }))[1]);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(selects()).toBe(0);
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
    await screen.findByRole('dialog', { name: /^Paint preview/ });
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
    // The owned lists come back empty here, so each preview button is the worn one's.
    gqlMock.fn.mockImplementation((async (q: unknown) =>
      /cosmeticCollection/.test(String(q)) ? { cosmeticCollection: { accountId: 'pub1', badges: [], paints: [] } } : {}) as any);
    render(ShownCosmetics, { accountId: 'pub1', name: 'quietoak', seed: { paint: paint('P1', 'Sunset'), badge: badge('B1', 'Early'), nameColor: null } as any });
    await user.click(await screen.findByRole('button', { name: 'Preview paint: Sunset' }));
    const panel = await screen.findByRole('dialog', { name: /^Paint preview/ });
    expect(panel.textContent).not.toMatch(/Worn|wears it in chat|Owned/);
    expect(panel.textContent).not.toMatch(/Not in the shop/);
    expect(panel.textContent).toMatch(/Winter pack/);
    await user.keyboard('{Escape}');
    await user.click(screen.getByRole('button', { name: 'Preview badge: Early' }));
    await screen.findByRole('dialog', { name: /^Badge preview/ });
  });
});
