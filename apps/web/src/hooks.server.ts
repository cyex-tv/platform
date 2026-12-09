import type { Handle, HandleServerError } from '@sveltejs/kit';

/** Headers set on every response unless a route already set them. */
const HEADERS: Record<string, string> = {
  'X-Frame-Options': 'DENY',
  'Content-Security-Policy': "frame-ancestors 'none'",
  'X-Content-Type-Options': 'nosniff',
  'Referrer-Policy': 'strict-origin-when-cross-origin',
  'Permissions-Policy': 'camera=(), microphone=(), geolocation=()',
};

export const handle: Handle = async ({ event, resolve }) => {
  const response = await resolve(event);
  for (const [name, value] of Object.entries(HEADERS)) {
    if (!response.headers.has(name)) response.headers.set(name, value);
  }
  // Rendered pages may carry the visitor's data: shared caches must not keep them. Only HTML
  // that the server renders goes through here (prerendered files and assets are served before
  // this hook), and a route's own Cache-Control wins.
  if ((response.headers.get('content-type') ?? '').startsWith('text/html') && !response.headers.has('Cache-Control')) {
    response.headers.set('Cache-Control', 'private, no-store');
  }
  // SvelteKit also lists every script and stylesheet of the page in a `Link` header. The <head>
  // holds the same preloads, and on big pages (profiles) the header pushed the response headers
  // past what link-preview crawlers read (Discord showed no card), so it goes.
  response.headers.delete('link');
  if (event.url.protocol === 'https:' && !response.headers.has('Strict-Transport-Security')) {
    response.headers.set('Strict-Transport-Security', 'max-age=31536000');
  }
  return response;
};

/** An error nobody expected: the log has the details under a short id the visitor also sees, so a
 *  report can quote it. A request error (404, 405, 413) keeps the framework's own message and isn't logged. */
export const handleError: HandleServerError = ({ error, event, status, message }) => {
  if (status < 500) return { message };
  const id = crypto.randomUUID().slice(0, 8);
  console.error(`[${id}] ${event.route?.id ?? event.url.pathname} ${status}`, error);
  return { message: `Internal Error (${id})` };
};
