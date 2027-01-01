import { describe, expect, it } from 'vitest';
import type { HubBilling, HubProgress, ReceivedGift } from '$lib/queries/subscription';
import { chargeNote, daysText, giftDays, slotsText, giftEndText, giftLength, giftMessage, giftSpan, giftedBy, headline, hubOf, ladder, money, monthCosmetics, nextCharge, offerOf, offerPrice, planName, queuedPast, stepDays, stepPercent, stepProgress, stepTime, untilText, yearlyDeal } from './hub';

const offers = [
  { plan: 'MONTHLY' as const, priceCents: 399, currency: 'USD' },
  { plan: 'YEARLY' as const, priceCents: 3990, currency: 'USD' },
];
const billing = (over: Partial<HubBilling> = {}): HubBilling => ({
  available: true,
  state: 'NONE',
  plan: null,
  paidUntil: null,
  renewsAt: null,
  canManage: false, canMove: false, moved: false,
  trial: false,
  chargeMovedFrom: null, chargeMovingTo: null, nextChargeCents: 399, nextChargeCurrency: 'USD',
  nextPlan: null,
  nextPlanAt: null,
  offers,
  giftOffers: [{ kind: 'MONTH', months: 1, days: 30, priceCents: 399, currency: 'USD' }],
  ...over,
});
const progress = (over: Partial<HubProgress> = {}): HubProgress => ({ changesInSeconds: null, subscribed: false, months: 0, steps: [0, 3, 6], nextStep: 3, totalDays: 0, currentCosmetics: [], reachedStep: null, reachedCosmetics: [], nextCosmetics: [], nextStepAt: null, reachedPending: 0, nextRunAt: '2026-12-10T11:00:00Z', ...over });
const gift = (state: ReceivedGift['state'], over: Partial<ReceivedGift> = {}): ReceivedGift => ({
  id: 'g' + Math.random(),
  kind: 'MONTH',
  from: { id: 'u1', displayName: 'Ana', login: 'ana', platform: 'TWITCH', avatar: null },
  anonymous: false,
  startsAt: '2026-12-01T10:00:00Z',
  endsAt: '2026-12-31T10:00:00Z',
  state,
  ...over,
});

describe('hubOf: which of the situations this is', () => {
  it('never subscribed', () => {
    const h = hubOf(billing(), progress(), []);
    expect(h).toMatchObject({ key: 'none', paid: false, running: false, canSubscribe: true, canGift: true, until: null });
  });
  it('Polar not set up and no history', () => {
    const h = hubOf(billing({ available: false, offers: [], giftOffers: [] }), progress(), []);
    expect(h).toMatchObject({ key: 'unavailable', canSubscribe: false, canGift: false });
  });
  it('Polar not set up but there is history: lapsed, not unavailable', () => {
    expect(hubOf(billing({ available: false, offers: [] }), progress({ totalDays: 40 }), []).key).toBe('lapsed');
  });
  it('monthly and yearly', () => {
    const active = { state: 'ACTIVE' as const, paidUntil: '2027-01-01T00:00:00Z', renewsAt: '2027-01-01T00:00:00Z' };
    expect(hubOf(billing({ ...active, plan: 'MONTHLY' }), progress({ subscribed: true }), [])).toMatchObject({ key: 'monthly', paid: true, running: true, canSubscribe: false, until: active.paidUntil });
    expect(hubOf(billing({ ...active, plan: 'YEARLY' }), progress({ subscribed: true }), []).key).toBe('yearly');
  });
  it('cancelled but still running, and past due', () => {
    expect(hubOf(billing({ state: 'CANCELING', plan: 'MONTHLY', paidUntil: '2027-01-01T00:00:00Z' }), progress({ subscribed: true }), []).key).toBe('canceling');
    expect(hubOf(billing({ state: 'PAST_DUE', plan: 'MONTHLY' }), progress({ subscribed: true }), []).key).toBe('past_due');
  });
  it('gifted only: running and queued, and the end is the last queued one', () => {
    const run = gift('RUNNING');
    const next = gift('QUEUED', { startsAt: '2026-12-31T10:00:00Z', endsAt: '2027-01-30T10:00:00Z' });
    const h = hubOf(billing(), progress({ subscribed: true }), [next, run]);
    expect(h).toMatchObject({ key: 'gifted', paid: false, running: true, runningGift: run, queued: [next], until: '2027-01-30T10:00:00Z', canSubscribe: true });
  });
  it('paid and gifted', () => {
    const h = hubOf(billing({ state: 'ACTIVE', plan: 'MONTHLY', paidUntil: '2027-02-15T00:00:00Z' }), progress({ subscribed: true }), [gift('RUNNING')]);
    expect(h.key).toBe('gifted_paid');
    expect(h.until).toBe('2027-02-15T00:00:00Z');
  });
  it('time running without a gift or a payment (a code, a campaign) is given time, not lapsed', () => {
    expect(hubOf(billing({ state: 'ENDED' }), progress({ subscribed: true, totalDays: 18 }), [])).toMatchObject({ key: 'gifted', running: true, canSubscribe: true });
  });

  it('lapsed: ended, nothing running, old gifts listed newest first', () => {
    const a = gift('ENDED', { endsAt: '2026-10-01T00:00:00Z' });
    const b = gift('REFUNDED', { endsAt: '2026-11-01T00:00:00Z' });
    const h = hubOf(billing({ state: 'ENDED' }), progress({ totalDays: 60 }), [a, b]);
    expect(h).toMatchObject({ key: 'lapsed', running: false, canSubscribe: true });
    expect(h.past).toEqual([b, a]);
  });
});

