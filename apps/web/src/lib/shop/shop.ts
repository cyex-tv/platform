// The shop's words and numbers, pure so they are tested: prices in the cyex number format, redeem
// codes as people type them, what each error code says to a person, what an order's state reads
// as. Nothing here talks to the network.
import { ApiError } from '$lib/api';
import { COPY, unreachableMessage } from '$lib/components/problem';
import { count, dateTime } from '$lib/format';

const SYMBOL: Record<string, string> = { EUR: '€', USD: '$', GBP: '£' };

/** `499, 'EUR'` → `4,99 €`; `0` → `Free`; `123456, 'USD'` → `1.234,56 $`; other currencies keep their code. */
export function price(cents: number, currency: string): string {
  if (cents <= 0) return 'Free';
  const whole = Math.floor(cents / 100);
  const rest = String(cents % 100).padStart(2, '0');
  return `${count(whole)},${rest} ${SYMBOL[currency.toUpperCase()] ?? currency.toUpperCase()}`;
}

/** The price in cents from what someone typed (`4,99`, `4.99`, `5`), or null when it isn't a price. */
export function centsFrom(text: string): number | null {
  const t = text.trim().replace(/\s/g, '');
  if (!/^\d{1,6}([.,]\d{1,2})?$/.test(t)) return null;
  const [w, f = ''] = t.split(/[.,]/);
  return Number(w) * 100 + Number(f.padEnd(2, '0'));
}

/** `499` → `4,99`: a price as it goes into a field. */
export function centsText(cents: number): string {
  return `${Math.floor(cents / 100)},${String(cents % 100).padStart(2, '0')}`;
}

/** A code as the API wants it: upper case, no spaces, no dashes (case, spaces and dashes don't matter; full-width letters count as plain ones). */
export function normaliseCode(raw: string): string {
  return raw.normalize('NFKC').toUpperCase().replace(/[\s\-‐-―−]/g, '');
}

export const CODE_MIN = 6;
export const CODE_MAX = 64;

/** Whether a normalised code can be a code at all: letters and digits, 6 to 64 of them. */
export function plausibleCode(normalised: string): boolean {
  return new RegExp(`^[A-Z0-9]{${CODE_MIN},${CODE_MAX}}$`).test(normalised);
}

/** Why a normalised code can't be one (null when it can): the message names the real problem. */
export function codeProblem(normalised: string): string | null {
  if (!normalised) return 'Enter a code.';
  if (plausibleCode(normalised)) return null;
  if (/[^A-Z0-9]/.test(normalised)) return 'Codes use only letters and numbers. Check for typos and try again.';
  if (normalised.length < CODE_MIN) return 'That code is too short. Check for typos and try again.';
  return `That code is too long. Codes are up to ${CODE_MAX} characters.`;
}

/** A code as shown while typing: full-width letters made plain, upper case, spaces turned into dashes. Nothing but blank space is dropped. */
export function tidyCode(raw: string): string {
  if (!raw.trim()) return '';
  return raw.normalize('NFKC').toUpperCase().replace(/^\s+/, '').replace(/\s+/g, '-').replace(/-{2,}/g, '-');
}

// A code from a shared link (/redeem?code=, ADR 0059) waits in this tab's sessionStorage, out of the address,
// so signing in (or any other detour) comes back to plain /redeem with the field still filled.
const SHARED_CODE = 'cyexRedeemCode';

/** Keeps a shared code for this tab, tidied like a typed one; returns it. */
export function keepSharedCode(raw: string): string {
  // A generous cap for a link's code (a pasted one is kept whole): still long enough to say "too long".
  const code = tidyCode(raw.trim().slice(0, CODE_MAX * 4));
  try {
    sessionStorage.setItem(SHARED_CODE, code);
  } catch {
    // Storage off: the field is still filled on this page.
  }
  return code;
}

/** The shared code this tab keeps, or ''. */
export function sharedCode(): string {
  try {
    return sessionStorage.getItem(SHARED_CODE) ?? '';
  } catch {
    return '';
  }
}

/** Forgets the shared code, once it has been redeemed. */
export function forgetSharedCode(): void {
  try {
    sessionStorage.removeItem(SHARED_CODE);
  } catch {
    // Nothing kept.
  }
}

