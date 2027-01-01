// Switching between monthly and yearly at the next renewal, on the subscription page: the quiet
// action with its one question, the line once a switch is scheduled, and when none is offered.
import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { HubBilling } from '$lib/queries/subscription';

const { state, actions } = vi.hoisted(() => ({
  state: { billing: null as unknown, progress: null as unknown, gifts: null as unknown, hubFailed: false, phase: 'idle', error: null as string | null, busy: false },
  actions: { subscribe: vi.fn(), cancel: vi.fn(), resume: vi.fn(), changePlan: vi.fn(), keepPlan: vi.fn(), openPortal: vi.fn(), loadHub: vi.fn() },
}));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/shop/subscription.svelte', () => ({ subscription: state, ...actions }));

import SubscriptionHub from './SubscriptionHub.svelte';

const offers = [
  { plan: 'MONTHLY' as const, priceCents: 399, currency: 'USD' },
  { plan: 'YEARLY' as const, priceCents: 3990, currency: 'USD' },
];
const active: HubBilling = {
  available: true,
  state: 'ACTIVE',
  plan: 'MONTHLY',
  nextPlan: null,
  nextPlanAt: null,
  paidUntil: '2027-01-05T18:30:00Z',
  renewsAt: '2027-01-05T18:30:00Z',
  canManage: true, canMove: false, moved: false,
  trial: false,
  chargeMovedFrom: null, chargeMovingTo: null, nextChargeCents: 399, nextChargeCurrency: 'USD',
  offers,
  giftOffers: [],
};

function show(b: HubBilling) {
  Object.assign(state, { billing: b, progress: null, gifts: [], hubFailed: false, phase: 'idle', error: null, busy: false });
  return render(SubscriptionHub, { props: { billing: b } });
}
const switchButton = (name: RegExp) => screen.queryByRole('button', { name });

beforeEach(() => {
  for (const f of Object.values(actions)) f.mockReset();
});
afterEach(() => cleanup());

describe('plan switch', () => {
  it('monthly: offers yearly, asks once, says when and that nothing is charged now', async () => {
    show(active);
    await fireEvent.click(screen.getByRole('button', { name: 'Switch to yearly' }));
    const bubble = await screen.findByRole('alertdialog');
    expect(bubble.textContent).toContain('$39.90 a year');
    expect(bubble.textContent).toContain('on 2027/01/05');
    expect(bubble.textContent).toContain('Nothing is charged now');
    // Nothing happened yet.
    expect(actions.changePlan).not.toHaveBeenCalled();
    await fireEvent.click(within(bubble).getByRole('button', { name: 'Switch to yearly' }));
    expect(actions.changePlan).toHaveBeenCalledWith('YEARLY');
  });

  it('yearly: offers monthly', async () => {
    show({ ...active, plan: 'YEARLY' });
    await fireEvent.click(screen.getByRole('button', { name: 'Switch to monthly' }));
    const bubble = await screen.findByRole('alertdialog');
    expect(bubble.textContent).toContain('$3.99 a month');
    await fireEvent.click(within(bubble).getByRole('button', { name: 'Switch to monthly' }));
    expect(actions.changePlan).toHaveBeenCalledWith('MONTHLY');
  });

  it('a switch is scheduled: one line with the date, and Keep takes it back', async () => {
    show({ ...active, nextPlan: 'YEARLY', nextPlanAt: '2027-01-05T18:30:00Z' });
    expect(screen.getByText('Switches to yearly on 2027/01/05.')).toBeTruthy();
    expect(switchButton(/^Switch to/)).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Keep monthly' }));
    expect(actions.keepPlan).toHaveBeenCalled();
  });

  it('no switch while cancelling, past due, on a free trial, or when the other plan is not offered', () => {
    show({ ...active, state: 'CANCELING', renewsAt: null });
    expect(switchButton(/^Switch to/)).toBeNull();
    cleanup();
    show({ ...active, state: 'PAST_DUE', renewsAt: null });
    expect(switchButton(/^Switch to/)).toBeNull();
    cleanup();
    show({ ...active, trial: true });
    expect(switchButton(/^Switch to/)).toBeNull();
    cleanup();
    show({ ...active, offers: [offers[0]] });
    expect(switchButton(/^Switch to/)).toBeNull();
    cleanup();
    show({ ...active, plan: null });
    expect(switchButton(/^Switch to/)).toBeNull();
  });
});
