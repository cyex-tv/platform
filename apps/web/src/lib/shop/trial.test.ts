import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { HubBilling } from '$lib/queries';

vi.mock('$lib/api', () => ({ gql: vi.fn() }));
vi.mock('$lib/queries', () => ({ MY_SUBSCRIPTION: 'BILLING' }));

import { trialConfirmed, watchTrial } from './trial';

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

describe('watchTrial', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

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
