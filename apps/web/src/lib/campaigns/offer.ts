// Campaign offers (ADR 0056, 0081), the pure part: which offer the pop-up shows and where, which
// one the subscription page shows, what an offer and a gift say, and what each error of
// claimCampaignOffer says to a person. A campaign gives days at once with no card
// (SUBSCRIPTION_DAYS), or a Polar trial through a checkout with a card on file
// (SUBSCRIPTION_TRIAL). Nothing here talks to the network; campaigns.svelte.ts does.
import { ApiError } from '$lib/api';
import { count, date } from '$lib/format';

export type OfferState = 'ELIGIBLE' | 'PENDING' | 'CLAIMED' | 'NOT_ELIGIBLE';
export type OfferReward = 'SUBSCRIPTION_DAYS' | 'SUBSCRIPTION_TRIAL';

/** What the website reads of a `CampaignOffer` (the generated fragment has these and more). */
export type Offer = {
  campaignId: string;
  title: string;
  body?: string | null;
  /** Missing (an older answer): days. */
  reward?: OfferReward;
  trialDays: number;
  autoRenew: boolean;
  endsAt?: string | null;
  state: OfferState;
  dismissed: boolean;
  reason?: string | null;
  /** When the days were given or the trial confirmed (CLAIMED). */
  claimedAt?: string | null;
  /** A trial still to claim while time runs: when it would start, after that time ends (ADR 0085). */
  trialStartsAt?: string | null;
  /** What opens it: days given while the site wasn't open (a sign-in that linked a platform) are thanked for on the next visit. */
  trigger?: 'EMOTE_IMPORT' | 'RULES' | 'PROVIDER_MOVE';
  /** Claiming moves the subscription the account has to Stripe (ADR 0106), instead of starting one. */
  moves?: boolean;
  /** A trial still to claim: when the first payment would be. */
  firstPaymentAt?: string | null;
};

/** A Polar trial (a checkout with a card), not days given at once. */
export const isTrial = (o: Pick<Offer, 'reward'>) => o.reward === 'SUBSCRIPTION_TRIAL';

/** The offer can still be taken (PENDING: a trial checkout that wasn't finished). */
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

/** The offers the subscription page shows: claimable, put away or not (they stay reachable there). */
export function pageOffers(offers: readonly Offer[] | null | undefined): Offer[] {
  return [...(offers ?? [])].filter(claimable).sort(rank);
}

/**
 * Where the pop-up may open: not on staff pages, not on the sign-in pages, not over a code being redeemed, and not on the
 * subscription page (the offer is on that page already).
 */
export const popupAllowedOn = (pathname: string) => !/^\/(admin|signin|authorize|activate|restore|redeem)(\/|$)/.test(pathname) && !/^\/me\/subscription(\/|$)/.test(pathname);

/** Everything that decides whether the pop-up opens now. */
export function shouldShow(a: { offer: Offer | null; path: string; shown: boolean; busy: boolean; signedIn: boolean }): boolean {
  return a.signedIn && !a.shown && !a.busy && !!a.offer && popupAllowedOn(a.path);
}

/** "30 free days". */
export const daysText = (days: number) => `${count(days)} free ${days === 1 ? 'day' : 'days'}`;

/** "30-day free trial". */
export const trialText = (days: number) => `${count(days)}-day free trial`;

/** Whether the trial turns into a paid subscription on its own. */
export const renewText = (autoRenew: boolean) =>
  autoRenew ? 'Renews monthly after the trial unless you cancel' : 'Doesn’t renew unless you turn it on';

/** The trial in a button: a month when it is one, else its days. */
const trialName = (days: number) => (days === 30 || days === 31 ? 'free month' : `${count(days)}-day trial`);

/** When a trial put after the running time starts (ADR 0085), or null when it starts at once. */
export const startText = (startsAt: string | null | undefined) =>
  startsAt && date(startsAt) ? `Starts after your current time ends on ${date(startsAt)}` : null;

