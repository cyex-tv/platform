import { gql } from '$lib/api';
import type { ShopStatusQuery } from '$lib/gql/graphql';
import { SHOP_ITEMS, SHOP_LAYOUT, SHOP_STATUS } from '$lib/queries';
import type { Layout } from '$lib/shop/layout';
import type { PageLoad } from './$types';

// What is on sale (public, signed out too), and whether the shop is paused with its banner (ADR
// 0076). Who owns what comes in the browser, where the session is. The status failing leaves the
// shop as it was: open, no banner (the API refuses a checkout while paused anyway).
// Which banner this device closed is asked at the same time (./closed), so a closed one is never drawn.
export const load: PageLoad = async ({ fetch }) => {
  const status: Promise<ShopStatusQuery['shopStatus'] | null> = gql(SHOP_STATUS, {}, fetch)
    .then((r) => r.shopStatus)
    .catch(() => null);
  // How staff arranged it (ADR 0119). Not being told only means the page arranges itself.
  const layout: Promise<Layout | null> = gql(SHOP_LAYOUT, { all: false }, fetch)
    .then((r) => r.shopLayout ?? null)
    .catch(() => null);
  const closed: Promise<number | null> = fetch('/shop/closed')
    .then((r) => (r.ok ? r.json() : null))
    .catch(() => null);
  try {
    const [{ shopItems }, shopStatus] = await Promise.all([gql(SHOP_ITEMS, { all: false }, fetch), status]);
    return { items: shopItems, layout: await layout, status: shopStatus, bannerClosed: await closed, error: null };
  } catch {
    // The one error pattern (Problem) words it: "Couldn’t reach cyex.tv", and "You’re offline" only when the browser itself has no network.
    return { items: [], layout: null, status: await status, bannerClosed: await closed, error: 'server' as const };
  }
};
