// Mock API: the renewing subscription, its plans and gifts (plan-subscription-hub.md, section 3).
// SAMPLE DATA ONLY. MOCK_SUBSCRIPTION picks where it starts (default none):
//   none | active | yearly | canceling | past_due | ended | lapsed | gifted | gifted_paid | unavailable | fail
// trial runs a free trial (ADR 0055): active, with the first payment 14 days away. Redeeming POLAR-TRIAL opens a
// checkout; the mutation mockFinishCheckout finishes it, and the trial starts PAY_DELAY ms later.
// MOCK_GIFTS picks the gifts you were given (default follows MOCK_SUBSCRIPTION): none | named | anonymous | queued | mixed
// MOCK_OFFERS=monthly (no yearly plan) | nogifts (gifts not set up) | noprices (Polar's prices unreadable)
// While it renews, gifts and given days put the next charge off (ADR 0117), as the page then says (chargeMovedFrom);
// MOCK_CHARGE=moving stops before the provider has confirmed it (chargeMovingTo).
// MOCK_MOVE=1 offers moving a running subscription to the provider that sells now (with MOCK_PROVIDER=stripe);
// MOCK_CAMPAIGN=move adds the campaign that gives 30 days for it (./campaigns.mjs).
// MOCK_GIFT_FAIL=<error code> makes startGiftCheckout answer with it; MOCK_GIFT_END=expired|undeliverable|mismatch
// ends a paid-for gift that way instead of paying it. Subscribing and gifting pay PAY_DELAY ms
// after the checkout is asked for, as the webhook would; cancel and resume flip the cancel flag; a plan switch is
// kept as nextPlan until the renewal (changeSubscriptionPlan, keepSubscriptionPlan).
import { SLOTS } from './emote-slots.mjs';
import { ME_ID, OWNERS, OTHERS, PAY_DELAY, PAY_PAGE, PAYMENT_PROVIDER } from './config.mjs';
import { err } from './sets.mjs';
import { hasLogin } from './logins.mjs';

const DAY = 86_400_000;
const iso = (ms) => new Date(ms).toISOString();
const MODE = (process.env.MOCK_SUBSCRIPTION ?? 'none').toLowerCase().replace('-', '_');
const OFFERS = process.env.MOCK_OFFERS ?? '';
const LIVE = ['active', 'yearly', 'canceling', 'past_due', 'trial'];

const SUB = {
  state: { active: 'ACTIVE', yearly: 'ACTIVE', canceling: 'CANCELING', past_due: 'PAST_DUE', ended: 'ENDED', lapsed: 'ENDED', trial: 'ACTIVE' }[MODE] ?? 'NONE',
  plan: MODE === 'yearly' ? 'YEARLY' : LIVE.includes(MODE) || MODE === 'gifted_paid' ? 'MONTHLY' : null,
  paidUntil: { active: 17, yearly: 250, canceling: 12, past_due: 3, gifted_paid: 17, trial: 14 }[MODE] != null ? Date.now() + { active: 17, yearly: 250, canceling: 12, past_due: 3, gifted_paid: 17, trial: 14 }[MODE] * DAY : null,
  days: { trial: 14, active: 128, yearly: 400, canceling: 95, past_due: 70, gifted_paid: 128, ended: 190, lapsed: 190, gifted: 20 }[MODE] ?? 0,
  since: 0,
  pendingPlan: 'MONTHLY',
  nextPlan: null, // a switch scheduled for the next renewal (changeSubscriptionPlan)
  trial: MODE === 'trial',
  canMove: process.env.MOCK_MOVE === '1' && LIVE.includes(MODE) && MODE !== 'past_due', // paid through Polar while Stripe sells (ADR 0105)
  moving: false, // a move's checkout was opened
  moveDays: 0, // the free days it moves with (a campaign, ADR 0106)
  moved: false,
  trialDays: 0, // days of a free trial waiting for Polar to confirm it
  givenUntil: 0, // the end of days given outright (a campaign, ADR 0081), queued after the running time
};
const TRIAL_DONE = [];
if (MODE === 'gifted_paid') SUB.state = 'ACTIVE';

const party = (id) => {
  const o = OWNERS.find((x) => x.id === id) ?? OTHERS[0];
  return { id: o.id, displayName: o.displayName, login: o.displayName.toLowerCase().slice(0, 30), platform: 'TWITCH', avatar: o.avatar };
};

