// One purchase at a time, from the click on Buy to "it's yours". The flow lives here, not in the
// item dialog, because the payment window (Polar's or Paddle's) opens above the page and the dialog (a modal in the top
// layer) would hide it: the dialog closes when the payment opens, and the shop page shows this
// state in its place (CheckoutStatus).
//
//   idle → starting → paying → confirming → paid
//                        ↘ cancelled (closed without paying: open it again or dismiss)
//                                      ↘ slow (still pending after a while: it keeps checking)
//                                           ↘ stalled (it stopped checking after 15 minutes: Check again)
//        ↘ failed (an error sentence, or the order was not completed)
//
// A cart purchase is the same flow with startCartCheckout and several lines (items for yourself and
// gifts); it empties the cart of the lines it paid for.
//
// Polling asks `order(id)` every few seconds until the order is PAID, REFUNDED or FAILED. The order
// id is kept in sessionStorage while a hosted checkout page (checkoutUrl) has the tab, so coming
// back to /shop picks the purchase up again.
import { ApiError, gql } from '$lib/api';
import { ORDER, START_CART_CHECKOUT, START_CHECKOUT } from '$lib/queries';
import type { OrderFieldsFragment, Platform } from '$lib/gql/graphql';
import { keyKeeper } from '$lib/idempotency';
import { notify } from '$lib/tool/notices.svelte';
import { removeLines } from './cart.svelte';
import { openPaddle, type PaddleEvent } from './paddle';
import { openPayment, takesTab, type PolarEvent } from './polar';
import { safeCheckoutUrl, settled, shopMessage, type OrderStatus } from './shop';

export type Phase = 'idle' | 'starting' | 'paying' | 'confirming' | 'slow' | 'stalled' | 'cancelled' | 'paid' | 'failed';
export type Recipient = { platform: Platform; login: string } | null;
/** One line of a cart purchase: the item, and the account it is a gift for (null: yourself). */
export type PaidLine = { itemId: string; recipientId: string | null };
/**
 * `to`: who a gift goes to, for the sentence (their login, or their name after a resume).
 * `cart`: the lines of a cart purchase (each for yourself or a gift); `itemId` is then its first and
 * `itemName` a summary.
 */
export type Purchase = {
  itemId: string;
  itemName: string;
  gift: Recipient;
  to: string | null;
  cart?: readonly PaidLine[];
  /** A resumed order carries no recipient, only whether it was a gift. */
  resumedGift?: boolean;
};

export const flow = $state<{ phase: Phase; purchase: Purchase | null; order: OrderFieldsFragment | null; error: string | null }>({
  phase: 'idle',
  purchase: null,
  order: null,
  error: null,
});

/** Bumped when a checkout was refused because the shop is paused (ADR 0076): the shop page asks for its status again. */
export const pausedSeen = $state({ count: 0 });

const KEY = 'cyex-shop-order';
const PAGE_KEY = 'cyex-shop-page';
const POLL_MS = 2500;
const SLOW_MS = 90_000;
const GIVE_UP_MS = 15 * 60_000;
/** How long a purchase picked up after a reload waits before it offers Check again and Dismiss. */
const RESUMED_MS = 20_000;

let timer: ReturnType<typeof setTimeout> | undefined;
let since = 0;
let reopen: (() => void) | null = null;
let gen = 0;
// A purchase picked up from an earlier page (a reload, or back from the hosted page): nobody is
// paying in a window here, so it never blocks a new checkout and gives up on waiting quickly.
let resumed = false;
// One idempotency key per purchase: buying the same item for the same person again after a start
// that failed or ran out of time sends the same key, so a start that did go through answers with
// its first order instead of making a second. A start that answered ends the purchase's key.
const keys = keyKeeper();

/** `page`: the payment page that takes over the tab, to open it again after coming back unpaid. */
const keep = (id: string | null, page: string | null = null) => {
  try {
    if (id) sessionStorage.setItem(KEY, id);
    else sessionStorage.removeItem(KEY);
    if (id && page) sessionStorage.setItem(PAGE_KEY, page);
    else sessionStorage.removeItem(PAGE_KEY);
  } catch {
    // Private mode: the flow still works, it just can't be resumed after a redirect.
  }
};

function stop() {
  clearTimeout(timer);
  timer = undefined;
}

function finish(order: OrderFieldsFragment) {
  stop();
  flow.order = order;
  keep(null);
  if (order.status === 'PAID') {
    flow.phase = 'paid';
    flow.error = null;
    // What was paid for leaves the cart (and only that; a failed or closed checkout leaves it be): a
    // one-item purchase for yourself, or each line of a cart, for yourself or as a gift.
    if (order.cart && order.lines?.length) removeLines(...paidKeys(order));
    else if (!order.gift) removeLines(order.itemId);
    // Finished while the shop page was left (a slow confirmation): say so where they are.
    if (typeof location !== 'undefined' && !location.pathname.startsWith('/shop')) notify(`${order.itemName} has been added to your Cosmetics.`);
  } else {
    flow.phase = 'failed';
    flow.error =
      order.status === 'REFUNDED'
        ? 'This order was refunded, and the cosmetics were removed from your account.'
        : 'Payment wasn’t completed, so nothing was charged. You can try again.';
  }
}

