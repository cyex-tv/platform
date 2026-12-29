import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
const polarOpen = vi.fn();
let polarEvent: ((e: { name: 'success' | 'close' }) => void) | null = null;
const { ApiError } = vi.hoisted(() => ({
  ApiError: class extends Error {
    code: string;
    constructor(code: string, message = code) {
      super(message);
      this.code = code;
    }
  },
}));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a), ApiError, onSignedOut: () => () => {} }));
vi.mock('$lib/queries', () => ({ MY_SENT_GIFTS: 'SENT', START_GIFT_CHECKOUT: 'START' }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: vi.fn(), fail: vi.fn() }));
vi.mock('$lib/shop/polar', () => ({
  openPayment: (url: string, onevent: (e: { name: 'success' | 'close' }) => void) => {
    polarEvent = onevent;
    return polarOpen(url);
  },
}));

import { gift, resetGift, startGift, watchGift, waiting } from './gift.svelte';

const to = { id: 'u2', displayName: 'quietoak' };
const checkout = { startGiftCheckout: { transactionId: 'co1', checkoutUrl: 'https://buy.polar.sh/polar_c_x', provider: 'polar', giftId: 'g1' } };
const sent = (status: string) => ({ mySentGifts: [{ id: 'g1', kind: 'MONTH', anonymous: false, status, createdAt: '', paidAt: null, checkoutId: 'co1', recipient: { id: 'u2', displayName: 'quietoak', login: 'quietoak', platform: 'TWITCH', avatar: null } }] });

beforeEach(() => {
  vi.useFakeTimers();
  gql.mockReset();
  polarOpen.mockReset().mockResolvedValue(undefined);
  polarEvent = null;
  resetGift();
});
afterEach(() => vi.useRealTimers());

describe('starting a gift', () => {
  it('asks for the checkout with the recipient, length and anonymity, then opens Polar', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('PENDING'));
    await startGift(to, 'YEAR', true);
    expect(gql).toHaveBeenCalledWith('START', { recipientId: 'u2', kind: 'YEAR', anonymous: true });
    expect(polarOpen).toHaveBeenCalledWith('https://buy.polar.sh/polar_c_x');
    expect(gift.phase).toBe('paying');
    expect(waiting()).toBe(true);
  });

  it('sends the login the page showed with the ID', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('PENDING'));
    await startGift({ ...to, platform: 'KICK', login: 'quietoak' }, 'MONTH', false);
    expect(gql).toHaveBeenCalledWith('START', { recipientId: 'u2', kind: 'MONTH', anonymous: false, recipientPlatform: 'KICK', recipientLogin: 'quietoak' });
  });

  it('says it is done only after the webhook has marked the gift paid', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('PENDING'));
    await startGift(to, 'MONTH', false);
    polarEvent!({ name: 'success' });
    expect(gift.phase).toBe('confirming');
    await vi.advanceTimersByTimeAsync(5100);
    expect(gift.phase).toBe('confirming');
    gql.mockResolvedValue(sent('PAID'));
    await vi.advanceTimersByTimeAsync(2600);
    expect(gift.phase).toBe('done');
    expect(gift.paid?.id).toBe('g1');
  });

  it('turns slow after 90 seconds and gives up after ten minutes, still honest', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('PENDING'));
    await startGift(to, 'MONTH', false);
    polarEvent!({ name: 'success' });
    await vi.advanceTimersByTimeAsync(95_000);
    expect(gift.phase).toBe('slow');
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(gift.phase).toBe('idle');
    expect(gift.error).toMatch(/Your gift will arrive once payment is confirmed/);
  });

  it('closing the window without paying goes back to the form', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('PENDING'));
    await startGift(to, 'MONTH', false);
    polarEvent!({ name: 'close' });
    expect(gift.phase).toBe('idle');
    expect(waiting()).toBe(false);
  });

  it('shows why a gift ended unpaid', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('EXPIRED'));
    await startGift(to, 'MONTH', false);
    polarEvent!({ name: 'success' });
    await vi.advanceTimersByTimeAsync(2600);
    expect(gift.phase).toBe('failed');
    expect(gift.error).toMatch(/Nothing was charged/);
  });

  it('never opens a link outside Polar’s hosts', async () => {
    gql.mockResolvedValueOnce({ startGiftCheckout: { ...checkout.startGiftCheckout, checkoutUrl: 'https://evil.example/pay' } });
    await startGift(to, 'MONTH', false);
    expect(polarOpen).not.toHaveBeenCalled();
    expect(gift.phase).toBe('idle');
    expect(gift.error).toMatch(/securely/);
  });

  it('maps the API’s error codes to plain sentences', async () => {
    for (const [code, text] of [
      ['self_gift', /can’t gift yourself/],
      ['recipient_not_found', /No cyex.tv account was found/],
      ['gift_limit_reached', /as much subscription time queued/],
      ['too_many_open_gifts', /three gift payments open/],
      ['gift_unavailable', /isn’t available/],
      ['checkout_busy', /already/],
      ['checkout_failed', /weren’t charged/],
    ] as const) {
      resetGift();
      gql.mockRejectedValueOnce(new ApiError(code, 'raw'));
      await startGift(to, 'MONTH', false);
      expect(gift.phase).toBe('idle');
      expect(gift.error).toMatch(text);
    }
  });

  it('says nothing was charged when the server cannot be reached', async () => {
    gql.mockRejectedValueOnce(new Error('down'));
    await startGift(to, 'MONTH', false);
    expect(gift.error).toMatch(/Nothing was charged/);
  });

  it('ignores a second start while one is running', async () => {
    gql.mockResolvedValueOnce(checkout).mockResolvedValue(sent('PENDING'));
    await startGift(to, 'MONTH', false);
    await startGift(to, 'YEAR', false);
    expect(gql.mock.calls.filter((c) => c[0] === 'START')).toHaveLength(1);
  });
});

describe('coming back from Polar’s page', () => {
  it('waits for the gift by its checkout id', async () => {
    gql.mockResolvedValue(sent('PAID'));
    watchGift('co1');
    expect(gift.phase).toBe('confirming');
    await vi.advanceTimersByTimeAsync(2600);
    expect(gift.phase).toBe('done');
  });
});
