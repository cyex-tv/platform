// The renewing subscription: where it stands, and the few things someone does with it (subscribe
// through Polar's overlay, cancel, resume, open Polar's portal). Whether a payment went through is
// never decided here: after the overlay, the panel asks `mySubscription` until the webhook has made
// it ACTIVE.
//
//   idle → starting → paying → confirming → idle (billing is ACTIVE)
//                        ↘ idle (closed without paying)        ↘ slow (still waiting; it keeps checking)
//        ↘ idle with an error sentence
import { ApiError, gql } from '$lib/api';
import {
  MY_SUBSCRIPTION,
  CANCEL_SUBSCRIPTION,
  HUB_PROGRESS,
  RESUME_SUBSCRIPTION,
  CHANGE_SUBSCRIPTION_PLAN,
  KEEP_SUBSCRIPTION_PLAN,
  START_SUBSCRIPTION,
  MY_RECEIVED_GIFTS,
  SUBSCRIPTION_PORTAL,
  type HubBilling,
  type HubProgress,
  type ReceivedGift,
  type SubscriptionPlan,
} from '$lib/queries';
import { loadMe } from '$lib/tool/session.svelte';
import { notify } from '$lib/tool/notices.svelte';
import { openPayment, type PolarEvent } from './polar';
import { giftMessage } from '$lib/subscription/hub';
import { safeCheckoutUrl, shopMessage } from './shop';

/** The sentence for a failed call: the API's own, or a plain one (these calls don't charge anything). */
const say = (e: unknown) => (e instanceof ApiError ? (e.code === 'checkout_open' ? giftMessage(e.code, shopMessage(e)) : shopMessage(e)) : 'Couldn’t reach the server. Try again in a moment.');

export type Billing = HubBilling;
export type SubPhase = 'idle' | 'starting' | 'paying' | 'confirming' | 'slow';

export const subscription = $state<{
  billing: Billing | null;
  phase: SubPhase;
  error: string | null;
  busy: boolean;
  /** The subscription page's other reads; null until read, and `hubFailed` lists those that failed. */
  progress: HubProgress | null;
  gifts: ReceivedGift[] | null;
  hubFailed: boolean;
}>({
  billing: null,
  progress: null,
  gifts: null,
  hubFailed: false,
  phase: 'idle',
  error: null,
  busy: false,
});

const POLL_MS = 2500;
const SLOW_MS = 90_000;
const GIVE_UP_MS = 10 * 60_000;
let timer: ReturnType<typeof setTimeout> | undefined;
let gen = 0;

function stop() {
  clearTimeout(timer);
  timer = undefined;
}

export async function loadBilling(): Promise<void> {
  try {
    subscription.billing = (await gql(MY_SUBSCRIPTION, {})).mySubscription;
  } catch (e) {
    subscription.error = say(e);
  }
}

/**
 * Everything the subscription page shows: the billing (its failure is the page's error), then the
 * progress and the received gifts (their failure only leaves those blocks out).
 */
export async function loadHub(): Promise<void> {
  subscription.error = null;
  const [billing, progress, gifts] = await Promise.allSettled([gql(MY_SUBSCRIPTION, {}), gql(HUB_PROGRESS, {}), gql(MY_RECEIVED_GIFTS, { limit: 20 })]);
  if (billing.status === 'rejected') {
    subscription.error = say(billing.reason);
    return;
  }
  subscription.billing = billing.value.mySubscription;
  subscription.progress = progress.status === 'fulfilled' ? progress.value.mySubscriberProgress : null;
  subscription.gifts = gifts.status === 'fulfilled' ? gifts.value.myReceivedGifts : null;
  subscription.hubFailed = progress.status === 'rejected' || gifts.status === 'rejected';
}

function poll(mine: number, since: number) {
  stop();
  timer = setTimeout(async () => {
    if (mine !== gen) return;
    await loadBilling();
    if (mine !== gen) return;
    if (subscription.billing?.state === 'ACTIVE') {
      subscription.phase = 'idle';
      notify('You’re subscribed. Thank you!');
      // The header's Subscription link, and the rest of the page, follow.
      void loadMe({ fresh: true }).catch(() => {});
      void loadHub();
      return;
    }
    const waited = Date.now() - since;
    if (waited > GIVE_UP_MS) {
      subscription.phase = 'idle';
      subscription.error = 'Still waiting for the payment to be confirmed. It will show here once it is; reload the page to check.';
      return;
    }
    if (waited > SLOW_MS) subscription.phase = 'slow';
    poll(mine, since);
  }, POLL_MS);
}

