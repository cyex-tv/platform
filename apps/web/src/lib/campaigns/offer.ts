// Campaign offers (ADR 0056), the pure part: which offer the pop-up shows and where, which one the
// subscription page shows, what each state says, and what each error of claimCampaignOffer says
// to a person. Nothing here talks to the network; campaigns.svelte.ts does.
import { ApiError } from '$lib/api';
import { count, date } from '$lib/format';

export type OfferState = 'ELIGIBLE' | 'PENDING' | 'CLAIMED' | 'NOT_ELIGIBLE';

/** What the website reads of a `CampaignOffer` (the generated fragment has these and more). */
export type Offer = {
  campaignId: string;
  title: string;
  body?: string | null;
  trialDays: number;
  autoRenew: boolean;
  endsAt?: string | null;
  state: OfferState;
  dismissed: boolean;
  reason?: string | null;
};

/** The offer can still be taken: never claimed, or a checkout was started and not finished. */
export const claimable = (o: Pick<Offer, 'state'>) => o.state === 'ELIGIBLE' || o.state === 'PENDING';

/** A started checkout first (the person was halfway), then the offer that ends soonest. */
function rank(a: Offer, b: Offer): number {
  if (a.state !== b.state) return a.state === 'PENDING' ? -1 : b.state === 'PENDING' ? 1 : 0;
  const end = (o: Offer) => (o.endsAt ? Date.parse(o.endsAt) : Infinity);
  return end(a) - end(b);
}

/** The offer the pop-up shows: claimable and not put away; null when there is none. */
export function popupOffer(offers: readonly Offer[] | null | undefined): Offer | null {
  return [...(offers ?? [])].filter((o) => claimable(o) && !o.dismissed).sort(rank)[0] ?? null;
}

/** The offer the subscription page shows: claimable, put away or not (it stays reachable there). */
export function pageOffer(offers: readonly Offer[] | null | undefined): Offer | null {
  return [...(offers ?? [])].filter(claimable).sort(rank)[0] ?? null;
}

/**
 * Where the pop-up may open: not on staff pages, not on the sign-in pages, and not on the
 * subscription page (the offer is on that page already).
 */
export const popupAllowedOn = (pathname: string) => !/^\/(admin|signin|authorize|restore)(\/|$)/.test(pathname) && !/^\/me\/subscription(\/|$)/.test(pathname);

/** Everything that decides whether the pop-up opens now. */
export function shouldShow(a: { offer: Offer | null; path: string; shown: boolean; busy: boolean; signedIn: boolean }): boolean {
  return a.signedIn && !a.shown && !a.busy && !!a.offer && popupAllowedOn(a.path);
}

/** "30-day free trial". */
export const trialText = (days: number) => `${count(days)}-day free trial`;

/** Whether the trial turns into a paid subscription on its own. */
export const renewText = (autoRenew: boolean) =>
  autoRenew ? 'Renews monthly after the trial unless you cancel' : 'Doesn’t renew unless you turn it on';

/** When the offer ends, or null when it runs without an end. */
export const endText = (endsAt: string | null | undefined) => (endsAt && date(endsAt) ? `Offer ends ${date(endsAt)}` : null);

/** The trial in a button: a month when it is one, else its days. */
const trialName = (days: number) => (days === 30 || days === 31 ? 'free month' : `${count(days)}-day trial`);

export type Fact = { icon: 'gift' | 'refresh' | 'calendar'; text: string };

export type Copy = {
  /** The small uppercase line over the heading. */
  kicker: string;
  heading: string;
  text: string;
  /** Facts in a row: the trial, renewal, the end of the offer. */
  facts: Fact[];
  /** The line about the card and the charge. */
  fine: string;
  action: string;
  /** The action while the checkout is being made. */
  busyAction: string;
};

/** What the pop-up and the subscription page say for an offer, by its state. */
export function copyOf(o: Offer): Copy {
  const end = endText(o.endsAt);
  const facts: Fact[] = [
    { icon: 'gift', text: trialText(o.trialDays) },
    { icon: 'refresh', text: renewText(o.autoRenew) },
    ...(end ? [{ icon: 'calendar' as const, text: end }] : []),
  ];
  const fine = o.autoRenew
    ? 'You add a card at checkout. Nothing is charged during the trial; cancel before it ends and nothing ever is.'
    : 'You add a card at checkout. Nothing is charged: the trial simply ends unless you turn renewal on.';
  if (o.state === 'PENDING') {
    return {
      kicker: 'Almost there',
      heading: `Finish claiming your ${count(o.trialDays)}-day trial`,
      text: 'You started the checkout but didn’t finish it. Pick up where you left off; nothing has been charged.',
      facts,
      fine,
      action: 'Finish claiming',
      busyAction: 'Opening checkout…',
    };
  }
  return {
    kicker: 'Free trial',
    heading: o.title,
    text: o.body?.trim() || `Try everything a subscription gives, free for ${count(o.trialDays)} days.`,
    facts,
    fine,
    action: `Claim your ${trialName(o.trialDays)}`,
    busyAction: 'Opening checkout…',
  };
}

/** What each error of claimCampaignOffer says. `campaign_not_eligible` keeps the server's own sentence. */
const CLAIM: Record<string, string> = {
  campaign_ended: 'This offer has ended.',
  campaign_claimed: 'You’ve claimed this offer already.',
  already_subscribed: 'You already have a subscription, so this trial isn’t needed. It keeps running as it is.',
  checkout_open: 'You have another checkout open. Finish it or wait for it to expire, then try again.',
  checkout_busy: 'A checkout is starting already. Wait a moment and try again.',
  trial_used: 'The payment provider says this account has had a free trial before, so this one can’t start. Nothing was charged.',
  trial_unavailable: 'Free trials aren’t available right now. Nothing was charged. Try again later.',
  subscription_unavailable: 'Subscriptions aren’t available right now. Try again later.',
  checkout_failed: 'The checkout couldn’t start. Nothing was charged. Try again in a moment.',
  payment_provider_error: 'The checkout couldn’t start. Nothing was charged. Try again in a moment.',
  rate_limited: 'Too many attempts. Wait a moment and try again.',
  signed_out: 'Sign in to claim this offer.',
  not_found: 'This offer isn’t available any more.',
};

export function claimMessage(e: unknown): string {
  if (!(e instanceof ApiError)) return 'Couldn’t reach the server. Nothing was charged. Try again in a moment.';
  if (e.code === 'campaign_not_eligible') return e.message || 'This offer isn’t available for your account.';
  return CLAIM[e.code] ?? e.message;
}

/** Errors after which the list of offers has changed on the server: read it again. */
export const changesOffers = (e: unknown) =>
  e instanceof ApiError && ['campaign_ended', 'campaign_claimed', 'campaign_not_eligible', 'already_subscribed', 'not_found'].includes(e.code);
