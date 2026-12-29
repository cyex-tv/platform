import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
const polarOpen = vi.fn();
const notify = vi.fn();
let polarEvent: ((e: { name: 'success' | 'close' }) => void) | null = null;
const { ApiError, session } = vi.hoisted(() => ({
  session: { me: null as { id: string } | null },
  ApiError: class ApiError extends Error {
    constructor(
      message: string,
      readonly code: string,
    ) {
      super(message);
    }
  },
}));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), ApiError }));
vi.mock('$lib/queries', () => ({ ME: 'ME', MY_CAMPAIGN_OFFERS: 'OFFERS', CLAIM_CAMPAIGN_OFFER: 'CLAIM', DISMISS_CAMPAIGN_OFFER: 'DISMISS', MY_SUBSCRIPTION: 'BILLING' }));
vi.mock('$lib/tool/session.svelte', () => ({ session, loadMe: vi.fn().mockResolvedValue({}) }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: (...a: unknown[]) => notify(...a) }));
vi.mock('$lib/shop/polar', () => ({
  openPayment: (url: string, onevent: (e: { name: 'success' | 'close' }) => void) => {
    polarEvent = onevent;
    return polarOpen(url);
  },
}));

import { again } from '$lib/tool/same-account';
import { campaigns, claimOffer, dismissOffer, loadOffers, noteImport, resetCampaigns, stopWatching, thanked, timing, watchClaim } from './campaigns.svelte';

const offer = (over: object = {}) => ({ campaignId: 'c1', title: 'Free month', body: null, reward: 'SUBSCRIPTION_DAYS', trialDays: 30, autoRenew: false, endsAt: null, state: 'ELIGIBLE', dismissed: false, reason: null, ...over });
const trial = (over: object = {}) => offer({ reward: 'SUBSCRIPTION_TRIAL', ...over });
const billing = (state = 'NONE', over: object = {}) => ({ state, paidUntil: null, ...over });
const URL_OK = 'https://buy.polar.sh/mock-campaign-checkout';

/** Answers by operation: a value, or a function of the variables. */
function answer(map: Record<string, unknown>) {
  gql.mockImplementation(async (op: string, v: unknown) => {
    const a = map[op];
    if (a instanceof Error) throw a;
    return typeof a === 'function' ? a(v) : a;
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  gql.mockReset();
  notify.mockReset();
  polarOpen.mockReset().mockResolvedValue(undefined);
  polarEvent = null;
  session.me = null;
  resetCampaigns();
  Object.assign(timing, { poll: 1000, slow: 5000, giveUp: 20_000 });
});
afterEach(() => vi.useRealTimers());

describe('reading the offers', () => {
  it('once per page load; an import reads them again', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] } });
    await loadOffers();
    await loadOffers();
    expect(gql).toHaveBeenCalledTimes(1);
    expect(campaigns.offers).toHaveLength(1);
    await noteImport();
    expect(gql).toHaveBeenCalledTimes(2);
  });

  it('a failed read leaves no offers and no error', async () => {
    answer({ OFFERS: new ApiError('down', 'server') });
    await loadOffers();
    expect(campaigns.offers).toBeNull();
    expect(campaigns.error).toBeNull();
  });

  it('dismissing marks it at once and tells the server', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] }, DISMISS: { dismissCampaignOffer: true } });
    await loadOffers();
    dismissOffer('c1');
    expect(campaigns.offers![0].dismissed).toBe(true);
    expect(gql).toHaveBeenLastCalledWith('DISMISS', { campaignId: 'c1' });
  });
});

describe('days given at once (ADR 0081)', () => {
  it('an import that gave days queues one thank-you each and refreshes the account', async () => {
    let given = false;
    answer({ OFFERS: () => ({ myCampaignOffers: given ? [offer({ state: 'CLAIMED' })] : [] }) });
    await loadOffers();
    given = true;
    await noteImport();
    expect(campaigns.given.map((o) => o.campaignId)).toEqual(['c1']);
    await noteImport();
    expect(campaigns.given).toHaveLength(1);
    thanked('c1');
    expect(campaigns.given).toEqual([]);
  });

  it('an import without new days thanks for nothing; nor does one after a failed first read', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer({ state: 'CLAIMED' })] } });
    await loadOffers();
    await noteImport();
    expect(campaigns.given).toEqual([]);
    resetCampaigns();
    answer({ OFFERS: new ApiError('down', 'server') });
    await loadOffers();
    answer({ OFFERS: { myCampaignOffers: [offer({ state: 'CLAIMED' })] } });
    await noteImport();
    expect(campaigns.given).toEqual([]);
  });

  it('claiming days: given at once, no Polar, the offer reads CLAIMED and a note says so', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] }, CLAIM: { claimCampaignOffer: { offer: offer({ state: 'CLAIMED' }), checkout: null } } });
    await loadOffers();
    const ondone = vi.fn();
    await claimOffer('c1', { ondone });
    expect(polarOpen).not.toHaveBeenCalled();
    expect(campaigns.offers![0].state).toBe('CLAIMED');
    expect(campaigns.phase).toBe('idle');
    expect(ondone).toHaveBeenCalled();
    expect(notify).toHaveBeenCalledWith('30 free days added to your subscription. Thank you!');
    // Thanked here and now: put away, so no later visit thanks for it again.
    expect(gql).toHaveBeenCalledWith('DISMISS', { campaignId: 'c1' });
  });
});

