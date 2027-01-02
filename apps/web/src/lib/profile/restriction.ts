// What shows of a restriction (ADR 0123): the countdown's words, the one ticker behind it, and the
// `?restricted=` the API puts on the sign-in page. No imports of state or links: anything may use it.
import { date, clock } from '$lib/format';

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** `2026/12/31, 18:05` in the reader's time zone. */
export const endTime = (at: number): string => {
  const iso = new Date(at).toISOString();
  return `${date(iso)}, ${clock(iso)}`;
};

const unit = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;

/** `2 days, 5 hours left`; below a day with minutes, below an hour minutes, below a minute seconds. */
export function countdownText(ms: number): string {
  const pair = (big: number, a: string, small: number, b: string) => `${unit(big, a)}${small ? `, ${unit(small, b)}` : ''} left`;
  if (ms >= DAY) return pair(Math.floor(ms / DAY), 'day', Math.floor((ms % DAY) / HOUR), 'hour');
  if (ms >= HOUR) return pair(Math.floor(ms / HOUR), 'hour', Math.floor((ms % HOUR) / MINUTE), 'minute');
  if (ms >= MINUTE) return `${unit(Math.floor(ms / MINUTE), 'minute')} left`;
  return `${unit(Math.max(1, Math.floor(ms / SECOND)), 'second')} left`;
}

/** How long until `countdownText` reads differently, never past the end itself. */
export function nextChange(ms: number): number {
  const step = ms >= DAY ? HOUR : ms >= MINUTE ? MINUTE : SECOND;
  return Math.max(1, Math.min(ms, (ms % step) + 1));
}

/**
 * Calls `show` with the time left until `at`, only as often as the words change, and `end` once it
 * is over. Nothing runs while the tab is hidden. Returns the stop.
 */
export function watchCountdown(at: number, show: (left: number) => void, end: () => void): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let over = false;
  const stop = () => {
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', run);
  };
  function run() {
    clearTimeout(timer);
    if (over || document.visibilityState === 'hidden') return;
    const left = at - Date.now();
    if (left <= 0) {
      over = true;
      stop();
      end();
      return;
    }
    show(left);
    timer = setTimeout(run, nextChange(left));
  }
  document.addEventListener('visibilitychange', run);
  run();
  return stop;
}

export type SignInRestriction = { kind: 'until'; at: number } | { kind: 'indefinite' } | { kind: 'ended' };

/**
 * The sign-in page's `?restricted=`. Anyone can write that address, so only exactly what the API
 * sends counts: once, `indefinite` or a real UTC time at most ten years ahead. Anything else: null.
 */
export function signInRestriction(params: URLSearchParams, now = Date.now()): SignInRestriction | null {
  const all = params.getAll('restricted');
  if (all.length !== 1) return null;
  const value = all[0];
  if (value === 'indefinite') return { kind: 'indefinite' };
  if (!/^20[2-9]\d-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/.test(value)) return null;
  const at = Date.parse(value);
  // A day that doesn't exist (02/30) would roll over into another one.
  if (Number.isNaN(at) || new Date(at).toISOString() !== `${value.slice(0, -1)}.000Z`) return null;
  if (at > now + 3660 * DAY) return null;
  return at > now ? { kind: 'until', at } : { kind: 'ended' };
}
