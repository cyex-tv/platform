// The subscription page's states, decided in one place from what the API says (pure, so it is
// tested): which of the twelve situations of the plan this is, and the facts each one shows.
import { count, date, dateTime } from '$lib/format';
import { price } from '$lib/shop/shop';
import type { CurrentCosmetic, GiftKind, GiftOffer, HubBilling, HubProgress, PlanOffer, ReceivedGift, SubscriptionPlan } from '$lib/queries/subscription';

export type HubKey =
  | 'unavailable' // Polar isn't set up and nothing runs
  | 'none' // never subscribed
  | 'lapsed' // had time, none running now
  | 'monthly'
  | 'yearly'
  | 'canceling' // paid, cancelled, still running
  | 'past_due'
  | 'gifted' // only given time runs (a gift, a code, a campaign, staff)
  | 'gifted_paid'; // paid and gifted time

export type Hub = {
  key: HubKey;
  /** A paid (renewing) subscription exists, in any state. */
  paid: boolean;
  /** Some period (paid or gifted) is running right now. */
  running: boolean;
  plan: SubscriptionPlan | null;
  /** When the whole running time ends (paid and queued gifts); null when nothing runs. */
  until: string | null;
  /** Subscribing is possible: Polar is set up and no paid subscription exists. */
  canSubscribe: boolean;
  canGift: boolean;
  /** The gift running now and the ones waiting for it. */
  runningGift: ReceivedGift | null;
  queued: ReceivedGift[];
  /** The gifts that ended or were refunded, newest first. */
  past: ReceivedGift[];
};

const liveGift = (g: ReceivedGift) => g.state === 'RUNNING' || g.state === 'QUEUED';
/** A time as milliseconds; 0 when the API left it out. */
const ms = (iso: string | null | undefined) => (iso ? Date.parse(iso) || 0 : 0);
const later = (a: string | null, b: string | null) => (!a ? b : !b ? a : Date.parse(a) >= Date.parse(b) ? a : b);

export function hubOf(b: HubBilling, p: HubProgress | null, gifts: ReceivedGift[]): Hub {
  const paid = b.state === 'ACTIVE' || b.state === 'CANCELING' || b.state === 'PAST_DUE';
  const runningGift = gifts.find((g) => g.state === 'RUNNING') ?? null;
  const queued = gifts.filter((g) => g.state === 'QUEUED').sort((x, y) => ms(x.startsAt) - ms(y.startsAt));
  const past = gifts.filter((g) => !liveGift(g)).sort((x, y) => ms(y.endsAt) - ms(x.endsAt));
  const gifted = !!runningGift || queued.length > 0;
  let until: string | null = paid ? b.paidUntil : null;
  for (const g of gifts) if (liveGift(g)) until = later(until, g.endsAt ?? null);
  const running = paid || !!runningGift || !!p?.subscribed;
  const history = (p?.totalDays ?? 0) > 0 || b.state === 'ENDED' || past.length > 0;

  let key: HubKey;
  if (paid && gifted) key = 'gifted_paid';
  else if (b.state === 'PAST_DUE') key = 'past_due';
  else if (b.state === 'CANCELING') key = 'canceling';
  else if (b.state === 'ACTIVE') key = b.plan === 'YEARLY' ? 'yearly' : 'monthly';
  else if (gifted || running) key = 'gifted';
  else if (!b.available && !history) key = 'unavailable';
  else if (history) key = 'lapsed';
  else key = 'none';

  return {
    key,
    paid,
    running,
    plan: b.plan,
    until,
    canSubscribe: b.available && !paid && b.offers.length > 0,
    canGift: b.giftOffers.length > 0,
    runningGift,
    queued,
    past,
  };
}

/** The plan's offer, or null when that plan isn't set up. */
export const offerOf = (b: Pick<HubBilling, 'offers'>, plan: SubscriptionPlan): PlanOffer | null => b.offers.find((o) => o.plan === plan) ?? null;
export const giftOffer = (b: Pick<HubBilling, 'giftOffers'>, kind: GiftKind): GiftOffer | null => b.giftOffers.find((o) => o.kind === kind) ?? null;

/** A subscription price: USD reads `$3.99` (`$1,234.50`); every other currency keeps the site's format (`3,99 €`). */
export function money(cents: number, currency: string): string {
  if (currency.toUpperCase() !== 'USD' || cents <= 0) return price(cents, currency);
  const whole = Math.floor(cents / 100).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `$${whole}.${String(cents % 100).padStart(2, '0')}`;
}

/** `$3.99` (or `3,99 €`), or "price at checkout" when Polar's price could not be read. */
export const offerPrice = (o: { priceCents?: number | null; currency?: string | null } | null): string => (hasPrice(o) ? money(o.priceCents, o.currency) : 'Price at checkout');

