// Short notices for the signed-in pages (cyex-app web-tool toasts): notices bottom right,
// errors bottom left. A repeat bumps a count instead of stacking; at most three passive ones of each.
// A notice with a live action (an Undo, a Sign in link) is never pushed out to make room.
export type Toast = { id: number; text: string; error: boolean; count: number; action?: { label: string; run?: () => void; /** A link instead of a button; a function is read when it is clicked, so it follows the page. */ href?: string | (() => string) };
  /** How long a toast with an Undo waits, for its countdown line. */ ms?: number };

import { holds, pausableTimer, type HoldReason, type PausableTimer } from './pausable-timer';

export const toasts = $state<Toast[]>([]);
/** The notice that says the session ended (see `announceSignedOut`). */
export const SIGNED_OUT_TEXT = 'You’re signed out.';
let next = 1;
/** The auto-dismiss timers of passive toasts, held while the pointer or focus is on one. */
const timers = new Map<number, PausableTimer>();
const holding = new Map<number, ReturnType<typeof holds>>();
/** When each passive toast last showed or merged a repeat, so repeats fired together count once. */
const stamped = new Map<number, number>();
const TOGETHER_MS = 400;

/** Holds a toast's auto-dismiss while it is hovered or focused. A toast with a live Undo (an action and a deadline) is never held: its send time must match its countdown line. */
export function pauseToast(id: number, by: HoldReason = 'pointer') {
  if (toasts.find((t) => t.id === id)?.ms) return;
  holding.get(id)?.(by, true);
}

/** Lets a held toast run out the time it had left, once neither the pointer nor focus holds it. */
export function resumeToast(id: number, by: HoldReason = 'pointer') {
  holding.get(id)?.(by, false);
}

export function dismiss(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
  timers.get(id)?.cancel();
  timers.delete(id);
  holding.delete(id);
  stamped.delete(id);
}

/**
 * Shows a notice and returns its id. `action` adds a button to it (an Undo); `ms` is how long it
 * stays (`sticky` keeps it until it is dismissed). A toast with an action never merges with a repeat.
 */
export function notify(text: string, error = false, opts: { action?: Toast['action']; ms?: number; sticky?: boolean } = {}): number {
  const same = opts.action ? undefined : toasts.find((t) => t.text === text && t.error === error && !t.action);
  if (same) {
    // The same failure reported by several callers at once is one event, not a repeat.
    // The window starts at the last counted one, so a steady stream of repeats still counts up.
    const now = Date.now();
    if (now - (stamped.get(same.id) ?? 0) > TOGETHER_MS) {
      same.count += 1;
      stamped.set(same.id, now);
    }
    return same.id;
  }
  const toast: Toast = { id: next++, text, error, count: 1, action: opts.action, ms: opts.action ? opts.ms : undefined };
  toasts.push(toast);
  stamped.set(toast.id, Date.now());
  const passive = toasts.filter((t) => t.error === error && !t.action);
  if (passive.length > 3) dismiss(passive[0].id);
  if (!opts.sticky) {
    const timer = pausableTimer(() => dismiss(toast.id), opts.ms ?? (error ? 9000 : 3500));
    timers.set(toast.id, timer);
    holding.set(toast.id, holds(timer));
  }
  return toast.id;
}

/** Shows an error's message, for `catch` blocks. */
export function fail(e: unknown) {
  // The signed-out notice already says it (once, with a way back in); a second red line would only repeat it.
  if ((e as { code?: unknown } | null)?.code === 'signed_out' && toasts.some((t) => t.text === SIGNED_OUT_TEXT)) return;
  notify(e instanceof Error ? e.message : 'Something went wrong. Try again.', true);
}
