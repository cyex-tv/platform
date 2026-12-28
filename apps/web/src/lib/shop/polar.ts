// Polar's checkout overlay, loaded only when someone starts a checkout (never on a page view), then
// opened for the checkout link the API made. The embed script is the npm package's own, pinned in
// package.json and imported lazily so it never weighs on a page view. It frames Polar's checkout page
// (polar.sh or sandbox.polar.sh) and listens for its messages from those two origins only; the CSP
// allows those frames (svelte.config.js). Whether the payment went through is never decided here:
// the shop polls the order, which the webhook completes.
//
// Stripe's page (ADR 0104) can't be framed: openPayment sends the tab there, and its success and
// cancel addresses bring it back.

import { theme } from '$lib/shell/theme.svelte';

export type PolarEvent = { name: 'success' | 'close' };
type Overlay = {
  addEventListener(name: string, listener: (e: Event) => void, options?: { once?: boolean }): void;
  close(): void;
};
type PolarEmbed = { create(url: string, options?: { theme?: 'light' | 'dark' }): Promise<Overlay> };

/** How long the overlay may take to show Polar's page before the hosted page is used instead. */
export const LOAD_MS = 15_000;

let loading: Promise<PolarEmbed> | null = null;

/** Loads the embed script once. A failed load isn't kept, so the next checkout tries again. */
export function loadPolar(): Promise<PolarEmbed> {
  if (typeof window === 'undefined') return Promise.reject(new Error('no window'));
  if (loading) return loading;
  const mine = import('@polar-sh/checkout/embed').then((m) => m.PolarEmbedCheckout as unknown as PolarEmbed);
  loading = mine;
  mine.catch(() => {
    if (loading === mine) loading = null;
  });
  return mine;
}

/**
 * Opens Polar's checkout over the page. `onevent` hears `success` (the payment was confirmed in the
 * window) and `close` (the buyer closed it). The overlay stays on the page: its own redirect to the
 * success page is stopped, and the window is closed here. Rejects when the script or the checkout
 * page doesn't load in time, so the caller can fall back to the hosted page.
 */
export async function openPolar(url: string, onevent: (e: PolarEvent) => void): Promise<void> {
  const embed = await loadPolar();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error('Polar checkout did not load')), LOAD_MS);
  });
  try {
    const overlay = await Promise.race([embed.create(url, { theme: theme.light ? 'light' : 'dark' }), late]);
    overlay.addEventListener('success', (e) => {
      e.preventDefault();
      overlay.close();
      onevent({ name: 'success' });
    });
    overlay.addEventListener('close', () => onevent({ name: 'close' }));
  } finally {
    clearTimeout(timer);
  }
}

/** Whether a (checked) checkout address is Stripe's own page, which takes over the tab. */
export const takesTab = (url: string) => new URL(url).hostname === 'checkout.stripe.com';

/**
 * Opens a checkout: Stripe's page in this tab, Polar's over ours. Someone who presses Back on
 * Stripe's page may get this page as they left it: that counts as closed without paying.
 */
export async function openPayment(url: string, onevent: (e: PolarEvent) => void): Promise<void> {
  if (!takesTab(url)) return openPolar(url, onevent);
  const back = (e: PageTransitionEvent) => {
    if (!e.persisted) return;
    window.removeEventListener('pageshow', back);
    onevent({ name: 'close' });
  };
  window.addEventListener('pageshow', back);
  window.location.assign(url);
}