/** Polar's price could be read (the API sends null for both when it could not). */
export const hasPrice = (o: { priceCents?: number | null; currency?: string | null } | null | undefined): o is { priceCents: number; currency: string } =>
  !!o && typeof o.priceCents === 'number' && o.priceCents > 0 && !!o.currency;

/** "12 months for the price of 10", from the two prices; null when the yearly one isn't cheaper. */
export function yearlyDeal(offers: PlanOffer[]): string | null {
  const m = offers.find((o) => o.plan === 'MONTHLY');
  const y = offers.find((o) => o.plan === 'YEARLY');
  if (!hasPrice(m) || !hasPrice(y) || y.priceCents >= m.priceCents * 12) return null;
  const paidMonths = Math.round(y.priceCents / m.priceCents);
  return paidMonths >= 1 && paidMonths < 12 ? `12 months for the price of ${paidMonths}` : null;
}

export const planName = (plan: SubscriptionPlan | null) => (plan === 'YEARLY' ? 'Yearly' : 'Monthly');
export const giftLength = (kind: GiftKind) => (kind === 'YEAR' ? '1 year' : '1 month');
export const giftDays = (kind: GiftKind) => (kind === 'YEAR' ? 365 : 30);

/** "Gifted by Ana", or "Anonymous gift". */
export const giftedBy = (g: Pick<ReceivedGift, 'from' | 'anonymous'>): string => (g.from && !g.anonymous ? `Gifted by ${g.from.displayName}` : 'Anonymous gift');

/** "1 month, 2026/12/24 18:30 to 2027/01/23 18:30". */
export function giftSpan(g: ReceivedGift): string {
  if (!g.startsAt || !g.endsAt) return '';
  return `${dateTime(g.startsAt)} to ${dateTime(g.endsAt)}`;
}

/** "Subscribed for 1.234 days" with the singular. */
export const daysText = (n: number) => `${count(n)} ${n === 1 ? 'day' : 'days'}`;

/** `me.setSlots` (ADR 0057). */
export type SetSlots = { unlocked: number; max: number; next?: number | null; nextAt?: string | null };

/** The emote slots line: "1.100 · 1.150 on 2027/01/12", "1.100" while nothing runs, or "2.500, the most". */
export function slotsText(s: SetSlots | null | undefined): string | null {
  if (!s) return null;
  if (s.unlocked >= s.max) return `${count(s.unlocked)}, the most`;
  const on = s.next != null && s.nextAt ? date(s.nextAt) : '';
  return on ? `${count(s.unlocked)} · ${count(s.next ?? 0)} on ${on}` : count(s.unlocked);
}

/** How long until a time, in the largest unit that fits: "31 days", "1 day", "5 hours", "under an hour"; null once it has passed. */
export function untilText(iso: string | null | undefined, now = Date.now()): string | null {
  const left = ms(iso) - now;
  if (!iso || left <= 0) return null;
  const hours = Math.floor(left / 3_600_000);
  if (hours < 1) return 'under an hour';
  if (hours < 48) return `${count(hours)} ${hours === 1 ? 'hour' : 'hours'}`;
  return daysText(Math.floor(hours / 24));
}

type Charge = Pick<HubBilling, 'state' | 'renewsAt' | 'chargeMovedFrom' | 'chargeMovingTo' | 'nextChargeCents' | 'nextChargeCurrency'>;

/** The day of the next charge and what it takes, when that is known: "2027/02/14 · $3.99". Empty without a charge to come. */
export function nextCharge(b: Charge): string {
  if (b.state !== 'ACTIVE' || !b.renewsAt) return '';
  const amount = { priceCents: b.nextChargeCents, currency: b.nextChargeCurrency };
  return `${date(b.renewsAt)}${hasPrice(amount) ? ` · ${offerPrice(amount)}` : ''}`;
}

/** Why the next charge isn't when it was due (ADR 0117): free days go first. Null when nothing moved it. */
export function chargeNote(b: Charge): string | null {
  if (b.state !== 'ACTIVE' || !b.renewsAt) return null;
  if (b.chargeMovingTo) {
    const why = ms(b.chargeMovingTo) > ms(b.renewsAt) ? 'Your free days come first' : 'Free days were taken back';
    return `${why}: the next charge moves to ${date(b.chargeMovingTo)}. This can take a few minutes.`;
  }
  return b.chargeMovedFrom ? `Your free days come first, so the charge moved from ${date(b.chargeMovedFrom)}.` : null;
}