// Gifts you were given.
const GIFTS_MODE = process.env.MOCK_GIFTS ?? ({ gifted: 'named', gifted_paid: 'mixed', lapsed: 'ended' }[MODE] ?? 'none');
const RECEIVED = [];
{
  const g = (id, kind, who, anon, from, to, state) => ({ id: `01JD8XGIFT0000000000000${id}`, kind, from: anon ? null : who ? party(who) : null, anonymous: anon, startsAt: iso(from), endsAt: iso(to), state });
  const now = Date.now();
  const first = SUB.paidUntil && SUB.state !== 'NONE' ? SUB.paidUntil : now;
  if (GIFTS_MODE === 'named') RECEIVED.push(g('001', 'MONTH', OTHERS[0].id, false, now - 10 * DAY, now + 20 * DAY, 'RUNNING'));
  if (GIFTS_MODE === 'anonymous') RECEIVED.push(g('002', 'YEAR', OTHERS[1].id, true, now - 5 * DAY, now + 360 * DAY, 'RUNNING'));
  if (GIFTS_MODE === 'queued') RECEIVED.push(g('003', 'MONTH', OTHERS[2].id, false, first, first + 30 * DAY, 'QUEUED'));
  if (GIFTS_MODE === 'mixed') {
    RECEIVED.push(g('004', 'MONTH', OTHERS[0].id, false, first, first + 30 * DAY, 'QUEUED'), g('005', 'YEAR', null, true, first + 30 * DAY, first + 395 * DAY, 'QUEUED'),
      g('006', 'MONTH', OTHERS[3].id, false, now - 70 * DAY, now - 40 * DAY, 'ENDED'));
  }
  if (GIFTS_MODE === 'ended') RECEIVED.push(g('007', 'MONTH', OTHERS[0].id, false, now - 60 * DAY, now - 30 * DAY, 'ENDED'), g('008', 'MONTH', null, true, now - 100 * DAY, now - 70 * DAY, 'REFUNDED'));
}
const giftRunning = () => RECEIVED.some((g) => g.state === 'RUNNING') || SUB.givenUntil > Date.now();

const AVAILABLE = MODE !== 'unavailable';
// Polar's price unreadable: the API sends null for the price and the currency, not 0.
const cents = (c) => (OFFERS === 'noprices' ? null : c);
const cur = () => (OFFERS === 'noprices' ? null : 'USD');
const offers = () => (!AVAILABLE ? [] : [{ plan: 'MONTHLY', priceCents: cents(399), currency: cur() }, ...(OFFERS === 'monthly' ? [] : [{ plan: 'YEARLY', priceCents: cents(3990), currency: cur() }])]);
const giftOffers = () => (!AVAILABLE || OFFERS === 'nogifts' ? [] : [{ kind: 'MONTH', months: 1, days: 30, priceCents: cents(399), currency: cur() }, { kind: 'YEAR', months: 12, days: 365, priceCents: cents(3990), currency: cur() }]);
const paid = () => SUB.state === 'ACTIVE' || SUB.state === 'CANCELING' || SUB.state === 'PAST_DUE';

/** When everything there is runs out: what is paid for, days given and every gift still to come. */
const freeUntil = () => Math.max(paid() ? SUB.paidUntil : 0, SUB.givenUntil, ...RECEIVED.filter((g) => g.state === 'RUNNING' || g.state === 'QUEUED').map((g) => Date.parse(g.endsAt)));
/** The next charge: its day, the day it was due before free days, and what it takes. */
const chargeOut = () => {
  if (SUB.state !== 'ACTIVE') return { renewsAt: null, chargeMovedFrom: null, chargeMovingTo: null, nextChargeCents: null, nextChargeCurrency: null };
  const until = freeUntil();
  const put = until > SUB.paidUntil;
  const moving = put && process.env.MOCK_CHARGE === 'moving';
  const offer = offers().find((o) => o.plan === (SUB.nextPlan ?? SUB.plan));
  return { renewsAt: iso(moving ? SUB.paidUntil : until), chargeMovedFrom: put && !moving ? iso(SUB.paidUntil) : null, chargeMovingTo: moving ? iso(until) : null,
    nextChargeCents: offer?.priceCents ?? null, nextChargeCurrency: offer?.currency ?? null };
};
/** The subscription as the API's SubscriptionBilling. */
export const billingOut = () => ({
  available: AVAILABLE, state: SUB.state, plan: paid() ? SUB.plan : null,
  nextPlan: SUB.state === 'ACTIVE' ? SUB.nextPlan : null, nextPlanAt: SUB.state === 'ACTIVE' && SUB.nextPlan ? chargeOut().renewsAt : null,
  paidUntil: paid() ? iso(freeUntil()) : null, ...chargeOut(),
  canManage: SUB.state !== 'NONE', trial: SUB.trial && paid(), canMove: SUB.canMove && paid(), moved: SUB.moved && paid(), offers: offers(), giftOffers: giftOffers(),
});
/** A free trial's checkout was opened: Polar confirms it after the delay, then `done` runs (the code's own rewards).
 * `renew` false: renewal is cancelled once the trial starts (a campaign or code trial without auto-renew). */
