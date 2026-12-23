// /download: there is no download page (owner, 2026/12/23). Old links land on the front page, at the extension or cyex deck.
import { redirect } from '@sveltejs/kit';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = ({ url }) => redirect(308, url.searchParams.get('target') === 'deck' ? '/#deck' : '/#extension');
