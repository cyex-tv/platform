import { redirect } from '@sveltejs/kit';
import { browser } from '$app/environment';
import { ApiError, gql } from '$lib/api';
import { apiVars, PER_PAGE, parse, toSearch } from '$lib/components/browse/params';
import { SEARCH } from '$lib/queries';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
  const view = parse(url.searchParams);
  // The Users tab is gone (people are found from the header search): its old links open the emote search.
  if (url.searchParams.has('tab')) redirect(308, `/search${toSearch(view)}`);
  // Deleted emotes are for signed-in staff, and the server asks without the session cookie: the
  // browser asks instead (the page reloads its data once it is there).
  if (view.deleted && !browser) return { view, total: 0, items: [], pages: 1, next: null as string | null, error: null, late: true };
  const ask = (page: number) =>
    gql(SEARCH, apiVars(view, page), fetch).then((r) => r.searchEmotes);
  try {
    // A shared link with n=3 renders three pages at once, so the view matches.
    const first = await ask(1);
    const rest = Math.min(view.pages, Math.ceil(first.total / PER_PAGE)) - 1;
    const more = await Promise.all(Array.from({ length: Math.max(0, rest) }, (_, i) => ask(i + 2)));
    const items = [first, ...more].flatMap((r) => r.items);
    // Load more goes on from the last page read by its cursor (ADR 0030).
    const next = [first, ...more].at(-1)?.next ?? null;
    return { view, total: first.total, items, pages: 1 + more.length, next, error: null, late: false };
  } catch (e) {
    const error = e instanceof ApiError ? e.message : 'Search isn’t available right now.';
    return { view, total: 0, items: [], pages: 1, next: null as string | null, error, late: false };
  }
};
