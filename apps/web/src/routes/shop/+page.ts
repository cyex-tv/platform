import { gql } from '$lib/api';
import type { ShopStatusQuery } from '$lib/gql/graphql';
import { SHOP_ITEMS, SHOP_STATUS } from '$lib/queries';
import type { PageLoad } from './$types';

// What is on sale (public, signed out too), and whether the shop is paused with its banner (ADR
// 0076). Who owns what comes in the browser, where the session is. The status failing leaves the
// shop as it was: open, no banner (the API refuses a checkout while paused anyway).
export const load: PageLoad = async ({ fetch, data }) => {
  const status: Promise<ShopStatusQuery['shopStatus'] | null> = gql(SHOP_STATUS, {}, fetch)
    .then((r) => r.shopStatus)
    .catch(() => null);
  try {
    const [{ shopItems }, shopStatus] = await Promise.all([gql(SHOP_ITEMS, { all: false }, fetch), status]);
    return { ...data, items: shopItems, status: shopStatus, error: null };
  } catch {
    // The one error pattern (Problem) words it: "Couldn’t reach cyex.tv", and "You’re offline" only when the browser itself has no network.
    return { ...data, items: [], status: await status, error: 'server' as const };
  }
};