describe('money: USD reads $3.99, other currencies keep the site format', () => {
  it('writes USD symbol first with a decimal point and comma thousands', () => {
    expect(money(399, 'USD')).toBe('$3.99');
    expect(money(3990, 'usd')).toBe('$39.90');
    expect(money(123450, 'USD')).toBe('$1,234.50');
    expect(money(100000000, 'USD')).toBe('$1,000,000.00');
    expect(money(5, 'USD')).toBe('$0.05');
  });
  it('keeps the existing format for other currencies and says Free for zero', () => {
    expect(money(399, 'EUR')).toBe('3,99 €');
    expect(money(123456, 'EUR')).toBe('1.234,56 €');
    expect(money(399, 'CHF')).toBe('3,99 CHF');
    expect(money(0, 'USD')).toBe('Free');
    expect(money(0, 'EUR')).toBe('Free');
  });
});

describe('prices and wording', () => {
  it('finds the offer and writes the price, or says it is read at checkout', () => {
    expect(offerOf({ offers }, 'YEARLY')?.priceCents).toBe(3990);
    expect(offerOf({ offers: [] }, 'YEARLY')).toBeNull();
    expect(offerPrice(offers[0])).toBe('$3.99');
    expect(offerPrice({ priceCents: 0, currency: 'USD' })).toBe('Price at checkout');
    expect(offerPrice(null)).toBe('Price at checkout');
  });
  it('says "12 months for the price of 10" from the two prices, and only when it is cheaper', () => {
    expect(yearlyDeal(offers)).toBe('12 months for the price of 10');
    expect(yearlyDeal([offers[0], { ...offers[1], priceCents: 4788 }])).toBeNull();
    expect(yearlyDeal([offers[0]])).toBeNull();
    expect(yearlyDeal([{ ...offers[0], priceCents: 0 }, offers[1]])).toBeNull();
  });
  it('names plans, lengths and givers', () => {
    expect(planName('YEARLY')).toBe('Yearly');
    expect(planName(null)).toBe('Monthly');
    expect(giftLength('YEAR')).toBe('1 year');
    expect(giftDays('MONTH')).toBe(30);
    expect(giftDays('YEAR')).toBe(365);
    expect(giftedBy(gift('RUNNING'))).toBe('Gifted by Ana');
    expect(giftedBy(gift('RUNNING', { from: null, anonymous: true }))).toBe('Anonymous gift');
    expect(giftedBy(gift('RUNNING', { anonymous: true }))).toBe('Anonymous gift');
    expect(daysText(1)).toBe('1 day');
    expect(daysText(1234)).toBe('1.234 days');
  });
  it('writes a gift span in the cyex date format', () => {
    expect(giftSpan(gift('RUNNING', { startsAt: '2026-12-24T18:30:00Z', endsAt: '2027-01-23T18:30:00Z' }))).toMatch(/^2026\/12\/2\d \d\d:\d\d to 2027\/01\/2\d \d\d:\d\d$/);
  });
});

