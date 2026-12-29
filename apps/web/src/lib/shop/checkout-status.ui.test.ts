// What the shop page says once a purchase is paid: a gift of one item is one sentence naming the
// person, a cart lists its lines.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: () => new Promise(() => {}), onSignedOut: () => () => {} }));

import CheckoutStatus from './CheckoutStatus.svelte';
import { dismiss, flow } from './checkout.svelte';

const line = (id: string, itemName: string, recipient: { id: string; displayName: string }, gift: boolean) => ({ id, itemId: id, itemName, amountCents: 499, status: 'GRANTED', gift, recipient: { ...recipient, avatar: null } });
const ME = { id: 'me', displayName: 'Me' };
const PAL = { id: 'p1', displayName: 'Pal' };
const paid = (itemName: string, lines: ReturnType<typeof line>[]) =>
  ({ id: 'o1', status: 'PAID', cart: true, gift: false, buyer: ME, recipient: ME, itemId: lines[0].itemId, itemName, currency: 'EUR', amountCents: 499, lines }) as unknown as NonNullable<typeof flow.order>;
const said = () => screen.getByText('Payment').parentElement!.textContent!.replace(/\s+/g, ' ');

afterEach(() => {
  cleanup();
  dismiss();
});

describe('a paid purchase', () => {
  it('names who a gift of one item went to', () => {
    flow.order = paid('Winter pack', [line('42', 'Winter pack', PAL, true)]);
    flow.purchase = { itemId: '42', itemName: 'Winter pack', gift: { id: 'p1' }, to: 'Pal' };
    flow.phase = 'paid';
    render(CheckoutStatus);
    expect(said()).toContain('Gift sent');
    expect(said()).toContain('Winter pack has been sent to Pal.');
    expect(screen.queryByRole('list', { name: 'In this order' })).toBeNull();
  });

  it('lists the lines of a cart', () => {
    flow.order = paid('Winter pack + 1 more', [line('42', 'Winter pack', ME, false), line('43', 'Snow', PAL, true)]);
    flow.purchase = { itemId: '42', itemName: 'Winter pack + 1 more', gift: null, to: null, cart: [] };
    flow.phase = 'paid';
    render(CheckoutStatus);
    expect(screen.getByRole('list', { name: 'In this order' }).textContent).toContain('Gift for Pal');
  });

  it('marks what a cart couldn’t give', () => {
    const lines = [line('42', 'Winter pack', ME, false), { ...line('43', 'Snow', PAL, true), status: 'UNFULFILLED' }, { ...line('44', 'Ember', ME, false), status: 'REFUNDED' }];
    flow.order = paid('Winter pack + 2 more', lines);
    flow.purchase = { itemId: '42', itemName: 'Winter pack + 2 more', gift: null, to: null, cart: [] };
    flow.phase = 'paid';
    render(CheckoutStatus);
    expect(said()).toContain('Part of your order arrived');
    // The gift is among what is missing, so nothing says that it was sent.
    expect(said()).toContain('Your items were added to your Cosmetics, except for what’s marked here.');
    expect(screen.getAllByRole('listitem').map((l) => l.textContent)).toEqual([
      expect.not.stringContaining('delivered'),
      expect.stringContaining('Not delivered, you’ll get its price back'),
      expect.stringContaining('Refunded'),
    ]);
  });
});

describe('a payment that brought nothing', () => {
  const one = (status: string) => ({ ...paid('Gold', [line('42', 'Gold', ME, false)]), status, cart: false, soldOut: true, lines: [] }) as unknown as NonNullable<typeof flow.order>;

  it('says that one item had sold out, and whether the money is on its way or back', () => {
    flow.order = one('PAID');
    flow.purchase = { itemId: '42', itemName: 'Gold', gift: null, to: null };
    flow.phase = 'undelivered';
    const page = render(CheckoutStatus);
    expect(said()).toContain('Sold out before your payment arrived');
    expect(said()).toContain('Gold went to someone else first. Your money is on its way back to you.');
    expect(said()).not.toMatch(/Purchase complete|added to your Cosmetics/);
    expect(screen.getByRole('link', { name: 'Your orders' }).getAttribute('href')).toBe('/me/settings/billing');
    page.unmount();
    flow.order = one('REFUNDED');
    render(CheckoutStatus);
    expect(said()).toContain('Your money was sent back.');
  });

  it('never calls a gift sent that couldn’t be given', () => {
    flow.order = paid('Winter pack', [{ ...line('42', 'Winter pack', PAL, true), status: 'UNFULFILLED' }]);
    flow.purchase = { itemId: '42', itemName: 'Winter pack', gift: { id: 'p1' }, to: 'Pal' };
    flow.phase = 'undelivered';
    render(CheckoutStatus);
    expect(said()).toContain('Your gift couldn’t be delivered');
    expect(said()).toContain('Winter pack had most likely sold out before your payment arrived. You’ll get your money back.');
    expect(said()).not.toMatch(/sent to/);
  });
});

describe('a payment that failed', () => {
  const failed = (unknownRecipient: boolean) => {
    flow.purchase = { itemId: '42', itemName: 'Winter pack', gift: null, to: null, cart: [{ itemId: '42', recipientId: null }], unknownRecipient };
    flow.phase = 'failed';
    render(CheckoutStatus);
  };

  it('can be tried again', () => {
    failed(false);
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
  });

  it('offers no other try for a gift nobody knows the recipient of', () => {
    failed(true);
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Back to shop' })).toBeTruthy();
  });
});
