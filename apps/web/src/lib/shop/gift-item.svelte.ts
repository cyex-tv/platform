// Which item the gift dialog is open for. The card's gift button, the item panel's and the item
// dialog's all open the one dialog the shop page draws (GiftItemDialog).
import type { ShopItemFieldsFragment } from '$lib/gql/graphql';

export const giftFor = $state<{ item: ShopItemFieldsFragment | null }>({ item: null });

export function openGift(item: ShopItemFieldsFragment) {
  giftFor.item = item;
}

export function closeGift() {
  giftFor.item = null;
}