describe('the month ladder', () => {
  const cos = (id: string) => ({ kind: 'BADGE' as const, id, name: id, badge: null, paint: null });
  it('shows only the step you have and the next one, with their cosmetics', () => {
    const l = ladder(progress({ months: 4, steps: [0, 3, 6, 12], nextStep: 6, reachedStep: 3, reachedCosmetics: [cos('a')], nextCosmetics: [cos('b'), cos('c')] }));
    expect(l.have).toMatchObject({ months: 3, label: '3 months', reached: true });
    expect(l.have.cosmetics.map((c) => c.id)).toEqual(['a']);
    expect(l.next).toMatchObject({ months: 6, label: '6 months', reached: false });
    expect(l.next?.cosmetics.map((c) => c.id)).toEqual(['b', 'c']);
  });
  it('reads "Every subscriber" below the first step and "1 month" for a single one', () => {
    expect(ladder(progress({ reachedStep: null, nextStep: 1 })).have.label).toBe('Every subscriber');
    expect(ladder(progress({ reachedStep: 0, nextStep: 1 })).have.label).toBe('Every subscriber');
    expect(ladder(progress({ reachedStep: 0, nextStep: 1 })).next?.label).toBe('1 month');
  });
  it("keeps the step's streak badge out of this month's cosmetics and under the step you have", () => {
    const paint = { ...cos('p'), kind: 'PAINT' as const };
    const p = progress({ reachedStep: 1, nextStep: 2, currentCosmetics: [paint, cos('a')], reachedCosmetics: [cos('a')], nextCosmetics: [cos('c')] });
    expect(monthCosmetics(p).map((c) => c.id)).toEqual(['p']);
    expect(ladder(p).have.cosmetics.map((c) => c.id)).toEqual(['a']);
  });
  it('has no next row once every step is reached', () => {
    const l = ladder(progress({ months: 20, steps: [0, 12], nextStep: null, reachedStep: 12, reachedCosmetics: [cos('a')] }));
    expect(l.next).toBeNull();
    expect(l.have.label).toBe('12 months');
  });
  it('measures progress between the last reached step and the next', () => {
    expect(stepProgress({ months: 3, steps: [0, 3, 6], nextStep: 6 })).toBe(0);
    expect(stepProgress({ months: 4, steps: [0, 3, 6], nextStep: 6 })).toBeCloseTo(1 / 3);
    expect(stepProgress({ months: 4, steps: [0, 3, 6], nextStep: 6 }, 15)).toBeCloseTo(1.5 / 3);
    expect(stepProgress({ months: 9, steps: [0, 3, 6], nextStep: null })).toBe(1);
  });
});

describe('error sentences', () => {
  it('maps every code the API can give to a plain sentence', () => {
    for (const code of ['gift_unavailable', 'plan_unavailable', 'self_gift', 'recipient_not_found', 'gift_limit_reached', 'too_many_open_gifts', 'checkout_open', 'already_subscribed', 'subscription_unavailable', 'rate_limited', 'signed_out']) {
      expect(giftMessage(code, 'FALLBACK')).not.toBe('FALLBACK');
    }
    expect(giftMessage('checkout_open', 'FALLBACK')).toMatch(/another checkout open/);
    expect(giftMessage('mystery', 'FALLBACK')).toBe('FALLBACK');
    expect(giftMessage(null, 'FALLBACK')).toBe('FALLBACK');
  });
  it('explains a gift that ended unpaid, and nothing for a good one', () => {
    for (const s of ['EXPIRED', 'MISMATCH', 'UNDELIVERABLE', 'REFUNDED']) expect(giftEndText(s)).toBeTruthy();
    expect(giftEndText('PAID')).toBeNull();
    expect(giftEndText('PENDING')).toBeNull();
  });
});