// The site's one wording for a dropped network and an unplaceable failure (problem.ts), with the shop's own reassurance.
const SERVER = COPY.server.title;

/** What each error of the shop's operations says. Anything else falls back to the API's own sentence. */
const SHOP: Record<string, string> = {
  signed_out: 'Sign in to buy.',
  forbidden: 'You don’t have permission to do that.',
  item_unavailable: 'This item isn’t available for purchase.',
  sold_out: 'This item just sold out.',
  too_many_unpaid: 'You have several unpaid checkouts of this limited item. Pay one, or wait an hour.',
  already_owned: 'You already own this item, but you can still buy it as a gift.',
  recipient_not_found: 'No cyex.tv account has that login on that platform. The recipient must have signed in to cyex.tv at least once.',
  checkout_unavailable: 'Purchases aren’t available right now. Try again later.',
  shop_paused: 'The shop is paused for now, so nothing can be bought. Your cart is kept. Subscriptions aren’t affected.',
  payment_provider_error: 'The payment provider returned an unexpected response. Nothing was charged. Try again in a moment.',
  checkout_busy: 'Checkout is still starting. Try again in a moment.',
  checkout_failed: 'Couldn’t start checkout. Nothing was charged. Try again in a moment.',
  cart_empty: 'Your cart is empty. Add an item first.',
  cart_too_large: 'A cart holds up to 25 items. Remove some and try again.',
  cart_duplicate: 'An item is in your cart twice for the same person. Remove the extra one and try again.',
  cart_mixed_currency: 'The items in your cart are priced in different currencies. Check out one currency at a time.',
  unknown_client: 'Couldn’t verify this connection. Reload the page and try again.',
  rate_limited: 'Too many attempts. Wait a moment and try again.',
  not_found: 'That doesn’t exist anymore.',
};

// What the API says about one item of a cart names that item, so a cart shows its sentence as it is.
const CART_ITEM = new Set(['item_unavailable', 'sold_out', 'already_owned', 'recipient_not_found', 'self_gift']);

/** The sentence for an error from startCheckout or startCartCheckout (and the other shop reads). `gift` (one item for someone else) words what is about them; `cart` keeps the API's sentence naming the item. */
export function shopMessage(err: unknown, gift = false, cart = false): string {
  if (cart && err instanceof ApiError && CART_ITEM.has(err.code) && err.message) return err.message;
  if (!(err instanceof ApiError)) return `${SERVER} Nothing was charged.`;
  if (err.code === 'offline') return unreachableMessage();
  // A call that ran out of time may still have been done: never promise "nothing was charged". Trying
  // again is safe: the retry sends the same idempotency key, so a checkout that started answers again.
  if (err.code === 'timeout') return 'The request timed out. Try again; if checkout already started, it will resume without creating a duplicate.';
  if (err.code === 'idempotency_in_progress') return 'Your checkout is still starting. Try again in a moment.';
  if (err.code === 'already_owned' && gift) return 'The recipient already owns everything in this item.';
  if (err.code === 'recipient_not_found' && gift) return 'This gift can’t go to that account right now. Search for the person again and pick them.';
  return SHOP[err.code] ?? err.message;
}

const REDEEM: Record<string, string> = {
  bad_code: 'That code doesn’t exist. Check for typos and try again.',
  code_disabled: 'This code has been disabled.',
  code_expired: 'This code has expired.',
  already_redeemed: 'You’ve already redeemed this code on your account.',
  own_code: 'You made this code, so you can’t redeem it yourself.',
  code_used_up: 'This code has already been used as often as it can be.',
  code_held: 'A checkout for this code is still being finished. If that was you, give it a few minutes. Otherwise the code is free again soon.',
  code_not_started: 'This code doesn’t work yet. Try again when the giveaway starts.',
  code_limit_reached: 'Your account has redeemed as many codes from this giveaway as it can.',
  already_owned: 'You already own everything this code gives.',
  already_subscribed: 'You already have a subscription. Redeem this code after it ends.',
  subscription_past_due: 'Your last payment didn’t go through. Update your payment method on the subscription page, then redeem this code.',
  renews_soon: 'Your subscription renews within a few hours. Redeem this code after that.',
  trial_too_long: 'This code’s days and the time you still have are too long together. Redeem it when you have less time left.',
  checkout_unavailable: 'This code needs a checkout, which isn’t available right now. Try again later.',
  payment_provider_error: 'The checkout couldn’t start. Nothing was charged. Try again in a moment.',
  signed_out: 'Sign in to redeem a code.',
  rate_limited: 'Too many tries in a short time. Wait a minute, then try again.',
};

