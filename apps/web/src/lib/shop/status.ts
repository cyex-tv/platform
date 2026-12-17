// The shop's pause switch and its banner (ADR 0075). The shop page reads `shopStatus` (its load)
// and hands "paused" down by context, so every buy control on the page (cards, the item view, the
// gift dialog, the cart) turns off together; nothing here is module state, so the server never
// shares it between requests. The banner's dismissal is a cookie holding the banner's version
// (path /shop, a year): the page's server load reads it, so a dismissed banner is never drawn,
// and a banner whose text, link or tone changed has a higher version and shows again.
import { getContext, setContext } from 'svelte';

/** What every paused buy control says, and the paused notice at the top of the shop. */
export const PAUSED_TITLE = 'The shop is paused';
export const PAUSED_TEXT = 'Buying, gifting and checkout are off for now. Your cart is kept. Subscriptions aren’t affected.';
/** The short form, next to a disabled Buy. */
export const PAUSED_SHORT = 'The shop is paused. Buying and gifting are off for now.';

/** The context key (tests render a paused shop with it). */
export const PAUSED_KEY = Symbol('shop-paused');

/** The shop page: whether the shop is paused, read where a buy control is drawn. */
export function providePaused(get: () => boolean) {
  setContext(PAUSED_KEY, get);
}

/** Whether the shop is paused (false outside the shop page). Call while the component starts. */
export function pausedGetter(): () => boolean {
  return getContext<(() => boolean) | undefined>(PAUSED_KEY) ?? (() => false);
}

/** The dismissal cookie: the version of the shop banner this device closed. */
export const BANNER_COOKIE = 'cyexShopBanner';
const KEEP_S = 365 * 24 * 3600;

/** The version a cookie value names, or null. */
export function readBannerCookie(raw: string | null | undefined): number | null {
  if (!raw || !/^\d{1,9}$/.test(raw)) return null;
  return Number(raw);
}

/** The cookie that remembers closing banner `version`, for `document.cookie`. */
export function bannerCookie(version: number, secure: boolean): string {
  return `${BANNER_COOKIE}=${version}; Path=/shop; Max-Age=${KEEP_S}; SameSite=Lax${secure ? '; Secure' : ''}`;
}

/** Whether a banner at `version` was closed on this device (`closed` is the cookie's version). */
export function bannerClosed(version: number, closed: number | null): boolean {
  return closed !== null && closed >= version;
}
