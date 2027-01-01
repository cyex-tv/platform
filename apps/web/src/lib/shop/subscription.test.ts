import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';

const gql = vi.fn();
const polarOpen = vi.fn();
let polarEvent: ((e: { name: 'success' | 'close' }) => void) | null = null;
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), ApiError: class extends Error {} }));
vi.mock('$lib/queries', () => ({
  ME: 'ME',
  MY_SUBSCRIPTION: 'BILLING',
  HUB_PROGRESS: 'PROGRESS',
  MY_RECEIVED_GIFTS: 'GIFTS',
  START_SUBSCRIPTION: 'START',
  MOVE_SUBSCRIPTION: 'MOVE',
  CANCEL_SUBSCRIPTION: 'CANCEL',
  RESUME_SUBSCRIPTION: 'RESUME',
  SUBSCRIPTION_PORTAL: 'PORTAL',
}));
const loadOffers = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/campaigns/campaigns.svelte', () => ({ loadOffers }));
vi.mock('$lib/tool/session.svelte', () => ({ session: { me: null }, loadMe: vi.fn().mockResolvedValue({}) }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: vi.fn(), fail: vi.fn() }));
vi.mock('./polar', () => ({
  openPayment: (url: string, onevent: (e: { name: 'success' | 'close' }) => void) => {
    polarEvent = onevent;
    return polarOpen(url);
  },
}));

import { again } from '$lib/tool/same-account';
import { session } from '$lib/tool/session.svelte';
import { cancel, loadBilling, loadHub, move, resetSubscription, resume, safePortal, subscribe, subscription, watchCheckout } from './subscription.svelte';

const billing = (state: string, over: object = {}) => ({ available: true, state, plan: null, paidUntil: null, renewsAt: null, canManage: false, offers: [], giftOffers: [], ...over });

beforeEach(() => {
  vi.useFakeTimers();
  gql.mockReset();
  polarOpen.mockReset().mockResolvedValue(undefined);
  polarEvent = null;
  resetSubscription();
});
afterEach(() => vi.useRealTimers());

describe('safePortal', () => {
  it('allows https on polar.sh, its subdomains and Stripe’s portal only', () => {
    expect(safePortal('https://polar.sh/cyex/portal?x=1')).toBeTruthy();
    expect(safePortal('https://cyex.polar.sh/portal')).toBeTruthy();
    expect(safePortal('https://billing.stripe.com/p/session/x')).toBeTruthy();
    expect(safePortal('https://x.billing.stripe.com/')).toBeNull();
    for (const bad of ['http://polar.sh/x', 'https://evil.example/polar.sh', 'https://polar.sh.evil.example/', 'https://polar.sh:8443/', 'https://u:p@polar.sh/', 'javascript:alert(1)', '', null, undefined]) {
      expect(safePortal(bad as string)).toBeNull();
    }
  });
});

describe('moving to another provider', () => {
  it('is through once the API says moved, not because the old one is still active', async () => {
    gql
      .mockResolvedValueOnce({ moveSubscription: { transactionId: 'c1', checkoutUrl: 'https://checkout.stripe.com/c/pay/x', provider: 'stripe' } })
      .mockResolvedValue({ mySubscription: billing('ACTIVE', { canMove: true, moved: false }) });
    await move();
    expect(gql).toHaveBeenCalledWith('MOVE', {});
    expect(polarOpen).toHaveBeenCalledWith('https://checkout.stripe.com/c/pay/x');
    resetSubscription();
    // Back on the page.
    watchCheckout(true);
    await vi.advanceTimersByTimeAsync(2600);
    expect(subscription.phase).toBe('confirming');
    gql.mockResolvedValue({ mySubscription: billing('ACTIVE', { canMove: false, moved: true }) });
    await vi.advanceTimersByTimeAsync(2600);
    expect(subscription.phase).toBe('idle');
    expect(subscription.error).toBeNull();
    expect(loadOffers).toHaveBeenCalledWith(true);
  });
});

describe('signed in as someone else in another tab', () => {
  it.each([['subscribing', () => subscribe()], ['moving', () => move()]])('%s sends nothing: the page loads again', async (_what, start) => {
    const load = vi.spyOn(again, 'load').mockImplementation(() => {});
    Object.assign(session, { me: { id: 'U1' } });
    gql.mockResolvedValue({ me: { id: 'U2' } });
    await start();
    expect(load).toHaveBeenCalledOnce();
    expect(gql.mock.calls.some(([doc]) => doc === 'START' || doc === 'MOVE')).toBe(false);
    Object.assign(session, { me: null });
    load.mockRestore();
  });
});

