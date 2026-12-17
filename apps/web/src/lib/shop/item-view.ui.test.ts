// The redesigned shop item (owner, 2026/12/09): each badge and paint once, large, on your name in
// the page's theme; what it holds by name; Buy and the gift button pinned under it; the card's quick Buy and
// gift; the gift dialog's search pick going to the payment.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
import ItemView from './ItemView.svelte';
import ItemCard from './ItemCard.svelte';
import { giftFor } from './gift-item.svelte';
import ItemStage from './ItemStage.svelte';
import { looks } from '$lib/cosmetics/store.svelte';
import { session } from '$lib/tool/session.svelte';
import { cart, clearCart } from './cart.svelte';
import { PAUSED_KEY, PAUSED_SHORT } from './status';

const { buy, gqlMock } = vi.hoisted(() => ({ buy: vi.fn(), gqlMock: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('./checkout.svelte', () => ({ buy: (...a: unknown[]) => buy(...a), flow: { phase: 'idle', purchase: null } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gqlMock(...a) }));

const host = 'https://cdn.test/badges/star';
const badge = { id: 'b1', name: 'Star', tooltip: 'A gold star', image: { id: 'i', kind: 'BADGE', host, animated: false, ready: true, width: 512, height: 512, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: true }] } };
const paint = { id: 'p1', name: 'Ember', kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#cc6633', stops: [{ at: 0, color: '#cc6633' }, { at: 1, color: '#993366' }], shadows: [], image: null };

const item = (over: Partial<ShopItemFieldsFragment> = {}): ShopItemFieldsFragment =>
  ({
    id: '42', name: 'Winter pack', description: null, priceCents: 499, currency: 'EUR', paddlePriceId: null, badges: [badge], paints: [paint],
    activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: 0, available: true, owned: false, deleted: false, ...over,
  }) as unknown as ShopItemFieldsFragment;

function view(props: Partial<{ item: ShopItemFieldsFragment; signedIn: boolean }> = {}) {
  const onstarted = vi.fn();
  const r = render(ItemView, { item: item(), name: 'lumen_fox', signedIn: true, variant: 'panel', onstarted, showing: () => true, ...props });
  return { onstarted, ...r };
}

beforeEach(() => {
  buy.mockReset().mockResolvedValue(null);
  giftFor.item = null;
});

describe('the item view', () => {
  it('shows the item once on your name, its price, and what it holds by name', () => {
    const { container } = view();
    expect(screen.getByRole('heading', { level: 2, name: 'Winter pack' })).toBeTruthy();
    // One stage, in the page's own theme: no dark and light copies, no badge size strip.
    expect(container.querySelectorAll('.stage')).toHaveLength(1);
    expect(container.querySelector('[data-theme]')).toBeNull();
    // Each badge and each paint large on its own, then the preview with your name.
    expect(container.querySelectorAll('.large .badges img')).toHaveLength(1);
    expect(container.querySelectorAll('.large .paint')).toHaveLength(1);
    expect(container.querySelector('.stage .name')).toBeTruthy();
    const inside = screen.getByRole('region', { name: 'What’s inside' });
    expect(within(inside).getByText('Star')).toBeTruthy();
    expect(within(inside).getByText('Ember')).toBeTruthy();
  });

  it('Buy goes straight to the payment for yourself, and closes the item when it opens', async () => {
    const { onstarted } = view();
    await fireEvent.click(screen.getByRole('button', { name: 'Buy for 4,99 €' }));
    expect(buy).toHaveBeenCalledWith({ itemId: '42', itemName: 'Winter pack', gift: null, to: null });
    await waitFor(() => expect(onstarted).toHaveBeenCalled());
  });

  it('a start that fails says why and stays open', async () => {
    buy.mockResolvedValue('The payment didn’t go through.');
    const { onstarted } = view();
    await fireEvent.click(screen.getByRole('button', { name: 'Buy for 4,99 €' }));
    expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'The payment didn’t go through.');
    expect(onstarted).not.toHaveBeenCalled();
  });

  it('the gift button opens the gift dialog for this item', async () => {
    view();
    await fireEvent.click(screen.getByRole('button', { name: 'Gift Winter pack' }));
    expect(giftFor.item?.id).toBe('42');
  });

  it('an owned item says so and offers only the gift', async () => {
    view({ item: item({ owned: true }) });
    expect(screen.getByText('You own this')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Buy/ })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Gift for 4,99 €' }));
    expect(giftFor.item?.id).toBe('42');
  });

  it('signed out, Buy and the gift ask to sign in and come back to this item', () => {
    view({ signedIn: false });
    const back = `/signin?back=${encodeURIComponent('/shop?item=42')}`;
    expect(screen.getByRole('link', { name: 'Sign in to buy' }).getAttribute('href')).toBe(back);
    expect(screen.getByRole('link', { name: 'Sign in to gift Winter pack' }).getAttribute('href')).toBe(back);
  });
});

