import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { HubBilling } from '$lib/queries';

vi.mock('$lib/api', () => ({ gql: vi.fn() }));
vi.mock('$lib/queries', () => ({ MY_SUBSCRIPTION: 'BILLING' }));

import { HOLD_GRACE_MS, POLL_MS, holdWatch, timeLeft, trialConfirmed, trialStarted, watchTrial } from './trial';

const NOW = Date.parse('2026-12-04T12:00:00Z');
const b = (state: string, paidUntil: string | null = null) => ({ state, paidUntil }) as HubBilling;

describe('trialConfirmed', () => {
  it('waits while nothing runs', () => {
    expect(trialConfirmed(null, NOW)).toBe(false);
    expect(trialConfirmed(b('NONE'), NOW)).toBe(false);
    expect(trialConfirmed(b('ENDED'), NOW)).toBe(false);
  });
  it('is confirmed once the subscription runs', () => {
    expect(trialConfirmed(b('ACTIVE'), NOW)).toBe(true);
    expect(trialConfirmed(b('CANCELING'), NOW)).toBe(true);
  });
  it('is confirmed by time still to run, not by an old end', () => {
    expect(trialConfirmed(b('NONE', '2026-12-18T12:00:00Z'), NOW)).toBe(true);
    expect(trialConfirmed(b('ENDED', '2026-11-01T12:00:00Z'), NOW)).toBe(false);
  });
});

describe('trialStarted', () => {
  const at = (state: string, paidUntil: string | null = null, renewsAt: string | null = null, trial = true) => ({ state, paidUntil, renewsAt, trial }) as HubBilling;
  const GIFT = '2027-01-30T12:00:00Z';
  it('is not fooled by days that ran before, or that arrive meanwhile', () => {
    expect(trialStarted(at('NONE', GIFT), at('NONE', GIFT))).toBe(false);
    expect(trialStarted(at('ENDED', GIFT), at('ENDED', '2027-02-28T12:00:00Z'))).toBe(false);
    expect(trialStarted(null, at('NONE', GIFT))).toBe(false);
    expect(trialStarted(at('NONE'), null)).toBe(false);
  });
  it('is true once the trial itself runs, also one that does not renew', () => {
    expect(trialStarted(at('NONE', GIFT), at('ACTIVE', GIFT, GIFT))).toBe(true);
    expect(trialStarted(at('ENDED'), at('CANCELING', GIFT))).toBe(true);
    expect(trialStarted(null, at('ACTIVE', GIFT, GIFT))).toBe(true);
  });
  it('is not a subscription bought meanwhile', () => {
    expect(trialStarted(at('NONE'), at('ACTIVE', GIFT, GIFT, false))).toBe(false);
    expect(trialStarted(null, at('ACTIVE', GIFT, GIFT, false))).toBe(false);
  });
  it('needs a change when one ran before', () => {
    expect(trialStarted(at('ACTIVE', GIFT, GIFT), at('ACTIVE', GIFT, GIFT))).toBe(false);
    expect(trialStarted(at('ACTIVE', GIFT, GIFT), at('ACTIVE', GIFT, '2027-02-28T12:00:00Z'))).toBe(true);
  });
});

describe('timeLeft', () => {
  const left = (minutes: number) => timeLeft(new Date(NOW + minutes * 60_000).toISOString(), NOW);
  it('counts in minutes, up to the next whole one', () => {
    expect([120, 119.5, 112, 60, 12, 0.2].map(left)).toEqual(['2 h', '2 h', '1 h 52 min', '1 h', '12 min', '1 min']);
  });
  it('is null once the time is over', () => {
    expect([0, -5].map(left)).toEqual([null, null]);
    expect(timeLeft('not a time', NOW)).toBeNull();
  });
});

