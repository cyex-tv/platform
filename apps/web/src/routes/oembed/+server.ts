// oEmbed for link previews: <Meta> links here with the page's author (lib/oembed.ts).
import { json } from '@sveltejs/kit';
import { siteUrl } from '$lib/api';
import { oembedBody } from '$lib/oembed';
import type { RequestHandler } from './$types';

export const GET: RequestHandler = ({ url }) =>
  json(oembedBody(url.searchParams, siteUrl()), { headers: { 'Cache-Control': 'public, max-age=3600' } });
