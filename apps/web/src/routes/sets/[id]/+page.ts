import { error, redirect } from '@sveltejs/kit';
import { ApiError } from '$lib/api';
import { gqlRead } from '$lib/gql-read';
import { legacyRedirect } from '$lib/ids';
import { PUBLIC_SET } from '$lib/queries';
import { publicSet } from '$lib/sets/whole';
import { missingMeta, setMeta } from '$lib/meta';
import { unreachableMessage } from '$lib/components/problem';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, url, parent }) => {
  let found;
  try {
    // A very big set comes without its emotes: the page reads them in the browser.
    found = (await gqlRead(PUBLIC_SET, publicSet(params.id), fetch)).set ?? null;
  } catch (e) {
    error(503, e instanceof ApiError ? e.message : unreachableMessage());
  }
  // An old link with the set's ULID goes to its snowflake address (the query stays; the browser keeps the #hash).
  const moved = legacyRedirect('sets', params.id, found?.id, url.search);
  if (moved) redirect(308, moved);
  // The server asks without the session cookie, so a private set answers as nothing to it. A visitor
  // with a session gets the page asking again from the browser before it says the set isn't there;
  // one without can't see more than the server did: a real 404.
  if (!found && !(await parent()).signedIn) error(404, 'Set not found.');
  const meta = found ? setMeta(found) : missingMeta(`/sets/${encodeURIComponent(params.id)}`, 'Set not found');
  return { id: params.id, set: found, meta };
};
