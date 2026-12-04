import { describe, expect, it } from 'vitest';
import type { HubBilling, HubProgress, ReceivedGift } from '$lib/queries/subscription';
import { daysText, giftDays, giftEndText, giftLength, giftMessage, giftSpan, giftedBy, hubOf, ladder, money, offerOf, offerPrice, planName, stepProgress, yearlyDeal } from './hub';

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
  canManage: false,
  offers,
  giftOffers: [{ kind: 'MONTH', months: 1, days: 30, priceCents: 399, currency: 'USD' }],
  ...over,
});
const progress = (over: Partial<HubProgress> = {}): HubProgress => ({ subscribed: false, months: 0, steps: [0, 3, 6], nextStep: 3, totalDays: 0, currentCosmetics: [], ...over });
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
  it('marks reached steps and the next one, once each', () => {
    const rungs = ladder({ months: 4, steps: [3, 0, 6, 3], nextStep: 6 });
    expect(rungs.map((r) => [r.months, r.label, r.reached, r.next])).toEqual([
      [0, 'Every subscriber', true, false],
      [3, '3 months', true, false],
      [6, '6 months', false, true],
    ]);
    expect(ladder({ months: 0, steps: [1], nextStep: 1 })[0].label).toBe('1 month');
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
    expect(giftMessage('checkout_open', 'FALLBACK')).toMatch(/checkout open for the other plan/);
    expect(giftMessage('mystery', 'FALLBACK')).toBe('FALLBACK');
    expect(giftMessage(null, 'FALLBACK')).toBe('FALLBACK');
  });
  it('explains a gift that ended unpaid, and nothing for a good one', () => {
    for (const s of ['EXPIRED', 'MISMATCH', 'UNDELIVERABLE', 'REFUNDED']) expect(giftEndText(s)).toBeTruthy();
    expect(giftEndText('PAID')).toBeNull();
    expect(giftEndText('PENDING')).toBeNull();
  });
});
