// Which cyex deck installer is the newest. The server asks GitHub, at most once an hour for everyone,
// so a visitor's browser never contacts GitHub to see the front page. While GitHub doesn't answer the
// last known release stays.
import { API, PINNED, newer, pick, type DeckRelease } from '$lib/home/deck-release';

const HOUR = 60 * 60 * 1000;
/** After GitHub failed to answer: ask again sooner, but not on every request. */
const SOON = 5 * 60 * 1000;

type Fetch = typeof fetch;

async function ask(get: Fetch): Promise<DeckRelease | null> {
  try {
    const res = await get(API, { headers: { Accept: 'application/vnd.github+json' }, signal: AbortSignal.timeout(5000) });
    return res.ok ? pick(await res.json()) : null;
  } catch {
    return null;
  }
}

/** One keeper per server: `get()` answers from memory and asks GitHub when that is old. */
export function deckRelease(get: Fetch = fetch, now: () => number = Date.now) {
  let known: DeckRelease = { ...PINNED };
  let until = 0;
  let asking: Promise<void> | null = null;
  return async (): Promise<DeckRelease> => {
    if (now() >= until) {
      asking ??= ask(get)
        .then((got) => {
          if (got && !newer(known.version, got.version)) known = got;
          until = now() + (got ? HOUR : SOON);
        })
        .finally(() => (asking = null));
      await asking;
    }
    return known;
  };
}