export const beginTrial = (days, done, renew = true) => {
  SUB.since = Date.now();
  SUB.trialRenew = renew;
  SUB.pendingPlan = planNow();
  SUB.trialDays = days;
  TRIAL_DONE.push(done);
};
/** Days given outright, with no checkout (a campaign, ADR 0081; a shop item, ADR 0117): they start when everything there is runs out. */
export const giveDays = (days) => {
  SUB.givenUntil = Math.max(freeUntil(), Date.now()) + days * DAY;
  SUB.days += 1;
};
/** Days a refunded order gave go again. */
export const takeDays = (days) => {
  SUB.givenUntil = Math.max(0, SUB.givenUntil - days * DAY);
};
/** What a code's checkout comes after (ADR 0112): the time still there in whole days, and the subscription it takes over. */
export const headDays = () => Math.max(0, Math.ceil(((Date.parse(subscriptionEndsAt() ?? '') || 0) - Date.now()) / DAY));
export const runs = () => paid();
export const renewing = () => SUB.state === 'ACTIVE';
export const pastDue = () => SUB.state === 'PAST_DUE';
export const planNow = () => (paid() ? SUB.nextPlan ?? SUB.plan : 'MONTHLY');
/** Moves the subscription with a campaign's free days on top; false when there is none to move. */
export const canMoveNow = () => SUB.canMove && paid();
export const beginMove = (days, done) => {
  SUB.since = Date.now();
  SUB.moving = true;
  SUB.moveDays = days;
  TRIAL_DONE.splice(0, Infinity, done);
};
/** A free trial is waiting for Polar. */
export const trialPending = () => SUB.trialDays > 0;
/** `me.subscribed`: a period is running now. */
export const subscribedNow = () => paid() || giftRunning();
/** When the running period ends: the later of the paid period and a running gift (an ISO time), or null. */
export const subscriptionEndsAt = () => {
  const ends = [paid() ? iso(SUB.paidUntil) : null, SUB.givenUntil > Date.now() ? iso(SUB.givenUntil) : null, ...RECEIVED.filter((g) => g.state === 'RUNNING').map((g) => g.endsAt)].filter(Boolean);
  return ends.sort().pop() ?? null;
};
/** `me.setSlots` (ADR 0057): the start, a step more on subscribing and for every 30 days of subscribed time, up to the most (./emote-slots.mjs). */
export const setSlotsOut = () => {
  const started = SUB.days > 0 || subscribedNow();
  const months = Math.floor(SUB.days / 30);
  const unlocked = started ? Math.min(SLOTS.max, SLOTS.base + SLOTS.step * (months + 1)) : SLOTS.base;
  const next = unlocked < SLOTS.max ? Math.min(SLOTS.max, unlocked + SLOTS.step) : null;
  const nextAt = next != null && subscribedNow() ? iso(Date.now() + ((months + 1) * 30 - SUB.days) * DAY) : null;
  return { unlocked, max: SLOTS.max, step: SLOTS.step, next, nextAt };
};
/** What HubProgress needs: the month the steps count (ADR 0061: the month you're in while
 * subscribed, the months reached otherwise), days and whether something runs. */
export const progressFacts = () => {
  const subscribed = subscribedNow();
  const months = subscribed ? Math.floor(SUB.days / 30) + 1 : Math.ceil(SUB.days / 30);
  return { subscribed, totalDays: SUB.days, months };
};

