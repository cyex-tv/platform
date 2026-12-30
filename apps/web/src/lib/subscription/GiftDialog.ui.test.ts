import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
const polarOpen = vi.fn();
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), fetchWith: (signal: AbortSignal) => ({ signal }), ApiError: class extends Error {}, onSignedOut: () => () => {} }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: vi.fn(), fail: vi.fn() }));
vi.mock('$lib/shop/polar', () => ({ openPayment: (url: string) => polarOpen(url) }));

import GiftDialog from './GiftDialog.svelte';
import { gift, resetGift } from './gift.svelte';

const offers = [
  { kind: 'MONTH' as const, months: 1, days: 30, priceCents: 399, currency: 'USD' },
  { kind: 'YEAR' as const, months: 12, days: 365, priceCents: 3990, currency: 'USD' },
];
const user2 = { account: { id: 'u2', displayName: 'quietoak', avatar: null }, identities: [{ login: 'quietoak', platform: 'TWITCH' }] };
const checkout = { startGiftCheckout: { transactionId: 'co1', checkoutUrl: 'https://buy.polar.sh/polar_c_x', provider: 'polar', giftId: 'g1' } };

beforeEach(() => {
  gql.mockReset().mockImplementation(async (doc: { toString(): string }) => {
    const t = String(doc);
    if (t.includes('StartGiftCheckout')) return checkout;
    if (t.includes('MySentGifts')) return { mySentGifts: [] };
    return { quickSearch: { emotes: [], users: [user2] } };
  });
  polarOpen.mockReset().mockResolvedValue(undefined);
  resetGift();
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});
afterEach(() => {
  cleanup();
  resetGift();
});

async function opened(props: Record<string, unknown> = {}) {
  const r = render(GiftDialog, { props: { offers, meId: 'me', ...props } });
  await (r.component as unknown as { open: () => Promise<void> }).open();
  return r;
}
const dialogEl = () => document.querySelector('dialog')!;
const pickOne = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.type(screen.getByRole('combobox'), 'quiet');
  await screen.findByRole('option');
  await user.keyboard('{ArrowDown}{Enter}');
};

describe('the gift dialog', () => {
  it('shows both lengths with their prices, an anonymous tick box and its explanation', async () => {
    await opened();
    expect(screen.getByText(/One payment, no renewal\. It adds time to their subscription\./)).toBeTruthy();
    expect(screen.getByText(/1 month · \$3\.99/)).toBeTruthy();
    expect(screen.getByText(/1 year · \$39\.90/)).toBeTruthy();
    expect(screen.getByRole('checkbox', { name: /Gift anonymously/ })).toBeTruthy();
    expect(screen.getByText('They won’t see your name. Staff can.')).toBeTruthy();
  });

  it('asks who gets it when no one is picked', async () => {
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Continue to payment' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Pick who gets the gift.');
    expect(gql.mock.calls.some((c) => String(c[0]).includes('StartGiftCheckout'))).toBe(false);
  });

  it('writes a summary and starts the checkout with the choices, anonymous included', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    await user.click(screen.getByRole('radio', { name: /1 year/ }));
    await user.click(screen.getByRole('checkbox', { name: /Gift anonymously/ }));
    expect(screen.getByText(/gets 365 days for \$39\.90/)).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Continue to payment' }));
    await waitFor(() => expect(polarOpen).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_x'));
    const call = gql.mock.calls.find((c) => String(c[0]).includes('StartGiftCheckout'))!;
    expect(call[1]).toEqual({ recipientId: 'u2', kind: 'YEAR', anonymous: true, recipientPlatform: 'TWITCH', recipientLogin: 'quietoak' });
  });

  it('steps aside while the Polar window is open', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    await user.click(screen.getByRole('button', { name: 'Continue to payment' }));
    await waitFor(() => expect(gift.phase).toBe('paying'));
    await waitFor(() => expect(dialogEl().hasAttribute('open')).toBe(false));
  });

  it('asks before closing when something was entered', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    const e = new Event('cancel', { cancelable: true });
    dialogEl().dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    await screen.findByText('Discard your changes?');
  });

  it('closes at once when untouched', async () => {
    await opened();
    const e = new Event('cancel', { cancelable: true });
    dialogEl().dispatchEvent(e);
    expect(e.defaultPrevented).toBe(false);
  });

  it('says why it failed, in a sentence, and keeps the form', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    Object.assign(gift, { phase: 'idle', error: 'They already have a lot of subscription time queued. Try again when some of it has run.' });
    expect(await screen.findByText(/already have a lot of subscription time/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Change' })).toBeTruthy();
  });

  it('a failed start moves focus to the error message, which stays an alert', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    Object.assign(gift, { phase: 'failed', error: 'The payment window closed before the payment went through. Nothing was charged. Start again to gift.' });
    const msg = await screen.findByRole('alert');
    await waitFor(() => expect(document.activeElement).toBe(msg));
    expect(msg.getAttribute('tabindex')).toBe('-1');
  });

  it('focus is on the message that replaces the form, never on the page behind', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    screen.getByRole('button', { name: 'Continue to payment' }).focus();
    Object.assign(gift, { phase: 'starting' });
    await screen.findByText('Opening the payment…');
    await waitFor(() => expect(document.activeElement).not.toBe(document.body));
    expect(dialogEl().contains(document.activeElement)).toBe(true);
  });

  it('after picking someone with Enter, focus is on Change', async () => {
    const user = userEvent.setup();
    await opened();
    await pickOne(user);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Change' })));
  });

  it('Escape: the first closes the list, the next asks about what was typed, the one after closes', async () => {
    const user = userEvent.setup();
    await opened();
    await user.type(screen.getByRole('combobox'), 'quiet');
    await screen.findByRole('option');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(dialogEl().hasAttribute('open')).toBe(true);
    await user.keyboard('{Escape}');
    await screen.findByText('Discard your changes?');
    expect(dialogEl().hasAttribute('open')).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Discard' }));
    expect(dialogEl().hasAttribute('open')).toBe(false);
  });

  it('Escape with nothing typed closes the dialog on the second press', async () => {
    const user = userEvent.setup();
    await opened();
    await user.type(screen.getByRole('combobox'), 'quiet');
    await screen.findByRole('option');
    await user.clear(screen.getByRole('combobox'));
    await user.keyboard('{Escape}');
    expect(dialogEl().hasAttribute('open')).toBe(false);
  });

  it('shows the confirming and slow states, and the done state with the days', async () => {
    await opened();
    Object.assign(gift, { phase: 'confirming', to: { id: 'u2', displayName: 'quietoak' } });
    expect(await screen.findByText('Confirming your payment…')).toBeTruthy();
    gift.phase = 'slow';
    expect(await screen.findByText('Still waiting for the payment to be confirmed')).toBeTruthy();
    Object.assign(gift, { phase: 'done', kind: 'YEAR' });
    expect(await screen.findByText(/gets 365 days/)).toBeTruthy();
  });

  it('offers a failed gift a fresh start', async () => {
    await opened();
    Object.assign(gift, { phase: 'failed', error: 'The payment window closed before the payment went through. Nothing was charged. Start again to gift.' });
    await fireEvent.click(await screen.findByRole('button', { name: 'Start again' }));
    expect(gift.phase).toBe('idle');
  });

  it('keeps a line on the page when the dialog is closed while confirming', async () => {
    await opened();
    Object.assign(gift, { phase: 'confirming' });
    await screen.findByText('Confirming your payment…');
    dialogEl().close();
    expect(await screen.findByText('Confirming the gift payment…')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Details' })).toBeTruthy();
  });
});