describe('the cart button', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} });
    clearCart();
  });

  it('on a card, adds and takes out the item, and stays next to Buy', async () => {
    render(ItemCard, { item: item(), name: 'lumen_fox', signedIn: true, onopen: vi.fn() });
    await fireEvent.click(screen.getByRole('button', { name: 'Add Winter pack to cart' }));
    expect(cart.ids).toEqual(['42']);
    expect(buy).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Winter pack from cart' }));
    expect(cart.ids).toEqual([]);
    expect(screen.getByRole('button', { name: /^Buy Winter pack/ })).toBeTruthy();
  });

  it('is not on an owned, sold out or unavailable item', () => {
    for (const over of [{ owned: true }, { stockLeft: 0 }, { available: false }]) {
      const { unmount } = render(ItemCard, { item: item(over as Partial<ShopItemFieldsFragment>), name: 'lumen_fox', signedIn: true, onopen: vi.fn() });
      expect(screen.queryByRole('button', { name: /to cart$/ })).toBeNull();
      unmount();
    }
  });

  it('in the item view, Add to cart turns into In cart', async () => {
    view();
    await fireEvent.click(screen.getByRole('button', { name: 'Add Winter pack to cart' }));
    expect(cart.ids).toEqual(['42']);
    expect(screen.getByRole('button', { name: 'Remove Winter pack from cart' }).textContent).toContain('In cart');
  });
});

describe('the item card', () => {
  const card = (props: Partial<{ item: ShopItemFieldsFragment; signedIn: boolean }> = {}) => {
    const onopen = vi.fn();
    render(ItemCard, { item: item(), name: 'lumen_fox', signedIn: true, onopen, ...props });
    return { onopen };
  };

  it('Buy on the card starts the payment without opening the item', async () => {
    const { onopen } = card();
    await fireEvent.click(screen.getByRole('button', { name: 'Buy Winter pack for 4,99 €' }));
    expect(buy).toHaveBeenCalledWith({ itemId: '42', itemName: 'Winter pack', gift: null, to: null });
    expect(onopen).not.toHaveBeenCalled();
  });

  it('the card opens the item, and its gift button opens the gift dialog', async () => {
    const { onopen } = card();
    await fireEvent.click(screen.getByRole('link', { name: /Winter pack/ }));
    expect(onopen).toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Gift Winter pack' }));
    expect(giftFor.item?.id).toBe('42');
  });

  it('an owned item has one full-width Gift button in place of Buy and the small gift button', async () => {
    card({ item: item({ owned: true }) });
    expect(screen.queryByRole('button', { name: /^Buy/ })).toBeNull();
    const gifts = screen.getAllByRole('button', { name: 'Gift Winter pack' });
    expect(gifts).toHaveLength(1);
    expect(gifts[0].textContent).toContain('Gift');
    await fireEvent.click(gifts[0]);
    expect(giftFor.item?.id).toBe('42');
  });

  it('a sold-out item says so', () => {
    card({ item: item({ stockLeft: 0, available: false }) });
    expect(screen.getByText('Sold out')).toBeTruthy();
  });

  it('signed out keeps Buy and the small gift link', () => {
    card({ signedIn: false });
    expect(screen.getByRole('link', { name: 'Sign in to buy Winter pack' })).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Sign in to gift Winter pack' })).toBeTruthy();
  });
});

