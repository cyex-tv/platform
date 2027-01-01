// Pure helpers for the emote page (src/routes/emotes/[id]): the back link, facts, chat lines,
// review copy.
import { CHATTERS } from '$lib/chatters';
import type { ChatEmote, ChatLine } from '$lib/components/ChatPreview.svelte';
import type { IconName } from '$lib/components/Icon.svelte';
import { isWide, type Picture } from '$lib/emote';
import { count } from '$lib/format';
import { visibilityOf } from '$lib/tool/visibility';
import type { EmoteFieldsFragment, EmoteState } from '$lib/gql/graphql';

export type PageEmote = EmoteFieldsFragment;

/** Another channel of the same person that has the emote in its active set. */
export type AlsoIn = Pick<EmoteChannel, 'platform' | 'login' | 'setId' | 'setName' | 'alias' | 'aliases'>;

/** Someone with the emote in their channel's active set: that channel, and their others in `also`. */
export type EmoteChannel = {
  platform: 'TWITCH' | 'KICK';
  /** The channel's account, whose paint its name is drawn in. */
  accountId: string;
  login: string;
  displayName: string;
  avatar?: string | null;
  /** The set holding the emote there, the emote's name in it, and when it was added. */
  setId?: string;
  setName?: string;
  alias?: string;
  /** Every name it has in that set, oldest first (one emote can be in a set under several names). */
  aliases?: string[];
  addedAt?: string;
  also?: AlsoIn[];
};

/** When a deleted emote was deleted, and by whom when the reader may know (staff only). */
export type Deletion = { at: string; restorableUntil?: string | null; by?: { id: string; displayName: string; avatar?: string | null } | null };

/** Whether a deleted emote can still be restored (7 days after its deletion; the API checks again). */
export const restorable = (d: Pick<Deletion, 'restorableUntil'>, now = Date.now()): boolean =>
  !!d.restorableUntil && Date.parse(d.restorableUntil) > now;

/**
 * The emote page's tab from the address (`?tab=activity`): one of `ids`, else the first (the
 * default, which has no `tab` in its address). An unknown or unavailable tab falls back to it.
 */
export function tabFrom<T extends string>(asked: string | null, ids: readonly T[]): T | undefined {
  return ids.find((id) => id === asked) ?? ids[0];
}

/** The address of a tab: the page's own with `?tab=` set, or without it for the default tab. */
export function tabUrl(url: URL, id: string, first: string | undefined): string {
  const u = new URL(url);
  if (id === first) u.searchParams.delete('tab');
  else u.searchParams.set('tab', id);
  return u.pathname + u.search + u.hash;
}

/** Whether the address names a tab it shouldn't (unknown, unavailable, or the default spelled out). */
export function tabUrlStale(asked: string | null, shown: string | undefined, first: string | undefined): boolean {
  return asked !== null && (asked !== shown || shown === first);
}

/** How many channels use the emote; null (the fact is hidden) when none do. */
export function channelCount(e: Pick<PageEmote, 'channelCount'>): number | null {
  return e.channelCount > 0 ? e.channelCount : null;
}

/** Where the back link goes: the browse view the reader came from, else all emotes. */
export function backTarget(from: URL | null | undefined, here: string): { href: string; label: string; back: boolean } {
  if (from && from.pathname !== here) {
    const p = from.pathname;
    const href = p + from.search;
    if (p === '/search') return { href, label: from.searchParams.get('q') ? 'Back to results' : 'Back to emotes', back: true };
    if (p.startsWith('/users/')) return { href, label: 'Back to creator', back: true };
    if (p.startsWith('/channels/')) return { href, label: 'Back to channel', back: true };
    if (p === '/') return { href, label: 'Back to home', back: true };
  }
  return { href: '/search', label: 'All emotes', back: false };
}

/** The file shown at each scale (moving one for animated emotes, WebP first), smallest first. */
export function scaleFiles(files: PageEmote['files']): PageEmote['files'] {
  const out: PageEmote['files'] = [];
  for (const s of [1, 2, 3, 4]) {
    const at = files.filter((f) => f.scale === s && !f.isStatic);
    const pick = at.find((f) => f.format === 'WEBP') ?? at[0];
    if (pick) out.push(pick);
  }
  return out;
}

/** The 256 px file (8x), which only an emote with a large enough original has; null without one. */
export function detailFile(files: PageEmote['files']): PageEmote['files'][number] | null {
  return files.find((f) => f.name === '8x.webp') ?? null;
}

/** One flag on the emote page's card: its icon, word, and what it means (the tooltip). */
export type Flag = { key: 'animated' | 'zero-width' | 'wide' | 'unlisted' | 'private'; label: string; icon: IconName; tip: string };

/**
 * The emote's flags, in reading order: how it moves, how it sits in chat, then who can find it
 * (ADR 0020: unlisted and private say so). A still, public, ordinary emote has none. There is no
 * NSFW flag: NSFW emotes aren't allowed.
 */
