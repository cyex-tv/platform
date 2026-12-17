import { BANNER_COOKIE, readBannerCookie } from '$lib/shop/status';
import type { PageServerLoad } from './$types';

// Which shop banner this device closed (a cookie, ADR 0076), so a closed banner is never drawn.
export const load: PageServerLoad = ({ cookies }) => ({ bannerClosed: readBannerCookie(cookies.get(BANNER_COOKIE)) });
