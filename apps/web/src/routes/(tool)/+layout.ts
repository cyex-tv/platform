// The signed-in pages are rendered by the server too, but only their shell: the header, the rail
// and a skeleton of the content area. Nothing personal is drawn on the server: the session cookie
// belongs to the API's domain, so the server can't see who you are, and the layout shows the
// skeleton until the browser has asked the API. The real content then replaces the skeleton.
// Rendered at request time, never at build time (a prerendered page would need its own
// Cloudflare rule; see prerender-doc.test.ts).
export const prerender = false;