describe('holdWatch', () => {
  it('asks until a while after the hold, less and less often', () => {
    const w = holdWatch(new Date(NOW + 7_200_000).toISOString(), NOW);
    expect(w.giveUpMs).toBe(7_200_000 + HOLD_GRACE_MS);
    expect([0, 59_000, 60_000, 599_000, 600_000, 7_000_000].map(w.pollMs)).toEqual([POLL_MS, POLL_MS, 10_000, 10_000, 30_000, 30_000]);
    expect(holdWatch(new Date(NOW - 5000).toISOString(), NOW).giveUpMs).toBe(HOLD_GRACE_MS);
    expect(holdWatch('not a time', NOW).giveUpMs).toBe(HOLD_GRACE_MS);
  });
});

describe('watchTrial', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('asks nothing while the tab is hidden, and at once when it comes back', async () => {
    const tab = Object.assign(new EventTarget(), { visibilityState: 'visible' });
    vi.stubGlobal('document', tab);
    const read = vi.fn().mockResolvedValue(b('NONE'));
    const gaveUp = vi.fn();
    const stop = watchTrial(vi.fn(), gaveUp, { read, pollMs: 1000, giveUpMs: 5000 });
    await vi.advanceTimersByTimeAsync(10);
    expect(read).toHaveBeenCalledTimes(1);
    tab.visibilityState = 'hidden';
    await vi.advanceTimersByTimeAsync(3000);
    expect(read).toHaveBeenCalledTimes(1);
    tab.visibilityState = 'visible';
    tab.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(0);
    expect(read).toHaveBeenCalledTimes(2);
    // One chain of reads goes on, not two.
    await vi.advanceTimersByTimeAsync(1000);
    expect(read).toHaveBeenCalledTimes(3);
    stop();
    tab.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(10_000);
    expect(read).toHaveBeenCalledTimes(3);
    expect(gaveUp).not.toHaveBeenCalled();
  });

  it('takes the caller’s own rule for what confirms it', async () => {
    const before = b('NONE', '2999-01-01T00:00:00Z');
    const read = vi.fn().mockResolvedValueOnce(before).mockResolvedValue({ ...b('ACTIVE', '2999-01-01T00:00:00Z'), trial: true });
    const done = vi.fn();
    watchTrial(done, vi.fn(), { read, pollMs: 1000, confirmed: (x) => trialStarted(before, x) });
    await vi.advanceTimersByTimeAsync(500);
    expect(done).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    expect(done).toHaveBeenCalledTimes(1);
  });

  it('asks again until the webhook has made it run', async () => {
    const read = vi.fn().mockResolvedValueOnce(b('NONE')).mockRejectedValueOnce(new Error('offline')).mockResolvedValue(b('ACTIVE'));
    const done = vi.fn();
    const gaveUp = vi.fn();
    watchTrial(done, gaveUp, { read, pollMs: 1000, giveUpMs: 60_000 });
    await vi.advanceTimersByTimeAsync(2500);
    expect(read).toHaveBeenCalledTimes(3);
    expect(done).toHaveBeenCalledWith(expect.objectContaining({ state: 'ACTIVE' }));
    expect(gaveUp).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(read).toHaveBeenCalledTimes(3);
  });

  it('gives up after the time and stops asking', async () => {
    const read = vi.fn().mockResolvedValue(b('NONE'));
    const done = vi.fn();
    const gaveUp = vi.fn();
    watchTrial(done, gaveUp, { read, pollMs: 1000, giveUpMs: 5000 });
    await vi.advanceTimersByTimeAsync(5500);
    expect(gaveUp).toHaveBeenCalledTimes(1);
    expect(done).not.toHaveBeenCalled();
    const asked = read.mock.calls.length;
    await vi.advanceTimersByTimeAsync(10_000);
    expect(read).toHaveBeenCalledTimes(asked);
  });

  it('stops when told to', async () => {
    const read = vi.fn().mockResolvedValue(b('NONE'));
    const gaveUp = vi.fn();
    const stop = watchTrial(vi.fn(), gaveUp, { read, pollMs: 1000, giveUpMs: 5000 });
    await vi.advanceTimersByTimeAsync(1500);
    stop();
    const asked = read.mock.calls.length;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(read).toHaveBeenCalledTimes(asked);
    expect(gaveUp).not.toHaveBeenCalled();
  });
});