describe('the gift dialog', () => {
  beforeEach(() => {
    HTMLDialogElement.prototype.showModal = function () {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close = function () {
      this.removeAttribute('open');
      this.dispatchEvent(new Event('close'));
    };
  });

  it('needs someone picked, then gives to the person found by the search', async () => {
    gqlMock.mockResolvedValue({
      quickSearch: { emotes: [], users: [{ account: { id: 'oak', displayName: 'quietoak', avatar: null }, identities: [{ platform: 'TWITCH', login: 'quietoak' }] }] },
    });
    const { default: GiftItemDialog } = await import('./GiftItemDialog.svelte');
    render(GiftItemDialog, { meId: 'me' });
    giftFor.item = item();
    const dialog = await waitFor(() => {
      const d = document.querySelector('dialog[open]');
      expect(d).toBeTruthy();
      return d as HTMLElement;
    });
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Give for 4,99 €' }));
    expect(buy).not.toHaveBeenCalled();
    expect(await within(dialog).findByText('Pick who gets the gift.')).toBeTruthy();
    const field = within(dialog).getByRole('combobox');
    await fireEvent.focus(field);
    await fireEvent.input(field, { target: { value: 'quiet' } });
    await fireEvent.click(await within(dialog).findByRole('option', { name: /quietoak/ }));
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Give for 4,99 €' }));
    expect(buy).toHaveBeenCalledWith({ itemId: '42', itemName: 'Winter pack', gift: { platform: 'TWITCH', login: 'quietoak' }, to: 'quietoak' });
    await waitFor(() => expect(dialog.hasAttribute('open')).toBe(false));
    expect(giftFor.item).toBeNull();
  });
});

describe('the preview on your name', () => {
  const worn = { ...paint, id: 'p9', name: 'Worn', color: '#33aa66', stops: [{ at: 0, color: '#33aa66' }, { at: 1, color: '#2277aa' }] };
  const wornBadge = { ...badge, id: 'b9', name: 'Mine', tooltip: 'Mine' };
  const signIn = (look: Record<string, unknown>) => {
    session.me = { id: 'acc1' } as never;
    looks.acc1 = look as never;
  };
  beforeEach(() => {
    session.me = null;
    delete looks.acc1;
  });

  it('a badge is shown on your name in the paint you wear', () => {
    signIn({ badge: null, paint: worn, nameColor: null });
    const { container } = render(ItemStage, { badges: [badge] as never, paints: [], name: 'lumen_fox' });
    const line = container.querySelector('.stage .name') as HTMLElement;
    expect(line.innerHTML).toContain('#33aa66');
  });

  it('without a paint, your role colour', () => {
    signIn({ badge: null, paint: null, nameColor: '#5599ff' });
    const { container } = render(ItemStage, { badges: [badge] as never, paints: [], name: 'lumen_fox' });
    expect((container.querySelector('.stage .name') as HTMLElement).innerHTML.toLowerCase()).toMatch(/#5599ff|5599ff/);
  });

  it('a paint is shown with the badge you wear in front', () => {
    signIn({ badge: wornBadge, paint: null, nameColor: null });
    const { container } = render(ItemStage, { badges: [], paints: [paint] as never, name: 'lumen_fox' });
    const line = container.querySelector('.stage .name') as HTMLElement;
    expect(line.querySelector('img')).toBeTruthy();
    expect(line.innerHTML).toContain('#cc6633');
  });

  it('signed out, a paint-only item shows no extra line', () => {
    const { container } = render(ItemStage, { badges: [], paints: [paint] as never, name: 'lumen_fox' });
    expect(container.querySelector('.stage .name')).toBeNull();
  });
});

describe('while the shop is paused (ADR 0075)', () => {
  const paused = new Map([[PAUSED_KEY, () => true]]);
  beforeEach(() => {
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} });
    clearCart();
    buy.mockReset();
  });

  it('turns off Buy, the gift and Add to cart on a card', () => {
    render(ItemCard, { props: { item: item(), name: 'lumen_fox', signedIn: true, onopen: vi.fn() }, context: paused });
    for (const name of [/^Buy Winter pack/, /^Gift Winter pack/, /^Add Winter pack to cart/]) {
      expect((screen.getByRole('button', { name }) as HTMLButtonElement).disabled).toBe(true);
    }
  });

  it('turns them off signed out too, instead of asking to sign in', () => {
    render(ItemCard, { props: { item: item(), name: 'lumen_fox', signedIn: false, onopen: vi.fn() }, context: paused });
    expect((screen.getByRole('button', { name: /^Buy Winter pack/ }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole('link', { name: /Buy/ })).toBeNull();
  });

  it('says why in the item view and turns its buttons off', async () => {
    render(ItemView, { props: { item: item(), name: 'lumen_fox', signedIn: true, variant: 'panel', onstarted: vi.fn(), showing: () => true }, context: paused });
    expect(screen.getByText(PAUSED_SHORT)).toBeTruthy();
    const buyBtn = screen.getByRole('button', { name: /^Buy for/ }) as HTMLButtonElement;
    expect(buyBtn.disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Add Winter pack to cart' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(buyBtn);
    expect(buy).not.toHaveBeenCalled();
  });
});
