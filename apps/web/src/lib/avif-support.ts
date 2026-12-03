// Whether this browser decodes AVIF, found out once per session and answered synchronously after.
//
// `avifSupported()` is a plain read of module state, never a `$state`: pictures take it once, when
// their URL is first worked out, and keep that choice for as long as they live (no src swap after a
// load began, no double download, nothing for a render to subscribe to). It is false on the server,
// until the browser has said yes, and until the page has hydrated (`startAvif` arms it one task after
// the root layout mounted): the server-rendered pictures are already loading as WebP and stay so.
// The answer is remembered in localStorage, so a later visit knows before its first render; the
// decode check still runs once per page load to keep it true.

const KEY = 'cyex.avif';

/** A 1 x 1 AVIF (8-bit, 4:2:0). */
export const AVIF_PROBE =
  'data:image/avif;base64,AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUIAAADybWV0YQAAAAAAAAAoaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAAAGxpYmF2aWYAAAAADnBpdG0AAAAAAAEAAAAeaWxvYwAAAABEAAABAAEAAAABAAABGgAAAB0AAAAoaWluZgAAAAAAAQAAABppbmZlAgAAAAABAABhdjAxQ29sb3IAAAAAamlwcnAAAABLaXBjbwAAABRpc3BlAAAAAAAAAAEAAAABAAAAEHBpeGkAAAAAAwgICAAAAAxhdjFDgQAMAAAAABNjb2xybmNseAACAAIABoAAAAAXaXBtYQAAAAAAAAABAAEEAQKDBAAAACVtZGF0EgAKCBgABogQEAwgMg8f8D///8WfhwB8+ErK42A=';

function stored(): boolean {
  try {
    return localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

function remember(yes: boolean) {
  try {
    localStorage.setItem(KEY, yes ? '1' : '0');
  } catch {
    // Storage blocked or full: the answer simply is not kept for the next visit.
  }
}

let known = typeof window === 'undefined' ? false : stored();
let armed = false;
let pending: Promise<boolean> | undefined;

/** True only once the browser said yes (this visit, or remembered from an earlier one) and the page is armed. */
export function avifSupported(): boolean {
  return known && armed;
}

/** The root layout calls this once mounted (the browser only): runs the check and arms the answer. */
export function startAvif() {
  if (typeof window === 'undefined') return;
  setTimeout(() => (armed = true), 0);
  void checkAvif();
}

/**
 * Decodes the probe once and settles the answer (later calls share the first one). Never rejects:
 * any failure counts as "no".
 */
export function checkAvif(): Promise<boolean> {
  if (pending) return pending;
  if (typeof Image === 'undefined') return (pending = Promise.resolve(false));
  pending = new Promise<boolean>((resolve) => {
    let img: HTMLImageElement;
    try {
      img = new Image();
    } catch {
      resolve(false);
      return;
    }
    img.onload = () => resolve(img.width > 0 && img.height > 0);
    img.onerror = () => resolve(false);
    img.src = AVIF_PROBE;
  }).then((yes) => {
    known = yes;
    remember(yes);
    return yes;
  });
  return pending;
}

/** Test hook: forget everything, optionally starting from a known answer. */
export function resetAvifForTests(answer = false, arm = true) {
  known = answer;
  armed = arm;
  pending = undefined;
}
