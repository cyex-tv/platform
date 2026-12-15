// The shop cart: the ids of the items someone picked, nothing else. Prices, names and whether an
// item can still be bought always come from the current shop list (the server's), never from
// here, so a price that changed or an item that sold out is seen as it is at checkout time.
//
// Kept in this browser's localStorage under the signed-in account (`cyex-shop-cart:<accountId>`),
// so it survives reloads and follows the account on this device. Signed out, the cart lives under a
// guest key; signing in adopts it into the account's cart (up to the maximum). Other tabs stay in
// step through the `storage` event.
const PREFIX = 'cyex-shop-cart:';
const GUEST = `${PREFIX}guest`;

/** The most items one cart (and one cart payment) holds. */
export const CART_MAX = 25;

export const cart = $state<{ ids: string[]; ready: boolean }>({ ids: [], ready: false });

let key = GUEST;
let listening = false;

function read(k: string): string[] {
  try {
    const raw = globalThis.localStorage?.getItem(k);
    if (!raw) return [];
    const list: unknown = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    return tidy(list.filter((x): x is string => typeof x === 'string'));
  } catch {
    return [];
  }
}

function write(k: string, ids: readonly string[]) {
  try {
    if (ids.length) globalThis.localStorage?.setItem(k, JSON.stringify(ids));
    else globalThis.localStorage?.removeItem(k);
  } catch {
    // Storage off or full: the cart still works until the page is left.
  }
}

/** No blanks, no duplicates, at most the maximum, order kept. */
function tidy(ids: readonly string[]): string[] {
  return [...new Set(ids.filter(Boolean))].slice(0, CART_MAX);
}

function set(ids: readonly string[]) {
  cart.ids = tidy(ids);
  write(key, cart.ids);
}

function onstorage(e: StorageEvent) {
  // Another tab changed this account's cart (or cleared storage altogether).
  if (e.key === null || e.key === key) cart.ids = read(key);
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
  let ids = read(key);
  if (accountId) {
    const guest = read(GUEST);
    if (guest.length) {
      ids = tidy([...ids, ...guest]);
      write(GUEST, []);
      write(key, ids);
    }
  }
  cart.ids = ids;
  cart.ready = true;
}

export const inCart = (id: string) => cart.ids.includes(id);
export const cartFull = () => cart.ids.length >= CART_MAX;

/** Adds an item: 'added', 'exists' (already in the cart) or 'full'. */
export function addToCart(id: string): 'added' | 'exists' | 'full' {
  if (cart.ids.includes(id)) return 'exists';
  if (cart.ids.length >= CART_MAX) return 'full';
  set([...cart.ids, id]);
  return 'added';
}

export function removeFromCart(...ids: string[]) {
  if (!ids.some((id) => cart.ids.includes(id))) return;
  set(cart.ids.filter((x) => !ids.includes(x)));
}

/** The cart button on a card or an item: out if it is in, in if it is not. Returns what happened. */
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
