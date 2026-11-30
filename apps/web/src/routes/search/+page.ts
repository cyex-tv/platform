import { redirect } from '@sveltejs/kit';
import { browser } from '$app/environment';
import { ApiError, gql } from '$lib/api';
import { apiVars, parse, toSearch } from '$lib/components/browse/params';
import { SEARCH } from '$lib/queries';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
  const view = parse(url.searchParams);
  // The Users tab is gone (people are found from the header search): its old links open the emote search.
  if (url.searchParams.has('tab')) redirect(308, `/search${toSearch(view)}`);
  // Deleted emotes are for signed-in staff, and the server asks without the session cookie: the
  // browser asks instead (the page reloads its data once it is there).
  if (view.deleted && !browser) return { view, total: 0, items: [], error: null, late: true };
  try {
    // One numbered page (?page=, 100 emotes): the page and its total come from the API.
    const r = (await gql(SEARCH, apiVars(view, view.page), fetch)).searchEmotes;
    return { view, total: r.total, items: r.items, error: null, late: false };
  } catch (e) {
    const error = e instanceof ApiError ? e.message : 'Search isn’t available right now.';
    return { view, total: 0, items: [], error, late: false };
  }
};
