// The shop item's pop-up: the item large on your name and in a dark or light chat, its pieces and your own
// cosmetics to try on together; Buy and the gift button pinned under it; the cards, the featured item; the gift dialog's search pick going to the payment.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
import ItemView from './ItemView.svelte';
import ItemCard from './ItemCard.svelte';
import { giftFor } from './gift-item.svelte';
import Featured from './Featured.svelte';
import ItemArt from './ItemArt.svelte';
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
    id: '42', name: 'Winter pack', description: null, priceCents: 499, currency: 'EUR', badges: [badge], paints: [paint],
    activeFrom: null, activeTo: null, stockLimit: null, stockLeft: null, visible: true, sortOrder: 0, available: true, owned: false, deleted: false, ...over,
  }) as unknown as ShopItemFieldsFragment;

function view(props: Partial<{ item: ShopItemFieldsFragment; signedIn: boolean }> = {}) {
  const onstarted = vi.fn();
  const r = render(ItemView, { item: item(), name: 'lumen_fox', signedIn: true, onstarted, showing: () => true, ...props });
  return { onstarted, ...r };
}

beforeEach(() => {
  buy.mockReset().mockResolvedValue(null);
  giftFor.item = null;
});

describe('the item view', () => {
  it('shows the item large on your name and in a chat, its price, and what it holds by name', () => {
    const { container } = view();
    expect(screen.getByRole('heading', { level: 2, name: 'Winter pack' })).toBeTruthy();
    expect(screen.getByText('4,99 €')).toBeTruthy();
    expect(container.querySelectorAll('.big .pic img')).toHaveLength(1);
    expect((container.querySelector('.big .nm') as HTMLElement).innerHTML).toContain('#cc6633');
    expect(container.querySelector('.chat')?.textContent).toContain('lumen_fox');
    const inside = screen.getByRole('region', { name: 'What’s inside' });
    expect(within(inside).getByRole('button', { name: /Star/ }).getAttribute('aria-pressed')).toBe('true');
    expect(within(inside).getByRole('button', { name: /Ember/ }).getAttribute('aria-pressed')).toBe('true');
  });

  it('the switch turns the preview to the light chat and back, and only the preview', async () => {
    const { container } = view();
    const stage = container.querySelector('.try') as HTMLElement;
    expect(stage.dataset.theme).toBe('dark');
    await fireEvent.click(screen.getByRole('radio', { name: 'Light' }));
    expect(stage.dataset.theme).toBe('light');
    expect(document.documentElement.dataset.theme).toBeUndefined();
    await fireEvent.click(screen.getByRole('radio', { name: 'Dark' }));
    expect(stage.dataset.theme).toBe('dark');
  });

  it('a bundle: pressing another piece puts it on, Reset look goes back', async () => {
    const dusk = { ...paint, id: 'p2', name: 'Dusk' };
    view({ item: item({ paints: [paint, dusk] as never }) });
    await fireEvent.click(screen.getByRole('button', { name: /Dusk/ }));
    expect(screen.getByRole('button', { name: /Dusk/ }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: /Ember/ }).getAttribute('aria-pressed')).toBe('false');
    expect(screen.getByText('Dusk + Star')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Reset look' }));
    expect(screen.getByText('Ember + Star')).toBeTruthy();
  });

  it('a name or item text with markup in it stays text', () => {
    const bad = '<img src=x onerror=alert(1)>';
    const { container } = view({ item: item({ name: bad, description: bad, badges: [{ ...badge, name: bad }] as never }) });
    expect(container.querySelector('img[src="x"]')).toBeNull();
    expect(screen.getByRole('heading', { level: 2 }).textContent).toBe(bad);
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

  it('on a card, adds and takes out the item, and starts no payment', async () => {
    render(ItemCard, { item: item(), name: 'lumen_fox', signedIn: true, onopen: vi.fn() });
    await fireEvent.click(screen.getByRole('button', { name: 'Add Winter pack to cart' }));
    expect(cart.ids).toEqual(['42']);
    expect(buy).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Winter pack from cart' }));
    expect(cart.ids).toEqual([]);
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

  it('opens the item, with what it is and its price on it', async () => {
    const { onopen } = card();
    const link = screen.getByRole('link', { name: /Winter pack/ });
    expect(link.textContent).toContain('1 badge and 1 paint');
    expect(link.textContent).toContain('4,99 €');
    await fireEvent.click(link);
    expect(onopen).toHaveBeenCalled();
  });

  it('an owned item has the gift in place of the cart', async () => {
    card({ item: item({ owned: true }) });
    expect(screen.getByText('Owned')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /cart/ })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Gift Winter pack' }));
    expect(giftFor.item?.id).toBe('42');
  });

  it('a sold-out item says so and has no button', () => {
    card({ item: item({ stockLeft: 0, available: false }) });
    expect(screen.getByText('Sold out')).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('a name with markup in it stays text', () => {
    card({ item: item({ name: '<img src=x onerror=alert(1)>' }) });
    expect(screen.getByText('<img src=x onerror=alert(1)>')).toBeTruthy();
    expect(document.querySelector('img[src="x"]')).toBeNull();
  });
});

describe('the featured item', () => {
  const list = ['One', 'Two', 'Three', 'Four', 'Five'].map((name, i) => item({ id: `f${i}`, name }));
  const show = (props: Record<string, unknown> = {}) => {
    const onopen = vi.fn();
    render(Featured, { items: list, name: 'lumen_fox', signedIn: true, onopen, ...props });
    return { onopen };
  };

  it('is the first item; a small picture puts one of the next three in its place', async () => {
    const { onopen } = show();
    expect(screen.getByRole('region', { name: 'One' })).toBeTruthy();
    const thumbs = within(screen.getByRole('group', { name: 'Featured items' })).getAllByRole('button');
    expect(thumbs.map((t) => t.getAttribute('aria-label'))).toEqual(['One', 'Two', 'Three', 'Four']);
    await fireEvent.click(thumbs[2]);
    expect(thumbs[2].getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('region', { name: 'Three' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('link', { name: 'Try it on' }));
    expect(onopen).toHaveBeenCalledWith(expect.objectContaining({ id: 'f2' }));
  });

  it('has the cart and the gift, and no cart for an item you own', async () => {
    show({ items: [item({ owned: true })] });
    expect(screen.queryByRole('button', { name: /cart/ })).toBeNull();
    expect(screen.queryByRole('group', { name: 'Featured items' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Gift Winter pack' }));
    expect(giftFor.item?.id).toBe('42');
  });

  it('signed out, offers to sign in to see your own name', () => {
    show({ signedIn: false });
    expect(screen.getByRole('link', { name: 'Sign in' }).getAttribute('href')).toBe('/signin?back=%2Fshop');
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
    expect(buy).toHaveBeenCalledWith({ itemId: '42', itemName: 'Winter pack', gift: { id: 'oak', platform: 'TWITCH', login: 'quietoak' }, to: 'quietoak' });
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
    const { container } = render(ItemArt, { badges: [badge] as never, paints: [], name: 'lumen_fox' });
    const line = container.querySelector('.art .nm') as HTMLElement;
    expect(line.innerHTML).toContain('#33aa66');
  });

  it('without a paint, your role colour', () => {
    signIn({ badge: null, paint: null, nameColor: '#5599ff' });
    const { container } = render(ItemArt, { badges: [badge] as never, paints: [], name: 'lumen_fox' });
    expect((container.querySelector('.art .nm') as HTMLElement).innerHTML.toLowerCase()).toMatch(/#5599ff|5599ff/);
  });

  it('a paint is your name in it, and its ground takes the paint’s own colour', () => {
    const { container } = render(ItemArt, { badges: [], paints: [paint] as never, name: 'lumen_fox' });
    const art = container.querySelector('.art') as HTMLElement;
    expect(art.querySelectorAll('.nm')).toHaveLength(1);
    expect((art.querySelector('.nm') as HTMLElement).innerHTML).toContain('#cc6633');
    expect(art.style.getPropertyValue('--c')).toBe('#cc6633');
  });

  it('a colour that is no colour never reaches the page', () => {
    const bad = { ...paint, color: 'red;background:url(//evil.test)', stops: [] };
    const { container } = render(ItemArt, { badges: [], paints: [bad] as never, name: 'lumen_fox' });
    expect(container.innerHTML).not.toContain('evil.test');
    expect((container.querySelector('.art') as HTMLElement).classList.contains('tinted')).toBe(false);
  });

  it('a big bundle draws three of each and counts the rest', () => {
    const { container } = render(ItemArt, {
      badges: Array.from({ length: 5 }, (_, i) => ({ ...badge, id: `b${i}` })) as never,
      paints: Array.from({ length: 4 }, (_, i) => ({ ...paint, id: `p${i}` })) as never,
      name: 'lumen_fox',
    });
    expect(container.querySelectorAll('.badges img')).toHaveLength(3);
    expect(container.querySelectorAll('.nm')).toHaveLength(3);
    expect(container.textContent).toContain('and 3 more');
  });
});

describe('mixing with what you own', () => {
  const own = (n: number, over: Record<string, unknown> = {}) => ({
    badges: [{ ...badge, id: 'b9', name: 'Mine', tooltip: 'Mine' }, badge], paints: Array.from({ length: n }, (_, i) => ({ ...paint, id: `o${i}`, name: `Own ${i}` })),
    fonts: [], badgeId: null, paintId: null, fontId: null, ...over,
  });
  // A new account each time: what someone owns is asked for once and kept.
  let n = 0;
  beforeEach(() => {
    session.me = { id: `mix${++n}` } as never;
  });
  afterEach(() => {
    session.me = null;
  });
  const answer = (owned: object) => gqlMock.mockReset().mockImplementation((_q: unknown, v: object) => Promise.resolve('accountId' in v ? { myCosmetics: owned } : { accountCosmetics: [] }));

  it('puts your paint with the item’s badge, and never saves anything', async () => {
    answer(own(2));
    view();
    await fireEvent.click(await screen.findByRole('button', { name: 'Own 1' }));
    expect(screen.getByText('Own 1 + Star')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'No paint' }));
    expect(screen.getByText('Star', { selector: '.cap bdi' })).toBeTruthy();
    // Only questions went out: what is owned, and the role colour.
    for (const [q] of gqlMock.mock.calls) expect(JSON.stringify(q)).not.toMatch(/mutation/i);
    expect(looks[session.me!.id]?.paint ?? null).toBeNull();
  });

  it('lists your badges without the ones the item holds, and a filter only for many', async () => {
    answer(own(30));
    view();
    await fireEvent.input(await screen.findByRole('searchbox'), { target: { value: 'own 29' } });
    expect(screen.getAllByRole('button', { name: /^Own / })).toHaveLength(1);
    await fireEvent.click(screen.getByRole('radio', { name: 'Badges' }));
    expect(screen.queryByRole('searchbox')).toBeNull();
    const mine = within(screen.getByRole('list', { name: 'Your badges' }));
    expect(mine.getAllByRole('button').map((b) => b.getAttribute('aria-label'))).toEqual(['No badge', 'Mine']);
  });

  it('a failed load says so, and the item can still be bought', async () => {
    gqlMock.mockReset().mockRejectedValue(new Error('down'));
    view();
    expect(await screen.findByText(/Couldn’t load your cosmetics/)).toBeTruthy();
    expect((screen.getByRole('button', { name: /^Buy for/ }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('signed out there is nothing of yours to mix, only the way in', () => {
    session.me = null;
    view({ signedIn: false });
    expect(screen.queryByText('Mix with yours')).toBeNull();
    expect(screen.getByRole('link', { name: 'Sign in' }).getAttribute('href')).toBe(`/signin?back=${encodeURIComponent('/shop?item=42')}`);
  });
});

describe('while the shop is paused (ADR 0076)', () => {
  const paused = new Map([[PAUSED_KEY, () => true]]);
  beforeEach(() => {
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} });
    clearCart();
    buy.mockReset();
  });

  it('turns off Add to cart and the gift on a card, signed in or out', () => {
    for (const signedIn of [true, false]) {
      const a = render(ItemCard, { props: { item: item(), name: 'lumen_fox', signedIn, onopen: vi.fn() }, context: paused });
      expect((screen.getByRole('button', { name: /^Add Winter pack to cart/ }) as HTMLButtonElement).disabled).toBe(true);
      a.unmount();
      const b = render(ItemCard, { props: { item: item({ owned: true }), name: 'lumen_fox', signedIn, onopen: vi.fn() }, context: paused });
      expect((screen.getByRole('button', { name: /^Gift Winter pack/ }) as HTMLButtonElement).disabled).toBe(true);
      b.unmount();
    }
  });

  it('says why in the item view and turns its buttons off', async () => {
    render(ItemView, { props: { item: item(), name: 'lumen_fox', signedIn: true, onstarted: vi.fn(), showing: () => true }, context: paused });
    expect(screen.getByText(PAUSED_SHORT)).toBeTruthy();
    const buyBtn = screen.getByRole('button', { name: /^Buy for/ }) as HTMLButtonElement;
    expect(buyBtn.disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Add Winter pack to cart' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(buyBtn);
    expect(buy).not.toHaveBeenCalled();
  });
});
