// What the shop sells, asked for once when a preview first needs it (the preview names the shop
// item that holds a cosmetic and links to it). A failed ask isn't kept, so the next preview tries again.
import { gql } from '$lib/api';
import { SHOP_ITEMS } from '$lib/queries';
import type { ShopLike } from './preview';

export const shop = $state<{ items: ShopLike[] | null; failed: boolean }>({ items: null, failed: false });
let asking: Promise<void> | null = null;

export function loadShop(): Promise<void> {
  if (shop.items) return Promise.resolve();
  asking ??= gql(SHOP_ITEMS, { all: false })
    .then((r) => {
      shop.items = r.shopItems;
      shop.failed = false;
    })
    .catch(() => {
      shop.failed = true;
    })
    .finally(() => {
      asking = null;
    });
  return asking;
}
