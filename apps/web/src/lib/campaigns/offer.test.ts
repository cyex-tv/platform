import { describe, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import { changesOffers, claimMessage, claimable, copyOf, endText, pageOffer, popupAllowedOn, popupOffer, renewText, shouldShow, trialText, type Offer } from './offer';

const offer = (over: Partial<Offer> = {}): Offer => ({
  campaignId: 'c1',
  title: 'Your first month is on us',
  body: 'You brought your emotes over. Try everything a subscription gives, free for 30 days.',
  trialDays: 30,
  autoRenew: false,
  endsAt: '2026-12-31T12:00:00Z',
  state: 'ELIGIBLE',
  dismissed: false,
  reason: null,
  ...over,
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

  it('the subscription page keeps an offer that was put away', () => {
    expect(pageOffer([offer({ dismissed: true })])?.campaignId).toBe('c1');
    expect(pageOffer([offer({ state: 'CLAIMED' })])).toBeNull();
    expect(pageOffer([offer({ state: 'NOT_ELIGIBLE' })])).toBeNull();
  });
});

describe('where and when the pop-up opens', () => {
  it('not on staff, sign-in or subscription pages', () => {
    for (const p of ['/', '/emotes', '/users/abc', '/me/emotes', '/me/settings', '/shop', '/administrator']) expect(popupAllowedOn(p)).toBe(true);
    for (const p of ['/admin', '/admin/campaigns', '/signin', '/authorize/x', '/restore', '/me/subscription', '/me/subscription/']) expect(popupAllowedOn(p)).toBe(false);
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

describe('what it says', () => {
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

  it('pending: "Finish claiming your 30-day trial", and the button resumes', () => {
    const c = copyOf(offer({ state: 'PENDING' }));
    expect(c.heading).toBe('Finish claiming your 30-day trial');
    expect(c.action).toBe('Finish claiming');
    expect(c.text).toMatch(/didn’t finish/);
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
    expect(claimMessage(new ApiError('x', 'trial_used'))).toMatch(/already used a free trial/);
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
