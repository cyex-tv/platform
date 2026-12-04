// The staff account page's gifted subscriptions (ADR 0053): both directions, the buyer always
// named, anonymous marked, refundable with subscriptions.refund, "Refund requested" until Polar's
// webhook confirms it, and no empty label cells on a phone.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import SubscriptionGifts from './SubscriptionGifts.svelte';

const { gql, perms } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => perms.has(p) }));

const party = (id: string, name: string) => ({ id, displayName: name, login: name.toLowerCase(), platform: 'TWITCH' as const, avatar: null });
const gift = (n: number, over: Record<string, unknown> = {}) => ({
  id: `gift_${n}`,
  kind: 'MONTH',
  anonymous: false,
  status: 'PAID',
  amountCents: 399,
  currency: 'USD',
  polarOrderId: `order_${n}`,
  checkoutId: `co_${n}`,
  createdAt: '2026-11-01T10:00:00Z',
  paidAt: '2026-11-01T10:01:00Z',
  refundRequestedAt: null,
  refundedAt: null,
  buyer: party('A', 'Ana'),
  recipient: party('B', 'Ben'),
  ...over,
});

beforeEach(() => {
  gql.mockReset();
  perms.clear();
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); };
});

describe('subscription gifts', () => {
  it('list both directions, the buyer of an anonymous gift and what became of each', async () => {
    perms.add('billing.view');
    gql.mockResolvedValue({
      accountSubscriptionGifts: [
        gift(1),
        gift(2, { kind: 'YEAR', anonymous: true, buyer: party('C', 'Cleo'), recipient: party('A', 'Ana'), amountCents: 3990 }),
        gift(3, { status: 'UNDELIVERABLE', recipient: null }),
        gift(4, { status: 'EXPIRED', amountCents: null, currency: null, polarOrderId: null, paidAt: null }),
      ],
    });
    render(SubscriptionGifts, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-gifts');
    expect(within(table).getByText('1 year')).toBeTruthy();
    expect(within(table).getByText('Cleo')).toBeTruthy(); // the buyer of an anonymous gift, as staff see it
    expect(within(table).getByText('Anonymous')).toBeTruthy();
    expect(within(table).getAllByText('(this account)')).toHaveLength(4);
    expect(within(table).getByText('Deleted account')).toBeTruthy();
    expect(within(table).getByText('Paid, not delivered (account gone)')).toBeTruthy();
    expect(within(table).getByText('Expired, not paid')).toBeTruthy();
    expect(within(table).queryByRole('button', { name: 'Refund' })).toBeNull();
  });

  it('never gives a cell a label without a value', async () => {
    perms.add('subscriptions.refund');
    gql.mockResolvedValue({ accountSubscriptionGifts: [gift(4, { status: 'EXPIRED', amountCents: null, currency: null, polarOrderId: null, paidAt: null })] });
    render(SubscriptionGifts, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-gifts');
    for (const td of table.querySelectorAll('tbody td[data-l]')) expect((td.textContent ?? '').trim(), td.getAttribute('data-l') ?? '').not.toBe('');
  });

  it('refund a paid one with a reason and then read Refund requested', async () => {
    perms.add('billing.view');
    perms.add('subscriptions.refund');
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('refundSubscriptionGift')) return { refundSubscriptionGift: gift(1, { refundRequestedAt: '2026-12-03T10:00:00Z' }) };
      return { accountSubscriptionGifts: [gift(1), gift(2, { status: 'REFUNDED', refundedAt: '2026-12-01T10:00:00Z' }), gift(3, { status: 'EXPIRED', polarOrderId: null, amountCents: null, currency: null })] };
    });
    render(SubscriptionGifts, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-gifts');
    const buttons = within(table).getAllByRole('button', { name: 'Refund' });
    expect(buttons).toHaveLength(1); // not the refunded one, not the unpaid one
    await fireEvent.click(buttons[0]);
    await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'asked by the buyer' } });
    const submit = screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!;
    await fireEvent.click(submit);
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { giftId: 'gift_1', reason: 'asked by the buyer' }));
    await waitFor(() => expect(within(table).getByText('Refund requested')).toBeTruthy());
    expect(within(table).queryByRole('button', { name: 'Refund' })).toBeNull();
  });

  it('say why a refund failed and load the real state again', async () => {
    perms.add('subscriptions.refund');
    perms.add('billing.view');
    let loads = 0;
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('refundSubscriptionGift')) throw new ApiError('raw', 'refund_in_progress');
      loads += 1;
      return { accountSubscriptionGifts: [gift(1, loads > 1 ? { refundRequestedAt: '2026-12-03T10:00:00Z' } : {})] };
    });
    render(SubscriptionGifts, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-gifts');
    await fireEvent.click(within(table).getByRole('button', { name: 'Refund' }));
    await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'twice' } });
    await fireEvent.click(screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!);
    await screen.findByText(/already under way/);
    await waitFor(() => expect(within(screen.getByTestId('subscription-gifts')).getByText('Refund requested')).toBeTruthy());
  });

  it('has a sentence for a gift that was never paid', async () => {
    perms.add('subscriptions.refund');
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('refundSubscriptionGift')) throw new ApiError('raw', 'no_gift');
      return { accountSubscriptionGifts: [gift(1)] };
    });
    render(SubscriptionGifts, { accountId: 'A' });
    const table = await screen.findByTestId('subscription-gifts');
    await fireEvent.click(within(table).getByRole('button', { name: 'Refund' }));
    await fireEvent.input(await screen.findByRole('textbox'), { target: { value: 'x' } });
    await fireEvent.click(screen.getAllByRole('button', { name: 'Refund' }).find((b) => !table.contains(b))!);
    await screen.findByText(/never paid/);
  });
});
