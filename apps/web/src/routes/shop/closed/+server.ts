import { json } from '@sveltejs/kit';
import { BANNER_COOKIE, readBannerCookie } from '$lib/shop/status';
import type { RequestHandler } from './$types';

// Which shop banner this device closed (a cookie, ADR 0076). An address of its own, not a server load of
// the page: that one has to answer before the page may ask the API, on every click to the shop. The cookie
// is for /shop only, and a script can't read it on a page that was first opened elsewhere.
export const GET: RequestHandler = ({ cookies }) =>
  json(readBannerCookie(cookies.get(BANNER_COOKIE)), { headers: { 'cache-control': 'private, no-store' } });