// Gifts you bought.
const SENT = [];
let sentSeq = 1;
const sentOut = (g) => {
  if (g.status === 'PENDING' && Date.now() - g.createdAtMs > PAY_DELAY) {
    g.status = { expired: 'EXPIRED', undeliverable: 'UNDELIVERABLE', mismatch: 'MISMATCH' }[process.env.MOCK_GIFT_END ?? ''] ?? 'PAID';
    if (g.status === 'PAID') g.paidAt = iso(Date.now());
  }
  const { createdAtMs, ...rest } = g;
  return { ...rest, createdAt: iso(createdAtMs) };
};

/** A checkout asked for PAY_DELAY ms ago is paid now, as the webhook would (also read by ./campaigns.mjs). */
export const settle = () => {
  if (SUB.since && Date.now() - SUB.since > PAY_DELAY) {
    SUB.since = 0;
    // A move changes nothing that was paid for: the same date, or a campaign's days later, is the first payment at the new provider.
    if (SUB.moving) {
      SUB.paidUntil += SUB.moveDays * DAY;
      TRIAL_DONE.splice(0).forEach((done) => done());
      Object.assign(SUB, { moving: false, canMove: false, moved: true, state: 'ACTIVE', plan: SUB.nextPlan ?? SUB.plan, nextPlan: null });
      return;
    }
    SUB.state = SUB.trialDays > 0 && SUB.trialRenew === false ? 'CANCELING' : 'ACTIVE';
    SUB.trialRenew = true;
    SUB.plan = SUB.pendingPlan;
    SUB.nextPlan = null;
    SUB.trial = SUB.trialDays > 0;
    // A free trial's days run first; the first payment comes when they end.
    SUB.paidUntil = Date.now() + (SUB.trial ? SUB.trialDays : SUB.plan === 'YEARLY' ? 365 : 30) * DAY;
    SUB.trialDays = 0;
    SUB.days += 1;
    TRIAL_DONE.splice(0).forEach((done) => done());
  }
};

const subAnswer = (q, v, session, has, signedOut) => {
  settle();
  const denied = signedOut();
  if (denied) return denied;
  if (MODE === 'fail' && /\b(mySubscription|mySubscriberProgress|myReceivedGifts)\b/.test(q)) return err('The database is not answering.', 'internal');
  if (has('mySubscription')) return { data: { mySubscription: billingOut() } };
  if (has('startSubscriptionCheckout')) {
    if (!AVAILABLE) return err('Subscribing isn’t available yet.', 'subscription_unavailable');
    if (paid()) return err('You already have a subscription.', 'already_subscribed');
    const plan = v.plan ?? 'MONTHLY';
    if (!offers().some((o) => o.plan === plan)) return err('That plan isn’t available.', 'plan_unavailable');
    SUB.since = Date.now();
    SUB.pendingPlan = plan;
    SUB.trialDays = 0;
    return { data: { startSubscriptionCheckout: { transactionId: 'checkout_mock_sub', checkoutUrl: PAY_PAGE, provider: PAYMENT_PROVIDER, giftId: null } } };
  }
  if (has('moveSubscription')) {
    if (!paid()) return err('There is no subscription to change.', 'no_subscription');
    if (!SUB.canMove) return err('This subscription can’t be moved.', 'move_unavailable');
    SUB.since = Date.now();
    SUB.moving = true;
    return { data: { moveSubscription: { transactionId: 'checkout_mock_move', checkoutUrl: PAY_PAGE, provider: PAYMENT_PROVIDER, giftId: null } } };
  }
  if (has('cancelSubscription') || has('resumeSubscription')) {
    if (!paid()) return err('There is no subscription to change.', 'no_subscription');
    SUB.state = has('cancelSubscription') ? 'CANCELING' : 'ACTIVE';
    return { data: has('cancelSubscription') ? { cancelSubscription: billingOut() } : { resumeSubscription: billingOut() } };
  }
  if (has('changeSubscriptionPlan') || has('keepSubscriptionPlan')) {
    if (!paid()) return err('There is no subscription to change.', 'no_subscription');
    if (SUB.state === 'CANCELING') return err('Resume your subscription first, then change the plan.', 'subscription_canceling');
    if (SUB.state === 'PAST_DUE') return err('Your last payment didn’t go through. Fix it first, then change the plan.', 'subscription_past_due');
    if (has('changeSubscriptionPlan')) {
      const plan = v.plan ?? 'MONTHLY';
      if (!offers().some((o) => o.plan === plan)) return err('That plan isn’t available. Pick another one.', 'plan_unavailable');
      SUB.nextPlan = plan === SUB.plan ? null : plan;
      return { data: { changeSubscriptionPlan: billingOut() } };
    }
    SUB.nextPlan = null;
    return { data: { keepSubscriptionPlan: billingOut() } };
  }
  if (has('subscriptionPortal')) return SUB.state === 'NONE' ? err('There is no subscription to change.', 'no_subscription') : { data: { subscriptionPortal: PAYMENT_PROVIDER === 'stripe' ? 'https://billing.stripe.com/p/session/mock' : 'https://polar.sh/mock/portal' } };
  if (has('myReceivedGifts')) return { data: { myReceivedGifts: RECEIVED.slice(0, Math.min(50, v.limit ?? 20)) } };
  if (has('mySentGifts')) {
    if ((v.limit ?? 20) > 50) return err('Ask for 50 or fewer.', 'bad_limit');
    return { data: { mySentGifts: SENT.slice().reverse().slice(0, v.limit ?? 20).map(sentOut) } };
  }
  if (has('startGiftCheckout')) {
    if (process.env.MOCK_GIFT_FAIL) return err('Mock failure.', process.env.MOCK_GIFT_FAIL);
    if (!giftOffers().length) return err('Gifting isn’t available.', 'gift_unavailable');
    if (v.recipientId === ME_ID) return err('You can’t gift yourself.', 'self_gift');
    if (!OWNERS.some((o) => o.id === v.recipientId) || !hasLogin(v.recipientId, v.recipientPlatform, v.recipientLogin)) return err('That account was not found.', 'recipient_not_found');
    if (SENT.filter((g) => g.status === 'PENDING').length > 3) return err('Too many open gifts.', 'too_many_open_gifts');
    const n = sentSeq++;
    const gift = { id: `01JD8XSENT0000000000000${String(n).padStart(3, '0')}`, kind: v.kind, recipient: party(v.recipientId), anonymous: !!v.anonymous, status: 'PENDING', createdAtMs: Date.now(), paidAt: null, checkoutId: `checkout_mock_gift_${n}` };
    SENT.push(gift);
    return { data: { startGiftCheckout: { transactionId: gift.checkoutId, checkoutUrl: PAY_PAGE, provider: PAYMENT_PROVIDER, giftId: gift.id } } };
  }
  return null;
};

