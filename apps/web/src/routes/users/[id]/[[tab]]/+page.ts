import { withCard, profileCard } from '$lib/share-card';
import { error, redirect } from '@sveltejs/kit';
import { browser } from '$app/environment';
import { ApiError } from '$lib/api';
import { gqlRead } from '$lib/gql-read';
import type { Look } from '$lib/cosmetics/store.svelte';
import { legacyRedirect } from '$lib/ids';
import { missingMeta, profileMeta } from '$lib/meta';
import { canonicalProfile } from '$lib/profile/rows';
import { preloadFor } from '$lib/profile/sections/lazy.svelte';
import { ACCOUNT_COSMETICS, ACCOUNT_PROFILE, SEARCH_BY_OWNER } from '$lib/queries';
import { PUBLIC_RESTRICTION } from '$lib/queries/staff-messages';
import { DEFAULT_COLUMNS, MAX_COLUMNS, perPageFor, UPLOAD_ROWS, uploadColumns } from '$lib/components/browse/params';
import { readPage } from '$lib/components/pagination';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, url, untrack }) => {
  // Old ?s=<tab> addresses (and the removed Collection and Profile picture tabs) go to their path, and a
  // tab the profile doesn't have goes to the bare address. Read without tracking, so switching tabs
  // never loads the page again.
  const fixed = untrack(() => canonicalProfile(url));
  if (fixed) redirect(308, fixed);
  // The section the address asks for loads with the page, so it renders at once (server and browser).
  const tab = untrack(() => params.tab ?? null);
  const preload = preloadFor(tab, !browser);
  // The uploads page in the address renders at once; changing it later is the grid's own fetch.
  const uploadsPage = readPage(untrack(() => url.searchParams.get('page')));
  // UPLOAD_ROWS whole rows of the columns the grid makes. The first page doesn't know them yet (unless the grid measured before): it loads the
  // widest layout's worth and the grid cuts it to whole rows locally. Later pages start at a page size that can't be cut, so they
  // ask for what the grid measured before (else a typical width) and the grid asks again if it differs.
  const uploadsPerPage = perPageFor(uploadColumns.get() ?? (uploadsPage === 1 ? MAX_COLUMNS : DEFAULT_COLUMNS), UPLOAD_ROWS);
  let loaded;
  try {
    loaded = await Promise.all([
      gqlRead(SEARCH_BY_OWNER, { owner: params.id, page: uploadsPage, perPage: uploadsPerPage, sort: 'TOP' }, fetch),
      gqlRead(ACCOUNT_PROFILE, { accountId: params.id }, fetch),
      gqlRead(ACCOUNT_COSMETICS, { accountIds: [params.id] }, fetch),
      // Only a flag on the page: without it the profile still shows.
      gqlRead(PUBLIC_RESTRICTION, { accountId: params.id }, fetch).then((r) => r.publicRestriction ?? null).catch(() => null),
    ]);
  } catch (e) {
    const message = e instanceof ApiError ? e.message : 'Couldn’t load this page.';
    return { id: params.id, profile: null, creator: null, look: null, items: [], total: 0, uploadsPage, uploadsPerPage, restriction: null, error: message, meta: missingMeta(`/users/${encodeURIComponent(params.id)}`, 'cyex.tv') };
  }
  const [{ searchEmotes }, { accountProfile }, { accountCosmetics }, restriction] = loaded;
  await preload;
  // Restricted as a whole: a notice and nothing of the account, so no uploads, no link preview (`meta: null`,
  // which also keeps the id out of it); the page asks search engines to stay away.
  if (!accountProfile && restriction?.wholeAccount) {
    return { id: params.id, profile: null, creator: null, look: null, items: [], total: 0, uploadsPage, uploadsPerPage, restriction, error: null as string | null, meta: null };
  }
  // Unknown, deleted or blocked: the API has no profile, so there is no page (whatever emotes remain): a real 404.
  if (!accountProfile) error(404, 'Profile not found.');
  // An old link with the account's ULID goes to its snowflake address (the query stays; the browser keeps the #hash).
  const moved = legacyRedirect('users', params.id, accountProfile.account.id, `${tab ? `/${encodeURIComponent(tab)}` : ''}${untrack(() => url.search)}`);
  if (moved) redirect(308, moved);
  const shown = accountCosmetics.find((c) => c.accountId === params.id);
  const look: Look = { badge: shown?.badge ?? null, paint: shown?.paint ?? null, fontId: shown?.fontId ?? null, nameColor: shown?.nameColor ?? null };
  return {
    id: params.id,
    profile: accountProfile,
    creator: accountProfile.account,
    look,
    items: searchEmotes.items,
    total: searchEmotes.total,
    uploadsPage,
    uploadsPerPage,
    restriction,
    error: null as string | null,
    meta: withCard(profileMeta(accountProfile, searchEmotes.total, look), profileCard(accountProfile, searchEmotes.total, look)),
  };
};
