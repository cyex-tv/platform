// The staff account page's subscription payments (ADR 0049, amendment 2027/01/12): listed for
// billing readers, refundable only with subscriptions.refund, and "Refund requested" after a
// refund until Polar's webhook marks the payment refunded.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import SubscriptionPayments from './SubscriptionPayments.svelte';

const { gql, perms } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => perms.has(p) }));

const payment = (n: number, status = 'PAID') => ({
  provider: n === 1 ? 'polar' : 'stripe',
  polarOrderId: `order_${n}`,
  polarSubscriptionId: 'sub_1',
  amountCents: 299,
  currency: 'EUR',
  billingReason: n === 1 ? 'subscription_create' : 'subscription_cycle',
  granted: true,
  status,
  paidAt: `2026-1${n}-01T10:00:00Z`,
  refundRequestedAt: status === 'PAID' ? null : '2026-12-03T10:00:00Z',
  refundedAt: status === 'REFUNDED' ? '2026-12-03T10:01:00Z' : null,
});

beforeEach(() => {
  gql.mockReset();
  perms.clear();
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

afterEach(() => vi.useRealTimers());

async function requestRefund(table: HTMLElement) {
  await fireEvent.click(within(table).getByRole('button', { name: 'Refund' }));
  await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'asked' } });
  await fireEvent.click(screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!);
}

describe('subscription payments', () => {
  it('are read-only without subscriptions.refund', async () => {
    perms.add('billing.view');
    gql.mockResolvedValue({ accountSubscriptionPayments: [payment(2), payment(1, 'REFUNDED')] });
    render(SubscriptionPayments, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-payments');
    expect(within(table).getByText('Renewal')).toBeTruthy();
    expect(within(table).getByText('First payment')).toBeTruthy();
    expect(within(table).getByText('Refunded')).toBeTruthy();
    expect([...table.querySelectorAll('td[data-l="Provider"]')].map((td) => td.textContent)).toEqual(['Stripe', 'Polar']);
    expect(within(table).queryByRole('button', { name: 'Refund' })).toBeNull();
  });

  it('refund a paid one with a reason and then read Refund requested', async () => {
    perms.add('billing.view');
    perms.add('subscriptions.refund');
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('refundSubscriptionPayment')) return { refundSubscriptionPayment: payment(2, 'REFUND_REQUESTED') };
      return { accountSubscriptionPayments: [payment(2), payment(1, 'REFUNDED')] };
    });
    render(SubscriptionPayments, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-payments');
    // Only the paid one can be refunded.
    const buttons = within(table).getAllByRole('button', { name: 'Refund' });
    expect(buttons).toHaveLength(1);
    await fireEvent.click(buttons[0]);
    const box = await screen.findByRole('textbox');
    await fireEvent.input(box, { target: { value: 'asked by the subscriber' } });
    const submit = screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!;
    await fireEvent.click(submit);
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { polarOrderId: 'order_2', reason: 'asked by the subscriber' }));
    await waitFor(() => expect(within(table).getByText('Refund requested')).toBeTruthy());
    expect(within(table).queryByRole('button', { name: 'Refund' })).toBeNull();
  });

  it('show why a refund failed and load the real state again', async () => {
    perms.add('subscriptions.refund');
    perms.add('shop.orders');
    let loads = 0;
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('refundSubscriptionPayment')) throw new ApiError('in progress', 'refund_in_progress');
      loads += 1;
      return { accountSubscriptionPayments: [payment(2, loads > 1 ? 'REFUND_REQUESTED' : 'PAID')] };
    });
    render(SubscriptionPayments, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-payments');
    await fireEvent.click(within(table).getByRole('button', { name: 'Refund' }));
    await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'twice' } });
    const submit = screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!;
    await fireEvent.click(submit);
    await screen.findByText(/already under way/);
    await waitFor(() => expect(within(screen.getByTestId('subscription-payments')).getByText('Refund requested')).toBeTruthy());
  });

  it('read Refund requested after Polar didn’t answer', async () => {
    perms.add('subscriptions.refund');
    perms.add('billing.view');
    let loads = 0;
    const unknown = 'Polar didn’t answer. The refund may still go through; try again in 10 minutes if the payment isn’t marked refunded.';
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('refundSubscriptionPayment')) throw new ApiError(unknown, 'refund_failed');
      loads += 1;
      return { accountSubscriptionPayments: [payment(2, loads > 1 ? 'REFUND_REQUESTED' : 'PAID')] };
    });
    render(SubscriptionPayments, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-payments');
    await fireEvent.click(within(table).getByRole('button', { name: 'Refund' }));
    await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'timed out' } });
    const submit = screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!;
    await fireEvent.click(submit);
    await screen.findByText(/may still go through/);
    await waitFor(() => expect(within(screen.getByTestId('subscription-payments')).getByText('Refund requested')).toBeTruthy());
  });

  it('after a successful refund focus is on the row’s status cell, not the page', async () => {
    perms.add('subscriptions.refund');
    perms.add('billing.view');
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('refundSubscriptionPayment') ? { refundSubscriptionPayment: payment(2, 'REFUND_REQUESTED') } : { accountSubscriptionPayments: [payment(2)] }));
    render(SubscriptionPayments, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-payments');
    await requestRefund(table);
    await waitFor(() => expect(within(table).getByText('Refund requested')).toBeTruthy());
    await waitFor(() => expect(document.activeElement).toBe(table.querySelector('td[data-status="order_2"]')));
    expect(document.activeElement?.getAttribute('tabindex')).toBe('-1');
  });

  it('a requested refund is looked at again until it turns Refunded, without a reload', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    perms.add('billing.view');
    let loads = 0;
    gql.mockImplementation(async () => ({ accountSubscriptionPayments: [payment(2, ++loads > 2 ? 'REFUNDED' : 'REFUND_REQUESTED')] }));
    render(SubscriptionPayments, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-payments');
    expect(within(table).getByText('Refund requested')).toBeTruthy();
    await vi.advanceTimersByTimeAsync(3100);
    expect(within(table).getByText('Refund requested')).toBeTruthy();
    await vi.advanceTimersByTimeAsync(6000);
    await waitFor(() => expect(within(table).getByText('Refunded')).toBeTruthy());
    const seen = loads;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(loads).toBe(seen); // done: nothing more is asked once it settled
  });

  it('stops looking when the page goes away', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    perms.add('billing.view');
    let loads = 0;
    gql.mockImplementation(async () => ({ accountSubscriptionPayments: [payment(2, (loads++, 'REFUND_REQUESTED'))] }));
    const r = render(SubscriptionPayments, { accountId: 'A' });
    await screen.findByTestId('subscription-payments');
    r.unmount();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(loads).toBe(1);
  });
});
