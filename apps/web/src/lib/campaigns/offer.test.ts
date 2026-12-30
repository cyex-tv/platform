import { describe, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import { changesOffers, claimMessage, claimable, copyOf, daysText, endText, giftCopy, isTrial, newlyGiven, pageOffers, popupAllowedOn, popupOffer, renewText, shouldShow, startText, trialText, unthanked, type Offer } from './offer';

const offer = (over: Partial<Offer> = {}): Offer => ({
  campaignId: 'c1',
  title: 'Your first month is on us',
  reward: 'SUBSCRIPTION_TRIAL',
  body: 'You brought your emotes over. Try everything a subscription gives, free for 30 days.',
  trialDays: 30,
  autoRenew: false,
  endsAt: '2026-12-31T12:00:00Z',
  state: 'ELIGIBLE',
  dismissed: false,
  reason: null,
  ...over,
});

describe('moving to Stripe (ADR 0106)', () => {
  const move = (over: Partial<Offer> = {}) => offer({ trigger: 'PROVIDER_MOVE', title: 'Move to Stripe', body: null, autoRenew: true, endsAt: null, moves: true, firstPaymentAt: '2027-01-23T18:30:00Z', ...over });

  it('a subscription that moves: the days on top, the first payment and what happens at Polar', () => {
    const c = copyOf(move());
    expect(c.text).toContain('your subscription carries on, with 30 days free');
    expect(c.facts.map((f) => f.text)).toEqual(['30 days free on top', 'First payment on 2027/01/23', 'Renews after that, cancel any time']);
    expect(c.fine).toContain('Nothing is charged before 2027/01/23.');
    expect(c.fine).toContain('Polar stops by itself');
    expect(c.action).toBe('Move my subscription');
  });

  it('nothing to move: it starts a subscription and doesn’t speak of one at Polar', () => {
    const c = copyOf(move({ moves: false }));
    expect(c.action).toBe('Get 30 days free');
    expect(JSON.stringify(c)).not.toContain('Polar');
    expect(c.facts[2].text).toBe('Renews monthly after that, cancel any time');
  });

  it('half done: finish moving', () => {
    const c = copyOf(move({ state: 'PENDING' }));
    expect([c.heading, c.action]).toEqual(['Finish moving to Stripe', 'Finish moving']);
  });
});

describe('which offer shows', () => {
  it('only ELIGIBLE and PENDING can be claimed', () => {
    expect(claimable(offer())).toBe(true);
    expect(claimable(offer({ state: 'PENDING' }))).toBe(true);
    expect(claimable(offer({ state: 'CLAIMED' }))).toBe(false);
    expect(claimable(offer({ state: 'NOT_ELIGIBLE' }))).toBe(false);
  });

  it('the pop-up leaves out what was put away, claimed or can’t be taken', () => {
    expect(popupOffer(null)).toBeNull();
    expect(popupOffer([])).toBeNull();
    expect(popupOffer([offer({ dismissed: true })])).toBeNull();
    expect(popupOffer([offer({ state: 'CLAIMED' }), offer({ campaignId: 'c2', state: 'NOT_ELIGIBLE', reason: 'No.' })])).toBeNull();
    expect(popupOffer([offer({ dismissed: true }), offer({ campaignId: 'c2' })])?.campaignId).toBe('c2');
  });

  it('a started checkout comes first, then the offer that ends soonest', () => {
    const late = offer({ campaignId: 'late', endsAt: '2027-02-01T00:00:00Z' });
    const soon = offer({ campaignId: 'soon', endsAt: '2027-01-01T00:00:00Z' });
    const open = offer({ campaignId: 'open', endsAt: null });
    const pending = offer({ campaignId: 'pending', state: 'PENDING', endsAt: '2027-03-01T00:00:00Z' });
    expect(popupOffer([open, late, soon])?.campaignId).toBe('soon');
    expect(popupOffer([open, late, soon, pending])?.campaignId).toBe('pending');
  });

  it('the subscription page keeps every offer, put away or not', () => {
    expect(pageOffers([offer({ dismissed: true }), offer({ campaignId: 'c2' })])).toHaveLength(2);
    expect(pageOffers([offer({ state: 'CLAIMED' })])).toEqual([]);
    expect(pageOffers([offer({ state: 'NOT_ELIGIBLE' })])).toEqual([]);
  });
});

describe('where and when the pop-up opens', () => {
  it('not on staff, sign-in or subscription pages', () => {
    for (const p of ['/', '/emotes', '/users/abc', '/me/cosmetics', '/me/settings', '/shop', '/administrator', '/activated-sets']) expect(popupAllowedOn(p)).toBe(true);
    for (const p of ['/admin', '/admin/campaigns', '/signin', '/authorize/x', '/activate', '/restore', '/redeem', '/me/subscription', '/me/subscription/']) expect(popupAllowedOn(p)).toBe(false);
  });

  it('signed in, not shown yet in this page load, nothing claiming, an offer', () => {
    const base = { offer: offer(), path: '/', shown: false, busy: false, signedIn: true };
    expect(shouldShow(base)).toBe(true);
    expect(shouldShow({ ...base, shown: true })).toBe(false);
    expect(shouldShow({ ...base, busy: true })).toBe(false);
    expect(shouldShow({ ...base, signedIn: false })).toBe(false);
    expect(shouldShow({ ...base, offer: null })).toBe(false);
    expect(shouldShow({ ...base, path: '/admin/users' })).toBe(false);
  });
});

describe('what a Polar trial says', () => {
  it('the trial, renewal and the end of the offer', () => {
    expect(trialText(30)).toBe('30-day free trial');
    expect(trialText(1000)).toBe('1.000-day free trial');
    expect(renewText(false)).toBe('Doesn’t renew unless you turn it on');
    expect(renewText(true)).toMatch(/^Renews monthly/);
    expect(endText(null)).toBeNull();
    expect(endText('2026-12-31T12:00:00Z')).toBe('Offer ends 2026/12/31');
  });

  it('eligible: the campaign’s own title and text, and a month says "free month"', () => {
    const c = copyOf(offer());
    expect(c.kicker).toBe('Free trial');
    expect(c.heading).toBe('Your first month is on us');
    expect(c.text).toMatch(/^You brought your emotes over/);
    expect(c.facts.map((f) => f.text)).toEqual(['30-day free trial', 'Doesn’t renew unless you turn it on', 'Offer ends 2026/12/31']);
    expect(c.action).toBe('Claim your free month');
    expect(c.fine).toMatch(/Nothing is charged/);
  });

  it('other lengths, no text and no end', () => {
    const c = copyOf(offer({ trialDays: 14, body: null, endsAt: null, autoRenew: true }));
    expect(c.action).toBe('Claim your 14-day trial');
    expect(c.text).toBe('Try everything a subscription gives, free for 14 days.');
    expect(c.facts.map((f) => f.icon)).toEqual(['gift', 'refresh']);
    expect(c.fine).toMatch(/cancel before it ends/);
  });

  it('with time running: when the trial starts, after that time (ADR 0085)', () => {
    expect(startText(null)).toBeNull();
    expect(startText('2027-01-15T09:00:00Z')).toBe('Starts after your current time ends on 2027/01/15');
    const c = copyOf(offer({ trialStartsAt: '2027-01-15T09:00:00Z' }));
    expect(c.facts.map((f) => f.text)).toEqual([
      '30-day free trial',
      'Starts after your current time ends on 2027/01/15',
      'Doesn’t renew unless you turn it on',
      'Offer ends 2026/12/31',
    ]);
    expect(copyOf(offer({ trialStartsAt: '2027-01-15T09:00:00Z', state: 'PENDING' })).facts[1].text).toMatch(/^Starts after your current time ends/);
    // Days given at once say nothing about it.
    expect(copyOf(offer({ reward: 'SUBSCRIPTION_DAYS', trialStartsAt: '2027-01-15T09:00:00Z' })).facts.map((f) => f.text)).not.toContain('Starts after your current time ends on 2027/01/15');
  });

  it('pending: "Finish claiming your 30-day trial", and the button resumes', () => {
    const c = copyOf(offer({ state: 'PENDING' }));
    expect(c.heading).toBe('Finish claiming your 30-day trial');
    expect(c.action).toBe('Finish claiming');
    expect(c.text).toMatch(/didn’t finish/);
  });
});

describe('days given at once (ADR 0081)', () => {
  const days = (over: Partial<Offer> = {}) => offer({ reward: 'SUBSCRIPTION_DAYS', ...over });

  it('an offer without a reward (an older answer) is days', () => {
    expect(isTrial(days())).toBe(false);
    expect(isTrial(offer({ reward: undefined }))).toBe(false);
    expect(isTrial(offer())).toBe(true);
  });

  it('says no card and nothing renews, and the button gets the days', () => {
    const c = copyOf(days());
    expect(daysText(30)).toBe('30 free days');
    expect(daysText(1)).toBe('1 free day');
    expect(c.kicker).toBe('A thank-you');
    expect(c.heading).toBe('Your first month is on us');
    expect(c.facts.map((f) => f.text)).toEqual(['30 free days', 'No card, nothing to cancel', 'Offer ends 2026/12/31']);
    expect(c.action).toBe('Get your 30 free days');
    expect(c.fine).toMatch(/Nothing renews and nothing is ever charged/);
    expect(c.fine).not.toMatch(/card at checkout/);
    expect(copyOf(days({ body: null, trialDays: 14 })).text).toMatch(/14 days of everything a subscription gives/);
  });

  it('the thank-you, once given', () => {
    const c = giftCopy(days({ state: 'CLAIMED' }));
    expect(c.heading).toBe('30 free days of cyex.tv are yours');
    expect(c.action).toBe('See your subscription');
    expect(c.facts.map((f) => f.icon)).toEqual(['gift', 'check']);
  });

  it('newly given: offers that turned CLAIMED between two reads', () => {
    const before = [days({ campaignId: 'a' }), days({ campaignId: 'b', state: 'CLAIMED' })];
    const after = [days({ campaignId: 'a', state: 'CLAIMED' }), days({ campaignId: 'b', state: 'CLAIMED' }), days({ campaignId: 'c', state: 'CLAIMED' })];
    expect(newlyGiven(before, after).map((o) => o.campaignId)).toEqual(['a', 'c']);
    expect(newlyGiven(after, after)).toEqual([]);
    expect(newlyGiven(before, null)).toEqual([]);
  });
});

describe('claim errors', () => {
  it('each code has its sentence; not eligible keeps the server’s', () => {
    expect(claimMessage(new ApiError('x', 'campaign_ended'))).toBe('This offer has ended.');
    expect(claimMessage(new ApiError('x', 'campaign_claimed'))).toMatch(/claimed this offer already/);
    expect(claimMessage(new ApiError('This offer is for accounts that haven’t had a subscription yet.', 'campaign_not_eligible'))).toBe(
      'This offer is for accounts that haven’t had a subscription yet.',
    );
    expect(claimMessage(new ApiError('x', 'already_subscribed'))).toMatch(/already have a subscription/);
    expect(claimMessage(new ApiError('x', 'checkout_open'))).toMatch(/another checkout open/);
    expect(claimMessage(new ApiError('x', 'trial_used'))).toMatch(/won’t start another free trial/);
    expect(claimMessage(new ApiError('x', 'trial_unavailable'))).toMatch(/Free trials aren’t available/);
    expect(claimMessage(new ApiError('x', 'rate_limited'))).toMatch(/Too many attempts/);
    expect(claimMessage(new ApiError('Something new.', 'brand_new_code'))).toBe('Something new.');
    expect(claimMessage(new Error('offline'))).toMatch(/Couldn’t reach the server/);
  });

  it('errors that change the offers read them again', () => {
    expect(changesOffers(new ApiError('x', 'campaign_ended'))).toBe(true);
    expect(changesOffers(new ApiError('x', 'campaign_not_eligible'))).toBe(true);
    expect(changesOffers(new ApiError('x', 'rate_limited'))).toBe(false);
    expect(changesOffers(new Error('x'))).toBe(false);
  });
});

describe('thanking for days given while away (ADR 0082)', () => {
  const now = Date.parse('2026-12-22T12:00:00Z');
  const given = (over: Partial<Offer> = {}) =>
    offer({ reward: 'SUBSCRIPTION_DAYS', trigger: 'RULES', trialDays: 14, state: 'CLAIMED', claimedAt: '2026-12-22T11:58:00Z', ...over });

  it('days given within a day and not put away', () => {
    expect(unthanked([given()], now)).toHaveLength(1);
    expect(unthanked([given({ dismissed: true })], now)).toEqual([]);
    expect(unthanked([given({ claimedAt: '2026-12-21T11:00:00Z' })], now)).toEqual([]);
    expect(unthanked([given({ claimedAt: null })], now)).toEqual([]);
    expect(unthanked([given({ reward: 'SUBSCRIPTION_TRIAL' })], now)).toEqual([]);
    expect(unthanked([given({ state: 'ELIGIBLE' })], now)).toEqual([]);
    expect(unthanked(null, now)).toEqual([]);
  });

  it('the thank-you says what the campaign was for', () => {
    expect(giftCopy(given()).heading).toBe('14 free days of cyex.tv are yours');
    expect(giftCopy(given({ body: 'You linked another platform.' })).text).toBe('You linked another platform. Your subscription is on now, free for 14 days.');
    expect(giftCopy(given({ trigger: 'EMOTE_IMPORT' })).text).toBe('Thanks for bringing your emotes. Your subscription is on now, free for 14 days.');
  });
});
