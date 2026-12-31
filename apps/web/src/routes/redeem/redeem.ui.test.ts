// /redeem for a code that starts a free trial (ADR 0055): the step first (days free, nothing charged
// now, renews unless cancelled), the checkout only on the button, then waiting for it to be confirmed.
// Stripe's checkout opens in a new tab while this one says the code is held; Polar's is an overlay.
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { ApiError } from '$lib/api';
import { dateTime } from '$lib/format';
import { again } from '$lib/tool/same-account';
import { session } from '$lib/tool/session.svelte';

const { gql, openPayment, pageUrl } = vi.hoisted(() => ({ gql: vi.fn(), openPayment: vi.fn(), pageUrl: { url: new URL('http://localhost/redeem') } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: pageUrl }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {}, replaceState: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadOwned: vi.fn().mockResolvedValue(undefined) }));
vi.mock('$lib/shop/polar', () => ({ openPayment: (...a: unknown[]) => openPayment(...a) }));

const checkout = { transactionId: 'checkout_1', checkoutUrl: 'https://buy.polar.sh/polar_c_1', environment: 'production', heldUntil: '2026-12-04T13:00:00Z', renews: true, provider: 'polar' };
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
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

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

  it('moves to the explanation, which starts below the ticket', async () => {
    const seen = vi.fn();
    Element.prototype.scrollIntoView = seen;
    try {
      render(Page);
      await redeem();
      await vi.waitFor(() => expect(document.activeElement?.textContent).toBe('Start your free trial'));
      expect(seen).toHaveBeenCalledOnce();
    } finally {
      delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    }
  });

  it('says so when it doesn’t renew', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      String(doc).includes('redeemCode') ? redeemed({ checkout: { ...checkout, renews: false } }) : { ...signedIn, ...subscription });
    render(Page);
    await redeem();
    expect(screen.getByText(/It doesn’t renew: after the 14 days it ends by itself/)).toBeTruthy();
    expect(screen.queryByText(/regular monthly price/)).toBeNull();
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
    expect(screen.getByText(/Your free trial has started\. Free until 2026\/12\/18/)).toBeTruthy();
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

describe('a checkout at Stripe', () => {
  const url = 'https://checkout.stripe.com/c/pay/cs_1';
  const HEADING = 'Finish the checkout to get your reward';
  let heldUntil = '';

  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    heldUntil = new Date(Date.now() + 2 * 3_600_000).toISOString();
    gql.mockImplementation(async (doc: unknown) => ({
      ...signedIn,
      ...(String(doc).includes('redeemCode')
        ? redeemed({ checkout: { ...checkout, transactionId: 'cs_1', checkoutUrl: url, provider: 'stripe', heldUntil } })
        : subscription),
    }));
  });

  const tab = () => ({ opener: window as unknown });
  const said = () => (screen.getByRole('dialog').textContent ?? '').replace(/\s+/g, ' ');
  async function toDialog() {
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    return await screen.findByRole('dialog');
  }

  it('opens nothing before the button', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(tab() as Window);
    render(Page);
    await redeem();
    expect(open).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('opens a new tab inside the click, without an opener, and leaves this page where it is', async () => {
    const opened = tab();
    const open = vi.spyOn(window, 'open').mockReturnValue(opened as Window);
    const assign = vi.fn();
    vi.stubGlobal('location', { ...window.location, assign });
    render(Page);
    await redeem();
    // A native click, looked at before anything is awaited: a pop-up opened later would be blocked.
    screen.getByRole('button', { name: 'Continue to checkout' }).click();
    expect(open).toHaveBeenCalledTimes(1);
    expect(open.mock.calls[0][0]).toBe(url);
    expect(open.mock.calls[0][1]).toBe('_blank');
    expect(opened.opener).toBeNull();
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByRole('heading', { name: HEADING })).toBeTruthy();
    expect(within(dialog).queryByRole('link', { name: /checkout/i })).toBeNull();
    expect(openPayment).not.toHaveBeenCalled();
    expect(assign).not.toHaveBeenCalled();
  });

  it('shows a normal link when the pop-up is blocked', async () => {
    vi.spyOn(window, 'open').mockReturnValue(null);
    const dialog = await toDialog();
    const link = within(dialog).getByRole('link', { name: /checkout/i });
    expect(link.getAttribute('href')).toBe(url);
    // A plain link in this tab, which no blocker stops.
    expect(link.getAttribute('target')).toBeNull();
    expect(link.getAttribute('rel')).toMatch(/noopener/);
  });

  it('says nothing is added yet, until when the code is held, and what happens after', async () => {
    vi.spyOn(window, 'open').mockReturnValue(tab() as Window);
    await toDialog();
    expect(said()).toContain(dateTime(heldUntil));
    expect(said()).toMatch(/nothing is added/i);
    expect(said()).toMatch(/same code/i);
    expect(said()).toMatch(/no longer held for you/i);
    expect(said()).toMatch(/(doesn.t|does not|won.t) count as used/i);
  });

  it('opens the same checkout again without redeeming again', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(tab() as Window);
    const dialog = await toDialog();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Open checkout again' }));
    expect(open).toHaveBeenCalledTimes(2);
    expect(open.mock.calls[1][0]).toBe(url);
    expect(gql.mock.calls.filter(([doc]) => String(doc).includes('redeemCode'))).toHaveLength(1);
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('Finish later closes the notice without adding anything', async () => {
    vi.spyOn(window, 'open').mockReturnValue(tab() as Window);
    const dialog = await toDialog();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Finish later' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByText('Added to your account')).toBeNull();
    expect(screen.getByLabelText('Code')).toBeTruthy();
  });

  it('keeps asking past a minute and switches to done by itself', async () => {
    vi.spyOn(window, 'open').mockReturnValue(tab() as Window);
    await toDialog();
    await vi.advanceTimersByTimeAsync(5 * 60_000);
    expect(within(screen.getByRole('dialog')).getByRole('heading', { name: HEADING })).toBeTruthy();
    subscription = billing('ACTIVE', '2027-01-13T12:00:00Z');
    await vi.advanceTimersByTimeAsync(10_000);
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByRole('link', { name: 'Open subscription' }).getAttribute('href')).toBe('/me/subscription');
    expect(within(dialog).queryByRole('heading', { name: HEADING })).toBeNull();
    expect(said()).toMatch(/added/i);
    expect(within(dialog).queryByRole('button', { name: 'Open checkout again' })).toBeNull();
  });

  it('says the hold ran out once its time has passed', async () => {
    vi.spyOn(window, 'open').mockReturnValue(tab() as Window);
    await toDialog();
    await vi.advanceTimersByTimeAsync(2 * 3_600_000 + 60_000);
    expect(said()).toMatch(/nothing was charged/i);
    expect(said()).toMatch(/again/i);
    expect(within(screen.getByRole('dialog')).queryByRole('button', { name: 'Open checkout again' })).toBeNull();
    expect(screen.queryByText('Added to your account')).toBeNull();
  });
});

