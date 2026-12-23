// Which version of the extension each store has live. The server asks, at most once an hour for
// everyone, so a visitor's browser never contacts Google or Mozilla to see the front page. A store
// that doesn't answer keeps its last known version.
import { PINNED, isVersion, versionsFrom, type StoreKey, type Versions } from '$lib/home/stores';

const HOUR = 60 * 60 * 1000;
/** After a store failed to answer: ask again sooner, but not on every request. */
const SOON = 5 * 60 * 1000;

// What a browser asks to see whether an installed extension is up to date: the Chrome Web Store has no other public answer.
const CHROME = 'https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion=140.0&acceptformat=crx3&x=id%3Deaolhlilodknkmbjjfhnmbfhigbnamen%26uc';
const FIREFOX = 'https://addons.mozilla.org/api/v5/addons/addon/cyex-tv/';

export function chromeVersion(xml: string): string | null {
  const v = /<updatecheck\b[^>]*\sversion="([^"]*)"/.exec(xml)?.[1];
  return isVersion(v) ? v : null;
}

export function firefoxVersion(body: unknown): string | null {
  const v = (body as { current_version?: { version?: unknown } } | null)?.current_version?.version;
  return isVersion(v) ? v : null;
}

type Fetch = typeof fetch;

async function ask(key: StoreKey, get: Fetch): Promise<string | null> {
  try {
    const res = await get(key === 'chrome' ? CHROME : FIREFOX, { signal: AbortSignal.timeout(5000) });
    if (!res.ok) return null;
    return key === 'chrome' ? chromeVersion(await res.text()) : firefoxVersion(await res.json());
  } catch {
    return null;
  }
}

/** One keeper per server: `get()` answers from memory and asks the stores when that is old. */
export function storeVersions(get: Fetch = fetch, now: () => number = Date.now) {
  let known: Versions = { ...PINNED };
  let until = 0;
  let asking: Promise<void> | null = null;
  return async (): Promise<Versions> => {
    if (now() >= until) {
      asking ??= Promise.all([ask('chrome', get), ask('firefox', get)])
        .then(([chrome, firefox]) => {
          known = versionsFrom({ chrome, firefox }, known);
          until = now() + (chrome && firefox ? HOUR : SOON);
        })
        .finally(() => (asking = null));
      await asking;
    }
    return known;
  };
}