// The ticket's status line names the kind of failure in a few words, so an invalid code, a used
// one, a lockout and a limit read apart at a glance.
const REDEEM_KIND: Record<string, string> = {
  bad_code: 'Invalid code',
  code_disabled: 'Code disabled',
  code_expired: 'Code expired',
  already_redeemed: 'Already redeemed',
  own_code: 'Your own code',
  code_used_up: 'Already used',
  code_held: 'Held for someone',
  code_not_started: 'Not started yet',
  code_limit_reached: 'Account limit reached',
  already_owned: 'Already owned',
  already_subscribed: 'Already subscribed',
  subscription_past_due: 'Payment failed',
  renews_soon: 'Renews soon',
  trial_too_long: 'Not yet',
  locked_out: 'Locked',
  rate_limited: 'Too many tries',
};

/** A few words for the kind of failed redeem, or null when it isn't about the code (offline, server). */
export function redeemKind(err: unknown): string | null {
  return err instanceof ApiError ? (REDEEM_KIND[err.code] ?? null) : null;
}

/** Minutes out of the API's "Try again in 7 min." for a lockout, or null. */
export function lockoutMinutes(message: string): number | null {
  const m = /in (\d{1,4}) min/.exec(message);
  return m ? Number(m[1]) : null;
}

/** The sentence for a failed redeem; a lockout says when to try again. */
export function redeemMessage(err: unknown): string {
  if (!(err instanceof ApiError)) return `${SERVER} Try again in a moment.`;
  if (err.code === 'locked_out') {
    const n = lockoutMinutes(err.message);
    return n === null
      ? 'Too many invalid codes. Try again later.'
      : `Too many invalid codes. Try again in ${count(n)} ${n === 1 ? 'minute' : 'minutes'}.`;
  }
  if (err.code === 'offline') return unreachableMessage();
  // The retry sends the same idempotency key: a redeem that went through isn’t done twice.
  if (err.code === 'timeout') return 'The request timed out. Try again; a code won’t be redeemed twice.';
  if (err.code === 'idempotency_in_progress') return 'That code is still being checked. Try again in a moment.';
  return REDEEM[err.code] ?? err.message;
}

const STAFF: Record<string, string> = {
  not_refundable: 'Only paid orders can be refunded, and only once.',
  already_refunded: 'This order has already been refunded.',
  refund_in_progress: 'A refund is already in progress for this order. If it remains stuck, you can try again after 10 minutes.',
  refund_unavailable: 'Refunds are unavailable; the payment provider isn’t configured on this server.',
  refund_failed: 'The payment provider declined the refund. Nothing was changed. Try again, or process it directly with the payment provider.',
  bad_reason: 'Enter a reason between 1 and 500 characters.',
  bad_name: 'Names must be 1 to 64 characters.',
  bad_description: 'Description must be 500 characters or fewer.',
  bad_price: 'Price must be between 0 and 1.000,00.',
  bad_currency: 'Use a three-letter currency code like EUR.',
  bad_polar_product_id: 'Use a Polar product ID: a lowercase UUID.',
  bad_time: 'Enter valid start and end times. The sale end time must be after the start time.',
  bad_stock: 'Stock must be 1 or more, or left blank for unlimited.',
  bad_cosmetics: 'Select 1 to 10 badges and paints in total.',
  forbidden: 'You don’t have permission to do that.',
  rate_limited: 'Too many changes. Wait a moment and try again.',
};

/** The sentence for a failed staff write (items, refunds, code batches). */
export function staffMessage(err: unknown): string {
  if (!(err instanceof ApiError)) return 'Something went wrong. Nothing was changed.';
  // The API says whether the provider refused (nothing changed) or didn't answer (it may still go through).
  if (err.code === 'refund_failed' && err.message) return err.message;
  return STAFF[err.code] ?? err.message;
}

type OrderLike = {
  status: string;
  gift: boolean;
  buyer?: { id: string; displayName: string } | null;
  recipient?: { id: string; displayName: string } | null;
  amountCents: number;
  currency: string;
  paidTotalCents?: number | null;
  paidCurrency?: string | null;
};

