import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { REFUND_POLL_MS, pollAgain } from './refund-poll';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe('pollAgain', () => {
  it('asks again after each delay and then stops', () => {
    const load = vi.fn();
    pollAgain(load);
    vi.advanceTimersByTime(REFUND_POLL_MS[0]);
    expect(load).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(REFUND_POLL_MS[1] - REFUND_POLL_MS[0]);
    expect(load).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(REFUND_POLL_MS[2]);
    expect(load).toHaveBeenCalledTimes(3);
    vi.advanceTimersByTime(60_000);
    expect(load).toHaveBeenCalledTimes(3);
  });
  it('cancel stops the rest', () => {
    const load = vi.fn();
    const stop = pollAgain(load);
    vi.advanceTimersByTime(REFUND_POLL_MS[0]);
    stop();
    vi.advanceTimersByTime(60_000);
    expect(load).toHaveBeenCalledTimes(1);
  });
});