describe('days given while the site was closed (ADR 0082)', () => {
  const linked = (over: object = {}) =>
    offer({ campaignId: 'link', trigger: 'RULES', trialDays: 14, state: 'CLAIMED', claimedAt: new Date(Date.now() - 60_000).toISOString(), ...over });

  it('a sign-in that linked a platform gave days: the next visit thanks once, and the server puts it away', async () => {
    answer({ OFFERS: { myCampaignOffers: [linked()] } });
    await loadOffers();
    expect(campaigns.given.map((o) => o.campaignId)).toEqual(['link']);
    await loadOffers(true);
    expect(campaigns.given).toHaveLength(1);
    thanked('link');
    expect(campaigns.given).toEqual([]);
    expect(campaigns.offers![0].dismissed).toBe(true);
    expect(gql).toHaveBeenCalledWith('DISMISS', { campaignId: 'link' });
  });

  it('nothing for days thanked for already, given long ago, or a trial', async () => {
    const old = new Date(Date.now() - 2 * 86_400_000).toISOString();
    answer({ OFFERS: { myCampaignOffers: [linked({ dismissed: true }), linked({ campaignId: 'old', claimedAt: old }), linked({ campaignId: 't', reward: 'SUBSCRIPTION_TRIAL' }), linked({ campaignId: 'open', state: 'ELIGIBLE' })] } });
    await loadOffers();
    expect(campaigns.given).toEqual([]);
  });
});

