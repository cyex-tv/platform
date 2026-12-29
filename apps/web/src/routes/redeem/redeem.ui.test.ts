// /redeem for a code that starts a free trial (ADR 0055): the step first (days free, nothing charged
// now, renews unless cancelled), Polar's checkout only on the button, then waiting for Polar to confirm.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { ApiError } from '$lib/api';
import { again } from '$lib/tool/same-account';
import { session } from '$lib/tool/session.svelte';

const { gql, openPayment, pageUrl } = vi.hoisted(() => ({ gql: vi.fn(), openPayment: vi.fn(), pageUrl: { url: new URL('http://localhost/redeem') } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: pageUrl }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {}, replaceState: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadOwned: vi.fn().mockResolvedValue(undefined) }));
vi.mock('$lib/shop/polar', () => ({ openPayment: (...a: unknown[]) => openPayment(...a) }));

const checkout = { transactionId: 'checkout_1', checkoutUrl: 'https://buy.polar.sh/polar_c_1', environment: 'production', heldUntil: '2026-12-04T13:00:00Z', provider: 'polar' };
const redeemed = (over: object = {}) => ({ redeemCode: { name: 'Stream trial', badges: [], paints: [], subscriptionDays: 14, subscriptionEndsAt: null, checkout, ...over } });
const billing = (state: string, paidUntil: string | null = null) => ({ mySubscription: { available: true, state, paidUntil, renewsAt: paidUntil, canManage: true, trial: true, plan: null, offers: [], giftOffers: [] } });
let subscription = billing('NONE');
const signedIn = { me: { id: 'U1' } };

beforeEach(() => {
  gql.mockReset().mockImplementation(async (doc: unknown) => ({ ...signedIn, ...(String(doc).includes('redeemCode') ? redeemed() : subscription) }));
  openPayment.mockReset().mockResolvedValue(undefined);
  pageUrl.url = new URL('http://localhost/redeem');
  subscription = billing('NONE');
  Object.assign(session, { me: { id: 'U1', identities: [{ displayName: 'quietoak' }] }, known: true });
});
afterEach(() => vi.useRealTimers());

async function redeem() {
  await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'TRIAL-ABCD-1234' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
  await screen.findByText('Start your free trial');
}

describe('the code field', () => {
  it('has no hidden length limit, and blank input stays empty', async () => {
    render(Page);
    const field = screen.getByLabelText('Code') as HTMLInputElement;
    expect(field.hasAttribute('maxlength')).toBe(false);
    await fireEvent.input(field, { target: { value: '   ' } });
    expect(field.value).toBe('');
  });
});

describe('a code that can not be one', () => {
  it('says too long for 80 characters, too short for 3', async () => {
    render(Page);
    await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'A'.repeat(200) } });
    expect((screen.getByLabelText('Code') as HTMLInputElement).value).toHaveLength(200);
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/too long/);
    await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'ABC' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/too short/);
    expect(gql).not.toHaveBeenCalled();
  });
});

describe('a code of your own batch', () => {
  it('says why it can’t be redeemed', async () => {
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('redeemCode')) throw new ApiError('raw', 'own_code');
      return { ...signedIn, ...subscription };
    });
    render(Page);
    await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'EVAB-CD12' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    expect((await screen.findByRole('alert')).textContent).toBe('You made this code, so you can’t redeem it yourself.');
    expect(screen.getByText('Your own code')).toBeTruthy();
  });
});

describe('redeeming a free-trial code', () => {
  it('explains the trial first and opens nothing', async () => {
    render(Page);
    await redeem();
    expect(screen.getByText(/gives 14 days of subscription\. You add your payment details at checkout, and nothing is charged now\./)).toBeTruthy();
    expect(screen.getByText(/After the 14 days it renews at the regular monthly price unless you cancel before then\./)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'subscription page' }).getAttribute('href')).toBe('/me/subscription');
    expect(screen.getByRole('button', { name: 'Continue to checkout' })).toBeTruthy();
    expect(openPayment).not.toHaveBeenCalled();
  });

  it('Not now goes back to the form without a checkout', async () => {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Not now' }));
    expect(screen.queryByText('Start your free trial')).toBeNull();
    expect(screen.getByLabelText('Code')).toBeTruthy();
    expect(openPayment).not.toHaveBeenCalled();
  });

  it('Continue opens Polar’s checkout, and a close without paying leaves the step in place', async () => {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    expect(openPayment).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_1', expect.any(Function));
    openPayment.mock.calls[0][1]({ name: 'close' });
    expect(await screen.findByText('The checkout was closed before it finished. Nothing was charged.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Continue to checkout' })).toBeTruthy();
  });

  it('goes to the hosted page when the overlay does not load', async () => {
    openPayment.mockRejectedValue(new Error('blocked'));
    const assign = vi.fn();
    vi.stubGlobal('location', { ...window.location, assign });
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    await vi.waitFor(() => expect(assign).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_1'));
    vi.unstubAllGlobals();
  });

  it('after paying waits for Polar, then shows the added time with a link to the subscription page', async () => {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    subscription = billing('NONE');
    openPayment.mock.calls[0][1]({ name: 'success' });
    expect(await screen.findByText('Waiting for confirmation')).toBeTruthy();
    subscription = billing('ACTIVE', '2026-12-18T12:00:00Z');
    expect(await screen.findByText('Added to your account', {}, { timeout: 6000 })).toBeTruthy();
    expect(screen.getByText(/Your 14-day trial has started\. Free until 2026\/12\/18/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Open subscription' }).getAttribute('href')).toBe('/me/subscription');
  }, 15_000);

  it('back from Polar’s page (?trial=) waits and then says it can take a moment', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    pageUrl.url = new URL('http://localhost/redeem?trial=checkout_1');
    render(Page);
    expect(await screen.findByText('Waiting for confirmation')).toBeTruthy();
    await vi.advanceTimersByTimeAsync(61_000);
    expect(await screen.findByText(/This can take a moment\. Your free days will show on the subscription page/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Open subscription' }).getAttribute('href')).toBe('/me/subscription');
  });
});

describe('signed in as someone else in another tab', () => {
  it.each([
    ['while this page was open', true],
    ['before a link inside the site opened it', false],
  ])('%s: loads again instead of redeeming the code for them', async (_when, returned) => {
    const load = vi.spyOn(again, 'load').mockImplementation(() => {});
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('redeemCode') ? redeemed() : { me: { id: 'U2' } }));
    render(Page);
    await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'TRIAL-ABCD-1234' } });
    if (returned) window.dispatchEvent(new Event('focus'));
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    await vi.waitFor(() => expect(load).toHaveBeenCalled());
    expect(gql.mock.calls.some(([doc]) => String(doc).includes('redeemCode'))).toBe(false);
    load.mockRestore();
  });
});