describe('the next charge (ADR 0117)', () => {
  const on = (over: Partial<HubBilling> = {}) => billing({ state: 'ACTIVE', plan: 'MONTHLY', renewsAt: '2027-02-14T12:00:00Z', paidUntil: '2027-02-14T12:00:00Z', ...over });

  it('is a day and, when it is known, an amount', () => {
    expect(nextCharge(on())).toBe('2027/02/14 · $3.99');
    expect(nextCharge(on({ nextChargeCents: null, nextChargeCurrency: null }))).toBe('2027/02/14');
    // Nobody who doesn't renew is told of a charge.
    expect(nextCharge(on({ state: 'CANCELING', renewsAt: null }))).toBe('');
    expect(nextCharge(on({ state: 'PAST_DUE', renewsAt: null }))).toBe('');
  });

  it('says why it moved, or that it is about to', () => {
    expect(chargeNote(on())).toBeNull();
    expect(chargeNote(on({ chargeMovedFrom: '2027-01-15T12:00:00Z' }))).toBe('Your free days come first, so the charge moved from 2027/01/15.');
    expect(chargeNote(on({ chargeMovingTo: '2027-03-16T12:00:00Z' }))).toMatch(/^Your free days come first: the next charge moves to 2027\/03\/16\./);
    // A refund: back towards today.
    expect(chargeNote(on({ chargeMovedFrom: '2027-01-15T12:00:00Z', chargeMovingTo: '2027-01-20T12:00:00Z' }))).toMatch(/^Free days were taken back: the next charge moves to 2027\/01\/20\./);
    expect(chargeNote(on({ state: 'CANCELING', renewsAt: null, chargeMovedFrom: '2027-01-15T12:00:00Z' }))).toBeNull();
  });

  it('only calls time queued behind a charge when a day or more of it is', () => {
    expect(queuedPast(on(), '2027-02-15T12:00:00Z')).toBe(false);
    expect(queuedPast(on(), '2027-03-16T12:00:00Z')).toBe(true);
    expect(queuedPast(on({ state: 'CANCELING', renewsAt: null }), '2027-03-16T12:00:00Z')).toBe(false);
  });
});

describe('the page headline', () => {
  const NOW = Date.parse('2026-12-04T12:00:00Z');
  const b = (over: Partial<HubBilling> = {}): HubBilling => ({ available: true, state: 'NONE', plan: null, paidUntil: null, renewsAt: null, canManage: false, canMove: false, moved: false, trial: false, chargeMovedFrom: null, chargeMovingTo: null, nextChargeCents: 399, nextChargeCurrency: 'USD', nextPlan: null, nextPlanAt: null, offers: [{ plan: 'MONTHLY', priceCents: 399, currency: 'USD' }], giftOffers: [], ...over });

  it('counts down in the largest unit that fits', () => {
    expect(untilText('2027-01-04T12:00:00Z', NOW)).toBe('31 days');
    expect(untilText('2026-12-06T12:00:00Z', NOW)).toBe('2 days');
    expect(untilText('2026-12-05T17:00:00Z', NOW)).toBe('29 hours');
    expect(untilText('2026-12-04T13:00:00Z', NOW)).toBe('1 hour');
    expect(untilText('2026-12-04T12:20:00Z', NOW)).toBe('under an hour');
    expect(untilText('2026-12-04T11:00:00Z', NOW)).toBeNull();
    expect(untilText(null, NOW)).toBeNull();
  });

  it('says where the subscription stands', () => {
    const active = b({ state: 'ACTIVE', plan: 'YEARLY', renewsAt: '2027-01-04T12:00:00Z', paidUntil: '2027-01-04T12:00:00Z' });
    expect(headline(hubOf(active, null, []), active, NOW)).toMatchObject({ title: 'Renews in 31 days' });
    expect(headline(hubOf(active, null, []), active, NOW).line).toMatch(/^Yearly plan, next charge on 2027\/01\/04$/);
    const ending = b({ state: 'CANCELING', plan: 'MONTHLY', paidUntil: '2026-12-06T12:00:00Z' });
    expect(headline(hubOf(ending, null, []), ending, NOW).title).toBe('Ends in 2 days');
    const failed = b({ state: 'PAST_DUE', plan: 'MONTHLY', paidUntil: '2026-12-06T12:00:00Z' });
    expect(headline(hubOf(failed, null, []), failed, NOW).title).toBe('Payment failed');
    expect(headline(hubOf(b(), null, []), b(), NOW).title).toBe('Subscribe to cyex.tv');
    const ended = b({ state: 'ENDED' });
    expect(headline(hubOf(ended, null, []), ended, NOW).title).toBe('Pick up where you left off');
    const off = b({ available: false, offers: [] });
    expect(headline(hubOf(off, null, []), off, NOW).title).toBe('Payments aren’t available');
  });

  it('a free trial says when the first payment comes, and that cancelling ends it without one', () => {
    const trial = b({ state: 'ACTIVE', plan: 'MONTHLY', trial: true, renewsAt: '2026-12-18T12:00:00Z', paidUntil: '2026-12-18T12:00:00Z' });
    expect(headline(hubOf(trial, null, []), trial, NOW).title).toBe('Free trial: first payment in 14 days');
    expect(headline(hubOf(trial, null, []), trial, NOW).line).toMatch(/^Monthly plan, nothing is charged until 2026\/12\/18/);
    const late = { ...trial, renewsAt: '2026-12-04T11:00:00Z' };
    expect(headline(hubOf(late, null, []), late, NOW).title).toBe('Free trial');
    const cancelled = b({ state: 'CANCELING', plan: 'MONTHLY', trial: true, paidUntil: '2026-12-18T12:00:00Z' });
    expect(headline(hubOf(cancelled, null, []), cancelled, NOW).title).toBe('Free trial ends in 14 days');
    expect(headline(hubOf(cancelled, null, []), cancelled, NOW).line).toMatch(/^It doesn’t renew, so nothing is charged\. Yours until 2026\/12\/18/);
  });

  it('a renewal time that has passed still reads as renewing', () => {
    const late = b({ state: 'ACTIVE', plan: 'MONTHLY', renewsAt: '2026-12-04T11:00:00Z', paidUntil: '2026-12-04T11:00:00Z' });
    expect(headline(hubOf(late, null, []), late, NOW).title).toBe('Renewing');
  });
});

