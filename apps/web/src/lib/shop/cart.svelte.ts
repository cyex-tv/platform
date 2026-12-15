// The shop cart: the lines someone picked, nothing else. A line is an item for yourself, or a gift:
// the item and who gets it (the person picked in the gift dialog: id, name, login, picture, kept to
// show them until the next check). Prices, names, whether an item can still be bought and whether
// a recipient can get it always come from the server (the shop list, cartGiftCheck), never from
// here, so a price that changed or an item that sold out is seen as it is at checkout time.
//
// The same item may be in the cart once per person: once for yourself and once for each recipient.
//
// Kept in this browser's localStorage under the signed-in account (`cyex-shop-cart:<accountId>`),
// so it survives reloads and follows the account on this device: a line for yourself is stored as
// its item id (the first form of the cart, still read), a gift as `{ itemId, to }`. Signed out, the
// cart lives under a guest key; signing in adopts it into the account's cart (up to the maximum).
// Other tabs stay in step through the `storage` event.
const PREFIX = 'cyex-shop-cart:';
const GUEST = `${PREFIX}guest`;

/** The most lines one cart (and one cart payment) holds. */
export const CART_MAX = 25;

/** Who a gift line is for, as the people search gave them. */
export type CartTo = { id: string; displayName: string; login: string; platform: string; avatar: string | null };
/** One line: an item for yourself (`to` null) or a gift for `to`. */
export type CartEntry = { itemId: string; to: CartTo | null };

/**
 * `lines`: every line, in the order added. `ids`: the item ids of the lines for yourself (what the
 * shop's cart buttons show).
 */
export const cart = $state<{ lines: CartEntry[]; ids: string[]; ready: boolean }>({ lines: [], ids: [], ready: false });

let key = GUEST;
let listening = false;

/** A line's key: the item id for yourself, `<item>:<recipient>` for a gift. */
export const lineKey = (l: CartEntry) => (l.to ? `${l.itemId}:${l.to.id}` : l.itemId);

function person(raw: unknown): CartTo | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Record<string, unknown>;
  if (typeof r.id !== 'string' || !r.id) return null;
  const text = (v: unknown) => (typeof v === 'string' ? v : '');
  return { id: r.id, displayName: text(r.displayName) || text(r.login), login: text(r.login), platform: text(r.platform), avatar: typeof r.avatar === 'string' ? r.avatar : null };
}

function entry(raw: unknown): CartEntry | null {
  if (typeof raw === 'string') return raw ? { itemId: raw, to: null } : null;
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Record<string, unknown>;
  if (typeof r.itemId !== 'string' || !r.itemId) return null;
  const to = person(r.to);
  return to ? { itemId: r.itemId, to } : null;
}

function read(k: string): CartEntry[] {
  try {
    const raw = globalThis.localStorage?.getItem(k);
    if (!raw) return [];
    const list: unknown = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    return tidy(list.map(entry).filter((x): x is CartEntry => !!x));
  } catch {
    return [];
  }
}

function write(k: string, lines: readonly CartEntry[]) {
  try {
    if (lines.length) globalThis.localStorage?.setItem(k, JSON.stringify(lines.map((l) => (l.to ? l : l.itemId))));
    else globalThis.localStorage?.removeItem(k);
  } catch {
    // Storage off or full: the cart still works until the page is left.
  }
}

/** No duplicates (one line per item and person), at most the maximum, order kept. */
function tidy(lines: readonly CartEntry[]): CartEntry[] {
  const seen = new Set<string>();
  const out: CartEntry[] = [];
  for (const l of lines) {
    const k = lineKey(l);
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(l);
  }
  return out.slice(0, CART_MAX);
}

function show(lines: CartEntry[]) {
  cart.lines = lines;
  cart.ids = lines.filter((l) => !l.to).map((l) => l.itemId);
}

function set(lines: readonly CartEntry[]) {
  show(tidy(lines));
  write(key, cart.lines);
}

function onstorage(e: StorageEvent) {
  // Another tab changed this account's cart (or cleared storage altogether).
  if (e.key === null || e.key === key) show(read(key));
}

/**
 * Points the cart at an account (null: signed out). Signing in adopts what the guest cart holds.
 * Call it whenever the signed-in account is known or changes; the same account again does nothing.
 */
export function bindCart(accountId: string | null) {
  const next = accountId ? `${PREFIX}${accountId}` : GUEST;
  if (typeof window !== 'undefined' && !listening) {
    window.addEventListener('storage', onstorage);
    listening = true;
  }
  if (next === key && cart.ready) return;
  key = next;
  let lines = read(key);
  if (accountId) {
    const guest = read(GUEST);
    if (guest.length) {
      lines = tidy([...lines, ...guest]);
      write(GUEST, []);
      write(key, lines);
    }
  }
  show(lines);
  cart.ready = true;
}

/** The item is in the cart for yourself. */
export const inCart = (id: string) => cart.ids.includes(id);
/** The item is in the cart as a gift for that person. */
export const giftInCart = (id: string, to: string) => cart.lines.some((l) => l.itemId === id && l.to?.id === to);
export const cartFull = () => cart.lines.length >= CART_MAX;

/** Adds a line, for yourself or as a gift for `to`: 'added', 'exists' (that line is in already) or 'full'. */
export function addToCart(id: string, to: CartTo | null = null): 'added' | 'exists' | 'full' {
  const line: CartEntry = { itemId: id, to };
  if (cart.lines.some((l) => lineKey(l) === lineKey(line))) return 'exists';
  if (cart.lines.length >= CART_MAX) return 'full';
  set([...cart.lines, line]);
  return 'added';
}

/** Takes the lines for yourself of these items out (gifts of them stay). */
export function removeFromCart(...ids: string[]) {
  if (!ids.some((id) => cart.ids.includes(id))) return;
  set(cart.lines.filter((l) => l.to || !ids.includes(l.itemId)));
}

/** Takes these lines out, by their key (`lineKey`). */
export function removeLines(...keys: string[]) {
  if (!cart.lines.some((l) => keys.includes(lineKey(l)))) return;
  set(cart.lines.filter((l) => !keys.includes(lineKey(l))));
}

/** The cart button on a card or an item: out if it is in, in if it is not (for yourself). Returns what happened. */
export function toggleCart(id: string): 'added' | 'removed' | 'full' {
  if (cart.ids.includes(id)) {
    removeFromCart(id);
    return 'removed';
  }
  return addToCart(id) === 'full' ? 'full' : 'added';
}

export function clearCart() {
  set([]);
}

/** The words for a full cart. */
export const CART_FULL_TEXT = `The cart holds up to ${CART_MAX} items. Check out or remove one first.`;
