// The mock's subscription page data: one mode per situation of the page, gifts, and the checkout.
import { afterEach, describe, expect, it, vi } from 'vitest';

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

async function mock(env = {}) {
  vi.resetModules();
  vi.unstubAllEnvs();
  for (const [k, v] of Object.entries({ PAYMENT_PROVIDER: 'polar', MOCK_PADDLE_DELAY: '0', ...env })) vi.stubEnv(k, v);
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
  ])('%s: state %s, subscribed %s', async (mode, state, subscribed) => {
    const { sub } = await mock({ MOCK_SUBSCRIPTION: mode });
    expect(sub.billingOut().state).toBe(state);
    expect(sub.subscribedNow()).toBe(subscribed);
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
