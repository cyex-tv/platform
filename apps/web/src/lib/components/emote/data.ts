// What the emote page asks for besides the emote itself. Both are best-effort: a failure hides
// the part that needed them instead of failing the page.
import { gqlRead } from '$lib/gql-read';
import { EMOTE_CHANNEL_USES, EMOTE_TRENDING, SEARCH_BY_OWNER } from '$lib/queries';
import { CHANNEL_PAGE, type EmoteChannel, type PageEmote } from './emote-page';

/** Up to 12 more listed emotes by the same creator, this one left out (their profile has the unlisted ones, ADR 0092). */
export async function moreBy(e: PageEmote, fetcher: typeof fetch = fetch): Promise<PageEmote[]> {
  if (!e.owner || e.state !== 'APPROVED') return [];
  try {
    const found = (await gqlRead(SEARCH_BY_OWNER, { owner: e.owner.id, perPage: 13 }, fetcher)).searchEmotes;
    return found.items.filter((x) => x.id !== e.id && x.visibility === 'PUBLIC' && x.owner?.id === e.owner?.id).slice(0, 12);
  } catch {
    return [];
  }
}

/** Where the emote stands among the trending ones of the last 7 days (top 100), or null. */
export async function trendingOf(e: PageEmote, fetcher: typeof fetch = fetch): Promise<{ rank: number; channels: number } | null> {
  if (e.state !== 'APPROVED' || e.flags.private) return null;
  try {
    const t = (await gqlRead(EMOTE_TRENDING, { id: e.id, window: 'WEEK' }, fetcher)).emoteTrending;
    return t ? { rank: t.rank, channels: t.channels } : null;
  } catch {
    return null;
  }
}

/** One page of the people whose channels show the emote, newest first, each once, with the set and when it was added; one more than a page when there is a next one. Throws when the API can't be reached. */
export async function channelPage(id: string, offset: number, fetcher: typeof fetch = fetch): Promise<EmoteChannel[]> {
  const list = (await gqlRead(EMOTE_CHANNEL_USES, { id, limit: CHANNEL_PAGE + 1, offset }, fetcher)).emoteChannelUses;
  return list.map((u) => ({
    platform: u.channel.platform as EmoteChannel['platform'], // a channel is Twitch or Kick, never Discord
    login: u.channel.login,
    accountId: u.channel.account.id,
    displayName: u.channel.account.displayName,
    avatar: u.channel.account.avatar,
    setId: u.setId,
    setName: u.setName,
    alias: u.alias,
    aliases: u.aliases ?? [],
    addedAt: u.addedAt,
    also: u.others.map((o) => ({
      platform: o.channel.platform as EmoteChannel['platform'],
      login: o.channel.login,
      setId: o.setId,
      setName: o.setName,
      alias: o.alias,
      aliases: o.aliases ?? [],
    })),
  }));
}

/**
 * The first page of channels with the emote in their active set: empty when none can (not
 * approved, private, deleted, or in no channel), null when it didn't load (the tab asks again).
 */
export async function channelsUsing(e: PageEmote, fetcher: typeof fetch = fetch): Promise<EmoteChannel[] | null> {
  if (e.state !== 'APPROVED' || e.flags.private || e.deleted || e.channelCount <= 0) return [];
  try {
    return await channelPage(e.id, 0, fetcher);
  } catch {
    return null;
  }
}
