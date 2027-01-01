import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { HubBilling, HubProgress, ReceivedGift } from '$lib/queries/subscription';

const { state, actions } = vi.hoisted(() => ({
  state: { billing: null as unknown, progress: null as unknown, gifts: null as unknown, hubFailed: false, phase: 'idle', error: null as string | null, busy: false },
  actions: { subscribe: vi.fn(), move: vi.fn(), cancel: vi.fn(), resume: vi.fn(), changePlan: vi.fn(), keepPlan: vi.fn(), openPortal: vi.fn(), loadHub: vi.fn() },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/shop/subscription.svelte', () => ({ subscription: state, ...actions }));
// The campaign offer (ADR 0056): its store is the real one, its calls are counted; no 3D in jsdom.
const { claimOffer } = vi.hoisted(() => ({ claimOffer: vi.fn() }));
vi.mock('$lib/campaigns/campaigns.svelte', async (real) => ({ ...(await real<object>()), claimOffer }));
vi.mock('$lib/home/capable', () => ({ capable: () => false, readEnv: () => ({}), motionReduced: () => true }));

import SubscriptionHub from './SubscriptionHub.svelte';
import { campaigns, resetCampaigns } from '$lib/campaigns/campaigns.svelte';

const offers = [
  { plan: 'MONTHLY' as const, priceCents: 399, currency: 'USD' },
  { plan: 'YEARLY' as const, priceCents: 3990, currency: 'USD' },
];
const billing = (over: Partial<HubBilling> = {}): HubBilling => ({ available: true, state: 'NONE', plan: null, paidUntil: null, renewsAt: null, canManage: false, canMove: false, moved: false, trial: false, chargeMovedFrom: null, chargeMovingTo: null, nextChargeCents: 399, nextChargeCurrency: 'USD', nextPlan: null, nextPlanAt: null, offers, giftOffers: [], ...over });
const progress = (over: Partial<HubProgress> = {}): HubProgress => ({ changesInSeconds: null, subscribed: false, months: 0, steps: [0, 3, 6], nextStep: 3, totalDays: 0, currentCosmetics: [], reachedStep: null, reachedCosmetics: [], nextCosmetics: [], nextStepAt: null, reachedPending: 0, nextRunAt: '2026-12-10T11:00:00Z', ...over });
const ana = { id: 'u1', displayName: 'Ana', login: 'ana', platform: 'TWITCH' as const, avatar: null };
const gift = (state: ReceivedGift['state'], over: Partial<ReceivedGift> = {}): ReceivedGift => ({ id: 'g' + Math.random(), kind: 'MONTH', from: ana, anonymous: false, startsAt: '2026-12-01T10:00:00Z', endsAt: '2026-12-31T10:00:00Z', state, ...over });
const active = { state: 'ACTIVE' as const, plan: 'MONTHLY' as const, renewsAt: '2026-12-24T18:30:00Z', paidUntil: '2026-12-24T18:30:00Z', canManage: true };

function show(b: HubBilling, p: HubProgress | null, gifts: ReceivedGift[] | null = [], over: Partial<typeof state> = {}) {
  Object.assign(state, { billing: b, progress: p, gifts, hubFailed: false, phase: 'idle', error: null, busy: false, ...over });
  return render(SubscriptionHub, { props: { billing: b } });
}
const has = (t: string | RegExp) => screen.queryAllByText(t).length > 0;

beforeEach(() => {
  for (const f of Object.values(actions)) f.mockReset();
  claimOffer.mockReset();
  resetCampaigns();
});
afterEach(() => cleanup());

describe('the subscription page, state by state', () => {
  it('Polar not set up: one calm sentence and the shop link', () => {
    show(billing({ available: false, offers: [] }), progress());
    expect(has('Payments aren’t available')).toBe(true);
    expect(screen.getByRole('link', { name: 'Browse the shop' })).toBeTruthy();
    expect(screen.queryByText('Your subscription')).toBeNull();
  });

  it('not subscribed: Monthly is preselected, Yearly one click away with its price', async () => {
    show(billing(), progress());
    expect(has('$3.99')).toBe(true);
    expect(screen.getByRole('button', { name: 'Subscribe monthly' })).toBeTruthy();
    expect(has('12 months for the price of 10')).toBe(false);
    await fireEvent.click(screen.getByRole('radio', { name: 'Yearly' }));
    expect(has('$39.90')).toBe(true);
    expect(screen.getByRole('button', { name: 'Subscribe yearly' })).toBeTruthy();
  });

  it('only Yearly offered: Yearly stays selected', () => {
    show(billing({ offers: [offers[1]] }), progress());
    expect(screen.getByRole('button', { name: 'Subscribe yearly' })).toBeTruthy();
    expect(has('$39.90')).toBe(true);
  });

  it('not subscribed: the offer with Monthly and Yearly, and "12 months for the price of 10"', async () => {
    show(billing(), progress());
    await fireEvent.click(screen.getByRole('radio', { name: 'Yearly' }));
    expect(has('Subscribe')).toBe(true);
    expect(has('12 months for the price of 10')).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: /Subscribe/ }));
    expect(actions.subscribe).toHaveBeenCalled();
    expect(screen.queryByText('Cancel subscription')).toBeNull();
  });

  it('monthly: plan and price, the day and amount of the next charge, Cancel and Manage billing', () => {
    show(billing(active), progress({ subscribed: true, months: 2, totalDays: 61 }));
    expect(has('Monthly · $3.99 a month')).toBe(true);
    expect(has('Active')).toBe(true);
    expect(has('Next charge')).toBe(true);
    expect(has('2026/12/24 · $3.99')).toBe(true);
    expect(has('61 days')).toBe(true);
    expect(screen.getByRole('button', { name: 'Cancel subscription' })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Manage billing/ })).toBeTruthy();
    expect(screen.queryByText('Resume subscription')).toBeNull();
  });

  it('one paid through the old provider can be moved: what is charged when, and the button', async () => {
    show(billing({ ...active, canMove: true }), progress({ subscribed: true }));
    expect(has(/Nothing is charged until 2026\/12\/24\. After that it’s \$3\.99 a month/)).toBe(true);
    expect(has(/turns your renewal back on/)).toBe(false);
    await fireEvent.click(screen.getByRole('button', { name: 'Move my subscription' }));
    expect(actions.move).toHaveBeenCalledOnce();
  });

  it('a cancelled one says that moving renews it; with a switch scheduled, that plan’s price', () => {
    show(billing({ ...active, canMove: true, state: 'CANCELING', renewsAt: null }), progress({ subscribed: true }));
    expect(has(/turns your renewal back on/)).toBe(true);
    expect(has(/until the time you’ve paid for ends/)).toBe(true);
    cleanup();
    show(billing({ ...active, canMove: true, nextPlan: 'YEARLY' }), progress({ subscribed: true }));
    expect(has(/\$39\.90 a year/)).toBe(true);
  });

  it('while the move campaign runs, its offer stands in for the plain box, with the price after it', async () => {
    const move = { campaignId: 'm', title: 'Move to Stripe, get 30 days free', body: null, trigger: 'PROVIDER_MOVE' as const, reward: 'SUBSCRIPTION_TRIAL' as const, trialDays: 30, autoRenew: true,
      endsAt: null, state: 'ELIGIBLE' as const, dismissed: true, reason: null, moves: true, firstPaymentAt: '2027-01-23T18:30:00Z' };
    Object.assign(campaigns, { offers: [move] });
    show(billing({ ...active, canMove: true }), progress({ subscribed: true }));
    expect(screen.getByRole('heading', { name: 'Move to Stripe, get 30 days free' })).toBeTruthy();
    expect(screen.queryByText('Move your subscription')).toBeNull();
    expect(has('First payment on 2027/01/23')).toBe(true);
    expect(has(/After that it’s \$3\.99 a month/)).toBe(true);
    const buttons = screen.getAllByRole('button', { name: 'Move my subscription' });
    expect(buttons).toHaveLength(1);
    await fireEvent.click(buttons[0]);
    expect(claimOffer).toHaveBeenCalledWith('m', expect.anything());
    expect(actions.move).not.toHaveBeenCalled();
  });

  it('time from a code or a campaign: never says that the subscription has ended', () => {
    show(billing({ state: 'ENDED' }), progress({ subscribed: true, totalDays: 18 }));
    expect(has('Gifted time')).toBe(true);
    expect(has('Keep it going')).toBe(true);
    expect(has(/has ended/)).toBe(false);
  });

  it('moved: the first payment’s date, no button and no plan switch until then', () => {
    show(billing({ ...active, moved: true }), progress({ subscribed: true }));
    expect(has(/Nothing has been charged; the first payment is on 2026\/12\/24/)).toBe(true);
    expect(screen.queryByRole('button', { name: 'Move my subscription' })).toBeNull();
    expect(screen.queryByRole('button', { name: /Switch to/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Cancel subscription' })).toBeTruthy();
  });

  it('a free trial: says so, and that the first payment comes at the end', () => {
    show(billing({ ...active, trial: true }), progress({ subscribed: true }));
    expect(has('Free trial')).toBe(true);
    expect(has('First charge')).toBe(true);
    expect(screen.queryByText('Next charge')).toBeNull();
  });

  it('the cancel bubble’s action reads "Cancel subscription", not a bare "Cancel"', async () => {
    show(billing(active), progress({ subscribed: true }));
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel subscription' }));
    const bubble = await screen.findByRole('alertdialog');
    expect(within(bubble).getByRole('button', { name: 'Cancel subscription' })).toBeTruthy();
  });

  it('the cancel bubble says what happens, not just the label again', async () => {
    show(billing(active), progress({ subscribed: true }));
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel subscription' }));
    const bubble = await screen.findByRole('alertdialog');
    expect(within(bubble).getByText(/You keep it until .*It won’t renew after that\./)).toBeTruthy();
  });

  it('yearly: says a year', () => {
    show(billing({ ...active, plan: 'YEARLY' }), progress({ subscribed: true }));
    expect(has('Yearly · $39.90 a year')).toBe(true);
  });

  it('cancelled but still running: says when it ends, offers Resume, no Cancel', async () => {
    show(billing({ ...active, state: 'CANCELING', renewsAt: null }), progress({ subscribed: true }));
    expect(has('Cancelled, still running')).toBe(true);
    expect(screen.getByText(/It won’t renew\./)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Cancel subscription' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Resume subscription' }));
    expect(actions.resume).toHaveBeenCalled();
  });

  it('a trial that does not renew: not called cancelled, and renewal can be turned on', async () => {
    show(billing({ ...active, state: 'CANCELING', renewsAt: null, trial: true }), progress({ subscribed: true }));
    expect(has('Free trial, doesn’t renew')).toBe(true);
    expect(has('Cancelled, still running')).toBe(false);
    expect(screen.getByText(/Nothing is charged: the trial ends/)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Turn on renewal' }));
    expect(actions.resume).toHaveBeenCalled();
  });

  it('past due: says the payment failed and points to billing', () => {
    show(billing({ ...active, state: 'PAST_DUE', renewsAt: null }), progress({ subscribed: true }));
    expect(has('Payment failed')).toBe(true);
    expect(screen.getByText(/Update your payment method under Manage billing/)).toBeTruthy();
  });

  it('gifted only: names the giver, when it ends, and still offers your own', () => {
    show(billing(), progress({ subscribed: true }), [gift('RUNNING'), gift('QUEUED', { startsAt: '2026-12-31T10:00:00Z', endsAt: '2027-01-30T10:00:00Z', from: null, anonymous: true })]);
    expect(has('Gifted time')).toBe(true);
    expect(document.body.textContent).toMatch(/Gifted by .?Ana/);
    expect(document.body.textContent).toContain('Anonymous gift');
    // The anonymous row has its own round tile with the gift icon inside it, like a named row's avatar.
    expect(document.querySelector('.gifts .anon svg')).toBeTruthy();
    expect(has('Keep it going')).toBe(true);
    expect(screen.queryByRole('button', { name: 'Cancel subscription' })).toBeNull();
    expect(screen.getByText(/Queued gifts start when/)).toBeTruthy();
  });

  it('gifted and paid: the charge waits for the gift, and the page says from when it moved', () => {
    const until = '2027-01-23T18:30:00Z';
    show(billing({ ...active, renewsAt: until, paidUntil: until, chargeMovedFrom: active.renewsAt }), progress({ subscribed: true }), [gift('QUEUED', { startsAt: active.renewsAt, endsAt: until })]);
    expect(has('2027/01/23 · $3.99')).toBe(true);
    expect(has('Your free days come first, so the charge moved from 2026/12/24.')).toBe(true);
    expect(screen.queryByText('Gifted time until')).toBeNull();
  });

  it('a charge that isn’t moved yet keeps its date and says where it goes', () => {
    show(billing({ ...active, chargeMovingTo: '2027-01-23T18:30:00Z' }), progress({ subscribed: true }));
    expect(has('2026/12/24 · $3.99')).toBe(true);
    expect(has(/the next charge moves to 2027\/01\/23/)).toBe(true);
  });

  it('a charge that couldn’t be moved: the gifted days come after it', () => {
    show(billing(active), progress({ subscribed: true }), [gift('QUEUED', { startsAt: active.renewsAt, endsAt: '2027-01-23T18:30:00Z' })]);
    expect(has('Your gifted days come after your paid time.')).toBe(true);
    expect(has('Gifted time until')).toBe(true);
  });

  it('cancelled with days to come: when everything runs out, and no charge', () => {
    show(billing({ ...active, state: 'CANCELING', renewsAt: null, paidUntil: '2027-01-23T18:30:00Z' }), progress({ subscribed: true }));
    expect(has('Runs out')).toBe(true);
    expect(has(/^2027\/01\/23 \d\d:\d\d$/)).toBe(true);
    expect(screen.queryByText('Next charge')).toBeNull();
  });

  it('lapsed: says it ended, the total days, and offers to subscribe again', async () => {
    show(billing({ state: 'ENDED' }), progress({ totalDays: 90 }), [gift('ENDED')]);
    expect(screen.getByText(/Your subscription has ended. You were subscribed for 90 days in total./)).toBeTruthy();
    await fireEvent.click(screen.getByRole('radio', { name: 'Yearly' }));
    expect(has('12 months for the price of 10')).toBe(true);
  });

  it('shows the monthly cosmetics and the ladder with the days to the next step', () => {
    const at = new Date(Date.now() + 40 * 86_400_000 - 3_600_000).toISOString();
    show(billing(active), progress({ subscribed: true, months: 1, nextStepAt: at, currentCosmetics: [{ kind: 'BADGE', id: 'b1', name: 'Winter badge', badge: null, paint: null }] }));
    expect(has('Monthly cosmetics')).toBe(true);
    expect(has('Winter badge')).toBe(true);
    expect(has('Month ladder')).toBe(true);
    expect(screen.getByText('40 days to go')).toBeTruthy();
    // No word for what a cosmetic is: the picture says it.
    expect(screen.queryByText('Badge')).toBeNull();
  });

  it('a step whose time is there, or whose cosmetics wait, says when the next run brings them', () => {
    const past = new Date(Date.now() - 60_000).toISOString();
    const c = (id: string, name: string) => ({ kind: 'BADGE' as const, id, name, badge: null, paint: null });
    show(billing(active), progress({ subscribed: true, months: 2, steps: [1, 2, 3], nextStep: 3, reachedStep: 2, reachedPending: 1, nextStepAt: past, reachedCosmetics: [c('r', 'Two')], nextCosmetics: [c('n', 'Three')] }));
    expect(within(screen.getByRole('region', { name: 'You have: 2 months' })).getByText(/Arrives/)).toBeTruthy();
    expect(screen.getByText('Reached. Arrives with the next run')).toBeTruthy();
    expect(document.querySelectorAll('time[datetime="2026-12-10T11:00:00Z"]').length).toBe(2);
  });

  it('the ladder lists two steps only: the one you have and the next', () => {
    const c = (id: string, name: string) => ({ kind: 'BADGE' as const, id, name, badge: null, paint: null });
    show(billing(active), progress({ subscribed: true, months: 4, steps: [0, 3, 6, 12], nextStep: 6, reachedStep: 3, nextStepAt: new Date(Date.now() + 70 * 86_400_000 - 3_600_000).toISOString(), reachedCosmetics: [c('r', 'Spring badge')], nextCosmetics: [c('n', 'Summer badge')] }));
    const have = screen.getByRole('region', { name: 'You have: 3 months' });
    // The steps carry no marks of their own: no tick, no circle, no "You have" or "Next".
    expect(screen.queryByText('You have')).toBeNull();
    expect(screen.queryByText('Next')).toBeNull();
    expect(document.querySelector('.rung .hd svg, .rung .mk')).toBeNull();
    expect(within(have).getByText('Spring badge')).toBeTruthy();
    const next = screen.getByRole('region', { name: 'Next: 6 months' });
    expect(within(next).getByText('Summer badge')).toBeTruthy();
    expect(screen.queryByRole('region', { name: /12 months/ })).toBeNull();
    expect(screen.queryByRole('region', { name: /Every subscriber/ })).toBeNull();
    expect(screen.getByText('70 days to go')).toBeTruthy();
  });

  it('the monthly cosmetics leave out the streak badge: it shows under the step you have, the paint once', () => {
    const paint = { id: 'p1', name: 'Rose Ember', kind: 'LINEAR', requiresSubscription: true, createdAt: '2026-12-01T00:00:00Z', angle: 90, repeat: false, shape: 'CIRCLE', color: null, stops: [{ at: 0, color: '#f00' }, { at: 1, color: '#00f' }], shadows: [], image: null };
    const rose = { kind: 'PAINT' as const, id: 'p1', name: 'Rose Ember', badge: null, paint: paint as never };
    const one = { kind: 'BADGE' as const, id: 'b1', name: 'Subscriber - 1 Month', badge: null, paint: null };
    const two = { kind: 'BADGE' as const, id: 'b2', name: 'Subscriber - 2 Months', badge: null, paint: null };
    show(billing(active), progress({ subscribed: true, months: 1, steps: [1, 2], nextStep: 2, reachedStep: 1, currentCosmetics: [rose, one], reachedCosmetics: [one], nextCosmetics: [two] }));
    const month = screen.getByRole('heading', { name: /Monthly cosmetics/ }).closest('section') as HTMLElement;
    expect(within(month).queryByText('Subscriber - 1 Month')).toBeNull();
    expect(screen.getAllByRole('button', { name: 'Preview paint: Rose Ember' })).toHaveLength(1);
    expect(within(screen.getByRole('region', { name: 'You have: 1 month' })).getByText('Subscriber - 1 Month')).toBeTruthy();
    expect(within(screen.getByRole('region', { name: 'Next: 2 months' })).getByText('Subscriber - 2 Months')).toBeTruthy();
  });

  it('clicking a paint opens the large preview', async () => {
    const paint = { id: 'p1', name: 'Rose Ember', kind: 'LINEAR', requiresSubscription: true, createdAt: '2026-12-01T00:00:00Z', angle: 90, repeat: false, shape: 'CIRCLE', color: null, stops: [{ at: 0, color: '#f00' }, { at: 1, color: '#00f' }], shadows: [], image: null };
    show(billing(active), progress({ subscribed: true, months: 1, currentCosmetics: [{ kind: 'PAINT', id: 'p1', name: 'Rose Ember', badge: null, paint: paint as never }] }));
    const open = screen.getByRole('button', { name: 'Preview paint: Rose Ember' });
    expect(open.getAttribute('aria-haspopup')).toBe('dialog');
    await fireEvent.click(open);
    expect(open.getAttribute('aria-expanded')).toBe('true');
    expect(document.querySelector('dialog.cos-pv, .cos-pv')).toBeTruthy();
  });

  it('the ladder says "Every subscriber" below the first step, and ends at the last one', () => {
    show(billing(active), progress({ subscribed: true, months: 0, steps: [3], nextStep: 3, reachedStep: null }));
    expect(screen.getByRole('region', { name: 'You have: Every subscriber' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Next: 3 months' })).toBeTruthy();
    cleanup();
    show(billing(active), progress({ subscribed: true, months: 9, steps: [0, 6], nextStep: null, reachedStep: 6 }));
    expect(screen.getByRole('region', { name: 'You have: 6 months' })).toBeTruthy();
    expect(screen.queryByText('Next')).toBeNull();
    expect(has('You have reached every step.')).toBe(true);
  });

  it('confirming and slow: a status line while the payment is checked', () => {
    show(billing(), progress(), [], { phase: 'confirming' });
    expect(screen.getByRole('status').textContent).toContain('Confirming your payment…');
    cleanup();
    show(billing(), progress(), [], { phase: 'slow' });
    expect(screen.getByRole('status').textContent).toContain('Still waiting for the payment to be confirmed');
  });

  it('shows a failed call as a sentence, and a retry when the gifts did not load', async () => {
    show(billing(active), progress({ subscribed: true }), null, { error: 'Couldn’t reach the server. Try again in a moment.', hubFailed: true });
    expect(screen.getByRole('alert').textContent).toContain('Couldn’t reach the server');
    await fireEvent.click(screen.getByRole('button', { name: /Try again|Retry/ }));
    expect(actions.loadHub).toHaveBeenCalled();
  });
});

describe('the campaign offer on the subscription page', () => {
  const offer = (over: object = {}) => ({
    campaignId: 'c1', title: 'Your first month is on us', body: 'You brought your emotes over.', reward: 'SUBSCRIPTION_TRIAL', trialDays: 30, autoRenew: false,
    endsAt: '2026-12-31T12:00:00Z', state: 'ELIGIBLE' as const, dismissed: false, reason: null, ...over,
  });
  const withOffers = (list: object[], over: Partial<typeof campaigns> = {}, via = false) => {
    Object.assign(campaigns, { offers: list, ...over });
    Object.assign(state, { billing: billing(), progress: progress(), gifts: [], hubFailed: false, phase: 'idle', error: null, busy: false });
    return render(SubscriptionHub, { props: { billing: billing(), campaignVia: via } });
  };

  it('eligible: the offer first, with the trial, renewal and end, and the claim button', async () => {
    withOffers([offer()]);
    expect(screen.getByRole('heading', { name: 'Your first month is on us' })).toBeTruthy();
    expect(has('30-day free trial')).toBe(true);
    expect(has('Doesn’t renew unless you turn it on')).toBe(true);
    expect(has('Offer ends 2026/12/31')).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Claim your free month' }));
    expect(claimOffer).toHaveBeenCalledWith('c1', expect.objectContaining({ ondone: actions.loadHub }));
    // The plans are still there below it.
    expect(screen.getByRole('button', { name: 'Subscribe monthly' })).toBeTruthy();
  });

  it('free days: no card, and the button gets them', async () => {
    withOffers([offer({ reward: 'SUBSCRIPTION_DAYS' })]);
    expect(has('No card, nothing to cancel')).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Get your 30 free days' }));
    expect(claimOffer).toHaveBeenCalledWith('c1', expect.objectContaining({ ondone: actions.loadHub }));
  });

  it('put away in the pop-up: still here', () => {
    withOffers([offer({ dismissed: true })]);
    expect(screen.getByRole('button', { name: 'Claim your free month' })).toBeTruthy();
  });

  it('pending: "Finish claiming your 30-day trial"', () => {
    withOffers([offer({ state: 'PENDING' })]);
    expect(screen.getByRole('heading', { name: 'Finish claiming your 30-day trial' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Finish claiming' })).toBeTruthy();
  });

  it('claimed: nothing more', () => {
    withOffers([offer({ state: 'CLAIMED' })]);
    expect(screen.queryByText(/free month|Finish claiming/)).toBeNull();
  });

  it('not eligible: nothing, unless the person came back from the checkout, then the reason', () => {
    const reason = 'This offer is for accounts that haven’t had a subscription yet.';
    withOffers([offer({ state: 'NOT_ELIGIBLE', reason })]);
    expect(screen.queryByText(reason)).toBeNull();
    cleanup();
    withOffers([offer({ state: 'NOT_ELIGIBLE', reason })], {}, true);
    expect(screen.getByText(reason)).toBeTruthy();
  });

  it('starting the trial, then slow: a calm status line in place of the offer', () => {
    withOffers([offer({ state: 'PENDING' })], { phase: 'confirming' });
    expect(screen.getByRole('status').textContent).toContain('Starting your trial…');
    expect(screen.queryByRole('button', { name: 'Finish claiming' })).toBeNull();
    cleanup();
    withOffers([offer({ state: 'PENDING' })], { phase: 'slow' });
    expect(screen.getByRole('status').textContent).toContain('We’re checking your trial status. This can take a minute.');
  });

  it('a claim error shows with the offer', () => {
    withOffers([offer()], { error: 'This offer has ended.', claiming: 'c1' });
    expect(screen.getByRole('alert').textContent).toBe('This offer has ended.');
  });
});
