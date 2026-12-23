import { withCard, emoteCard } from '$lib/share-card';
import { error, redirect } from '@sveltejs/kit';
import { ApiError } from '$lib/api';
import { gqlRead } from '$lib/gql-read';
import { channelsUsing, moreBy, trendingOf } from '$lib/components/emote/data';
import { seasonalOf } from '$lib/components/emote/seasonal.svelte';
import type { PageEmote } from '$lib/components/emote/emote-page';
import { legacyRedirect } from '$lib/ids';
import { mergedPath } from '$lib/components/emote/merge';
import { EMOTE } from '$lib/queries';
import { emoteMeta, missingMeta } from '$lib/meta';
import { unreachableMessage } from '$lib/components/problem';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, url, parent }) => {
  let found: (PageEmote & { mergedInto?: string | null }) | null;
  try {
    found = (await gqlRead(EMOTE, { id: params.id }, fetch)).emote ?? null;
  } catch (e) {
    error(503, e instanceof ApiError ? e.message : unreachableMessage());
  }
  // The server asks without the session cookie, so private pending, rejected and taken-down emotes come
  // back as nothing to it. A visitor with a session gets the page asking again from the browser
  // before it says the emote isn't there; one without can't see more than the server did: a real 404.
  if (!found && !(await parent()).signedIn) error(404, 'Emote not found.');
  if (!found) return { id: params.id, emote: null, more: [], channels: null, trending: null, seasonal: null, meta: missingMeta(`/emotes/${encodeURIComponent(params.id)}`, 'Emote not found') };
  // A merged emote's address answers the emote it was merged into (ADR 0040): go there, query kept.
  if (found.mergedInto) redirect(301, mergedPath(found.mergedInto, url.search));
  // An old link with the emote's ULID goes to its snowflake address (the query stays; the browser keeps the #hash).
  const moved = legacyRedirect('emotes', params.id, found.id, url.search);
  if (moved) redirect(308, moved);
  const [more, channels, trending, seasonal] = await Promise.all([
    moreBy(found, fetch),
    channelsUsing(found, fetch),
    trendingOf(found, fetch),
    seasonalOf(found, fetch),
  ]);
  return { id: params.id, emote: found, more, channels, trending, seasonal, meta: withCard(emoteMeta(found), emoteCard(found)) };
};
