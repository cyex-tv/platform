// What our own pages call a badge (ADR 0109). A badge's name starts with "cyex.tv" so chat clients say
// where it is from; here that goes without saying. Staff can give a badge a name for the website
// (`badgeSiteNames`), else its own name shows without the "cyex.tv". Chat previews keep the badge's
// real name and tooltip: they show what chat shows.
//   - store.svelte.ts asks for them: once per visit from the root layout, and again with the catalog.
//   - Until it is there, and when it fails, the shortened name shows.
let names = $state.raw<ReadonlyMap<string, string>>(new Map());

/** Puts in the names staff gave (loadSiteNames in store.svelte.ts). */
export const setSiteNames = (given: readonly { badgeId: string; siteName: string }[]) => {
  names = new Map(given.map((n) => [n.badgeId, n.siteName]));
};

/** The name staff gave a badge for the website, or null. */
export const givenSiteName = (id: string): string | null => names.get(id) ?? null;

/** A badge's name without the "cyex.tv" in front. */
export const shortBadgeName = (name: string): string => name.replace(/^\s*cyex\.tv\s+(?=\S)/i, '');

/** What our pages call a badge. */
export const badgeName = (b: { id?: string | null; name: string }): string => (b.id ? names.get(b.id) : undefined) ?? shortBadgeName(b.name);

/** The same for a list of badges and paints: a paint keeps its name. */
export const cosmeticName = (c: { name: string; badge?: { id: string; name: string } | null }): string => (c.badge ? badgeName(c.badge) : c.name);

/** Whether a search finds a badge: by what our pages call it, or by its real name. */
export const badgeMatches = (b: { id: string; name: string }, q: string): boolean => {
  const find = q.trim().toLowerCase();
  return !find || badgeName(b).toLowerCase().includes(find) || b.name.toLowerCase().includes(find);
};