/**
 * One row of "Your orders". A gift the viewer received has no price for them (the API sends 0 and
 * no paid fields), so the right-hand side says who it is from instead of an amount.
 */
export function orderRow(o: OrderLike, viewerId: string | undefined, name: (s: string | undefined) => string = (s) => s ?? '') {
  const received = o.gift && !!viewerId && o.buyer?.id !== viewerId;
  const who = (u: OrderLike['buyer']) => name(u?.displayName) || 'someone';
  const sent = o.gift && !received;
  const paid = o.status === 'PAID' || o.status === 'REFUNDED';
  return {
    received,
    note: sent ? `Gift to ${who(o.recipient)}` : received ? `Gift from ${who(o.buyer)}` : '',
    amount: received
      ? ''
      : paid
        ? price(o.paidTotalCents ?? o.amountCents, o.paidCurrency ?? o.currency)
        : price(o.amountCents, o.currency),
  };
}

export type OrderStatus = 'PENDING' | 'PAID' | 'REFUNDED' | 'FAILED';

/**
 * What an order's state reads as, to the person it is shown to. Refund reasons are never part of it.
 * `soldOut`: it was paid after the last copy had gone, so it gave nothing and the money goes back.
 */
export function orderStatusText(status: OrderStatus, soldOut = false): string {
  switch (status) {
    case 'PENDING':
      return 'Pending';
    case 'PAID':
      return soldOut ? 'Sold out, refund on its way' : 'Paid';
    case 'REFUNDED':
      return soldOut ? 'Sold out, refunded' : 'Refunded';
    case 'FAILED':
      return 'Not completed';
  }
}

/** The same in staff's lists. Whether a sold out order's refund is being sent stands in the order's panel. */
export const staffOrderText = (o: { status: OrderStatus; soldOut: boolean }): string => (o.soldOut && o.status === 'PAID' ? 'Sold out' : orderStatusText(o.status));

export type LineStatus = 'PENDING' | 'GRANTED' | 'UNFULFILLED' | 'REFUNDED';

/** What one line of a cart order reads as (staff's reasons are never part of it); '' when there is nothing to say. `refunding`: its refund is being sent, as staff see. */
export function lineStatusText(status: LineStatus, staff = false, refunding = false): string {
  switch (status) {
    case 'PENDING':
      return 'Pending';
    case 'GRANTED':
      return staff ? 'Given' : '';
    case 'UNFULFILLED':
      if (staff) return refunding ? 'Not given, refund being sent' : 'Not given, refund it';
      return 'Not delivered, you’ll get its price back';
    case 'REFUNDED':
      return 'Refunded';
  }
}

/** A line of a paid cart that gave nothing: its price goes back, or has. */
export const lineMissing = (l: { status: string }): boolean => l.status === 'UNFULFILLED' || l.status === 'REFUNDED';

/**
 * What a paid order gave: all of it, some, or nothing. An item gives nothing when it had sold out by the
 * time the payment arrived; a cart's line may also have had another reason, which only staff are told.
 */
export function given(o: { cart: boolean; soldOut: boolean; lines: readonly { status: string }[] }): 'all' | 'some' | 'none' {
  if (!o.cart) return o.soldOut ? 'none' : 'all';
  const missing = o.lines.filter(lineMissing).length;
  return !missing ? 'all' : missing < o.lines.length ? 'some' : 'none';
}

/** Who a cart order's line is for, in a few words: 'For you' (the buyer's own line, or `buyer`'s for staff), 'Gift for <name>'. */
export function lineFor(l: { gift: boolean; recipient?: { displayName: string } | null }, buyer?: string | null): string {
  if (!l.gift) return buyer ? `For ${buyer}` : 'For you';
  return l.recipient ? `Gift for ${l.recipient.displayName}` : 'Gift for a deleted account';
}

/** Whether polling an order can stop. */
export const settled = (status: OrderStatus) => status !== 'PENDING';

type Timed = {
  activeFrom?: string | null;
  activeTo?: string | null;
  stockLeft?: number | null;
  visible: boolean;
  deleted?: boolean;
};

export type ItemState = 'deleted' | 'hidden' | 'scheduled' | 'ended' | 'sold_out' | 'on_sale';

