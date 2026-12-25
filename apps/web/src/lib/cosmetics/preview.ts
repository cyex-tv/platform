// The cosmetic preview's decisions, pure so they are tested (ADR 0052): what a click on a badge or
// paint does for each viewer, the words of the confirmation, and which shop item
// sells a cosmetic. Nothing here touches the page or the network.
import { clean, iso } from '$lib/format';
import { price } from '$lib/shop/shop';

export type CosmeticKind = 'paint' | 'badge' | 'font';

/** What a plain click on a cosmetic does. A press and hold is always `preview`. */
export type Intent = 'equip' | 'confirm' | 'preview';

/**
 * The click of one viewer on one cosmetic:
 *   - your own: equips (no question), the way it always did;
 *   - another account you edit with PROFILE: asks first, naming whose cosmetic changes;
 *   - anyone else, or any locked one (it can't be worn until the subscription runs): the preview.
 */
export function clickIntent(o: { mine: boolean; editor: boolean; locked: boolean }): Intent {
  if (o.locked) return 'preview';
  if (o.mine) return 'equip';
  return o.editor ? 'confirm' : 'preview';
}

const kindWord = (kind: CosmeticKind) => (kind === 'font' ? 'name font' : kind);

/** "Set lumen_fox’s paint to Aurora?" / "Remove lumen_fox’s badge?" (`to` null: none). */
export function equipQuestion(owner: string, kind: CosmeticKind, to: string | null): string {
  const of = clean(owner).trim() ? `${iso(owner)}’s` : 'their';
  return to ? `Set ${of} ${kindWord(kind)} to ${clean(to)}?` : `Remove ${of} ${kindWord(kind)}?`;
}

export type ShopLike = {
  id: string;
  name: string;
  available: boolean;
  priceCents: number;
  currency: string;
  badges: readonly { id: string }[];
  paints: readonly { id: string }[];
};

/** The first item on sale now that holds the cosmetic (the API lists them in shop order), with its price as shown in the shop. */
export function shopItemFor(items: readonly ShopLike[], kind: CosmeticKind, id: string): { id: string; name: string; price: string; href: string } | null {
  if (kind === 'font') return null;
  const hit = items.find((i) => i.available && (kind === 'paint' ? i.paints : i.badges).some((c) => c.id === id));
  return hit ? { id: hit.id, name: clean(hit.name), price: price(hit.priceCents, hit.currency), href: `/shop?item=${encodeURIComponent(hit.id)}` } : null;
}
