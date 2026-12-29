// What a reviewer had on screen of an upload when they decided. The API refuses a verdict on one that changed since.
import type { SeenEmote } from '$lib/gql/graphql';

/** An upload's name and tags as they were shown; `tags` null where the page doesn't have them. */
export type Seen = { id: string; name: string; tags: readonly string[] | null };

export const seenOf = (e: { id: string; name: string; tags?: readonly string[] | null }): Seen => ({ id: e.id, name: e.name, tags: e.tags ? [...e.tags] : null });

/** What was seen, as `seen` on the calls for many takes it. */
export const seenInput = (s: Seen): SeenEmote => ({ id: s.id, name: s.name, ...(s.tags && { tags: [...s.tags] }) });

/** The same for the calls for one, which name the emote themselves. */
export const seenArgs = (s: Seen): { seenName: string; seenTags?: string[] } => ({ seenName: s.name, ...(s.tags && { seenTags: [...s.tags] }) });
