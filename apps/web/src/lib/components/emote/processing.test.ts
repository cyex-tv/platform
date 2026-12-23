import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', () => ({ gql: (...a: unknown[]) => gql(...a) }));

import { making, Processing } from './processing.svelte';

const made = { host: 'https://cdn.example.test/e1', files: [{ name: '1x.webp' }], processing: 'READY', animated: false };
const raw = { host: '', files: [], processing: 'PROCESSING', animated: false };
beforeEach(() => {
  vi.stubGlobal('document', Object.assign(new EventTarget(), { hidden: false }));
  vi.useFakeTimers();
  gql.mockReset();
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('an emote whose files are being made', () => {
  it('is looked at until the files are there, then handed over once', async () => {
    gql.mockResolvedValueOnce({ emote: raw }).mockRejectedValueOnce(new Error('down')).mockResolvedValue({ emote: made });
    const done = vi.fn();
    new Processing().watch('e1', done);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(done.mock.calls).toEqual([[made]]);
    expect(gql).toHaveBeenCalledTimes(3);
  });
  it('slows down after a minute, stops in the end, and stops when the page goes', async () => {
    gql.mockResolvedValue({ emote: raw });
    const p = new Processing();
    const stop = p.watch('e1', vi.fn());
    await vi.advanceTimersByTimeAsync(61_000);
    expect(p.slow).toBe(true);
    const n = gql.mock.calls.length;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(gql.mock.calls.length - n).toBe(2);
    stop();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(gql.mock.calls.length - n).toBe(2);
    p.watch('e1', vi.fn());
    await vi.advanceTimersByTimeAsync(900_000);
    expect(p.gaveUp).toBe(true);
  });
  it('a failed one counts as done; a ready or failed emote is not being made', async () => {
    const lost = { ...raw, processing: 'FAILED' };
    gql.mockResolvedValue({ emote: lost });
    const done = vi.fn();
    new Processing().watch('e1', done);
    await vi.advanceTimersByTimeAsync(2000);
    expect(done).toHaveBeenCalledOnce();
    expect([raw, lost, made].map((e) => making(e as never))).toEqual([true, false, false]);
  });
});
