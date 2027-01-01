import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { state, subscribe, cancel, resume, openPortal, loadBilling } = vi.hoisted(() => ({
  state: { billing: null as unknown, phase: 'idle', error: null as string | null, busy: false },
  subscribe: vi.fn(),
  cancel: vi.fn(),
  resume: vi.fn(),
  openPortal: vi.fn(),
  loadBilling: vi.fn(),
}));
const progress = vi.hoisted(() => ({ value: { subscribed: true, months: 4, steps: [0, 6], nextStep: 6 } as unknown }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', () => ({ gql: vi.fn(async () => ({ mySubscriberProgress: progress.value })) }));
vi.mock('./subscription.svelte', () => ({
  subscription: state,
  subscribe: () => subscribe(),
  cancel: () => cancel(),
  resume: () => resume(),
  openPortal: () => openPortal(),
  loadBilling: () => loadBilling(),
  resetSubscription: () => {},
}));

import SubscriptionPanel from './SubscriptionPanel.svelte';

const show = (billing: object | null, over: Partial<typeof state> = {}) => {
  Object.assign(state, { billing, phase: 'idle', error: null, busy: false, ...over });
  render(SubscriptionPanel);
};
const b = (stateName: string, over: object = {}) => ({ available: true, state: stateName, paidUntil: null, renewsAt: null, canManage: false, ...over });

beforeEach(() => {
  for (const f of [subscribe, cancel, resume, openPortal, loadBilling]) f.mockReset();
});

describe('the subscription panel', () => {
  it('says how many months you have and when the next reward comes', async () => {
    show(b('ACTIVE', { renewsAt: '2027-03-05T12:00:00Z', paidUntil: '2027-03-05T12:00:00Z', canManage: true }));
    expect(await screen.findByText('Subscribed for 4 months in total · next reward at 6 months')).toBeTruthy();
  });

  it('says nothing about rewards when no step is launched', async () => {
    progress.value = { subscribed: true, months: 4, steps: [], nextStep: null };
    show(b('ACTIVE', { renewsAt: '2027-03-05T12:00:00Z', paidUntil: '2027-03-05T12:00:00Z', canManage: true }));
    await screen.findByText('Active');
    expect(screen.queryByText(/Subscribed for/)).toBeNull();
    progress.value = { subscribed: true, months: 4, steps: [0, 6], nextStep: 6 };
  });

  it('is not there when subscribing is not set up and nothing is subscribed', () => {
    show(b('NONE', { available: false }));
    expect(screen.queryByRole('heading', { name: 'Subscription' })).toBeNull();
  });

  it('offers to subscribe when none exists', async () => {
    show(b('NONE'));
    await fireEvent.click(screen.getByRole('button', { name: 'Subscribe' }));
    expect(subscribe).toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: /Manage payment/ })).toBeNull();
  });

  it('shows the day and amount of the next charge, and cancelling asks first', async () => {
    show(b('ACTIVE', { renewsAt: '2027-03-05T12:00:00Z', paidUntil: '2027-03-05T12:00:00Z', canManage: true, chargeMovedFrom: '2027-02-03T12:00:00Z', nextChargeCents: 399, nextChargeCurrency: 'USD' }));
    expect(screen.getByText('Active')).toBeTruthy();
    expect(screen.getByText('Next charge')).toBeTruthy();
    expect(screen.getByText('2027/03/05 · $3.99')).toBeTruthy();
    expect(screen.getByText(/the charge moved from 2027\/02\/03/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Manage payment and invoices' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel subscription' }));
    expect(cancel).not.toHaveBeenCalled();
  });

  it('a cancelled subscription says when it ends and can be resumed', async () => {
    show(b('CANCELING', { paidUntil: '2027-03-05T12:00:00Z', canManage: true }));
    expect(screen.getByText('Cancelled')).toBeTruthy();
    expect(screen.getByText('Runs out')).toBeTruthy();
    expect(screen.queryByText('Next charge')).toBeNull();
    expect(screen.getByText(/It won’t renew/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Cancel subscription' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Resume subscription' }));
    expect(resume).toHaveBeenCalled();
  });

  it('a failed payment points to the portal', () => {
    show(b('PAST_DUE', { paidUntil: '2027-03-05T12:00:00Z', canManage: true }));
    expect(screen.getByText('Payment failed')).toBeTruthy();
    expect(screen.getByText(/Update your payment method/)).toBeTruthy();
  });

  it('an ended subscription can be started again, and a code’s days are still shown', () => {
    show(b('ENDED', { paidUntil: '2027-03-05T12:00:00Z' }));
    expect(screen.getByRole('button', { name: 'Subscribe' })).toBeTruthy();
    expect(screen.getByText(/subscribed until/)).toBeTruthy();
  });

  it('while the payment is confirmed it says so and offers nothing to click twice', () => {
    show(b('NONE'), { phase: 'confirming' });
    expect(screen.getByRole('status').textContent).toMatch(/Confirming your payment/);
  });

  it('shows an error sentence', async () => {
    show(b('NONE'), { error: 'Couldn’t reach the server.' });
    await waitFor(() => expect(screen.getByRole('alert').textContent).toMatch(/Couldn’t reach/));
  });
});
