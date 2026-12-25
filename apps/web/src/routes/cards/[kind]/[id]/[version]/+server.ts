import type { RequestHandler } from './$types';
import { isSnowflake } from '$lib/ids';
import { cardCache } from '$lib/server/card-cache';
import { loadCard } from '$lib/server/card-render';
import { visitorOf } from '$lib/server/visitor';

const cached = cardCache();
const missing = () => new Response(null, { status: 404, headers: { 'Cache-Control': 'no-store' } });
const fallback = () => new Response(null, { status: 302, headers: { Location: '/og.png', 'Cache-Control': 'no-store' } });

export const GET: RequestHandler = async ({ params: { kind, id, version }, request, url, getClientAddress }) => {
  if ((kind !== 'profile' && kind !== 'emote') || !isSnowflake(id) ||
      !/^v1-[a-z0-9]{1,7}\.(gif|png)$/.test(version) || url.search) return missing();
  try {
    const visitor = visitorOf(request.headers, getClientAddress);
    const job = cached(kind + '/' + id, version, visitor, previous => loadCard(kind, id, visitor, previous));
    if (!job) return fallback();
    const { value, created, ttl } = await job;
    if (!value) return missing();
    const seconds = Math.max(0, Math.floor((created + ttl - Date.now()) / 1000));
    const headers = {
      'Content-Type': value.image[0] === 71 ? 'image/gif' : 'image/png',
      'Cache-Control': value.revision === version ? 'public, max-age=' + Math.min(60, seconds) + ', s-maxage=' + seconds : 'no-store',
      ETag: value.etag,
    };
    if (request.headers.get('if-none-match') === value.etag) return new Response(null, { status: 304, headers });
    return new Response(value.image as BodyInit, { headers });
  } catch {
    return fallback();
  }
};
