// cyex deck cosmetics on cyex.tv (ADR 0064): the labels and pictures, as the deck's own page shows
// them (cyex deck: cyexBadges.ts kindLabel, badgeTitle, nothingToSet; spec "Pictures").
import { gql } from '$lib/api';
import type { DeckCosmeticsFieldsFragment } from '$lib/gql/graphql';
import { MY_DECK_COSMETICS } from '$lib/queries';

/** The cyex.app store, where deck badges and cyex Plus are bought. */
export const DECK_STORE = 'https://cyex.app/deck/cosmetics#store';
/** The cyex Plus picture and plan, managed on cyex.app. */
export const DECK_PLUS = 'https://cyex.app/deck/cosmetics#badge';

/** Whether the API has the cyex deck link set up (asked without a Twitch ID: no call to cyex deck). */
export function deckAvailable(): Promise<boolean> {
  return gql(MY_DECK_COSMETICS, { twitchId: null }).then(
    (r) => !!r?.myDeckCosmetics?.available,
    () => false,
  );
}

type DeckBadge = DeckCosmeticsFieldsFragment['badges'][number];
type DeckImage = { size: number; url: string };

/** A row card's name: `cyex founder` + 37 → `Founder #37`. */
export function deckLabel(b: Pick<DeckBadge, 'id' | 'title' | 'number'>): string {
  const name = b.title.replace(/^cyex\s+/i, '').trim() || b.id;
  const cap = name[0].toUpperCase() + name.slice(1);
  return b.number ? `${cap} #${b.number.toLocaleString('en-US')}` : cap;
}

/** The tooltip in chat: the title, with its number (`cyex founder #37`). */
export function deckTitle(b: Pick<DeckBadge, 'id' | 'title' | 'number'>): string {
  const base = b.title.trim() || b.id;
  return b.number ? `${base} #${b.number}` : base;
}

/** The smallest picture at or above `px` × the pixel ratio, else the largest. */
export function deckPicture(images: readonly DeckImage[], px: number, dpr: number): string | null {
  if (!images.length) return null;
  const want = px * Math.max(1, dpr);
  const sorted = [...images].sort((a, b) => a.size - b.size);
  return (sorted.find((i) => i.size >= want) ?? sorted[sorted.length - 1]).url;
}

/** Nothing to set: no one-time badge, and never a cyex Plus plan or picture. The store is the one action. */
export function nothingToSet(v: Pick<DeckCosmeticsFieldsFragment, 'badges' | 'plus'>): boolean {
  return !v.badges.length && !v.plus.active && v.plus.status === 'none' && !v.plus.live.length;
}

/** cyex Plus as one line of status (the deck's review wording). */
export function plusLine(p: DeckCosmeticsFieldsFragment['plus']): string {
  if (!p.active) return 'Not active';
  if (p.live.length) return p.status === 'pending' ? 'Active, new picture in review' : 'Active';
  if (p.status === 'pending') return 'Active, picture in review';
  if (p.status === 'rejected' || p.status === 'removed') return 'Active, picture not approved';
  return 'Active, no picture yet';
}