/** What a staff list calls an item: deleted, hidden, scheduled, ended, sold out or on sale. */
export function itemState(i: Timed, now = Date.now()): ItemState {
  if (i.deleted) return 'deleted';
  if (!i.visible) return 'hidden';
  if (i.activeFrom && Date.parse(i.activeFrom) > now) return 'scheduled';
  if (i.activeTo && Date.parse(i.activeTo) <= now) return 'ended';
  if (i.stockLeft === 0) return 'sold_out';
  return 'on_sale';
}

export const ITEM_STATE_TEXT: Record<ItemState, string> = {
  deleted: 'Deleted',
  hidden: 'Hidden',
  scheduled: 'Scheduled',
  ended: 'Ended',
  sold_out: 'Sold out',
  on_sale: 'Available',
};

/** `12 left`, `Sold out`, or null without a limit. */
export function stockText(i: Pick<Timed, 'stockLeft'>): string | null {
  if (i.stockLeft === null || i.stockLeft === undefined) return null;
  return i.stockLeft === 0 ? 'Sold out' : `${count(i.stockLeft)} left`;
}

/** When the sale ends: `Available until` (or `Ended`) and the moment, shown in the reader's local time; null without an end. */
export function saleEnd(i: Pick<Timed, 'activeTo'>, now = Date.now()): { label: string; at: string } | null {
  if (!i.activeTo) return null;
  return { label: Date.parse(i.activeTo) <= now ? 'Ended' : 'Available until', at: i.activeTo };
}

/** `Available until 2026/12/01 23:59` in the reader's time zone, or null without an end. */
export function saleEndText(i: Pick<Timed, 'activeTo'>, now = Date.now()): string | null {
  const e = saleEnd(i, now);
  return e && `${e.label} ${dateTime(e.at)}`;
}

/** What an item can hold: badges, paints and days of a subscription (ADR 0117). */
type Contents = { badges: readonly unknown[]; paints: readonly unknown[]; subscriptionDays?: number | null };

/** `30 days of subscription`, or null for an item without days. */
export function daysLine(i: Pick<Contents, 'subscriptionDays'>): string | null {
  const n = i.subscriptionDays ?? 0;
  return n > 0 ? `${count(n)} ${n === 1 ? 'day' : 'days'} of subscription` : null;
}