describe('subscribing', () => {
  const started = { startSubscriptionCheckout: { transactionId: 'c1', checkoutUrl: 'https://buy.polar.sh/polar_c_x', provider: 'polar' } };

  it('opens Polar’s checkout, then waits for the webhook before saying it is active', async () => {
    gql.mockResolvedValueOnce(started).mockResolvedValue({ mySubscription: billing('NONE') });
    await subscribe();
    expect(polarOpen).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_x');
    expect(gql).toHaveBeenCalledWith('START', { plan: 'MONTHLY' });
    expect(subscription.phase).toBe('paying');
    // "success" in the window only starts the wait.
    polarEvent!({ name: 'success' });
    expect(subscription.phase).toBe('confirming');
    await vi.advanceTimersByTimeAsync(2600);
    expect(subscription.phase).toBe('confirming');
    gql.mockResolvedValue({ mySubscription: billing('ACTIVE', { renewsAt: '2027-01-01T00:00:00Z' }) });
    await vi.advanceTimersByTimeAsync(2600);
    expect(subscription.phase).toBe('idle');
    expect(subscription.billing?.state).toBe('ACTIVE');
  });

  it('closing the window without paying goes back to idle', async () => {
    gql.mockResolvedValueOnce(started).mockResolvedValue({ mySubscription: billing('NONE') });
    await subscribe();
    polarEvent!({ name: 'close' });
    expect(subscription.phase).toBe('idle');
  });

  it('never opens a link outside Polar’s hosts', async () => {
    gql.mockResolvedValueOnce({ startSubscriptionCheckout: { ...started.startSubscriptionCheckout, checkoutUrl: 'https://evil.example/pay' } });
    await subscribe();
    expect(polarOpen).not.toHaveBeenCalled();
    expect(subscription.phase).toBe('idle');
    expect(subscription.error).toMatch(/securely/);
  });

  it('says why it could not start', async () => {
    gql.mockRejectedValueOnce(new Error('down'));
    await subscribe();
    expect(subscription.phase).toBe('idle');
    expect(subscription.error).toBeTruthy();
  });
  it('tells a plan change apart when another checkout is open', async () => {
    const e = Object.assign(new ApiError('x', 'checkout_open'), { code: 'checkout_open' });
    gql.mockRejectedValueOnce(e);
    await subscribe();
    expect(subscription.phase).toBe('idle');
    expect(subscription.error).toMatch(/another checkout open/);
  });
});

describe('cancel and resume', () => {
  it('take the answer as the new state', async () => {
    gql.mockResolvedValueOnce({ cancelSubscription: billing('CANCELING', { paidUntil: '2027-01-01T00:00:00Z' }) });
    await cancel();
    expect(subscription.billing?.state).toBe('CANCELING');
    gql.mockResolvedValueOnce({ resumeSubscription: billing('ACTIVE') });
    await resume();
    expect(subscription.billing?.state).toBe('ACTIVE');
  });

  it('keeps the old state and says so when it fails', async () => {
    gql.mockResolvedValueOnce({ mySubscription: billing('ACTIVE') });
    await loadBilling();
    gql.mockRejectedValueOnce(new Error('down'));
    await cancel();
    expect(subscription.billing?.state).toBe('ACTIVE');
    expect(subscription.error).toBeTruthy();
    expect(subscription.busy).toBe(false);
  });
});

describe('the yearly plan', () => {
  it('asks for the plan it was given', async () => {
    gql.mockResolvedValueOnce({ startSubscriptionCheckout: { transactionId: 'c2', checkoutUrl: 'https://buy.polar.sh/polar_c_y', provider: 'polar', giftId: null } });
    await subscribe('YEARLY');
    expect(gql).toHaveBeenCalledWith('START', { plan: 'YEARLY' });
    expect(subscription.phase).toBe('paying');
  });
});

describe('loadHub', () => {
  it('keeps what arrived when one part fails, and flags it', async () => {
    gql.mockImplementation(async (doc: string) => {
      if (doc === 'BILLING') return { mySubscription: billing('ACTIVE', { plan: 'MONTHLY' }) };
      if (doc === 'PROGRESS') return { mySubscriberProgress: { subscribed: true, months: 2, steps: [3], nextStep: 3, totalDays: 40, currentCosmetics: [] } };
      throw new Error('down');
    });
    await loadHub();
    expect(subscription.billing?.plan).toBe('MONTHLY');
    expect(subscription.progress?.months).toBe(2);
    expect(subscription.gifts).toBeNull();
    expect(subscription.hubFailed).toBe(true);
  });

  it('says so when the billing is missing', async () => {
    gql.mockRejectedValue(new Error('down'));
    await loadHub();
    expect(subscription.billing).toBeNull();
    expect(subscription.error).toBeTruthy();
  });
});

describe('new monthly cosmetics while the page is open', () => {
  const paint = { kind: 'PAINT', id: 'P1', name: 'Menthol Breeze' };
  const progress = (over: object) => ({ mySubscriberProgress: { subscribed: true, months: 1, steps: [0], nextStep: null, totalDays: 3, currentCosmetics: [], changesInSeconds: null, ...over } });
  let answers: (object | Error)[] = [];
  let asked = 0;
  beforeEach(() => {
    vi.useFakeTimers();
    asked = 0;
    gql.mockImplementation(async (doc: string) => {
      if (doc === 'BILLING') return { mySubscription: billing('ACTIVE') };
      if (doc !== 'PROGRESS') return { myReceivedGifts: [] };
      asked++;
      const a = answers.length > 1 ? answers.shift()! : answers[0];
      if (a instanceof Error) throw a;
      return a;
    });
  });
  afterEach(() => {
    resetSubscription();
    vi.useRealTimers();
  });

  it('shows them when they start, and then stops asking', async () => {
    answers = [progress({ changesInSeconds: 60 }), progress({ currentCosmetics: [paint] })];
    await loadHub();
    await vi.advanceTimersByTimeAsync(59_000);
    expect(asked).toBe(1);
    await vi.advanceTimersByTimeAsync(4_000);
    expect(subscription.progress?.currentCosmetics).toEqual([paint]);
    await vi.advanceTimersByTimeAsync(3_600_000);
    expect(asked).toBe(2);
  });

  it('keeps what it shows when asking fails, and gives up after a few tries', async () => {
    answers = [progress({ changesInSeconds: 5, currentCosmetics: [paint] }), new Error('down')];
    await loadHub();
    await vi.advanceTimersByTimeAsync(3_600_000);
    expect(subscription.progress?.currentCosmetics).toEqual([paint]);
    expect(asked).toBe(6);
  });

  it('never asks in a tight loop, and not at all once the page is left', async () => {
    answers = [progress({ changesInSeconds: 1 })];
    await loadHub();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(asked).toBeLessThanOrEqual(11);
    const before = asked;
    resetSubscription();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(asked).toBe(before);
    expect(subscription.progress).toBeNull();
  });
});
