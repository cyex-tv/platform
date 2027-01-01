// Starting a 3D object again after it failed: the browser can take a graphics context back at any
// time (the card was reset, the computer slept, another page needed it), and a file may not load for
// a moment. Each try waits longer than the one before; after the last the still picture stays.

/** How long each new try waits (ms). */
export const WAITS = [1000, 5000, 20_000] as const;
/** Running this long (ms) counts as well again: the next failure starts over with the first wait. */
export const WELL = 60_000;

export function retries(again: () => void) {
  let used = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let since = 0; // when it last started to run; 0 while it doesn't
  let waiting = false;
  const go = () => {
    clearTimeout(timer);
    // Not behind other tabs, where a context is the first to be taken: once the page is looked at.
    if (!waiting || document.hidden) return;
    waiting = false;
    again();
  };
  document.addEventListener('visibilitychange', go);
  return {
    /** It runs. */
    runs() {
      since = performance.now();
    },
    /** It failed: another try comes, unless they are used up. */
    failed() {
      if (waiting) return;
      if (since && performance.now() - since >= WELL) used = 0;
      since = 0;
      if (used >= WAITS.length) return;
      waiting = true;
      timer = setTimeout(go, WAITS[used++]);
    },
    stop() {
      waiting = false;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', go);
    },
  };
}
