// /redeem for a code that starts a free trial (ADR 0055): the step first (days free, nothing charged
// now, renews unless cancelled), Polar's checkout only on the button, then waiting for Polar to confirm.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { session } from '$lib/tool/session.svelte';

const { gql, openPolar, pageUrl } = vi.hoisted(() => ({ gql: vi.fn(), openPolar: vi.fn(), pageUrl: { url: new URL('http://localhost/redeem') } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: pageUrl }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {}, replaceState: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadOwned: vi.fn().mockResolvedValue(undefined) }));
vi.mock('$lib/shop/polar', () => ({ openPolar: (...a: unknown[]) => openPolar(...a) }));

const checkout = { transactionId: 'checkout_1', checkoutUrl: 'https://buy.polar.sh/polar_c_1', clientToken: null, environment: 'production', heldUntil: '2026-12-04T13:00:00Z', provider: 'polar' };
const redeemed = (over: object = {}) => ({ redeemCode: { name: 'Stream trial', badges: [], paints: [], subscriptionDays: 14, subscriptionEndsAt: null, checkout, ...over } });
const billing = (state: string, paidUntil: string | null = null) => ({ mySubscription: { available: true, state, paidUntil, renewsAt: paidUntil, canManage: true, trial: true, plan: null, offers: [], giftOffers: [] } });
let subscription = billing('NONE');

beforeEach(() => {
  gql.mockReset().mockImplementation(async (doc: unknown) => (String(doc).includes('redeemCode') ? redeemed() : subscription));
  openPolar.mockReset().mockResolvedValue(undefined);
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

describe('redeeming a free-trial code', () => {
  it('explains the trial first and opens nothing', async () => {
    render(Page);
    await redeem();
    expect(screen.getByText(/gives 14 days of subscription\. Polar takes your payment details, and nothing is charged now\./)).toBeTruthy();
    expect(screen.getByText(/After the 14 days it renews at the regular monthly price unless you cancel before then\./)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'subscription page' }).getAttribute('href')).toBe('/me/subscription');
    expect(screen.getByRole('button', { name: 'Continue to checkout' })).toBeTruthy();
    expect(openPolar).not.toHaveBeenCalled();
  });

  it('Not now goes back to the form without a checkout', async () => {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Not now' }));
    expect(screen.queryByText('Start your free trial')).toBeNull();
    expect(screen.getByLabelText('Code')).toBeTruthy();
    expect(openPolar).not.toHaveBeenCalled();
  });

  it('Continue opens Polar’s checkout, and a close without paying leaves the step in place', async () => {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    expect(openPolar).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_1', expect.any(Function));
    openPolar.mock.calls[0][1]({ name: 'close' });
    expect(await screen.findByText('The checkout was closed before it finished. Nothing was charged.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Continue to checkout' })).toBeTruthy();
  });

  it('after paying waits for Polar, then shows the added time with a link to the subscription page', async () => {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    subscription = billing('NONE');
    openPolar.mock.calls[0][1]({ name: 'success' });
    expect(await screen.findByText('Waiting for Polar to confirm')).toBeTruthy();
    subscription = billing('ACTIVE', '2026-12-18T12:00:00Z');
    expect(await screen.findByText('Added to your account', {}, { timeout: 6000 })).toBeTruthy();
    expect(screen.getByText(/Subscription: your free trial has started, 14 days free, running until 2026\/12\/18/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Open subscription' }).getAttribute('href')).toBe('/me/subscription');
  }, 15_000);

  it('back from Polar’s page (?trial=) waits and then says it can take a moment', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    pageUrl.url = new URL('http://localhost/redeem?trial=checkout_1');
    render(Page);
    expect(await screen.findByText('Waiting for Polar to confirm')).toBeTruthy();
    await vi.advanceTimersByTimeAsync(61_000);
    expect(await screen.findByText(/This can take a moment\. Your free days will show on the subscription page/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Open subscription' }).getAttribute('href')).toBe('/me/subscription');
  });
});

describe('redeeming a Paddle code', () => {
  it('still opens Paddle’s checkout step as before', async () => {
    gql.mockImplementation(async () => redeemed({ checkout: { ...checkout, provider: 'paddle', checkoutUrl: 'https://buy.paddle.com/x', clientToken: null } }));
    const assign = vi.fn();
    vi.stubGlobal('location', { ...window.location, assign });
    render(Page);
    await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'TRIAL-ABCD-1234' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    await vi.waitFor(() => expect(assign).toHaveBeenCalledWith('https://buy.paddle.com/x'));
    expect(screen.queryByText('Start your free trial')).toBeNull();
    vi.unstubAllGlobals();
  });
});