/** Given time still runs for a day or more after the next charge, or after a payment that failed: the charge didn't wait for it. */
export function queuedPast(b: Pick<HubBilling, 'state' | 'renewsAt' | 'paidUntil'>, until: string): boolean {
  const charged = b.state === 'ACTIVE' ? b.renewsAt : b.state === 'PAST_DUE' ? b.paidUntil : null;
  // A renewal keeps access a day longer than what is paid for.
  return !!charged && ms(until) - ms(charged) > 2 * 86_400_000;
}

/** The page's headline: where the subscription stands, in one line, and the fact under it. */
export function headline(hub: Hub, b: Pick<HubBilling, 'state' | 'renewsAt' | 'paidUntil' | 'trial'>, now = Date.now()): { title: string; line: string } {
  const at = (iso: string | null) => (iso ? dateTime(iso) : '');
  const inTime = (iso: string | null, lead: string, past: string) => {
    const left = untilText(iso, now);
    return left ? `${lead} ${left}` : past;
  };
  // A free trial (a code with days, taken through Polar): the first payment is still to come.
  if (b.trial && (hub.key === 'monthly' || hub.key === 'yearly')) {
    return { title: inTime(b.renewsAt, 'Free trial: first payment in', 'Free trial'), line: b.renewsAt ? `${planName(hub.plan)} plan, nothing is charged until ${at(b.renewsAt)}` : `${planName(hub.plan)} plan` };
  }
  if (b.trial && hub.key === 'canceling') {
    return { title: inTime(b.paidUntil, 'Free trial ends in', 'Free trial ending'), line: b.paidUntil ? `It doesn’t renew, so nothing is charged. Yours until ${at(b.paidUntil)}` : 'It doesn’t renew, so nothing is charged' };
  }
  switch (hub.key) {
    case 'monthly':
    case 'yearly':
      return { title: inTime(b.renewsAt, 'Renews in', 'Renewing'), line: b.renewsAt ? `${planName(hub.plan)} plan, next charge on ${date(b.renewsAt)}` : `${planName(hub.plan)} plan` };
    case 'canceling':
      return { title: inTime(b.paidUntil, 'Ends in', 'Ending'), line: b.paidUntil ? `Cancelled. Runs out ${at(b.paidUntil)}` : 'Cancelled, still running' };
    case 'past_due':
      return { title: 'Payment failed', line: b.paidUntil ? `Paid until ${at(b.paidUntil)}` : 'Update your payment method to keep it' };
    case 'gifted':
      return { title: inTime(hub.until, 'Gifted time ends in', 'Gifted time'), line: hub.until ? `Subscribed until ${at(hub.until)}` : 'You’re subscribed right now' };
    case 'gifted_paid':
      if (b.state === 'ACTIVE' && b.renewsAt) return { title: inTime(b.renewsAt, 'Renews in', 'Renewing'), line: `${planName(hub.plan)} plan, next charge on ${date(b.renewsAt)}` };
      return { title: inTime(hub.until, 'Subscribed for another', 'Subscribed'), line: hub.until ? `Paid and gifted time until ${at(hub.until)}` : 'Paid and gifted time' };
    case 'lapsed':
      return { title: 'Pick up where you left off', line: 'Your subscription has ended. Your months still count: subscribe again and they carry on from here, with your badges and paints ready to wear.' };
    case 'unavailable':
      return { title: 'Payments aren’t available', line: 'Subscriptions can’t be bought right now.' };
    default:
      return { title: 'Subscribe to cyex.tv', line: 'Get more emote slots and unlock new badges and name paints over time.' };
  }
}

/** One of the two rows of the month ladder: a step, what it gives, and whether you have it. */
export type LadderRow = { months: number; label: string; reached: boolean; cosmetics: CurrentCosmetic[] };
/** The ladder: the step you have and the one you work towards (null when every step is reached). */
export type Ladder = { have: LadderRow; next: LadderRow | null };

const stepText = (months: number) => (months <= 0 ? 'Every subscriber' : months === 1 ? '1 month' : `${count(months)} months`);

const key = (c: Pick<CurrentCosmetic, 'kind' | 'id'>) => `${c.kind}:${c.id}`;

/**
 * "Monthly cosmetics": what the every-subscriber reward gives this month (paints, mostly).
 * The month step's own cosmetics (the streak badge) are left out: the ladder shows them, under
 * the step you have.
 */
export function monthCosmetics(p: Pick<HubProgress, 'currentCosmetics' | 'reachedCosmetics'>): CurrentCosmetic[] {
  const step = new Set(p.reachedCosmetics.map(key));
  return p.currentCosmetics.filter((c) => !step.has(key(c)));
}

/**
 * The ladder from the progress the API sends: only two steps ever show. The one you have is
 * `reachedStep` (the every-subscriber step when you are below the first one), with what it gives
 * you now, the other is `nextStep`, with what it will give. Their cosmetics come from the API with
 * the hidden ones already left out.
 */
