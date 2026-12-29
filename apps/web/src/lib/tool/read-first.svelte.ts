// A button that hands something over works only once the person had a moment to read what it is for:
// the first press on a page that just came to the front may have been meant for what was in front of it.

/** How long the page has to be in front, in ms (tests make it short). */
export const timing = { read: 1000 };

/**
 * `done` once the page has been visible in a focused window for `timing.read`, counted while `shown()`
 * holds, and from the start again each time the window or the tab comes back to the front. Call it
 * during component setup.
 */
export function readFirst(shown: () => boolean): { readonly done: boolean } {
  let done = $state(false);
  $effect(() => {
    if (!shown()) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const start = () => {
      clearTimeout(timer);
      done = false;
      if (document.visibilityState === 'visible' && document.hasFocus()) timer = setTimeout(() => (done = true), timing.read);
    };
    start();
    addEventListener('focus', start);
    addEventListener('blur', start);
    document.addEventListener('visibilitychange', start);
    return () => {
      clearTimeout(timer);
      done = false;
      removeEventListener('focus', start);
      removeEventListener('blur', start);
      document.removeEventListener('visibilitychange', start);
    };
  });
  return { get done() { return done; } };
}
