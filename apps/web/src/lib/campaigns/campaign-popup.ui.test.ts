import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { ApiError, gql, polarOpen, goto, notify, mountGift, env } = vi.hoisted(() => ({
  ApiError: class ApiError extends Error {
    constructor(
      message: string,
      readonly code: string,
    ) {
      super(message);
    }
  },
  gql: vi.fn(),
  polarOpen: vi.fn(),
  goto: vi.fn(),
  notify: vi.fn(),
  mountGift: vi.fn((_canvas: unknown, _opts: unknown) => ({ dispose() {} })),
  env: { capable: false, reduced: true },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), ApiError }));
vi.mock('$lib/queries', () => ({ ME: 'ME', MY_CAMPAIGN_OFFERS: 'OFFERS', CLAIM_CAMPAIGN_OFFER: 'CLAIM', DISMISS_CAMPAIGN_OFFER: 'DISMISS', MY_SUBSCRIPTION: 'BILLING' }));
vi.mock('$app/navigation', () => ({ goto: (...a: unknown[]) => goto(...a) }));
vi.mock('$lib/tool/session.svelte', () => ({ session: { me: { id: 'u1' }, ended: false, known: true }, loadMe: vi.fn().mockResolvedValue({}) }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: (...a: unknown[]) => notify(...a) }));
vi.mock('$lib/shop/polar', () => ({ openPayment: (url: string, on: unknown) => polarOpen(url, on) }));
// The 3D box: whether the device gets it and whether motion is reduced, per test.
vi.mock('$lib/home/settle', () => ({ settled: () => Promise.resolve() }));
vi.mock('$lib/home/capable', () => ({ capable: () => env.capable, readEnv: () => ({}), motionReduced: () => env.reduced }));
vi.mock('$lib/art/load', () => ({ loadGift: async () => ({ mountGift }) }));

import CampaignPopup from './CampaignPopup.svelte';
import GiftArt from './GiftArt.svelte';
import { campaigns, resetCampaigns } from './campaigns.svelte';

const offer = (over: object = {}) => ({
  campaignId: 'c1',
  title: 'Your first month is on us',
  reward: 'SUBSCRIPTION_TRIAL' as 'SUBSCRIPTION_DAYS' | 'SUBSCRIPTION_TRIAL',
  body: 'You brought your emotes over. Try everything a subscription gives, free for 30 days.',
  trialDays: 30,
  autoRenew: false,
  endsAt: '2026-12-31T12:00:00Z',
  state: 'ELIGIBLE' as 'ELIGIBLE' | 'PENDING' | 'CLAIMED' | 'NOT_ELIGIBLE',
  dismissed: false,
  reason: null,
  ...over,
});
const CHECKOUT = { claimCampaignOffer: { offer: offer({ state: 'PENDING' }), checkout: { transactionId: 'chk_1', checkoutUrl: 'https://buy.polar.sh/mock-campaign-checkout', provider: 'polar' } } };
const days = (over: object = {}) => offer({ reward: 'SUBSCRIPTION_DAYS', ...over });

function answer(map: Record<string, unknown>) {
  gql.mockImplementation(async (op: string) => {
    const a = op === 'ME' ? { me: { id: 'u1' } } : map[op];
    if (a instanceof Error) throw a;
    return a;
  });
}
const dialog = () => document.querySelector<HTMLDialogElement>('dialog.campaign-dlg');
const opened = () => waitFor(() => expect(dialog()?.open).toBe(true));

beforeEach(() => {
  gql.mockReset();
  polarOpen.mockReset().mockResolvedValue(undefined);
  goto.mockReset();
  notify.mockReset();
  mountGift.mockClear();
  Object.assign(env, { capable: false, reduced: true });
  resetCampaigns();
});
afterEach(() => cleanup());

