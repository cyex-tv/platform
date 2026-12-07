// The one download queue for animated badge and paint files. A cosmetic draws its still frame at
// once and asks here for its animation; at most `MAX_IN_FLIGHT` animated files load at a time on
// the whole page, in the order tiles asked (tiles ask when they come on screen, so the first to
// show up is the first served). A tile that leaves before its turn takes its request back; a
// file that fails keeps its still and is never asked for again. Plain TypeScript, no framework.

/** Starts loading `url`; calls `done` once with whether the file arrived. */
export type Loader = (url: string, done: (ok: boolean) => void) => void;

export const MAX_IN_FLIGHT = 4;

type Entry = { url: string; waiters: Set<() => void>; started: boolean };

export function createQueue(load: Loader, max = MAX_IN_FLIGHT) {
  const entries = new Map<string, Entry>(); // waiting or loading, by address: one download per file
  const waiting: Entry[] = [];
  const loaded = new Set<string>();
  const failed = new Set<string>();
  let flying = 0;

  function pump() {
    while (flying < max && waiting.length) {
      const e = waiting.shift()!;
      e.started = true;
      flying++;
      load(e.url, (ok) => {
        flying--;
        entries.delete(e.url);
        (ok ? loaded : failed).add(e.url);
        if (ok) for (const w of [...e.waiters]) w();
        pump();
      });
    }
  }

  return {
    /**
     * Calls `onLoad` once `url` is loaded (at once when it already is; never when it failed).
     * Returns the way to take the request back: a file still waiting for its turn is dropped when
     * nobody else wants it; one already loading finishes (it lands in the cache for next time).
     */
    want(url: string, onLoad: () => void): () => void {
      if (failed.has(url)) return () => {};
      if (loaded.has(url)) {
        onLoad();
        return () => {};
      }
      let e = entries.get(url);
      if (!e) {
        e = { url, waiters: new Set(), started: false };
        entries.set(url, e);
        waiting.push(e);
      }
      const entry = e;
      entry.waiters.add(onLoad);
      pump();
      return () => {
        entry.waiters.delete(onLoad);
        if (entry.started || entry.waiters.size) return;
        waiting.splice(waiting.indexOf(entry), 1);
        entries.delete(url);
      };
    },
    /** Downloads running now (for tests and debugging). */
    get inFlight() {
      return flying;
    },
  };
}

// Held until they settle: a detached <img> may otherwise be collected before it fires.
const held = new Set<HTMLImageElement>();

/** Loads off-DOM at low priority, and decodes the first frame so the swap shows at once. */
const loadImage: Loader = (url, done) => {
  const img = new Image();
  held.add(img);
  const end = (ok: boolean) => {
    held.delete(img);
    img.onload = img.onerror = null;
    done(ok);
  };
  img.decoding = 'async';
  img.fetchPriority = 'low';
  img.onerror = () => end(false);
  img.onload = () => (img.decode ? img.decode().then(() => end(true), () => end(true)) : end(true));
  img.src = url;
};

export const animations = createQueue(loadImage);
