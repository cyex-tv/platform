// A free trial started from a redeem code (ADR 0055): after the checkout the page asks
// `mySubscription` until the webhook has made the subscription run. Whether it was paid is never
// decided here; the answer is. While the checkout is in another tab, the code is held for a time (ADR 0110).
import { gql } from '$lib/api';
import { MY_SUBSCRIPTION, type HubBilling } from '$lib/queries';

export const POLL_MS = 2500;
/** How long the page keeps asking before it says it can take a moment. */
export const GIVE_UP_MS = 60_000;
/** How long after a hold's end a checkout finished at the last moment may still be confirmed. */
export const HOLD_GRACE_MS = 10 * 60_000;

/** The trial's time is on the account: the subscription isn't NONE or ENDED, or it has time to run. */
export function trialConfirmed(b: Pick<HubBilling, 'state' | 'paidUntil'> | null | undefined, now = Date.now()): boolean {
  if (!b) return false;
  if (b.state !== 'NONE' && b.state !== 'ENDED') return true;
  return !!b.paidUntil && Date.parse(b.paidUntil) > now;
}

type Billed = Pick<HubBilling, 'state' | 'paidUntil' | 'renewsAt' | 'trial'>;
/** A subscription of its own runs, renewing or not; days from a gift or a code alone are NONE or ENDED. */
const live = (b: Billed) => b.state !== 'NONE' && b.state !== 'ENDED';

/**
 * The trial began since `before`, the subscription read before the checkout (null when that read failed):
 * one runs now that didn't, or not with these dates. Time alone doesn't count: days from a gift or
 * another code may run already, or arrive meanwhile, and are no answer about this checkout. Nor is a
 * subscription bought meanwhile, which has no free trial.
 */
export function trialStarted(before: Billed | null | undefined, b: Billed | null | undefined): boolean {
  if (!b || !live(b) || !b.trial) return false;
  return !before || !live(before) || before.renewsAt !== b.renewsAt || before.paidUntil !== b.paidUntil;
}

/** The time a code is still held, in minutes: `1 h 52 min`, `2 h`, `12 min`; null once it is over. */
export function timeLeft(heldUntil: string, now = Date.now()): string | null {
  const ms = Date.parse(heldUntil) - now;
  if (!(ms > 0)) return null;
  const minutes = Math.ceil(ms / 60_000);
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return [h ? `${h} h` : '', m ? `${m} min` : ''].filter(Boolean).join(' ');
}

type Watch = {
  /** The wait between two reads; a function gets the time since the start. */
  pollMs?: number | ((elapsed: number) => number);
  giveUpMs?: number;
  confirmed?: (b: HubBilling | null) => boolean;
  read?: () => Promise<HubBilling>;
};

/** How a held code's checkout is watched: often in the first minute, calmly for ten, then twice a minute (coming back to the tab asks at once), until a while after the hold's end. */
export function holdWatch(heldUntil: string, now = Date.now()): { pollMs: (elapsed: number) => number; giveUpMs: number } {
  const left = Date.parse(heldUntil) - now;
  return { pollMs: (elapsed) => (elapsed < 60_000 ? POLL_MS : elapsed < 600_000 ? 10_000 : 30_000), giveUpMs: (left > 0 ? left : 0) + HOLD_GRACE_MS };
}

const hidden = () => typeof document !== 'undefined' && document.visibilityState === 'hidden';

/**
 * Asks for the subscription until the trial is confirmed (`onconfirmed`) or `giveUpMs` have passed
 * (`ongaveup`). A failed read is asked again. Nothing is asked while the tab is hidden; it asks at once
 * when the tab comes back. Returns a function that stops it.
 */
export function watchTrial(
  onconfirmed: (b: HubBilling) => void,
  ongaveup: () => void,
  { pollMs = POLL_MS, giveUpMs = GIVE_UP_MS, confirmed = (b) => trialConfirmed(b), read = () => gql(MY_SUBSCRIPTION, {}).then((r) => r.mySubscription) }: Watch = {},
): () => void {
  const since = Date.now();
  let stopped = false;
  let asking = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const stop = () => {
    stopped = true;
    clearTimeout(timer);
    if (typeof document !== 'undefined') document.removeEventListener('visibilitychange', look);
  };
  async function look() {
    if (stopped || asking || hidden()) return;
    clearTimeout(timer);
    asking = true;
    let b: HubBilling | null = null;
    try {
      b = await read();
    } catch {
      // Asked again below.
    }
    asking = false;
    if (stopped) return;
    const elapsed = Date.now() - since;
    if (confirmed(b)) {
      stop();
      onconfirmed(b as HubBilling);
    } else if (elapsed >= giveUpMs) {
      stop();
      ongaveup();
    } else timer = setTimeout(look, typeof pollMs === 'function' ? pollMs(elapsed) : pollMs);
  }
  if (typeof document !== 'undefined') document.addEventListener('visibilitychange', look);
  timer = setTimeout(look, 0);
  return stop;
}
