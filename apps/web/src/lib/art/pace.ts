// How often the 3D objects are drawn, and noticing a device that can't keep up.

/**
 * The time between two pictures (ms), at least. The objects move slowly: on a screen of 120 Hz and
 * more every second or third frame is enough, one of 60 or 75 Hz gets them all.
 */
export const GAP = 13;
/**
 * The same where nothing moves faster than a fraction of a pixel a frame: 30 to 37 pictures a second.
 * On every usual screen that is well under what counts as a slow frame (42 ms in crystal/look.ts).
 */
export const SLOW_GAP = 26;

/**
 * Calls `picture` on the next frame that is `gap` ms after the last one (a function: as it is then). On a screen faster than that
 * a timer waits in between, not the frame loop: asking for every frame keeps the whole page drawing
 * frames in which nothing moved.
 */
export function ticker(gap: number | (() => number), picture: (now: number) => void) {
  let raf = 0;
  let wait = 0;
  let last = -Infinity;
  let fast = false;
  const least = () => (typeof gap === 'number' ? gap : gap());
  const ask = () => {
    wait = 0;
    raf = requestAnimationFrame(frame);
  };
  function frame(now: number) {
    if (now - last < least()) {
      fast = true;
      return ask();
    }
    raf = 0;
    last = now;
    picture(now);
  }
  return {
    /** Another picture, please (once, however often it is asked for). */
    next() {
      if (raf || wait) return;
      const rest = fast ? last + least() * 0.75 - performance.now() : 0;
      if (rest > 1) wait = window.setTimeout(ask, rest);
      else ask();
    },
    stop() {
      cancelAnimationFrame(raf);
      clearTimeout(wait);
      raf = wait = 0;
    },
  };
}

/**
 * Says so once frames keep running longer than `limit` ms. A slow one counts one and any other takes
 * half of that back, so a busy moment while the page loads, or a pause off screen, isn't enough.
 */
export function slowness(limit: number, count = 14): (ms: number) => boolean {
  let slow = 0;
  return (ms) => {
    slow = Math.max(0, slow + (ms > limit ? 1 : -0.5));
    if (slow <= count) return false;
    slow = 0;
    return true;
  };
}

/**
 * Says so once frames have run over `limit` ms by `allow` ms together: at once on a device far too
 * slow, after a second or so on one just short of it. Frames in time slowly win it back.
 */
export function overdue(limit: number, allow = 300): (ms: number) => boolean {
  let late = 0;
  return (ms) => {
    late = ms > limit ? late + Math.min(250, ms - limit) : Math.max(0, late - 4);
    return late > allow;
  };
}
