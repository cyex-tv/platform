import { redirect } from '@sveltejs/kit';
import { browser } from '$app/environment';
import { ApiError, gql } from '$lib/api';
import type { Look } from '$lib/cosmetics/store.svelte';
import { legacyRedirect } from '$lib/ids';
import { missingMeta, profileMeta } from '$lib/meta';
import { preloadFor } from '$lib/profile/sections/lazy.svelte';
import { ACCOUNT_COSMETICS, ACCOUNT_PROFILE, SEARCH_BY_OWNER } from '$lib/queries';
import { DEFAULT_COLUMNS, MAX_COLUMNS, perPageFor, UPLOAD_ROWS, uploadColumns } from '$lib/components/browse/params';
import { readPage } from '$lib/components/pagination';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, url, untrack }) => {
  // The Collection tab is gone: its old links open Cosmetics. Read without tracking, so switching
  // tabs (?s=) never loads the page again.
  if (untrack(() => url.searchParams.get('s')) === 'collection') {
    redirect(308, `/users/${encodeURIComponent(params.id)}?s=cosmetics`);
  }
  // Profile picture moved to Settings (owner rule 2026/12/04): its old tab opens that page.
  if (untrack(() => url.searchParams.get('s')) === 'avatar') redirect(308, '/me/settings/picture');
  // The section the address asks for loads with the page, so it renders at once (server and browser).
  const preload = preloadFor(untrack(() => url.searchParams.get('s')), !browser);
  // The uploads page in the address renders at once; changing it later is the grid's own fetch.
  const uploadsPage = readPage(untrack(() => url.searchParams.get('page')));
  // UPLOAD_ROWS whole rows of the columns the grid makes. The first page doesn't know them yet (unless the grid measured before): it loads the
  // widest layout's worth and the grid cuts it to whole rows locally. Later pages start at a page size that can't be cut, so they
  // ask for what the grid measured before (else a typical width) and the grid asks again if it differs.
  const uploadsPerPage = perPageFor(uploadColumns.get() ?? (uploadsPage === 1 ? MAX_COLUMNS : DEFAULT_COLUMNS), UPLOAD_ROWS);
  let loaded;
  try {
    loaded = await Promise.all([
      gql(SEARCH_BY_OWNER, { owner: params.id, page: uploadsPage, perPage: uploadsPerPage, sort: 'TOP' }, fetch),
      gql(ACCOUNT_PROFILE, { accountId: params.id }, fetch),
      gql(ACCOUNT_COSMETICS, { accountIds: [params.id] }, fetch),
    ]);
  } catch (e) {
    const message = e instanceof ApiError ? e.message : 'Couldn’t load this page.';
    return { id: params.id, profile: null, creator: null, look: null, items: [], total: 0, uploadsPage, uploadsPerPage, error: message, meta: missingMeta(`/users/${encodeURIComponent(params.id)}`, 'cyex.tv') };
  }
  const [{ searchEmotes }, { accountProfile }, { accountCosmetics }] = loaded;
  await preload;
  // An old link with the account's ULID goes to its snowflake address (the query stays; the browser keeps the #hash).
  const moved = legacyRedirect('users', params.id, accountProfile?.account.id, untrack(() => url.search));
  if (moved) redirect(308, moved);
  // Unknown, deleted or blocked: the API has no profile, so there is no page (whatever emotes remain).
  const shown = accountCosmetics.find((c) => c.accountId === params.id);
  const look: Look = { badge: shown?.badge ?? null, paint: shown?.paint ?? null, nameColor: shown?.nameColor ?? null };
  return {
    id: params.id,
    profile: accountProfile ?? null,
    creator: accountProfile?.account ?? null,
    look,
    items: searchEmotes.items,
    total: searchEmotes.total,
    uploadsPage,
    uploadsPerPage,
    error: null as string | null,
    meta: accountProfile ? profileMeta(accountProfile, searchEmotes.total) : missingMeta(`/users/${encodeURIComponent(params.id)}`, 'Profile not found'),
  };
};