describe('a checkout at Polar', () => {
  it('keeps the overlay: no new tab and no full-screen notice', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    render(Page);
    await redeem();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to checkout' }));
    expect(openPayment).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_1', expect.any(Function));
    expect(open).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('a code someone else is holding', () => {
  it('says so and that it comes free again', async () => {
    const text = 'A checkout for this code is still being finished. If that was you, give it a few minutes. Otherwise the code is free again soon.';
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('redeemCode')) throw new ApiError(text.replaceAll('’', "'"), 'code_held');
      return { ...signedIn, ...subscription };
    });
    render(Page);
    await fireEvent.input(screen.getByLabelText('Code'), { target: { value: 'TRIAL-ABCD-1234' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Redeem' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent?.replaceAll('’', "'")).toBe(text.replaceAll('’', "'"));
    expect(screen.queryByRole('button', { name: 'Continue to checkout' })).toBeNull();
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

describe('a code for someone with time left (ADR 0112)', () => {
  const step = async (over: object) => {
    gql.mockImplementation(async (doc: unknown) => ({ ...signedIn, ...(String(doc).includes('redeemCode') ? redeemed({ checkout: { ...checkout, plan: 'MONTHLY', freeUntil: null, replaces: false, ...over } }) : subscription) }));
    render(Page);
    await redeem();
  };
  const at = '2027-02-14T10:00:00Z';
  it('goes through the checkout, and says until when it is free and that the old one is taken over', async () => {
    await step({ freeUntil: at, replaces: true, plan: 'YEARLY' });
    expect(screen.getByText(`The days come after the time you still have, so it’s free until ${dateTime(at)}. It takes over the subscription you have now, which isn’t charged again.`)).toBeTruthy();
    expect(screen.getByText(/After that it renews at the regular yearly price/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Continue to checkout' })).toBeTruthy();
  });
  it('says nothing about a subscription when only given time runs', async () => {
    await step({ freeUntil: at });
    expect(screen.getByText(`The days come after the time you still have, so it’s free until ${dateTime(at)}.`)).toBeTruthy();
    expect(screen.getByText(/After that it renews at the regular monthly price/)).toBeTruthy();
  });
  it('says neither without time left', async () => {
    await step({});
    expect(screen.queryByText(/come after the time/)).toBeNull();
    expect(screen.getByText(/After the 14 days it renews/)).toBeTruthy();
  });
});