export const SUBSCRIPTION_FIELDS = /\b(mySubscription|startSubscriptionCheckout|moveSubscription|cancelSubscription|resumeSubscription|changeSubscriptionPlan|keepSubscriptionPlan|subscriptionPortal|myReceivedGifts|mySentGifts|startGiftCheckout)\b/;
export { subAnswer };

// subscriptionAge(accountId) and GET /v1/accounts/{id}/subscription (owner request, 2026/12/22): the
// signed-in account follows MOCK_SUBSCRIPTION and MOCK_GIFTS; the first other account has a named
// gift running, the second an anonymous one, the rest never subscribed. Unknown accounts answer
// null (the REST route 404s); the caller drops blocked ones, as the API does for everyone else.
const summaryOf = (o) => ({ id: o.id, displayName: o.displayName, avatar: o.avatar ?? null, avatarCustom: null, avatarPlatform: o.avatar ?? null });
export const subscriptionAge = (id) => {
  const now = Date.now();
  const out = (streak, total, gift) => ({ subscribed: streak != null, since: streak != null ? iso(now - streak * DAY) : null, streakDays: streak ?? 0, totalDays: total, gift });
  if (id === ME_ID) {
    const running = RECEIVED.find((g) => g.state === 'RUNNING');
    const gift = running && !paid() ? { anonymous: !running.from, gifter: running.from ? summaryOf(OWNERS.find((o) => o.id === running.from.id) ?? OTHERS[0]) : null } : null;
    return subscribedNow() ? out(Math.min(SUB.days, 79), SUB.days, gift) : out(null, SUB.days, null);
  }
  const i = OTHERS.findIndex((o) => o.id === id);
  if (i < 0) return null;
  if (i === 0) return out(79, 143, { anonymous: false, gifter: summaryOf(OTHERS[1] ?? OWNERS[0]) });
  if (i === 1) return out(12, 12, { anonymous: true, gifter: null });
  return out(null, 0, null);
};
