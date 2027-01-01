// Your orders: something that had sold out before its payment arrived is never just "Paid": it says that it
// gave nothing and where its price is, for one item and for a cart's line.
import { cleanup, render, screen, within } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import OrdersPanel from './OrdersPanel.svelte';

const ME = { id: 'me', displayName: 'Me', avatar: null };
const order = (id: string, itemName: string, over: object = {}) => ({
  id, itemName, itemId: id, status: 'PAID', cart: false, soldOut: false, gift: false, buyer: ME, recipient: ME, amountCents: 499, currency: 'EUR',
  paidTotalCents: 499, paidCurrency: 'EUR', refundReason: null, createdAt: '2026-12-20T10:00:00Z', paidAt: '2026-12-20T10:01:00Z', refundedAt: null, failedAt: null, lines: [], ...over,
});
const line = (id: string, itemName: string, status: string) =>
  ({ id, itemId: id, itemName, amountCents: 300, status, unfulfilledReason: null, refundReason: null, refundedAt: null, gift: false, recipient: ME });

afterEach(cleanup);

it('says what gave nothing, and that its price goes back', async () => {
  const items = [
    order('1', 'Gold'),
    order('2', 'Silver', { soldOut: true }),
    order('3', 'Bronze', { soldOut: true, status: 'REFUNDED' }),
    order('4', 'Winter pack + 1 more', { cart: true, lines: [line('a', 'Winter pack', 'GRANTED'), line('b', 'Snow', 'UNFULFILLED')] }),
  ];
  gql.mockResolvedValue({ myOrders: { total: items.length, items } });
  render(OrdersPanel);
  const list = await screen.findByRole('list', { name: 'Orders' });
  const row = (name: string) => within(list).getByText(name).closest('li')!.textContent!.replace(/\s+/g, ' ');
  expect(row('Gold')).toContain('Paid');
  expect(row('Silver')).toContain('Sold out, refund on its way');
  expect(row('Bronze')).toContain('Sold out, refunded');
  expect(row('Winter pack')).not.toContain('Not delivered');
  expect(row('Snow')).toContain('Not delivered, you’ll get its price back');
});

it('a gift you got names the giver under its title and leaves the price column empty', async () => {
  const ana = { ...ME, id: 'ana', displayName: 'Ana' };
  const { session } = await import('$lib/tool/session.svelte');
  session.me = { id: 'me' } as never;
  gql.mockResolvedValue({ myOrders: { total: 1, items: [order('1', 'Gold', { gift: true, buyer: ana, amountCents: 0, paidTotalCents: null })] } });
  render(OrdersPanel);
  const li = (await screen.findByText('Gold')).closest('li')!;
  expect(li.querySelector('.meta')!.textContent).toMatch(/Gift from \P{L}*Ana/u);
  expect(li.querySelector('.amt')!.textContent).toBe('');
  session.me = null;
});