describe('claiming a Polar trial', () => {
  it('opens Polar with the checkout, the offer reads PENDING, and success hands over the checkout id', async () => {
    answer({ OFFERS: { myCampaignOffers: [trial()] }, CLAIM: { claimCampaignOffer: { offer: trial({ state: 'PENDING' }), checkout: { transactionId: 'chk1', checkoutUrl: URL_OK, provider: 'polar' } } } });
    await loadOffers();
    const beforeOpen = vi.fn();
    const onpaid = vi.fn();
    await claimOffer('c1', { beforeOpen, onpaid });
    expect(beforeOpen).toHaveBeenCalled();
    expect(polarOpen).toHaveBeenCalledWith(URL_OK);
    expect(campaigns.phase).toBe('paying');
    expect(campaigns.offers![0].state).toBe('PENDING');
    polarEvent!({ name: 'success' });
    expect(onpaid).toHaveBeenCalledWith('chk1');
    expect(campaigns.phase).toBe('idle');
  });

  it('closing Polar without paying: back to idle, offers read again, the caller told', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer({ state: 'PENDING' })] }, CLAIM: { claimCampaignOffer: { offer: trial({ state: 'PENDING' }), checkout: { transactionId: 'chk1', checkoutUrl: URL_OK, provider: 'polar' } } } });
    const onclosed = vi.fn();
    await claimOffer('c1', { onclosed });
    polarEvent!({ name: 'close' });
    expect(campaigns.phase).toBe('idle');
    expect(onclosed).toHaveBeenCalled();
    expect(gql).toHaveBeenLastCalledWith('OFFERS', {});
  });

  it('an unsafe checkout link is never opened', async () => {
    answer({ CLAIM: { claimCampaignOffer: { offer: trial({ state: 'PENDING' }), checkout: { transactionId: 'chk1', checkoutUrl: 'https://evil.example/pay', provider: 'polar' } } } });
    await claimOffer('c1');
    expect(polarOpen).not.toHaveBeenCalled();
    expect(campaigns.phase).toBe('idle');
    expect(campaigns.error).toMatch(/securely/);
  });

  it('an error says why; one that changes the offers reads them again', async () => {
    answer({ CLAIM: new ApiError('This offer is for accounts that haven’t had a subscription yet.', 'campaign_not_eligible'), OFFERS: { myCampaignOffers: [] } });
    await claimOffer('c1');
    expect(campaigns.error).toBe('This offer is for accounts that haven’t had a subscription yet.');
    expect(campaigns.claiming).toBe('c1');
    expect(gql).toHaveBeenLastCalledWith('OFFERS', {});
    gql.mockClear();
    answer({ CLAIM: new ApiError('slow down', 'rate_limited') });
    await claimOffer('c1');
    expect(campaigns.error).toMatch(/Too many attempts/);
    expect(gql).toHaveBeenCalledTimes(1);
  });

  it('nothing is claimed for someone else who signed in in another tab: the page loads again', async () => {
    const load = vi.spyOn(again, 'load').mockImplementation(() => {});
    session.me = { id: 'A' };
    const CLAIM = { claimCampaignOffer: { offer: trial({ state: 'PENDING' }), checkout: { transactionId: 'chk1', checkoutUrl: URL_OK, provider: 'polar' } } };
    answer({ ME: { me: { id: 'B' } }, CLAIM });
    await claimOffer('c1');
    expect(load).toHaveBeenCalledTimes(1);
    expect(gql.mock.calls.map(([op]) => op)).toEqual(['ME']);
    load.mockRestore();
    // Still the one the pop-up was for: it goes on.
    resetCampaigns();
    answer({ ME: { me: { id: 'A' } }, CLAIM });
    await claimOffer('c1');
    expect(polarOpen).toHaveBeenCalledWith(URL_OK);
  });

  it('a second click while it starts does nothing', async () => {
    let release!: (v: unknown) => void;
    gql.mockImplementation(() => new Promise((r) => (release = r)));
    const first = claimOffer('c1');
    await claimOffer('c1');
    expect(gql).toHaveBeenCalledTimes(1);
    release({ claimCampaignOffer: { offer: trial({ state: 'PENDING' }), checkout: { transactionId: 'chk1', checkoutUrl: URL_OK, provider: 'polar' } } });
    await first;
  });

  it('on the subscription page (no onpaid), success waits for the trial there', async () => {
    let claimed = false;
    answer({
      CLAIM: { claimCampaignOffer: { offer: trial({ state: 'PENDING' }), checkout: { transactionId: 'chk1', checkoutUrl: URL_OK, provider: 'polar' } } },
      OFFERS: () => ({ myCampaignOffers: [offer({ state: claimed ? 'CLAIMED' : 'PENDING' })] }),
      BILLING: { mySubscription: billing() },
    });
    const ondone = vi.fn();
    await claimOffer('c1', { ondone });
    polarEvent!({ name: 'success' });
    expect(campaigns.phase).toBe('confirming');
    await vi.advanceTimersByTimeAsync(1500);
    expect(ondone).not.toHaveBeenCalled();
    claimed = true;
    await vi.advanceTimersByTimeAsync(1000);
    expect(ondone).toHaveBeenCalled();
    expect(campaigns.phase).toBe('idle');
    expect(notify).toHaveBeenCalledWith('Your free trial has started.');
  });
});

describe('waiting for the trial', () => {
  it('back from Polar: a running trial counts even when the campaign isn’t listed any more', async () => {
    answer({ OFFERS: { myCampaignOffers: [] }, BILLING: { mySubscription: billing('ACTIVE') } });
    watchClaim();
    await vi.advanceTimersByTimeAsync(0);
    expect(campaigns.phase).toBe('idle');
    expect(notify).toHaveBeenCalled();
  });

  it('slow after a while, then a calm sentence; it never claims anything itself', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer({ state: 'PENDING' })] }, BILLING: { mySubscription: billing() } });
    watchClaim();
    await vi.advanceTimersByTimeAsync(6000);
    expect(campaigns.phase).toBe('slow');
    await vi.advanceTimersByTimeAsync(20_000);
    expect(campaigns.phase).toBe('idle');
    expect(campaigns.error).toMatch(/isn’t confirmed yet/);
    expect(gql.mock.calls.every(([op]) => op === 'OFFERS' || op === 'BILLING')).toBe(true);
  });

  it('a failed read is asked again', async () => {
    let fail = true;
    gql.mockImplementation(async (op: string) => {
      if (fail) throw new ApiError('down', 'server');
      return op === 'OFFERS' ? { myCampaignOffers: [offer({ state: 'CLAIMED' })] } : { mySubscription: billing() };
    });
    watchClaim();
    await vi.advanceTimersByTimeAsync(0);
    expect(campaigns.phase).toBe('confirming');
    fail = false;
    await vi.advanceTimersByTimeAsync(1000);
    expect(campaigns.phase).toBe('idle');
  });

  it('leaving the page stops asking', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer({ state: 'PENDING' })] }, BILLING: { mySubscription: billing() } });
    watchClaim();
    await vi.advanceTimersByTimeAsync(0);
    stopWatching();
    const calls = gql.mock.calls.length;
    await vi.advanceTimersByTimeAsync(10_000);
    expect(gql.mock.calls.length).toBe(calls);
    expect(campaigns.phase).toBe('idle');
  });
});
