// "Random emote" on the browse page: the API has no random field, so it asks for the catalog's total
// (one emote), then for one random page of 100 and takes a random emote from it. Public emotes only:
// the search never lists private, unlisted or deleted ones without being asked. Pages past
// the API's deepest (MAX_PAGE) are not reachable, so a very large catalog is sampled from its top 100,000.
export const RANDOM_PAGE_SIZE = 100;
export const RANDOM_MAX_PAGE = 1000;

type Ask = (page: number, perPage: number) => Promise<{ total: number; items: { id: string }[] }>;

/** A random public emote's id, or null when there are none. `rnd` is Math.random, replaceable in tests. */
export async function randomEmoteId(ask: Ask, rnd: () => number = Math.random): Promise<string | null> {
  const { total } = await ask(1, 1);
  if (total < 1) return null;
  const pages = Math.min(RANDOM_MAX_PAGE, Math.ceil(total / RANDOM_PAGE_SIZE));
  const page = 1 + Math.floor(rnd() * pages);
  const { items } = await ask(page, RANDOM_PAGE_SIZE);
  if (!items.length) return null;
  return items[Math.floor(rnd() * items.length)].id;
}
