import { socketClient, socketExample, socketFrames, socketTopics, socketUrl } from '$lib/docs/events';
import { guides } from '$lib/docs/guides';
import { baseUrl } from '$lib/docs/rest';
import { navGroups, pageFacts, restBodies } from '$lib/docs/lazy.server';
import type { PageServerLoad } from './$types';

// Built once, at build time, from openapi/openapi.json and schema/schema.graphql. The page is
// static: it makes no request to the API. It carries the guides, the REST endpoints, the event
// socket and the index; each GraphQL group is its own prerendered JSON (groups/[id].json), drawn
// on the client as the reader nears it.
export const prerender = true;

export const load: PageServerLoad = () => ({
  footer: 'slim' as const, // the root layout shows the one-line footer here, so the scroll ends at the last section
  skipTo: 'api-contents', // the second skip link: past the index, to the guides and reference
  base: baseUrl,
  guides,
  socket: { client: socketClient, example: socketExample, frames: socketFrames, topics: socketTopics, url: socketUrl },
  nav: navGroups(),
  rest: restBodies(),
  ...pageFacts(),
});