/** What an item holds, for its card and panel: `1 badge and 2 paints`, `3 paints, 1 badge and 30 days of subscription`, `Nothing yet`. */
export function contentsText(i: Contents): string {
  const part = (n: number, one: string, many: string) => (n ? `${count(n)} ${n === 1 ? one : many}` : '');
  const parts = [part(i.badges.length, 'badge', 'badges'), part(i.paints.length, 'paint', 'paints'), daysLine(i)].filter(Boolean);
  return parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}` : (parts[0] ?? 'Nothing yet');
}

/** An item that holds more than one thing: the shop calls it a bundle. */
export function isBundle(i: Contents): boolean {
  return i.badges.length + i.paints.length + (daysLine(i) ? 1 : 0) > 1;
}

/** The line under an item's name: `Paint`, `Badge`, or what a bundle holds (`2 badges and 1 paint`). */
export function contentsLine(i: Contents): string {
  return isBundle(i) ? contentsText(i) : kindText(i);
}

/** On sale since less than two weeks (from the sale's start; an item without one never says so). */
export function isNew(i: Pick<Timed, 'activeFrom'>, now = Date.now()): boolean {
  const at = i.activeFrom ? Date.parse(i.activeFrom) : NaN;
  return at <= now && now - at < 14 * 86_400_000;
}

/** A shelf of the shop: the items of one kind, in the shop's order. */
export type Shelf<T> = { kind: Exclude<ShopKind, 'all'>; items: T[] };

/**
 * The shop's shelves from its items in order: one per kind that has any, and the kind whose item
 * comes first is the first shelf. So the one order staff arrange (lib/admin/shop-layout) decides all of it.
 */
export function shelvesOf<T extends Contents>(items: readonly T[]): Shelf<T>[] {
  const out: Shelf<T>[] = [];
  for (const i of items) {
    const kind = isBundle(i) ? 'bundles' : i.badges.length ? 'badges' : 'paints';
    const shelf = out.find((s) => s.kind === kind);
    if (shelf) shelf.items.push(i);
    else out.push({ kind, items: [i] });
  }
  return out;
}

/** The shop's kinds, for the filter above the grid (`?kind=` in the address). */
export type ShopKind = 'all' | 'paints' | 'badges' | 'bundles';
export const SHOP_KINDS: readonly ShopKind[] = ['all', 'paints', 'badges', 'bundles'];

/** Reads `?kind=`; anything else is all. */
export function shopKind(v: string | null): ShopKind {
  return (SHOP_KINDS as readonly string[]).includes(v ?? '') ? (v as ShopKind) : 'all';
}

/** Whether an item belongs under a kind: a bundle is its own kind; a single paint or badge is its kind. */
export function ofKind(i: Contents, kind: ShopKind): boolean {
  if (kind === 'all') return true;
  if (kind === 'bundles') return isBundle(i);
  if (isBundle(i)) return false;
  return kind === 'paints' ? i.paints.length > 0 : i.badges.length > 0;
}

/** The shop's orders, for the toolbar (`?sort=` in the address): the shop's own order, cheapest first, newest first. */
export type ShopSort = 'featured' | 'price' | 'new';
export const SHOP_SORTS: readonly ShopSort[] = ['featured', 'price', 'new'];

/** Reads `?sort=`; anything else is the shop's own order. */
export function shopSort(v: string | null): ShopSort {
  return (SHOP_SORTS as readonly string[]).includes(v ?? '') ? (v as ShopSort) : 'featured';
}

type Sortable = { id: string; priceCents: number; sortOrder: number; activeFrom?: string | null };

/** The items in a sort, as a new list. Ties keep the shop's own order (sortOrder, then the list's). "New" is the
 *  latest sale start first; items without one count by their id (ids grow with time), after dated ones. */
export function sortItems<T extends Sortable>(items: readonly T[], sort: ShopSort): T[] {
  const at = new Map(items.map((x, i) => [x.id, i]));
  const own = (a: T, b: T) => a.sortOrder - b.sortOrder || at.get(a.id)! - at.get(b.id)!;
  const byId = (a: T, b: T) => (a.id.length - b.id.length) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
  const list = [...items];
  if (sort === 'price') return list.sort((a, b) => a.priceCents - b.priceCents || own(a, b));
  if (sort === 'new')
    return list.sort((a, b) => {
      const ta = a.activeFrom ? Date.parse(a.activeFrom) : NaN;
      const tb = b.activeFrom ? Date.parse(b.activeFrom) : NaN;
      if (!Number.isNaN(ta) && !Number.isNaN(tb) && ta !== tb) return tb - ta;
      if (Number.isNaN(ta) !== Number.isNaN(tb)) return Number.isNaN(ta) ? 1 : -1;
      return byId(b, a) || own(a, b);
    });
  return list.sort(own);
}

/** The text file of a new batch's codes: one per line. */
export function codesText(codes: readonly string[]): string {
  return `${codes.join('\n')}\n`;
}

/** A whole number typed by a person: "1000" or the site's own "1.000" (dots between groups of three digits); NaN for anything else. */
export function parseCount(s: string): number {
  const t = s.trim();
  if (/^\d{1,9}$/.test(t)) return Number(t);
  if (/^\d{1,3}(\.\d{3})+$/.test(t) && t.length <= 11) return Number(t.replace(/\./g, ''));
  return NaN;
}

/** `cyex-tv-codes-<name>.txt`, with the name reduced to letters, digits and dashes. */
export function codesFilename(name: string): string {
  const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
  return `cyex-tv-codes${slug ? `-${slug}` : ''}.txt`;
}

export { fromLocalInput, toLocalInput } from '$lib/format';

/** The payment provider's name for a sentence (`polar`, `stripe`; `retired` on orders of a provider no longer used). */
const PROVIDERS: Record<string, string> = { polar: 'Polar', stripe: 'Stripe', retired: 'Closed provider' };
export const providerName = (provider: string | null | undefined) => PROVIDERS[provider ?? ''] ?? 'the payment provider';

const CHECKOUT_HOSTS = new Set(['cyex.tv', 'polar.sh', 'buy.polar.sh', 'sandbox.polar.sh', 'checkout.stripe.com']);

/** The hosted checkout page, only when it is https on cyex.tv or Polar's or Stripe's checkout hosts; else null. */
export function safeCheckoutUrl(u: string | null | undefined): string | null {
  if (!u) return null;
  try {
    const url = new URL(u);
    return url.protocol === 'https:' && !url.username && !url.password && CHECKOUT_HOSTS.has(url.hostname) ? url.href : null;
  } catch {
    return null;
  }
}

/** What an item is, in one word: Bundle, Paint, Badge (Item when it holds nothing yet). */
export function kindText(i: Contents): string {
  return isBundle(i) ? 'Bundle' : i.paints.length ? 'Paint' : i.badges.length ? 'Badge' : 'Item';
}

/** The minimal item the cart needs from the shop list. */
export type CartItem = {
  id: string;
  name: string;
  priceCents: number;
  currency: string;
  available: boolean;
  owned: boolean;
  stockLeft?: number | null;
  badges?: readonly unknown[];
  paints?: readonly unknown[];
};

export type CartLineState = 'ok' | 'owned' | 'sold_out' | 'gone' | 'theirs' | 'cant_receive';

/** Why a cart line can't be bought, in a few words. */
export const CART_REASON: Record<Exclude<CartLineState, 'ok'>, string> = {
  owned: 'You own this',
  sold_out: 'Sold out',
  gone: 'No longer on sale',
  theirs: 'They own this already',
  cant_receive: 'They can’t receive gifts',
};

/** One line of the cart as stored: an item id (for yourself), or the item and who a gift is for. */
export type CartLineInput = string | { itemId: string; to: { id: string } | null };
/** What cartGiftCheck said about a gift line. */
export type GiftCheck = { itemId: string; recipientId: string; canReceive: boolean; owned: boolean };
/** The key of a gift check, as of a cart line: `<item>:<recipient>`. */
export const giftKey = (itemId: string, recipientId: string) => `${itemId}:${recipientId}`;

/** What the shop's current list says about one item of the cart: buyable, or the reason it isn't. */
export function cartLineState(item: CartItem | null | undefined): CartLineState {
  if (!item) return 'gone';
  if (item.owned) return 'owned';
  if (item.stockLeft === 0) return 'sold_out';
  if (!item.available) return 'gone';
  return 'ok';
}

/** `id` is the line's key (the item id for yourself, `<item>:<recipient>` for a gift); `to` the gift's recipient id. */
export type CartLineView<T extends CartItem = CartItem> = { id: string; itemId: string; to: string | null; item: T | null; state: CartLineState };

/**
 * The cart's lines against the shop's current list, in the order they were added. A gift line isn't
 * about what you own: it is flagged when the recipient owns the item or can't get gifts, as the
 * latest cartGiftCheck said (`checks`, by giftKey; a line not checked yet counts as fine, the
 * checkout checks again).
 */
export function cartLines<T extends CartItem>(lines: readonly CartLineInput[], items: readonly T[], checks: ReadonlyMap<string, GiftCheck> = new Map()): CartLineView<T>[] {
  const by = new Map(items.map((i) => [i.id, i]));
  return lines.map((raw) => {
    const itemId = typeof raw === 'string' ? raw : raw.itemId;
    const to = typeof raw === 'string' ? null : (raw.to?.id ?? null);
    const item = by.get(itemId) ?? null;
    if (!to) return { id: itemId, itemId, to, item, state: cartLineState(item) };
    let state = cartLineState(item ? { ...item, owned: false } : null);
    const check = checks.get(giftKey(itemId, to));
    if (state === 'ok' && check && !check.canReceive) state = 'cant_receive';
    else if (state === 'ok' && check?.owned) state = 'theirs';
    return { id: giftKey(itemId, to), itemId, to, item, state };
  });
}

/** What would be paid: the buyable lines only, their total, and whether they mix currencies (then there is no total). */
export function cartSummary(lines: readonly CartLineView[]): { ok: CartLineView[]; count: number; total: number; currency: string; mixed: boolean } {
  const ok = lines.filter((l) => l.state === 'ok' && l.item);
  const currencies = [...new Set(ok.map((l) => l.item!.currency.toUpperCase()))];
  return {
    ok,
    count: ok.length,
    total: ok.reduce((sum, l) => sum + l.item!.priceCents, 0),
    currency: currencies[0] ?? '',
    mixed: currencies.length > 1,
  };
}
