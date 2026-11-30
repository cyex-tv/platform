import { error } from '@sveltejs/kit';
import { ApiError, gql } from '$lib/api';
import { EVENT_PAGE } from '$lib/queries';
import { clean } from '$lib/format';
import { missingMeta, siteMeta } from '$lib/meta';
import { unreachableMessage } from '$lib/components/problem';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
  let found;
  try {
    found = (await gql(EVENT_PAGE, { slug: params.slug }, fetch)).event ?? null;
  } catch (e) {
    error(503, e instanceof ApiError ? e.message : unreachableMessage());
  }
  // The server asks without the session cookie, so a draft (staff only) answers as nothing to it;
  // the page asks again from the browser before it says the event isn't there.
  const path = `/events/${encodeURIComponent(params.slug)}`;
  const meta = found
    ? { ...siteMeta(path), title: clean(found.title), description: clean(found.description).slice(0, 200) || `${clean(found.title)}: an event on cyex.tv with an emote set to earn.` }
    : missingMeta(path, 'Event not found');
  return { slug: params.slug, event: found, meta };
};
