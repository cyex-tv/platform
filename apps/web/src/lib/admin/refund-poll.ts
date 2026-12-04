// A refund Polar hasn't confirmed reads "Refund requested". Its webhook arrives a few seconds later,
// so the staff account page asks again a few times, then leaves it to a reload.

/** When to look again after a refund was requested, in ms. */
export const REFUND_POLL_MS = [3000, 9000, 20000];

/** Calls `load` after each delay; the returned function cancels the rest (use it as an effect's cleanup). */
export function pollAgain(load: () => void, delays: number[] = REFUND_POLL_MS): () => void {
  const timers = delays.map((ms) => setTimeout(load, ms));
  return () => timers.forEach(clearTimeout);
}
