import { error } from '@sveltejs/kit';
import { ApiError } from '$lib/api';
import { gqlRead } from '$lib/gql-read';
import { EVENT_PAGE } from '$lib/queries';
import { clean } from '$lib/format';
import { missingMeta, siteMeta } from '$lib/meta';
import { unreachableMessage } from '$lib/components/problem';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, parent }) => {
  let found;
  try {
    found = (await gqlRead(EVENT_PAGE, { slug: params.slug }, fetch)).event ?? null;
  } catch (e) {
    error(503, e instanceof ApiError ? e.message : unreachableMessage());
  }
  // The server asks without the session cookie, so a draft (staff only) answers as nothing to it. A
  // visitor with a session gets the page asking again from the browser before it says the event
  // isn't there; one without can't see more than the server did: a real 404.
  if (!found && !(await parent()).signedIn) error(404, 'Event not found.');
  const path = `/events/${encodeURIComponent(params.slug)}`;
  const meta = found
    ? { ...siteMeta(path), title: clean(found.title), description: clean(found.description).slice(0, 200) || `${clean(found.title)}: an event on cyex.tv with an emote set to earn.` }
    : missingMeta(path, 'Event not found');
  return { slug: params.slug, event: found, meta };
};