/** Opens the checkout: Polar's over the page (its hosted page when the overlay can't load), Stripe's in this tab. */
export async function subscribe(plan: SubscriptionPlan = 'MONTHLY'): Promise<void> {
  if (subscription.phase !== 'idle') return;
  const mine = ++gen;
  subscription.error = null;
  subscription.phase = 'starting';
  try {
    const { startSubscriptionCheckout: co } = await gql(START_SUBSCRIPTION, { plan });
    if (mine !== gen) return;
    const url = safeCheckoutUrl(co.checkoutUrl);
    if (!url) {
      subscription.phase = 'idle';
      subscription.error = 'Couldn’t open the payment page securely. Nothing was charged. Try again in a moment.';
      return;
    }
    const since = Date.now();
    subscription.phase = 'paying';
    const onevent = (e: PolarEvent) => {
      if (mine !== gen) return;
      if (e.name === 'success') {
        subscription.phase = 'confirming';
        poll(mine, Date.now());
      } else if (e.name === 'close' && subscription.phase === 'paying') {
        subscription.phase = 'idle';
        stop();
        // A payment can still land after the window was closed: look once more shortly.
        void loadBilling();
      }
    };
    openPayment(url, onevent).catch(() => {
      if (mine === gen && subscription.phase === 'paying') window.location.assign(url);
    });
    poll(mine, since);
  } catch (e) {
    if (mine !== gen) return;
    subscription.phase = 'idle';
    subscription.error = say(e);
  }
}

async function change(run: () => Promise<Billing>): Promise<void> {
  if (subscription.busy) return;
  subscription.busy = true;
  subscription.error = null;
  try {
    subscription.billing = await run();
  } catch (e) {
    subscription.error = say(e);
  } finally {
    subscription.busy = false;
  }
}

export const cancel = () => change(async () => (await gql(CANCEL_SUBSCRIPTION, {})).cancelSubscription);
export const resume = () => change(async () => (await gql(RESUME_SUBSCRIPTION, {})).resumeSubscription);
/** Switches between monthly and yearly at the next renewal (nothing is charged now), or, with the plan it has, takes a scheduled switch back. */
export const changePlan = (plan: SubscriptionPlan) => change(async () => (await gql(CHANGE_SUBSCRIPTION_PLAN, { plan })).changeSubscriptionPlan);
/** Takes a scheduled plan switch back. */
export const keepPlan = () => change(async () => (await gql(KEEP_SUBSCRIPTION_PLAN, {})).keepSubscriptionPlan);

/** The provider's customer portal, in a new tab (payment method, invoices). */
export async function openPortal(): Promise<void> {
  if (subscription.busy) return;
  subscription.busy = true;
  subscription.error = null;
  try {
    const { subscriptionPortal } = await gql(SUBSCRIPTION_PORTAL, {});
    const url = safePortal(subscriptionPortal);
    if (!url) throw new Error('unsafe');
    window.open(url, '_blank', 'noopener');
  } catch (e) {
    subscription.error = e instanceof Error && e.message === 'unsafe' ? 'Couldn’t open the portal securely. Try again in a moment.' : say(e);
  } finally {
    subscription.busy = false;
  }
}

/** The provider's portal: https on polar.sh or a subdomain of it, or on billing.stripe.com. */
export function safePortal(raw: string | null | undefined): string | null {
  if (!raw) return null;
  try {
    const u = new URL(raw);
    const ok = u.protocol === 'https:' && !u.port && !u.username && !u.password && (u.hostname === 'polar.sh' || u.hostname.endsWith('.polar.sh') || u.hostname === 'billing.stripe.com');
    return ok ? u.toString() : null;
  } catch {
    return null;
  }
}

/** Back from the provider's page (`?checkout=`): the payment may be confirmed by now, so it is awaited like after the overlay. */
export function watchCheckout() {
  if (subscription.phase !== 'idle') return;
  const mine = ++gen;
  subscription.phase = 'confirming';
  poll(mine, Date.now());
}

export function resetSubscription() {
  gen++;
  stop();
  subscription.billing = null;
  subscription.progress = null;
  subscription.gifts = null;
  subscription.hubFailed = false;
  subscription.phase = 'idle';
  subscription.error = null;
  subscription.busy = false;
}
