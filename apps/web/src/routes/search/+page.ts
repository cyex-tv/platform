import { redirect } from '@sveltejs/kit';
import { browser } from '$app/environment';
import { ApiError } from '$lib/api';
import { gqlRead } from '$lib/gql-read';
import { pageCount } from '$lib/components/pagination';
import { apiVars, DEFAULT_COLUMNS, estimateColumns, gridColumns, parse, perPageFor, readCols, toSearch } from '$lib/components/browse/params';
import { SEARCH } from '$lib/queries';
import type { PageLoad } from './$types';

/** Whether this browser has run the load yet: the first run is the hydration of a server-rendered page. */
let ran = false;

/**
 * The columns this load sizes the page for, so a page is ROWS whole rows of what the grid renders. In order: what the grid
 * measured; what this device remembered (a cookie the server reads too, so both sides ask the same page and hydrating
 * costs no second request); on hydration without one, the server's own guess (the page is cut to the measured columns
 * locally); else a guess from the layout width.
 */
function columnsHint(remembered: number | null): number {
  const measured = gridColumns.get();
  if (measured != null) return measured;
  if (!browser) return remembered ?? DEFAULT_COLUMNS;
  const saved = readCols(document.cookie) ?? remembered;
  if (saved != null) return saved;
  const hydrating = !ran && !!document.querySelector('.ws');
  if (hydrating) return DEFAULT_COLUMNS;
  const root = document.documentElement;
  return estimateColumns(root.clientWidth, { signed: 'signed' in root.dataset, trayShut: root.dataset.tray === 'shut' });
}

export const load: PageLoad = async ({ fetch, url, parent, depends }) => {
  // A resize across a breakpoint asks the page again at the new size: `invalidate('app:search')`, without the root load.
  depends('app:search');
  const view = parse(url.searchParams);
  const { searchColumns } = await parent();
  const perPage = perPageFor(columnsHint(searchColumns ?? null));
  ran = true;
  // The Users tab is gone (people are found from the header search): its old links open the emote search.
  if (url.searchParams.has('tab')) redirect(308, `/search${toSearch(view)}`);
  // Deleted emotes are for signed-in staff, and the server asks without the session cookie: the
  // browser asks instead (the page reloads its data once it is there).
  if (view.deleted && !browser) return { view, perPage, total: 0, items: [], error: null, late: true };
  const ask = async () => (await gqlRead(SEARCH, apiVars(view, view.page, perPage), fetch)).searchEmotes;
  let r: Awaited<ReturnType<typeof ask>>;
  try {
    // One numbered page (?page=, perPage emotes): the page and its total come from the API.
    r = await ask();
  } catch (e) {
    const error = e instanceof ApiError ? e.message : 'Search isn’t available right now.';
    return { view, perPage, total: 0, items: [], error, late: false };
  }
  // A page past the last one (an old link, a wider window): the last page, in the address too (a replace, so Back skips this one).
  const last = pageCount(r.total, perPage);
  if (r.total > 0 && view.page > last) redirect(307, `/search${toSearch({ ...view, page: last })}`);
  return { view, perPage, total: r.total, items: r.items, error: null, late: false };
};
