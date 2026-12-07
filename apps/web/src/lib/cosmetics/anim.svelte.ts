// What makes an animated badge or paint move: only while it is on screen (200 px of margin) and
// the tab is visible, one shared IntersectionObserver for the whole page, and only after its
// file has come through the shared queue (./animQueue). Everything else shows its still frame.
import { animations } from './animQueue';

/** Whether the tab is hidden: every animated picture shows its still then. */
export const page = $state({ hidden: false });

if (typeof document !== 'undefined') {
  page.hidden = document.hidden;
  document.addEventListener('visibilitychange', () => (page.hidden = document.hidden));
}

let io: IntersectionObserver | undefined;
const watching = new WeakMap<Element, (on: boolean) => void>();

/** Calls `cb` with whether `el` is on screen (or near it), now and on every change. */
export function onScreen(el: Element, cb: (on: boolean) => void): () => void {
  if (typeof IntersectionObserver !== 'function') {
    cb(true);
    return () => {};
  }
  io ??= new IntersectionObserver(
    (list) => {
      for (const e of list) watching.get(e.target)?.(e.isIntersecting);
    },
    { rootMargin: '200px' },
  );
  watching.set(el, cb);
  io.observe(el);
  return () => {
    watching.delete(el);
    io?.unobserve(el);
  };
}

/**
 * The address of the animated file to show now, or null (draw the still): set once `url` has
 * loaded while `el` is on screen and the tab is visible; null again when either stops holding.
 * Call during component setup. `url` null means nothing to animate (still picture, reduced motion).
 */
export function playback(el: () => Element | undefined, url: () => string | null | undefined): { readonly url: string | null } {
  let seen = $state(false);
  let playing = $state<string | null>(null);
  $effect(() => {
    const e = el();
    seen = false;
    if (e) return onScreen(e, (on) => (seen = on));
  });
  $effect(() => {
    const u = url();
    playing = null;
    if (!u || !seen || page.hidden) return;
    return animations.want(u, () => (playing = u));
  });
  return {
    get url() {
      return playing;
    },
  };
}