export function ladder(p: Pick<HubProgress, 'nextStep' | 'reachedStep' | 'reachedCosmetics' | 'nextCosmetics'>): Ladder {
  const months = p.reachedStep ?? 0;
  return {
    have: { months, label: stepText(months), reached: true, cosmetics: p.reachedCosmetics },
    next: p.nextStep == null ? null : { months: p.nextStep, label: stepText(p.nextStep), reached: false, cosmetics: p.nextCosmetics },
  };
}

const DAY = 86_400_000;
/** Days of subscribed time a month step needs: step N after N-1 whole months (a running period's month counts). */
export const stepDays = (step: number) => Math.max(0, step - 1) * 30;

/** The way to the next step in days: how many are left, the span from the reached step, and
 * whether the time is there already (the cosmetics then come with the next run). Null without a next step. */
export type StepTime = { left: number; span: number; done: number; due: boolean };
export function stepTime(
  p: Pick<HubProgress, 'nextStep' | 'reachedStep' | 'totalDays' | 'nextStepAt'>,
  now = Date.now(),
): StepTime | null {
  if (p.nextStep == null) return null;
  const from = stepDays(p.reachedStep ?? 0);
  const span = Math.max(1, stepDays(p.nextStep) - from);
  const at = p.nextStepAt ? Date.parse(p.nextStepAt) : NaN;
  // While a period runs the API says when the step comes; without one, the days still missing.
  const left = Number.isFinite(at) ? Math.max(0, Math.ceil((at - now) / DAY)) : Math.max(0, stepDays(p.nextStep) - p.totalDays);
  return { left, span, done: Math.min(span, Math.max(0, span - left)), due: Number.isFinite(at) && at <= now };
}

/** How far along the way to the next step is, as a whole percent; 100 only once the step's time is there. */
export const stepPercent = (t: StepTime): number => (t.due ? 100 : Math.max(0, Math.min(99, Math.floor((t.done / t.span) * 100))));

/** 0..1 progress from the last reached step to the next one (1 when there is no next). */
export function stepProgress(p: Pick<HubProgress, 'months' | 'steps' | 'nextStep'>, totalDays = 0): number {
  if (p.nextStep == null) return 1;
  const before = Math.max(0, ...p.steps.filter((s) => s <= p.months));
  const span = p.nextStep - before;
  if (span <= 0) return 1;
  // Whole months from the API plus the part month from the days counted so far.
  const part = Math.min(0.99, ((totalDays % 30) / 30) || 0);
  return Math.max(0, Math.min(1, (p.months - before + part) / span));
}

/** What the API's error codes of the gift and plan calls say to a person. */
const MESSAGES: Record<string, string> = {
  gift_unavailable: 'Gifting isn’t available right now. Try again later.',
  plan_unavailable: 'That plan isn’t available right now. Pick the other one, or try again later.',
  self_gift: 'You can’t gift yourself. Pick someone else.',
  recipient_not_found: 'No cyex.tv account was found to send that gift to. Search for the person again and pick them. They must have signed in to cyex.tv at least once.',
  gift_limit_reached: 'They already have as much subscription time queued as a gift can add. Try again when some of it has run.',
  too_many_open_gifts: 'You have three gift payments open. Finish them, or wait for them to expire, then try again.',
  checkout_busy: 'A payment is starting already. Wait a moment and try again.',
  checkout_open: 'You already have another checkout open or just finished one. Finish it or wait for it to expire.',
  checkout_failed: 'The payment couldn’t be started. You weren’t charged. Try again in a moment.',
  move_unavailable: 'This subscription can’t be moved.',
  trial_too_long: 'You still have more subscription time than Stripe can start with. Move it when less is left.',
  move_too_late: 'Your paid time ends in less than three days. Move it after it renews.',
  no_subscription: 'There is no subscription to change.',
  already_subscribed: 'You already have a subscription.',
  subscription_unavailable: 'Subscribing isn’t available right now. Try again later.',
  rate_limited: 'Too many attempts. Wait a moment and try again.',
  signed_out: 'Sign in to continue.',
};
export function giftMessage(code: string | null | undefined, fallback: string): string {
  return (code && MESSAGES[code]) || fallback;
}

/** Why a gift that ended without being paid did not work out. */
export function giftEndText(status: string): string | null {
  if (status === 'EXPIRED') return 'The payment window closed before the payment went through. Nothing was charged. Start again to gift.';
  if (status === 'MISMATCH') return 'The payment didn’t match this gift, so it wasn’t delivered. Contact support with the receipt.';
  if (status === 'UNDELIVERABLE') return 'The payment went through, but the gift couldn’t be delivered. Contact support: staff can refund it.';
  if (status === 'REFUNDED') return 'This gift was refunded.';
  return null;
}
