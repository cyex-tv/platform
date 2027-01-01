// The mock's subscription page data: one mode per situation of the page, gifts, and the checkout.
import { afterEach, describe, expect, it, vi } from 'vitest';

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

async function mock(env = {}) {
  vi.resetModules();
  vi.unstubAllEnvs();
  for (const [k, v] of Object.entries({ PAYMENT_PROVIDER: 'polar', MOCK_PAY_DELAY: '0', ...env })) vi.stubEnv(k, v);
  const sub = await import('./mock/subscription.mjs');
  const { ME_ID, OWNERS } = await import('./mock/config.mjs');
  const ask = (field, v = {}) => sub.subAnswer(field, v, null, (f) => f === field, () => null);
  return { sub, ask, ME_ID, OWNERS };
}

describe('mock subscription modes', () => {
  it.each([
    ['none', 'NONE', false],
    ['active', 'ACTIVE', true],
    ['yearly', 'ACTIVE', true],
    ['canceling', 'CANCELING', true],
    ['past_due', 'PAST_DUE', true],
    ['ended', 'ENDED', false],
    ['gifted', 'NONE', true],
    ['gifted_paid', 'ACTIVE', true],
    ['trial', 'ACTIVE', true],
  ])('%s: state %s, subscribed %s', async (mode, state, subscribed) => {
    const { sub } = await mock({ MOCK_SUBSCRIPTION: mode });
    expect(sub.billingOut().state).toBe(state);
    expect(sub.subscribedNow()).toBe(subscribed);
  });

  it('a move keeps the paid time and says moved once it is through', async () => {
    const { sub, ask } = await mock({ MOCK_SUBSCRIPTION: 'active', MOCK_MOVE: '1', MOCK_PAY_DELAY: '-1' });
    const before = sub.billingOut();
    expect(before).toMatchObject({ canMove: true, moved: false });
    expect(ask('moveSubscription').data.moveSubscription.checkoutUrl).toBeTruthy();
    sub.settle();
    expect(sub.billingOut()).toMatchObject({ state: 'ACTIVE', canMove: false, moved: true, renewsAt: before.renewsAt });
    expect(ask('moveSubscription').errors[0].extensions.code).toBe('move_unavailable');
    expect((await mock({ MOCK_SUBSCRIPTION: 'active' })).sub.billingOut().canMove).toBe(false);
  });

  it('days given and gifts put the next charge off; when it is cancelled they move its end', async () => {
    const { sub, ask } = await mock({ MOCK_SUBSCRIPTION: 'active' });
    const before = sub.billingOut();
    expect(before).toMatchObject({ chargeMovedFrom: null, chargeMovingTo: null, nextChargeCents: 399 });
    sub.giveDays(30);
    const day = 86_400_000;
    const moved = sub.billingOut();
    expect(Math.round((Date.parse(moved.renewsAt) - Date.parse(before.renewsAt)) / day)).toBe(30);
    expect(moved.chargeMovedFrom).toBe(before.renewsAt);
    sub.takeDays(30);
    expect(sub.billingOut()).toMatchObject({ renewsAt: before.renewsAt, chargeMovedFrom: null });
    sub.giveDays(30);
    ask('cancelSubscription');
    expect(sub.billingOut()).toMatchObject({ renewsAt: null, chargeMovedFrom: null, nextChargeCents: null, paidUntil: moved.renewsAt });
    const waiting = (await mock({ MOCK_SUBSCRIPTION: 'active', MOCK_CHARGE: 'moving' })).sub;
    waiting.giveDays(7);
    expect(waiting.billingOut().chargeMovedFrom).toBeNull();
    expect(Date.parse(waiting.billingOut().chargeMovingTo)).toBeGreaterThan(Date.parse(waiting.billingOut().renewsAt));
  });

  it('offers both plans and both gifts, with prices; the options trim them', async () => {
    let { sub } = await mock();
    expect(sub.billingOut().offers.map((o) => o.plan)).toEqual(['MONTHLY', 'YEARLY']);
    expect(sub.billingOut().giftOffers.map((o) => o.kind)).toEqual(['MONTH', 'YEAR']);
    ({ sub } = await mock({ MOCK_OFFERS: 'monthly' }));
    expect(sub.billingOut().offers.map((o) => o.plan)).toEqual(['MONTHLY']);
    ({ sub } = await mock({ MOCK_OFFERS: 'nogifts' }));
    expect(sub.billingOut().giftOffers).toEqual([]);
    ({ sub } = await mock({ MOCK_OFFERS: 'noprices' }));
    expect(sub.billingOut().offers.every((o) => o.priceCents === null)).toBe(true);
  });

  it('unavailable has no offers and says so', async () => {
    const { sub } = await mock({ MOCK_SUBSCRIPTION: 'unavailable' });
    expect(sub.billingOut()).toMatchObject({ available: false, offers: [], giftOffers: [] });
  });

  it('gives gifts by MOCK_GIFTS: named, anonymous (no giver), queued and mixed', async () => {
    const answer = async (gifts) => (await (await mock({ MOCK_GIFTS: gifts })).ask('myReceivedGifts')).data.myReceivedGifts;
    expect((await answer('named'))[0]).toMatchObject({ anonymous: false, state: 'RUNNING' });
    expect((await answer('named'))[0].from.displayName).toBeTruthy();
    expect((await answer('anonymous'))[0]).toMatchObject({ anonymous: true, from: null, kind: 'YEAR' });
    expect((await answer('queued'))[0].state).toBe('QUEUED');
    expect((await answer('mixed')).map((g) => g.state).sort()).toEqual(['ENDED', 'QUEUED', 'QUEUED']);
    expect(await answer('none')).toEqual([]);
  });
});