describe('the emote slots line', () => {
  it('names the slots, the next step and its date, or the most', () => {
    expect(slotsText(null)).toBeNull();
    const nextAt = new Date(2027, 0, 12, 15).toISOString();
    expect(slotsText({ unlocked: 1100, max: 2500, next: 1150, nextAt })).toBe('1.100 · 1.150 on 2027/01/12');
    expect(slotsText({ unlocked: 1100, max: 2500, next: 1150, nextAt: null })).toBe('1.100');
    expect(slotsText({ unlocked: 2500, max: 2500, next: null, nextAt: null })).toBe('2.500, the most');
  });
});

describe('stepTime: the way to the next step in days', () => {
  const now = Date.parse('2026-12-10T12:00:00Z');
  const day = 86_400_000;
  it('counts a step as its months less one, the running month included', () => {
    expect(stepDays(0)).toBe(0);
    expect(stepDays(1)).toBe(0);
    expect(stepDays(2)).toBe(30);
    expect(stepDays(6)).toBe(150);
  });
  it('takes the days left from when the running period reaches the step', () => {
    const at = new Date(now + 25 * day - 3_600_000).toISOString();
    expect(stepTime(progress({ subscribed: true, reachedStep: 1, nextStep: 2, totalDays: 5, nextStepAt: at }), now)).toEqual({ left: 25, span: 30, done: 5, due: false });
  });
  it('says the step is due once its time has passed (the next run gives it)', () => {
    const at = new Date(now - 60_000).toISOString();
    expect(stepTime(progress({ subscribed: true, reachedStep: 1, nextStep: 2, totalDays: 30, nextStepAt: at }), now)).toEqual({ left: 0, span: 30, done: 30, due: true });
  });
  it('without a running period, counts the days still missing', () => {
    expect(stepTime(progress({ reachedStep: 3, nextStep: 6, totalDays: 70 }), now)).toEqual({ left: 80, span: 90, done: 10, due: false });
  });
  it('has nothing to show once every step is reached', () => {
    expect(stepTime(progress({ nextStep: null }), now)).toBeNull();
  });
});

describe('the percent on the ladder', () => {
  const way = (done: number, span: number, due = false) => stepPercent({ left: span - done, span, done, due });
  it('is whole, rounded down, and never 100 before the step is there', () => {
    expect([way(0, 90), way(15, 90), way(89, 90), way(90, 90), way(90, 90, true), way(0, 1)]).toEqual([0, 16, 98, 99, 100, 0]);
  });
});