/** When the offer ends, or null when it runs without an end. */
export const endText = (endsAt: string | null | undefined) => (endsAt && date(endsAt) ? `Offer ends ${date(endsAt)}` : null);

export type Fact = { icon: 'gift' | 'check' | 'refresh' | 'calendar'; text: string };

export type Copy = {
  /** The small uppercase line over the heading. */
  kicker: string;
  heading: string;
  text: string;
  /** Facts in a row: the days or the trial, no card or renewal, the end of the offer. */
  facts: Fact[];
  /** The line under the facts (the card and the charge, for a trial). */
  fine: string;
  action: string;
  /** The action while the days are being added or the checkout made. */
  busyAction: string;
};

const NO_CARD = 'No card, nothing to cancel';
const FINE = 'A thank-you from us: the days are added to your account at once and simply run out. Nothing renews and nothing is ever charged.';

/** What the pop-up and the subscription page say for a Polar trial, by its state. */
function trialCopy(o: Offer): Copy {
  const end = endText(o.endsAt);
  const start = startText(o.trialStartsAt);
  const facts: Fact[] = [
    { icon: 'gift', text: trialText(o.trialDays) },
    ...(start ? [{ icon: 'calendar' as const, text: start }] : []),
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

/** The campaign for moving from Polar to Stripe (ADR 0106). */
export const isMove = (o: Pick<Offer, 'trigger'>) => o.trigger === 'PROVIDER_MOVE';

function moveCopy(o: Offer): Copy {
  const end = endText(o.endsAt);
  const first = o.firstPaymentAt ? date(o.firstPaymentAt) : '';
  const pending = o.state === 'PENDING';
  const days = `${count(o.trialDays)} ${o.trialDays === 1 ? 'day' : 'days'}`;
  return {
    kicker: pending ? 'Almost there' : 'We’ve switched to Stripe',
    heading: pending ? 'Finish moving to Stripe' : o.title,
    text: pending
      ? 'You started the checkout but didn’t finish it. Pick up where you left off; nothing has been charged.'
      : o.body?.trim() ||
        (o.moves
          ? `Payments on cyex.tv now go through Stripe. Enter your card there once and your subscription carries on, with ${days} free on top of the time you have.`
          : `Payments on cyex.tv now go through Stripe. Set up your subscription there and get ${days} free on top of the time you have.`),
    facts: [
      { icon: 'gift', text: `${days} free on top` },
      ...(first ? [{ icon: 'calendar' as const, text: `First payment on ${first}` }] : []),
      { icon: 'refresh', text: `Renews ${o.moves ? '' : 'monthly '}after that, cancel any time` },
      ...(end ? [{ icon: 'calendar' as const, text: end }] : []),
    ],
    fine: `Nothing is charged ${first ? `before ${first}` : 'during that time'}. ${o.moves ? 'Your old renewal with Polar stops by itself, and you keep your months and cosmetics.' : 'You keep your months and cosmetics.'}`,
    action: pending ? 'Finish moving' : o.moves ? 'Move my subscription' : `Get ${days} free`,
    busyAction: 'Opening checkout…',
  };
}

/** What the pop-up and the subscription page say for an offer the account can still take. */
export function copyOf(o: Offer): Copy {
  if (isMove(o)) return moveCopy(o);
  if (isTrial(o)) return trialCopy(o);
  const end = endText(o.endsAt);
  return {
    kicker: 'A thank-you',
    heading: o.title,
    text: o.body?.trim() || `Thanks for bringing your emotes to cyex.tv. Here are ${count(o.trialDays)} days of everything a subscription gives, on us.`,
    facts: [{ icon: 'gift', text: daysText(o.trialDays) }, { icon: 'check', text: NO_CARD }, ...(end ? [{ icon: 'calendar' as const, text: end }] : [])],
    fine: FINE,
    action: `Get your ${daysText(o.trialDays)}`,
    busyAction: 'Adding your days…',
  };
}

/** What the pop-up says once the days are given (right after an import, or a claim of days). */
export function giftCopy(o: Offer): Copy {
  const on = `Your subscription is on now, free for ${count(o.trialDays)} ${o.trialDays === 1 ? 'day' : 'days'}.`;
  return {
    kicker: 'Thank you',
    heading: `${daysText(o.trialDays)} of cyex.tv are yours`,
    text: o.trigger === 'RULES' ? `${o.body ?? 'Thanks for being here.'} ${on}` : `Thanks for bringing your emotes. ${on}`,
    facts: [{ icon: 'gift', text: daysText(o.trialDays) }, { icon: 'check', text: NO_CARD }],
    fine: FINE,
    action: 'See your subscription',
    busyAction: 'See your subscription',
  };
}

/** How long after they were given days still get their thank-you on a visit. */
const THANK_FOR = 24 * 60 * 60 * 1000;

/**
 * Days given while the site wasn't open, such as by a sign-in that linked another platform, and
 * not thanked for yet (the thank-you puts the offer away on the server).
 */
export function unthanked(offers: readonly Offer[] | null | undefined, now = Date.now()): Offer[] {
  return (offers ?? []).filter((o) => {
    const at = o.claimedAt ? Date.parse(o.claimedAt) : NaN;
    return o.state === 'CLAIMED' && !isTrial(o) && !o.dismissed && now - at < THANK_FOR && now - at > -THANK_FOR;
  });
}

/** Offers given between two reads of the list (an import gave them): the newest state wins. */
export function newlyGiven(before: readonly Offer[] | null | undefined, after: readonly Offer[] | null | undefined): Offer[] {
  const was = new Map((before ?? []).map((o) => [o.campaignId, o.state]));
  return (after ?? []).filter((o) => o.state === 'CLAIMED' && was.get(o.campaignId) !== 'CLAIMED');
}

/** What each error of claimCampaignOffer says. `campaign_not_eligible` keeps the server's own sentence. */
const CLAIM: Record<string, string> = {
  campaign_ended: 'This offer has ended.',
  campaign_claimed: 'You’ve claimed this offer already.',
  move_too_late: 'Your subscription renews in the next three days. Try again right after that.',
  move_unavailable: 'Your subscription can’t be moved right now. It keeps running as it is.',
  already_subscribed: 'You already have a subscription, so this trial isn’t needed. It keeps running as it is.',
  checkout_open: 'You have another checkout open or just finished one. Finish it or wait for it to expire, then try again.',
  checkout_busy: 'A checkout is starting already. Wait a moment and try again.',
  trial_too_long: 'You still have too much subscription time for this offer. Claim it when less is left.',
  trial_used: 'Our payment provider won’t start another free trial for this account or card. You weren’t charged.',
  trial_unavailable: 'Free trials aren’t available right now. Nothing was charged. Try again later.',
  subscription_unavailable: 'Subscriptions aren’t available right now. Try again later.',
  checkout_failed: 'The checkout couldn’t start. Nothing was charged. Try again in a moment.',
  payment_provider_error: 'The checkout couldn’t start. Nothing was charged. Try again in a moment.',
  rate_limited: 'Too many attempts. Wait a moment and try again.',
  signed_out: 'Sign in to claim this offer.',
  not_found: 'This offer isn’t available any more.',
};

export function claimMessage(e: unknown): string {
  if (!(e instanceof ApiError)) return 'Couldn’t reach the server. Try again in a moment.';
  if (e.code === 'campaign_not_eligible') return e.message || 'This offer isn’t available for your account.';
  return CLAIM[e.code] ?? e.message;
}

/** Errors after which the list of offers has changed on the server: read it again. */
export const changesOffers = (e: unknown) =>
  e instanceof ApiError && ['campaign_ended', 'campaign_claimed', 'campaign_not_eligible', 'already_subscribed', 'move_too_late', 'move_unavailable', 'not_found'].includes(e.code);