describe('free days (ADR 0081)', () => {
  it('an offer of days: no card, nothing renews; claiming adds them and the pop-up says thank you', async () => {
    answer({ OFFERS: { myCampaignOffers: [days()] }, CLAIM: { claimCampaignOffer: { offer: days({ state: 'CLAIMED' }), checkout: null } } });
    render(CampaignPopup, { props: { path: '/' } });
    await opened();
    expect(screen.getByText('No card, nothing to cancel')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Get your 30 free days' }));
    expect(await screen.findByRole('heading', { name: '30 free days of cyex.tv are yours' })).toBeTruthy();
    expect(polarOpen).not.toHaveBeenCalled();
    expect(dialog()!.open).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'See your subscription' }));
    expect(goto).toHaveBeenCalledWith('/me/subscription');
    // Thanked once: put away on the server, so no later visit thanks again.
    expect(gql.mock.calls.filter((c) => c[0] === 'DISMISS')).toEqual([['DISMISS', { campaignId: 'c1' }]]);
  });

  it('days an import gave: the thank-you opens, even after an offer showed, and is put away once seen', async () => {
    answer({ OFFERS: { myCampaignOffers: [] } });
    render(CampaignPopup, { props: { path: '/' } });
    await waitFor(() => expect(campaigns.offers).toEqual([]));
    campaigns.shown = true;
    campaigns.given.push(days({ state: 'CLAIMED' }));
    await opened();
    expect(screen.getByRole('heading', { name: '30 free days of cyex.tv are yours' })).toBeTruthy();
    expect(campaigns.given).toEqual([]);
    await fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(dialog()!.open).toBe(false);
    expect(gql.mock.calls.filter((c) => c[0] === 'DISMISS')).toEqual([['DISMISS', { campaignId: 'c1' }]]);
  });

  it('days a sign-in gave by linking a platform: thanked on the next visit, in the campaign’s words', async () => {
    const link = days({ campaignId: 'link', trigger: 'RULES', trialDays: 14, state: 'CLAIMED', claimedAt: new Date().toISOString(),
      body: 'You linked another platform to your account. Here are 14 days of everything a subscription gives, as a thank-you.' });
    answer({ OFFERS: { myCampaignOffers: [link] } });
    render(CampaignPopup, { props: { path: '/me/settings/account' } });
    await opened();
    expect(screen.getByRole('heading', { name: '14 free days of cyex.tv are yours' })).toBeTruthy();
    expect(dialog()!.textContent).toContain('You linked another platform to your account.');
    expect(gql).toHaveBeenCalledWith('DISMISS', { campaignId: 'link' });
  });

  it('a thank-you waits on the subscription page', async () => {
    answer({ OFFERS: { myCampaignOffers: [] } });
    render(CampaignPopup, { props: { path: '/me/subscription' } });
    await waitFor(() => expect(campaigns.offers).toEqual([]));
    campaigns.given.push(days({ state: 'CLAIMED' }));
    await new Promise((r) => setTimeout(r, 20));
    expect(dialog()?.open).toBeFalsy();
  });
});

