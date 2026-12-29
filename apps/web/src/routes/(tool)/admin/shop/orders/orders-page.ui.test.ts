// The staff order panel for what had sold out before its payment arrived: the refund goes out by itself, and
// staff are told when the provider refused it and it waits for them.
import { cleanup, render, screen, within } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/admin/shop/orders?order=o1'), params: {}, route: { id: '/' } } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { session } from '$lib/tool/session.svelte';
import Page from './+page.svelte';

const nora = { id: 'U1', displayName: 'nora_byte', avatar: null };
const SENT = 'Sold out before the payment arrived';
const order = (over: object) => ({
  id: 'o1', buyer: nora, recipient: nora, gift: false, itemId: 'i1', itemName: 'Gold', status: 'PAID', amountCents: 499, currency: 'EUR', paidTotalCents: 499, paidCurrency: 'EUR',
  refundReason: null, createdAt: '2026-12-20T10:00:00Z', paidAt: '2026-12-20T11:30:00Z', refundedAt: null, failedAt: null, cart: false, soldOut: false, lines: [],
  provider: 'polar', providerTransactionId: 'checkout_1', refundRejectedAt: null, ...over,
});
const line = (id: string, itemName: string, refundReason: string | null) =>
  ({ id, itemId: id, itemName, amountCents: 300, status: 'UNFULFILLED', unfulfilledReason: 'sold_out', refundReason, refundedAt: null, gift: false, recipient: nora });

function open(over: object) {
  session.me = { id: 'ME', permissions: ['shop.orders'], identities: [], roles: [] } as unknown as typeof session.me;
  gql.mockReset().mockImplementation(async (doc: unknown) => (String(doc).includes('query AdminOrders') ? { orders: { total: 1, items: [order(over)] } } : { shopItems: [] }));
  render(Page);
}
afterEach(cleanup);

it('says whether a sold out order’s refund is being sent or was refused', async () => {
  open({ soldOut: true, refundReason: SENT });
  expect((await screen.findByRole('note')).textContent).toContain('so it gave nothing. Its refund is being sent.');
  // In the list and in the panel, instead of "Paid".
  expect(screen.getAllByText('Sold out')).toHaveLength(2);
  cleanup();
  open({ soldOut: true });
  expect((await screen.findByRole('note')).textContent).toContain('Its refund was refused by Polar: send it again');
  cleanup();
  // Taken at first and rejected after all: still theirs to settle.
  open({ soldOut: true, status: 'REFUNDED', refundReason: SENT, refundedAt: '2026-12-20T11:31:00Z', refundRejectedAt: '2026-12-21T10:00:00Z' });
  expect((await screen.findByRole('note')).textContent).toMatch(/rejected by Polar on .* the buyer has neither the item nor the money\./);
});

it('says the same of each line of a cart', async () => {
  open({ cart: true, lines: [line('a', 'Snow', SENT), line('b', 'Ember', null)] });
  const list = within(await screen.findByRole('list', { name: 'Items in this order' }));
  const row = (name: string) => list.getByText(name).closest('li')!.textContent;
  expect(row('Snow')).toContain('Not given, refund being sent');
  expect(row('Ember')).toContain('Not given, refund it');
});