describe('mock gift checkout', () => {
  it('starts a gift for someone else and pays it after the delay', async () => {
    const { ask, OWNERS, ME_ID } = await mock();
    const to = OWNERS.find((o) => o.id !== ME_ID);
    const started = (await ask('startGiftCheckout', { recipientId: to.id, kind: 'YEAR', anonymous: true })).data.startGiftCheckout;
    expect(started.checkoutUrl).toMatch(/^https:\/\/buy\.polar\.sh\//);
    await new Promise((r) => setTimeout(r, 5));
    const sent = (await ask('mySentGifts')).data.mySentGifts[0];
    expect(sent).toMatchObject({ id: started.giftId, kind: 'YEAR', anonymous: true, status: 'PAID', checkoutId: started.transactionId });
  });

  it('refuses yourself, a stranger and an unavailable gift, with the API’s codes', async () => {
    const { ask, ME_ID } = await mock();
    const code = (r) => r.errors[0].extensions.code;
    expect(code(await ask('startGiftCheckout', { recipientId: ME_ID, kind: 'MONTH', anonymous: false }))).toBe('self_gift');
    expect(code(await ask('startGiftCheckout', { recipientId: 'nobody', kind: 'MONTH', anonymous: false }))).toBe('recipient_not_found');
    const off = await mock({ MOCK_OFFERS: 'nogifts' });
    expect(code(await off.ask('startGiftCheckout', { recipientId: 'x', kind: 'MONTH', anonymous: false }))).toBe('gift_unavailable');
  });

  it('refuses a login that is no longer that account’s, and takes the right one or none', async () => {
    const { ask, OWNERS, ME_ID } = await mock();
    const { registerPeople } = await import('./mock/logins.mjs');
    const to = OWNERS.find((o) => o.id !== ME_ID);
    registerPeople(() => [{ account: to, identities: [{ platform: 'TWITCH', login: 'theirs' }] }]);
    const start = (shown) => ask('startGiftCheckout', { recipientId: to.id, kind: 'MONTH', anonymous: false, ...shown });
    expect((await start({ recipientPlatform: 'TWITCH', recipientLogin: 'moved' })).errors[0].extensions.code).toBe('recipient_not_found');
    expect((await start({ recipientPlatform: 'KICK', recipientLogin: 'theirs' })).errors[0].extensions.code).toBe('recipient_not_found');
    expect((await start({ recipientPlatform: 'TWITCH', recipientLogin: 'Theirs' })).data.startGiftCheckout.giftId).toBeTruthy();
    expect((await start({})).data.startGiftCheckout.giftId).toBeTruthy();
  });

  it('MOCK_GIFT_FAIL answers with that code; MOCK_GIFT_END ends the gift unpaid', async () => {
    const f = await mock({ MOCK_GIFT_FAIL: 'gift_limit_reached' });
    expect((await f.ask('startGiftCheckout', { recipientId: f.OWNERS[1].id, kind: 'MONTH', anonymous: false })).errors[0].extensions.code).toBe('gift_limit_reached');
    const e = await mock({ MOCK_GIFT_END: 'expired' });
    const to = e.OWNERS.find((o) => o.id !== e.ME_ID);
    await e.ask('startGiftCheckout', { recipientId: to.id, kind: 'MONTH', anonymous: false });
    await new Promise((r) => setTimeout(r, 5));
    expect((await e.ask('mySentGifts')).data.mySentGifts[0].status).toBe('EXPIRED');
  });
});

describe('mock subscribing, cancelling and resuming', () => {
  it('subscribes to the plan asked for, then cancel and resume flip the state', async () => {
    const { ask } = await mock();
    await ask('startSubscriptionCheckout', { plan: 'YEARLY' });
    await new Promise((r) => setTimeout(r, 5));
    // The payment lands on the next question, as the webhook would.
    expect((await ask('mySubscription')).data.mySubscription).toMatchObject({ state: 'ACTIVE', plan: 'YEARLY' });
    expect((await ask('cancelSubscription')).data.cancelSubscription.state).toBe('CANCELING');
    expect((await ask('resumeSubscription')).data.resumeSubscription.state).toBe('ACTIVE');
    expect((await ask('startSubscriptionCheckout', { plan: 'MONTHLY' })).errors[0].extensions.code).toBe('already_subscribed');
  });
});

describe('mock plan switch at the renewal', () => {
  it('schedules, takes back, and is refused while cancelling', async () => {
    const { ask } = await mock({ MOCK_SUBSCRIPTION: 'active' });
    const next = async () => (await ask('mySubscription')).data.mySubscription;
    expect((await ask('changeSubscriptionPlan', { plan: 'YEARLY' })).data.changeSubscriptionPlan).toMatchObject({ plan: 'MONTHLY', nextPlan: 'YEARLY' });
    expect((await next()).nextPlanAt).toBeTruthy();
    expect((await ask('keepSubscriptionPlan')).data.keepSubscriptionPlan.nextPlan).toBeNull();
    await ask('changeSubscriptionPlan', { plan: 'YEARLY' });
    // The plan it has already: the scheduled switch is cleared.
    expect((await ask('changeSubscriptionPlan', { plan: 'MONTHLY' })).data.changeSubscriptionPlan.nextPlan).toBeNull();
    await ask('cancelSubscription');
    expect((await ask('changeSubscriptionPlan', { plan: 'YEARLY' })).errors[0].extensions.code).toBe('subscription_canceling');
  });
});

describe('the cosmetics mock follows the subscription mock', () => {
  it.each([
    ['none', false],
    ['active', true],
    ['canceling', true],
    ['ended', false],
    ['gifted', true],
  ])('%s: the signed-in account is a subscriber: %s', async (mode, subscribed) => {
    const { ME_ID } = await mock({ MOCK_SUBSCRIPTION: mode });
    await import('./mock/shop.mjs'); // the server's load order (shop and cosmetics import each other)
    const cos = await import('./mock/cosmetics.mjs');
    expect(cos.isSubscriber(ME_ID)).toBe(subscribed);
    expect(Boolean(cos.subscriptionEnd(ME_ID))).toBe(subscribed);
  });
});

describe('the free trial (ADR 0055)', () => {
  const DAY = 86_400_000;

  it('trial mode: active, a trial, the first payment 14 days away', async () => {
    const { sub } = await mock({ MOCK_SUBSCRIPTION: 'trial' });
    const b = sub.billingOut();
    expect(b).toMatchObject({ state: 'ACTIVE', plan: 'MONTHLY', trial: true });
    expect(Date.parse(b.renewsAt) - Date.now()).toBeGreaterThan(13.9 * DAY);
    expect(Date.parse(b.renewsAt) - Date.now()).toBeLessThan(14.1 * DAY);
  });

  it('other modes are no trial', async () => {
    const { sub } = await mock({ MOCK_SUBSCRIPTION: 'active' });
    expect(sub.billingOut().trial).toBe(false);
  });

  // The server's load order (shop and cosmetics import each other).
  const shopWith = async () => {
    const { sub, ask } = await mock();
    const shop = await import('./mock/shop.mjs');
    const redeem = (code) => shop.shopAnswer('mutation { redeemCode(code: $code) { name } }', { code }, {}, false);
    const finish = () => shop.shopAnswer('mutation { mockFinishCheckout }', {}, {}, false);
    return { sub, ask, redeem, finish };
  };
  const confirmed = () => new Promise((done) => setTimeout(done, 5)); // the "webhook"

  it('a trial code answers a Stripe checkout held for 2 hours, and counts only once it is finished', async () => {
    const { sub, ask, redeem, finish } = await shopWith();
    const first = (await redeem('polar trial')).data.redeemCode;
    expect(first).toMatchObject({ subscriptionDays: 14, subscriptionEndsAt: null, badges: [], paints: [] });
    expect(first.checkout).toMatchObject({ provider: 'stripe' });
    expect(first.checkout.checkoutUrl).toMatch(/^https:\/\/checkout\.stripe\.com\//);
    expect(Math.abs(Date.parse(first.checkout.heldUntil) - Date.now() - 2 * 3_600_000)).toBeLessThan(5000);
    // The same code again while it is held: the same checkout and the same time.
    expect((await redeem('POLAR-TRIAL')).data.redeemCode.checkout).toEqual(first.checkout);
    await confirmed();
    expect((await ask('mySubscription')).data.mySubscription.state).toBe('NONE');
    expect((await finish()).errors).toBeUndefined();
    await confirmed();
    const b = (await ask('mySubscription')).data.mySubscription;
    expect(b).toMatchObject({ state: 'ACTIVE', trial: true });
    expect(Date.parse(b.renewsAt) - Date.now()).toBeGreaterThan(13.9 * DAY);
    expect((await redeem('POLAR-TRIAL')).errors[0].extensions.code).toBe('already_redeemed');
    expect(sub.trialPending()).toBe(false);
  });

  it('the hold never runs past the code’s end, and is dropped after it', async () => {
    const { redeem, finish } = await shopWith();
    const held = (await redeem('TRIAL-SOON')).data.redeemCode.checkout;
    const left = Date.parse(held.heldUntil) - Date.now();
    expect(left).toBeLessThanOrEqual(45 * 60_000);
    expect(left).toBeGreaterThan(44 * 60_000);
    vi.useFakeTimers({ now: Date.parse(held.heldUntil) + 1 });
    try {
      expect((await redeem('TRIAL-SOON')).errors[0].extensions.code).toBe('code_expired');
      expect((await finish()).errors[0].extensions.code).toBe('not_found');
    } finally {
      vi.useRealTimers();
    }
  });

  it('a single-use code held by someone else is free again after their hold', async () => {
    const { redeem } = await shopWith();
    expect((await redeem('TRIAL-BUSY')).errors[0].extensions.code).toBe('code_held');
    vi.useFakeTimers({ now: Date.now() + 2 * 3_600_000 + 1000 });
    try {
      expect((await redeem('TRIAL-BUSY')).data.redeemCode.checkout.provider).toBe('stripe');
    } finally {
      vi.useRealTimers();
    }
  });

  it('a code without a checkout of its own can be given at once', async () => {
    await mock();
    const shop = await import('./mock/shop.mjs');
    const redeem = (code) => shop.shopAnswer('mutation { redeemCode(code: $code) { name } }', { code }, {}, false);
    const given = (await redeem('GIVEN-30')).data.redeemCode;
    expect(given).toMatchObject({ checkout: null, subscriptionDays: 30 });
    expect(given.subscriptionEndsAt).toBeTruthy();
  });
});

describe('mock sub age', () => {
  it('follows the mode for you and has fixed samples for others', async () => {
    const { sub, ME_ID, OWNERS } = await mock({ MOCK_SUBSCRIPTION: 'gifted', MOCK_GIFTS: 'named' });
    const mine = sub.subscriptionAge(ME_ID);
    expect(mine.subscribed).toBe(true);
    expect(mine.gift.anonymous).toBe(false);
    expect(mine.gift.gifter.id).toBeTruthy();
    const named = sub.subscriptionAge(OWNERS[1].id);
    expect(named).toMatchObject({ subscribed: true, streakDays: 79, totalDays: 143, gift: { anonymous: false } });
    expect(sub.subscriptionAge(OWNERS[2].id).gift).toEqual({ anonymous: true, gifter: null });
    expect(sub.subscriptionAge('nobody')).toBeNull();
    const none = await mock({ MOCK_SUBSCRIPTION: 'none' });
    expect(none.sub.subscriptionAge(none.ME_ID)).toEqual({ subscribed: false, since: null, streakDays: 0, totalDays: 0, gift: null });
  });
});
