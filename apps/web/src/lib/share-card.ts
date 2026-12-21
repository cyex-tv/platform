import type { AccountProfileQuery, EmoteFieldsFragment, CosmeticImageFieldsFragment } from './gql/graphql';
import type { Look } from './cosmetics/store.svelte';
import { clean, count } from './format';
import type { Meta } from './meta';
import { siteUrl } from './api';

type Profile = NonNullable<AccountProfileQuery['accountProfile']>;
const label = (s: string) => clean(s).replace(/[\r\n\t]/g, ' ').slice(0, 128);

function asset(image: CosmeticImageFieldsFragment | undefined | null, preferred: string) {
  if (!image?.ready) return null;
  const file = [preferred, '2x.webp', '1x.webp'].find(name => image.files.some(f => f.name === name));
  return file ? image.host + '/' + file : null;
}

export function profileCard(p: Profile, total: number, look: Pick<Look, 'badge' | 'paint'> | null) {
  const paint = look?.paint;
  return {
    kind: 'profile' as const, id: p.account.id, name: label(p.account.displayName),
    avatar: p.account.avatar, roleColor: p.roleColor, total: count(total),
    roles: (p.roles ?? []).map(r => ({ name: label(r.name), color: r.color })),
    links: p.identities.map(i => ({ platform: i.platform, login: label(i.login) })),
    badge: asset(look?.badge?.image, '4x.webp'),
    paint: paint && { name: label(paint.name), kind: paint.kind, angle: paint.angle, shape: paint.shape, stops: paint.stops, color: paint.color },
    texture: asset(paint?.image, '1x.webp'),
    animated: !!(look?.badge?.image?.animated || paint?.image?.animated || p.account.avatar?.endsWith('#animated')),
  };
}

export function emoteCard(e: EmoteFieldsFragment) {
  if (e.state !== 'APPROVED' || e.deleted || e.processing !== 'READY' || e.flags.private ||
      !['PUBLIC', 'UNLISTED'].includes(e.visibility) || !e.host) return null;
  // Shared artwork has one date across viewer time zones.
  const timestamp = Date.parse(e.createdAt);
  const uploaded = Number.isFinite(timestamp) ? new Date(timestamp).toISOString().slice(0, 10).replaceAll('-', '/') : null;
  const scales = e.animated && e.flags.wide ? [3, 2, 4, 1] : [4, 3, 2, 1];
  const file = scales.map(scale => scale + 'x.webp').find(name => e.files.some(f => f.name === name));
  if (!file) return null;
  return {
    kind: 'emote' as const, id: e.id, uploaded, name: label(e.name), image: e.host + '/' + file,
    avatar: e.owner?.avatar, creator: e.owner && label(e.owner.displayName), owner: e.owner?.id,
    animated: e.animated || !!e.owner?.avatar?.endsWith('#animated'),
    total: count(e.channelCount), tags: (e.tags ?? []).map(label).slice(0, 4),
    flags: [e.flags.zeroWidth && 'Zero width', e.visibility === 'UNLISTED' && 'Unlisted'].filter(Boolean),
  };
}

export type Card = ReturnType<typeof profileCard> | NonNullable<ReturnType<typeof emoteCard>>;

// A change detector for social cache keys only. Counters expire with the cache instead of
// triggering a new render on every add. Never trust a URL to supply the artwork or visibility.
export function revision(card: Card) {
  const input = JSON.stringify({ ...card, total: undefined, roleColor: card.kind === 'profile' ? card.roleColor : undefined });
  let hash = 2166136261;
  for (let i = 0; i < input.length; i++) hash = Math.imul(hash ^ input.charCodeAt(i), 16777619);
  return 'v1-' + (hash >>> 0).toString(36) + (card.animated ? '.gif' : '.png');
}

export function withCard(meta: Meta, card: Card | null): Meta {
  if (!card) return meta;
  const url = siteUrl() + '/cards/' + card.kind + '/' + card.id + '/' + revision(card);
  const alt = card.kind === 'profile'
    ? [card.name, ...card.roles.map(r => r.name), ...(card.paint?.name ? ['Paint ' + card.paint.name] : []), card.total + ' emotes made'].join(' · ')
    : [card.name, card.creator && 'by ' + card.creator, ...card.flags, card.uploaded && 'Uploaded ' + card.uploaded].filter(Boolean).join(' · ');
  return { ...meta, author: undefined, description: undefined, card: 'summary_large_image', images: [{ url, width: 1000, height: 500, alt }] };
}
