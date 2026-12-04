// A free trial started from a redeem code (ADR 0055): after Polar's checkout the page asks
// `mySubscription` until the webhook has made the subscription run. Whether it was paid is never
// decided here; the answer is.
import { gql } from '$lib/api';
import { MY_SUBSCRIPTION, type HubBilling } from '$lib/queries';

export const POLL_MS = 2500;
/** How long the page keeps asking before it says it can take a moment. */
export const GIVE_UP_MS = 60_000;

/** The trial's time is on the account: the subscription isn't NONE or ENDED, or it has time to run. */
export function trialConfirmed(b: Pick<HubBilling, 'state' | 'paidUntil'> | null | undefined, now = Date.now()): boolean {
  if (!b) return false;
  if (b.state !== 'NONE' && b.state !== 'ENDED') return true;
  return !!b.paidUntil && Date.parse(b.paidUntil) > now;
}

/**
 * Asks for the subscription until the trial is confirmed (`onconfirmed`) or `giveUpMs` have passed
 * (`ongaveup`). A failed read is asked again. Returns a function that stops it.
 */
export function watchTrial(
  onconfirmed: (b: HubBilling) => void,
  ongaveup: () => void,
  { pollMs = POLL_MS, giveUpMs = GIVE_UP_MS, read = () => gql(MY_SUBSCRIPTION, {}).then((r) => r.mySubscription) }: { pollMs?: number; giveUpMs?: number; read?: () => Promise<HubBilling> } = {},
): () => void {
  const since = Date.now();
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const look = async () => {
    let b: HubBilling | null = null;
    try {
      b = await read();
    } catch {
      // Asked again below.
    }
    if (stopped) return;
    if (trialConfirmed(b)) return void onconfirmed(b as HubBilling);
    if (Date.now() - since >= giveUpMs) return void ongaveup();
    timer = setTimeout(look, pollMs);
  };
  timer = setTimeout(look, 0);
  return () => {
    stopped = true;
    clearTimeout(timer);
  };
}