/** The cart keys of a cart order's lines: the item for the buyer's own lines, `<item>:<recipient>` for gifts. */
export function paidKeys(order: Pick<OrderFieldsFragment, 'buyer' | 'lines'>): string[] {
  return order.lines.map((l) => (l.gift && l.recipient && l.recipient.id !== order.buyer?.id ? `${l.itemId}:${l.recipient.id}` : l.itemId));
}

/** A cart order's lines as a purchase sends them. */
const linesOf = (order: Pick<OrderFieldsFragment, 'buyer' | 'lines'>): PaidLine[] =>
  order.lines.map((l) => ({ itemId: l.itemId, recipientId: l.gift && l.recipient && l.recipient.id !== order.buyer?.id ? l.recipient.id : null }));

function poll(id: string, mine: number) {
  stop();
  timer = setTimeout(async () => {
    if (mine !== gen) return;
    try {
      const { order } = await gql(ORDER, { id });
      if (mine !== gen) return;
      if (order && settled(order.status as OrderStatus)) return finish(order);
      if (order) flow.order = order;
    } catch {
      // A failed check isn't the end of the purchase: ask again.
    }
    if (mine !== gen) return;
    const waited = Date.now() - since;
    if (waited > (resumed ? RESUMED_MS : GIVE_UP_MS)) {
      stop();
      // Say so instead of going quiet; a payment window still open keeps its own state.
      if (flow.phase === 'confirming' || flow.phase === 'slow') flow.phase = 'stalled';
      return;
    }
    if (waited > SLOW_MS && flow.phase === 'confirming') flow.phase = 'slow';
    poll(id, mine);
  }, POLL_MS);
}

/**
 * Starts a purchase: the order, then the provider's checkout (Polar's overlay or Paddle.js, or the
 * hosted page), then the wait for payment. Resolves once the payment window is open (not when it is paid): null, or the sentence
 * for why the order couldn't start (the item dialog shows it where the person is looking).
 */
export async function buy(purchase: Purchase): Promise<string | null> {
  if (flow.phase === 'starting' || flow.phase === 'paying' || (flow.phase === 'confirming' && !resumed)) return 'You have a payment in progress. Finish or close it first.';
  const mine = ++gen;
  resumed = false;
  stop();
  flow.purchase = purchase;
  flow.order = null;
  flow.error = null;
  flow.phase = 'starting';
  try {
    const cartKey = purchase.cart?.map((l) => (l.recipientId ? `${l.itemId}:${l.recipientId}` : l.itemId)).sort();
    const idempotencyKey = keys.key(JSON.stringify(cartKey ? ['cart', cartKey] : [purchase.itemId, purchase.gift]));
    const co = purchase.cart
      ? (await gql(START_CART_CHECKOUT, { lines: purchase.cart.map((l) => (l.recipientId ? { itemId: l.itemId, recipientId: l.recipientId } : { itemId: l.itemId })), idempotencyKey })).startCartCheckout
      : (await gql(START_CHECKOUT, { itemId: purchase.itemId, recipient: purchase.gift, idempotencyKey })).startCheckout;
    keys.done();
    if (mine !== gen) return null;
    flow.order = co.order;
    since = Date.now();
    if (settled(co.order.status as OrderStatus)) {
      finish(co.order);
      return null;
    }
    keep(co.order.id);

    const onevent = (e: PaddleEvent) => {
      if (mine !== gen) return;
      if (e.name === 'checkout.completed') {
        flow.phase = 'confirming';
        since = Date.now();
        // The poll may have given up (a window left open past the cutoff): ask again from now.
        poll(co.order.id, mine);
      } else if (e.name === 'checkout.closed' && flow.phase === 'paying') {
        // Closed without paying (a completed checkout moved the phase on already).
        flow.phase = 'cancelled';
      } else if (e.name === 'checkout.error') {
        flow.phase = 'failed';
        flow.error = 'Something went wrong with the checkout window. Nothing was charged. Try again in a moment.';
        stop();
      }
    };

    const hosted = safeCheckoutUrl(co.checkoutUrl);
    const unsafe = !!co.checkoutUrl && !hosted;
    if ((co.provider === 'polar' || co.provider === 'stripe') && hosted) {
      if (takesTab(hosted)) keep(co.order.id, hosted);
      // Polar's window is the checkout page in a frame over ours; Stripe's page takes the tab. The `success` only starts the wait:
      // the order turns PAID when the webhook says so, which the poll sees.
      const onpolar = (e: PolarEvent) => {
        if (mine !== gen) return;
        if (e.name === 'success') {
          flow.phase = 'confirming';
          since = Date.now();
          poll(co.order.id, mine);
        } else if (e.name === 'close' && flow.phase === 'paying') {
          flow.phase = 'cancelled';
        }
      };
      const open = () => {
        flow.phase = 'paying';
        openPayment(hosted, onpolar).catch(() => {
          if (mine !== gen) return;
          // The overlay didn't load (blocked, offline, too slow): the hosted page, in this tab.
          window.location.assign(hosted);
        });
      };
      reopen = open;
      open();
      poll(co.order.id, mine);
    } else if (co.clientToken) {
      const open = () => {
        flow.phase = 'paying';
        openPaddle({ transactionId: co.transactionId, clientToken: co.clientToken!, environment: co.environment }, onevent).catch(() => {
          if (mine !== gen) return;
          // Paddle.js didn't load (blocked, offline): the hosted page is the fallback.
          if (hosted) window.location.assign(hosted);
          else {
            flow.phase = 'failed';
            flow.error = 'Couldn’t load checkout. Check whether your browser is blocking the payment provider and try again.';
            stop();
          }
        });
      };
      reopen = open;
      open();
      poll(co.order.id, mine);
    } else if (unsafe) {
      // A payment page we don't recognise is never opened.
      flow.phase = 'failed';
      flow.error = 'Couldn’t open the payment page securely. Nothing was charged. Try again in a moment.';
    } else if (hosted) {
      flow.phase = 'confirming';
      window.location.assign(hosted);
    } else {
      // Nothing to open: the order may complete without a payment page (a free item, the dev mock).
      flow.phase = 'confirming';
      poll(co.order.id, mine);
    }
    return null;
  } catch (e) {
    if (mine !== gen) return null;
    // The order never started: nothing to show on the page, the dialog says why.
    flow.phase = 'idle';
    flow.purchase = null;
    if (e instanceof ApiError && e.code === 'shop_paused') pausedSeen.count++;
    return shopMessage(e, !!purchase.gift, !!purchase.cart);
  }
}

