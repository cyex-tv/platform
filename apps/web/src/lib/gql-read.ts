// The page loaders' reads. A read that is the same for everyone goes as a cacheable GET with its
// persisted-query hash (gqlPublic, ADR 0035): always on the server, which never has the visitor's
// cookie, and in the browser until it knows someone is signed in, whose own view (a private set,
// a pending emote) only the POST with the cookie can answer. Matching the server's GET also lets
// the browser reuse the answer the page arrived with instead of asking again.
import { browser } from '$app/environment';
import { gql, gqlPublic } from '$lib/api';
import { session } from '$lib/tool/session.svelte';

export const gqlRead: typeof gql = (doc, variables, fetcher) =>
  browser && session.me ? gql(doc, variables, fetcher) : gqlPublic(doc, variables, fetcher);
