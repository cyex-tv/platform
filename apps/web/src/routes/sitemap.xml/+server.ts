// The public pages a search engine should know, named by static/robots.txt. Emotes, sets and
// profiles are found through the links on these; pages for the signed-in only stay out.
import { siteUrl } from '$lib/api';
import { ARTICLES } from '$lib/help/articles';
import type { RequestHandler } from './$types';

export const _PAGES = ['/', '/search', '/shop', '/changelog', '/developers', '/help', '/guidelines', '/terms', '/privacy', '/takedowns'];

export const GET: RequestHandler = () => {
  const urls = [..._PAGES, ...ARTICLES.map((a) => `/help/${a.id}`)].map((path) => `  <url><loc>${siteUrl()}${path}</loc></url>`).join('\n');
  return new Response(`<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`, {
    headers: { 'Content-Type': 'application/xml; charset=utf-8', 'Cache-Control': 'public, max-age=86400' },
  });
};
