// Link previews: what Discord, X, Slack and search engines read from a page's <head>. The public
// pages (emote, set, profile, channel) build theirs in their load function, so it is in the
// server-rendered HTML a crawler gets; every other page gets the site's own card (`siteMeta`).
// The root layout renders whichever the page has with <Meta>.
//
// The description is one fact per line ("Channels: 445"): Discord and Slack keep the line breaks,
// so the card reads like a small table instead of one long sentence. `author` is who the thing
// belongs to; <Meta> links an oEmbed document naming it (/oembed), which Discord shows as a
// clickable line above the title.
import { siteUrl } from './api';
import { badgeName } from '$lib/cosmetics/site-name.svelte';
import { ready, src, type Picture } from './emote';
import { badgeOriginal, badgeFiles } from './cosmetics/badgeFile';
import { clean, count, date } from './format';

export type MetaImage = { url: string; alt: string; width?: number; height?: number };

export type Meta = {
  /** og:title: the thing's own name, without "- cyex.tv" (og:site_name says that). Unset: the page's <title> (and any og:title it sets) stands. */
  title?: string;
  description?: string;
  /** The canonical address, absolute, without the query string. */
  url: string;
  /** In order: crawlers that show one picture take the first. */
  images: MetaImage[];
  /** `summary`: a square picture beside the text (emotes, avatars); `summary_large_image`: the wide site card. */
  card: 'summary' | 'summary_large_image';
  type: 'website' | 'profile';
  /** Kept out of search results (unlisted, private, pending, missing); the preview still works. */
  noindex: boolean;
  /** Who it belongs to, with where that links (their profile, or their channel on Twitch or Kick). */
  author?: MetaAuthor;
};

export type MetaAuthor = { name: string; url: string };

/** `Label: value` lines, skipping empty values. */
const lines = (rows: [string, string | null | undefined | false][]) =>
  rows.filter(([, v]) => !!v).map(([k, v]) => (k ? `${k}: ${v}` : String(v))).join('\n');

/** The site's own card: the cyex mark on the page ground, 1200 × 630. */
export const SITE_IMAGE = { path: '/og.png', width: 1200, height: 630, alt: 'cyex.tv' } as const;

const canonical = (path: string) => `${siteUrl()}${path}`;
const siteImage = (): MetaImage => ({ url: canonical(SITE_IMAGE.path), alt: SITE_IMAGE.alt, width: SITE_IMAGE.width, height: SITE_IMAGE.height });

/** Any page without its own card: the site's title, its picture and the page's own address. */
export function siteMeta(path: string, noindex = false): Meta {
  return { url: canonical(path), images: [siteImage()], card: 'summary_large_image', type: 'website', noindex };
}

/** A page that answers "nothing here": no preview worth showing, and never indexed. */
export function missingMeta(path: string, title: string): Meta {
  return { ...siteMeta(path, true), title };
}

/**
 * The picture at 4x (the biggest), moving when the emote moves (Discord and others play an
 * animated WebP), with its size when the files say it. Nothing while it is still processing.
 */
function picture(e: Picture & { name: string }): MetaImage | null {
  if (!ready(e)) return null;
  const file = e.files.find((f) => f.name === '4x.webp') as { width?: number; height?: number } | undefined;
  const sized = file?.width && file?.height ? { width: file.width, height: file.height } : {};
  return { url: src(e, 4), alt: clean(e.name), ...sized };
}

/** An emote's review state in a word or two; nothing for a state the reader needn't know. */
const STATE: Record<string, string> = { APPROVED: 'Approved', PENDING: 'Waiting for review', REJECTED: 'Rejected' };

type EmoteLike = Picture & {
  id: string;
  name: string;
  state: string;
  visibility?: string | null;
  channelCount?: number | null;
  tags?: readonly string[] | null;
  flags: { private: boolean; zeroWidth: boolean; wide?: boolean };
  owner?: { id?: string; displayName: string } | null;
  createdAt?: string | null;
};

/** A cyex.tv profile as an author line. */
const profileAuthor = (a: { id?: string; displayName: string } | null | undefined): MetaAuthor | undefined =>
  a?.id ? { name: clean(a.displayName), url: canonical(`/users/${encodeURIComponent(a.id)}`) } : undefined;

/**
 * `/emotes/<id>`: the emote itself, big and moving if it moves; its uploader as the linked author
 * line; then one line each for its kind, upload day, channels, review state and tags.
 */
export function emoteMeta(e: EmoteLike): Meta {
  const name = clean(e.name);
  const kind = [e.animated ? 'Animated emote' : 'Still emote', e.flags.zeroWidth && 'zero-width', e.flags.wide && 'wide'].filter(Boolean).join(', ');
  const tags = (e.tags ?? []).map(clean).filter(Boolean);
  const pic = picture(e);
  const hidden = e.state !== 'APPROVED' || e.flags.private || (e.visibility != null && e.visibility !== 'PUBLIC');
  return {
    title: name,
    description: lines([
      ['', kind],
      // The linked author line names the uploader; without one (no account id), this line does.
      ['Uploaded by', !e.owner?.id && e.owner && clean(e.owner.displayName)],
      ['Uploaded', e.createdAt && date(e.createdAt)],
      ['Channels', count(e.channelCount ?? 0)],
      ['Status', STATE[e.state]],
      ['Tags', tags.length > 0 && tags.join(', ')],
    ]),
    url: canonical(`/emotes/${encodeURIComponent(e.id)}`),
    images: pic ? [pic] : [siteImage()],
    card: 'summary_large_image',
    type: 'website',
    noindex: hidden,
    author: profileAuthor(e.owner),
  };
}