describe('the campaign pop-up (a Polar trial)', () => {
  it('eligible: the campaign’s words, the trial, that it doesn’t renew, the end, and the claim button', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] } });
    render(CampaignPopup, { props: { path: '/' } });
    await opened();
    expect(screen.getByRole('heading', { name: 'Your first month is on us' })).toBeTruthy();
    expect(screen.getByText(/You brought your emotes over/)).toBeTruthy();
    expect(screen.getByText('30-day free trial')).toBeTruthy();
    expect(screen.getByText('Doesn’t renew unless you turn it on')).toBeTruthy();
    expect(screen.getByText('Offer ends 2026/12/31')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Claim your free month' })).toBeTruthy();
    expect(dialog()!.getAttribute('aria-labelledby')).toBe('campaign-title');
  });

  it('"Not now" puts it away on the server and closes; it doesn’t come back in this page load', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] }, DISMISS: { dismissCampaignOffer: true } });
    render(CampaignPopup, { props: { path: '/' } });
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Not now' }));
    expect(dialog()!.open).toBe(false);
    expect(gql).toHaveBeenCalledWith('DISMISS', { campaignId: 'c1' });
    expect(campaigns.shown).toBe(true);
  });

  it('pending: "Finish claiming your 30-day trial", and the button picks the checkout up', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer({ state: 'PENDING' })] }, CLAIM: CHECKOUT });
    render(CampaignPopup, { props: { path: '/emotes' } });
    await opened();
    expect(screen.getByRole('heading', { name: 'Finish claiming your 30-day trial' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Finish claiming' }));
    await waitFor(() => expect(polarOpen).toHaveBeenCalled());
    expect(gql).toHaveBeenCalledWith('CLAIM', { campaignId: 'c1' });
  });

  it('claiming closes the pop-up before Polar’s window opens, without putting the offer away; success goes to the subscription page', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] }, CLAIM: CHECKOUT });
    render(CampaignPopup, { props: { path: '/' } });
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Claim your free month' }));
    await waitFor(() => expect(polarOpen).toHaveBeenCalled());
    expect(dialog()!.open).toBe(false);
    expect(gql).not.toHaveBeenCalledWith('DISMISS', expect.anything());
    const onevent = polarOpen.mock.calls[0][1] as (e: { name: string }) => void;
    onevent({ name: 'success' });
    expect(goto).toHaveBeenCalledWith('/me/subscription?campaign=chk_1');
  });

  it('closing Polar’s window leaves a note that the trial is waiting', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] }, CLAIM: CHECKOUT });
    render(CampaignPopup, { props: { path: '/' } });
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Claim your free month' }));
    await waitFor(() => expect(polarOpen).toHaveBeenCalled());
    (polarOpen.mock.calls[0][1] as (e: { name: string }) => void)({ name: 'close' });
    expect(notify).toHaveBeenCalledWith(expect.stringMatching(/30-day trial is waiting/), false, expect.objectContaining({ action: expect.anything() }));
  });

  it('a claim error shows in the pop-up, which stays open', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] }, CLAIM: new ApiError('ended', 'campaign_ended') });
    render(CampaignPopup, { props: { path: '/' } });
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Claim your free month' }));
    expect((await screen.findByRole('alert')).textContent).toBe('This offer has ended.');
    expect(dialog()!.open).toBe(true);
    expect(polarOpen).not.toHaveBeenCalled();
  });

  it('nothing for an offer put away, claimed or not eligible', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer({ dismissed: true }), offer({ campaignId: 'c2', state: 'CLAIMED' }), offer({ campaignId: 'c3', state: 'NOT_ELIGIBLE' })] } });
    render(CampaignPopup, { props: { path: '/' } });
    await waitFor(() => expect(gql).toHaveBeenCalledWith('OFFERS', {}));
    await new Promise((r) => setTimeout(r, 20));
    expect(dialog()?.open).toBeFalsy();
  });

  it('not on staff pages or the subscription page', async () => {
    answer({ OFFERS: { myCampaignOffers: [offer()] } });
    const { rerender } = render(CampaignPopup, { props: { path: '/admin/campaigns' } });
    await waitFor(() => expect(campaigns.offers).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 20));
    expect(dialog()?.open).toBeFalsy();
    await rerender({ path: '/me/subscription' });
    await new Promise((r) => setTimeout(r, 20));
    expect(dialog()?.open).toBeFalsy();
    // Moving on to a page that allows it: it opens there.
    await rerender({ path: '/emotes' });
    await opened();
  });

  it('never over another pop-up: it waits until that one closes', async () => {
    const other = document.createElement('dialog');
    document.body.append(other);
    other.showModal();
    answer({ OFFERS: { myCampaignOffers: [offer()] } });
    render(CampaignPopup, { props: { path: '/' } });
    await waitFor(() => expect(campaigns.offers).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 20));
    expect(dialog()?.open).toBeFalsy();
    other.close();
    await waitFor(() => expect(dialog()?.open).toBe(true), { timeout: 2000 });
  });
});

describe('the gift box', () => {
  it('a line drawing where 3D isn’t offered', async () => {
    render(GiftArt);
    await new Promise((r) => setTimeout(r, 0));
    expect(document.querySelector('[data-testid="gift-art"] svg')).toBeTruthy();
    expect(mountGift).not.toHaveBeenCalled();
  });

  it('reduced motion: the 3D box is drawn still', async () => {
    Object.assign(env, { capable: true, reduced: true });
    render(GiftArt);
    await waitFor(() => expect(mountGift).toHaveBeenCalled());
    expect(mountGift.mock.calls[0][1]).toMatchObject({ still: true });
  });

  it('with motion it moves', async () => {
    Object.assign(env, { capable: true, reduced: false });
    render(GiftArt);
    await waitFor(() => expect(mountGift).toHaveBeenCalled());
    expect(mountGift.mock.calls[0][1]).toMatchObject({ still: false });
  });
});
