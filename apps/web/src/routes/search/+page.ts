import { redirect } from '@sveltejs/kit';
import { browser } from '$app/environment';
import { ApiError, gql } from '$lib/api';
import { apiVars, estimateColumns, gridColumns, parse, perPageFor, toSearch } from '$lib/components/browse/params';
import { SEARCH } from '$lib/queries';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
  const view = parse(url.searchParams);
  // ROWS whole rows of what the grid renders: its measured columns, else a guess from the window (the server has none).
  const perPage = perPageFor(gridColumns.get() ?? estimateColumns(browser ? window.innerWidth : undefined));
  // The Users tab is gone (people are found from the header search): its old links open the emote search.
  if (url.searchParams.has('tab')) redirect(308, `/search${toSearch(view)}`);
  // Deleted emotes are for signed-in staff, and the server asks without the session cookie: the
  // browser asks instead (the page reloads its data once it is there).
  if (view.deleted && !browser) return { view, perPage, total: 0, items: [], error: null, late: true };
  try {
    // One numbered page (?page=, perPage emotes): the page and its total come from the API.
    const r = (await gql(SEARCH, apiVars(view, view.page, perPage), fetch)).searchEmotes;
    return { view, perPage, total: r.total, items: r.items, error: null, late: false };
  } catch (e) {
    const error = e instanceof ApiError ? e.message : 'Search isn’t available right now.';
    return { view, perPage, total: 0, items: [], error, late: false };
  }
};