type SetLike = {
  id: string;
  name: string;
  visibility: string;
  capacity: number;
  slotsUsed: number;
  owner?: { id?: string; displayName: string } | null;
  emotes: { name: string; emote: Picture & { name: string } }[];
};

/** How many emotes a set's card shows: the first one leads, the rest follow for crawlers that take several. */
export const SET_IMAGES = 4;

/** `/sets/<id>`: its first emotes (in set order, moving ones moving), owner, how full it is. */
export function setMeta(s: SetLike): Meta {
  const name = clean(s.name);
  const used = Math.max(s.slotsUsed, s.emotes.length);
  const pics = s.emotes
    .map((m) => picture({ ...m.emote, name: m.name }))
    .filter((p): p is MetaImage => !!p)
    .slice(0, SET_IMAGES);
  const first = s.emotes.slice(0, 3).map((m) => clean(m.name));
  return {
    title: name,
    description: lines([
      ['', 'Emote set'],
      ['By', !s.owner?.id && s.owner && clean(s.owner.displayName)],
      ['Slots', `${count(used)} of ${count(s.capacity)} used`],
      ['Includes', first.length > 0 && `${first.join(', ')}${used > first.length ? ' and more' : ''}`],
    ]),
    url: canonical(`/sets/${encodeURIComponent(s.id)}`),
    images: pics.length ? pics : [siteImage()],
    card: pics.length ? 'summary' : 'summary_large_image',
    type: 'website',
    noindex: s.visibility !== 'LISTED',
    author: profileAuthor(s.owner),
  };
}

type ProfileLike = {
  account: { id: string; displayName: string; avatar?: string | null };
  identities: { platform: string; login: string }[];
  activeSets: unknown[];
};

const PLATFORM: Record<string, string> = { TWITCH: 'Twitch', KICK: 'Kick' };
const PLATFORM_URL: Record<string, string> = { TWITCH: 'https://www.twitch.tv/', KICK: 'https://kick.com/' };

/** Someone's channel on Twitch or Kick as an author line ("nora_byte on Twitch"). */
function channelAuthor(name: string, identity: { platform: string; login: string } | undefined): MetaAuthor | undefined {
  const base = identity && PLATFORM_URL[identity.platform];
  return base ? { name: `${name} on ${PLATFORM[identity.platform]}`, url: `${base}${encodeURIComponent(identity.login.toLowerCase())}` } : undefined;
}

type BadgeImage = { host: string; ready: boolean; files: { name: string; width: number; height: number }[] };
/** What a profile wears: its badge and paint, by name, and the badge's picture. */
export type ProfileLook = { badge: { name: string; image?: BadgeImage | null } | null; paint: { name: string } | null };

/** A badge's picture at its biggest (its original, else the top of the ladder), moving if it moves. */
function badgePicture(b: { name: string; image?: BadgeImage | null }): MetaImage | null {
  const img = b.image;
  if (!img?.ready || !img.host) return null;
  const top = badgeFiles(img.files.map((f) => f.name), false).at(-1);
  const file = badgeOriginal(img.files) ?? (top ? img.files.find((f) => f.name === top.name) : undefined);
  return file ? { url: `${img.host}/${file.name}`, alt: clean(b.name), width: file.width, height: file.height } : null;
}

/**
 * `/users/<id>`: avatar (else the badge they wear), name, their first channel as the linked
 * author line, then where they stream, the badge and paint they wear, emotes made and channels.
 */
export function profileMeta(p: ProfileLike, emotes: number, look: ProfileLook | null = null): Meta {
  const name = clean(p.account.displayName);
  const on = [...new Set(p.identities.map((i) => PLATFORM[i.platform]).filter(Boolean))];
  const avatar = p.account.avatar ? [{ url: p.account.avatar, alt: name }] : [];
  const badge = look?.badge ? badgePicture(look.badge) : null;
  const pics = avatar.length ? avatar : badge ? [badge] : [];
  return {
    title: name,
    description: lines([
      ['Streams on', on.length > 0 && on.join(' and ')],
      ['Badge', look?.badge && clean(badgeName(look.badge))],
      ['Paint', look?.paint && clean(look.paint.name)],
      ['Emotes made', count(emotes)],
      ['Channels using cyex.tv', count(p.activeSets.length)],
    ]),
    url: canonical(`/users/${encodeURIComponent(p.account.id)}`),
    images: pics.length ? pics : [siteImage()],
    card: pics.length ? 'summary' : 'summary_large_image',
    type: 'profile',
    noindex: false,
    author: channelAuthor(name, p.identities.find((i) => PLATFORM_URL[i.platform])),
  };
}

type ChannelLike = {
  platform: string;
  login: string;
  account: { displayName: string; avatar?: string | null };
};

/** `/channels/<platform>/<login>`: the streamer's avatar, their channel as the linked author line, the active set and its size. */
export function channelMeta(c: ChannelLike, set: { name: string; emotes: unknown[] } | null): Meta {
  const who = clean(c.account.displayName);
  const platform = PLATFORM[c.platform] ?? c.platform;
  const avatar = c.account.avatar ? [{ url: c.account.avatar, alt: who }] : [];
  return {
    title: `${who} on ${platform}`,
    description: set
      ? lines([
          ['Emote set', `“${clean(set.name)}”`],
          ['Emotes', count(set.emotes.length)],
        ])
      : `${who} hasn’t picked an emote set for their ${platform} chat yet.`,
    url: canonical(`/channels/${c.platform.toLowerCase()}/${encodeURIComponent(c.login.toLowerCase())}`),
    images: avatar.length ? avatar : [siteImage()],
    card: avatar.length ? 'summary' : 'summary_large_image',
    type: 'profile',
    noindex: false,
    author: channelAuthor(who, c),
  };
}