export function flagsOf(e: PageEmote): Flag[] {
  const out: Flag[] = [];
  if (e.animated) out.push({ key: 'animated', label: 'Animated', icon: 'play', tip: 'Moves in chat' });
  if (e.flags.zeroWidth) out.push({ key: 'zero-width', label: 'Zero-width', icon: 'layers', tip: 'Overlays the previous emote in chat' });
  if (e.flags.wide || isWide(e)) out.push({ key: 'wide', label: 'Wide', icon: 'wide', tip: 'At least 1,75 times as wide as tall' });
  const vis = visibilityOf(e);
  // One that is closed isn't "unlisted" to anybody: its status says what it is.
  const closed = e.state === 'REJECTED' || e.state === 'TAKEN_DOWN';
  if (vis === 'UNLISTED' && !closed) out.push({ key: 'unlisted', label: 'Unlisted', icon: 'link', tip: 'Not in search. Anyone with the link can open it and add it to their sets.' });
  else if (vis === 'PRIVATE') out.push({ key: 'private', label: 'Private', icon: 'shield', tip: 'Only for the creator’s channel. Nobody else can add it to sets.' });
  return out;
}

/** Channels on one page of the Channels tab. */
export const CHANNEL_PAGE = 24;

/** `1–24 of 26`: which rows a page shows, for the pager. Empty when there is nothing. */
export function rangeLabel(from: number, shown: number, total?: number | null): string {
  if (shown <= 0) return '';
  const span = `${count(from + 1)}–${count(from + shown)}`;
  return total != null ? `${span} of ${count(total)}` : span;
}

type SetEmote = Picture & { name: string; flags?: { zeroWidth: boolean } | null };
/** Emotes the chat preview can put beside (or under) this one: the global set. */
export type ChatPool = SetEmote[];

const chat = (e: SetEmote, name = e.name): ChatEmote => ({ ...e, name, zeroWidth: e.flags?.zeroWidth ?? false });

/** An ordinary emote from the global set to stand under a zero-width one (not wide, not zero-width). */
export function baseEmote<T extends SetEmote>(pool: T[], not: string): T | null {
  const fits = pool.filter((e) => e.name !== not && !e.flags?.zeroWidth);
  return fits.find((e) => !isWide(e)) ?? fits[0] ?? null;
}

/** Three made-up chat lines showing the emote, layered over a global emote when it's zero-width. */
export function chatLines(e: PageEmote, pool: SetEmote[]): ChatLine[] {
  const me = chat(e);
  const base = baseEmote(pool, e.name);
  const other = baseEmote(
    pool.filter((x) => x !== base),
    e.name,
  );
  const lines: ChatLine[] = [];
  if (other) lines.push({ user: CHATTERS[1], parts: [{ text: 'that ending ' }, { emote: chat(other) }] });
  if (e.flags.zeroWidth && base) {
    lines.push({ user: CHATTERS[0], parts: [{ text: 'perfect ' }, { emote: chat(base) }, { text: ' ' }, { emote: me }] });
    lines.push({ user: CHATTERS[2], parts: [{ emote: chat(base) }, { text: ' ' }, { emote: me }] });
  } else {
    lines.push({ user: CHATTERS[0], parts: [{ text: 'perfect ' }, { emote: me }] });
    lines.push({ user: CHATTERS[2], parts: [{ emote: me }, { text: ' ' }, { emote: me }] });
  }
  return lines;
}

/** What the chat preview says until the reader changes it. */
export const chatDefault = (name: string) => `run it back ${name}`;

/** What the review status says, in plain words. */
export function trust(state: EmoteState, processingFailed = false): { status: string; line: string; tone: 'ok' | 'wait' | 'off' } {
  // An upload that couldn't be processed never reaches review: it says failed, not waiting.
  if (processingFailed && state === 'PENDING') {
    return { status: 'Failed', tone: 'off', line: 'This file couldn’t be processed, so it wasn’t sent for review. Delete it and try uploading again.' };
  }
  switch (state) {
    case 'APPROVED':
      return {
        status: 'Approved',
        tone: 'ok',
        line: 'Approved by a moderator. If it breaks the guidelines, report it for another review.',
      };
    case 'PENDING':
      return {
        status: 'Waiting for review',
        tone: 'wait',
        line: 'A moderator reviews every emote before it appears in search. Until then, anyone with the link can use it, unless it’s private.',
      };
    case 'REJECTED':
      return {
        status: 'Not approved',
        tone: 'off',
        line: 'This emote wasn’t approved, so it isn’t public and can’t be added to sets. Check your notifications for details.',
      };
    case 'TAKEN_DOWN':
      return {
        status: 'Taken down',
        tone: 'off',
        line: 'A moderator took this emote down. It no longer appears in search, sets, or chat.',
      };
  }
}

/** Whether anyone with the link may see it and add it to a channel set (ADR 0092). As the API's `EmoteState::open`. */
export function openToAll(e: Pick<PageEmote, 'state' | 'flags'>): boolean {
  return e.state === 'APPROVED' || (e.state === 'PENDING' && !e.flags.private);
}

/** Whether to offer Report: approved and pending emotes, and not your own (you can't report what you made). */
export function canReport(e: Pick<PageEmote, 'state' | 'owner'>, meId: string | null | undefined): boolean {
  return (e.state === 'APPROVED' || e.state === 'PENDING') && !(meId && e.owner?.id === meId);
}