/** Tries a purchase that failed once more, with the same item and recipient. */
export async function retry(): Promise<void> {
  const purchase = flow.purchase;
  if (flow.phase !== 'failed' || !purchase) return;
  const said = await buy(purchase);
  // The order couldn't start this time either: keep the failure on the page with the reason.
  if (said) {
    flow.purchase = purchase;
    flow.error = said;
    flow.phase = 'failed';
  }
}

/** Asks again after the checking stopped: the same wait as a fresh confirmation. */
export function checkAgain() {
  if (flow.phase !== 'stalled' || !flow.order) return;
  resumed = false;
  since = Date.now();
  flow.phase = 'confirming';
  poll(flow.order.id, gen);
}

/** Opens the payment window again after it was closed. */
export function again() {
  if (flow.phase !== 'cancelled' || !reopen) return;
  reopen();
  // The window was closed for a while: the poll may have stopped, and a payment can still land.
  if (!timer && flow.order) {
    since = Date.now();
    poll(flow.order.id, gen);
  }
}

/** Clears the state (Dismiss, or the next purchase). */
export function dismiss() {
  gen++;
  stop();
  keep(null);
  reopen = null;
  resumed = false;
  flow.phase = 'idle';
  flow.purchase = null;
  flow.order = null;
  flow.error = null;
}

/**
 * Picks up a purchase a hosted checkout page left (the tab came back to /shop): asks for the order
 * once and carries on from there. Back from Stripe's page without `?checkout=` nothing was paid, so
 * it offers to open that page again.
 */
export async function resume(): Promise<void> {
  if (flow.phase !== 'idle') return;
  let id: string | null = null;
  let page: string | null = null;
  try {
    id = sessionStorage.getItem(KEY);
    page = safeCheckoutUrl(sessionStorage.getItem(PAGE_KEY));
  } catch {
    return;
  }
  if (!id) return;
  const mine = ++gen;
  try {
    const { order } = await gql(ORDER, { id });
    if (mine !== gen) return;
    if (!order) return keep(null);
    flow.purchase = { itemId: order.itemId, itemName: order.itemName, gift: null, cart: order.cart ? linesOf(order) : undefined, to: order.gift ? (order.recipient?.displayName ?? null) : null, resumedGift: order.gift };
    flow.order = order;
    since = Date.now();
    if (settled(order.status as OrderStatus)) return finish(order);
    const paid = typeof location !== 'undefined' && new URLSearchParams(location.search).has('checkout');
    if (page && !paid) {
      const url = page;
      flow.phase = 'cancelled';
      reopen = () => {
        flow.phase = 'paying';
        window.location.assign(url);
      };
    } else {
      resumed = !(page && paid);
      flow.phase = 'confirming';
    }
    poll(id, mine);
  } catch {
    keep(null);
  }
}
