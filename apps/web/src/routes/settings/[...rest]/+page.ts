// /settings and /settings/<tab>: the short, account-free addresses of Settings (/me/settings/<tab>),
// to link to from anywhere (owner rule 2026/12/22). The query is kept; the browser keeps the #hash.
import { redirect } from '@sveltejs/kit';
import { settingsAlias } from '$lib/account/settings';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params, url }) => redirect(308, `${settingsAlias(params.rest)}${url.search}`);
