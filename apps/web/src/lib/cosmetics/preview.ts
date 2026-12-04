// The cosmetic preview's decisions, pure so they are tested (ADR 0052): what a click on a badge or
// paint does for each viewer, the words of the confirmation and of the facts, and which shop item
// sells a cosmetic. Nothing here touches the page or the network.
import { clean, iso } from '$lib/format';
import { price } from '$lib/shop/shop';

export type CosmeticKind = 'paint' | 'badge';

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

const kindWord = (kind: CosmeticKind) => (kind === 'paint' ? 'paint' : 'badge');

/** "Set lumen_fox’s paint to Aurora?" / "Remove lumen_fox’s badge?" (`to` null: none). */
export function equipQuestion(owner: string, kind: CosmeticKind, to: string | null): string {
  const of = clean(owner).trim() ? `${iso(owner)}’s` : 'their';
  return to ? `Set ${of} ${kindWord(kind)} to ${clean(to)}?` : `Remove ${of} ${kindWord(kind)}?`;
}

export const PAINT_KINDS: Record<string, string> = { LINEAR_GRADIENT: 'Linear gradient', RADIAL_GRADIENT: 'Radial gradient', IMAGE: 'Picture' };

/** "Paint, linear gradient" / "Badge". */
export function kindLine(kind: CosmeticKind, paintKind?: string | null): string {
  if (kind === 'badge') return 'Badge';
  const sub = paintKind ? PAINT_KINDS[paintKind] : null;
  return sub ? `Paint, ${sub.toLowerCase()}` : 'Paint';
}

export type FactInput = {
  kind: CosmeticKind;
  owner: string;
  /** Your own profile: the words speak to you. */
  mine: boolean;
  /** `worn`: shown in chat now. `owned`: owned, not worn. `public`: what the page shows publicly (a tile that is only known to be worn). */
  how: 'worn' | 'owned' | 'public';
  locked?: boolean;
  reward?: boolean;
  requiresSubscription?: boolean;
};

/**
 * The facts under the render. Only what the viewer may know: the public view says the account
 * wears it (it is drawn on the name everywhere) and nothing about what else it owns or how.
 */
export function facts(i: FactInput): { label: string; value: string }[] {
  const out: { label: string; value: string }[] = [];
  const who = i.mine ? 'You' : clean(i.owner).trim() ? iso(i.owner) : 'They';
  if (i.how === 'public' || i.how === 'worn') out.push({ label: 'Worn', value: i.mine ? 'You wear it in chat' : `${who} wears it in chat` });
  else out.push({ label: 'Worn', value: i.locked ? 'Not shown in chat' : 'Owned, not worn now' });
  if (i.locked) out.push({ label: 'Locked', value: `Needs a running subscription. ${i.mine ? 'You keep' : `${who} keeps`} it, and it shows again once there is one.` });
  else if (i.how !== 'public' && i.reward) out.push({ label: 'From', value: 'A subscriber reward' });
  if (!i.locked && i.requiresSubscription) out.push({ label: 'Access', value: 'Subscribers only: shown while a subscription runs' });
  return out;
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
  const hit = items.find((i) => i.available && (kind === 'paint' ? i.paints : i.badges).some((c) => c.id === id));
  return hit ? { id: hit.id, name: clean(hit.name), price: price(hit.priceCents, hit.currency), href: `/shop?item=${encodeURIComponent(hit.id)}` } : null;
}
