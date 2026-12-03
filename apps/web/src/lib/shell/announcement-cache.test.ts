import { describe, expect, it, vi } from 'vitest';
import { cachedAnnouncement } from './announcement-cache';
import type { Announcement } from './announcement.svelte';

const bar = (id: string) => ({ id }) as unknown as Announcement;

describe('the announcement cache', () => {
  it('asks once while the answer is fresh', async () => {
    const ask = vi.fn().mockResolvedValue(bar('a'));
    let t = 0;
    const read = cachedAnnouncement(ask, 100, 1000, () => t);
    expect(await read()).toEqual(bar('a'));
    t = 500;
    expect(await read()).toEqual(bar('a'));
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it('hands out the stale answer while one request refreshes it', async () => {
    let finish: (a: Announcement) => void = () => {};
    const ask = vi
      .fn()
      .mockResolvedValueOnce(bar('a'))
      .mockImplementation(() => new Promise<Announcement>((done) => (finish = done)));
    let t = 0;
    const read = cachedAnnouncement(ask, 100, 1000, () => t);
    await read();
    t = 2000;
    expect(await read()).toEqual(bar('a'));
    expect(await read()).toEqual(bar('a'));
    expect(ask).toHaveBeenCalledTimes(2);
    finish(bar('b'));
    await new Promise((r) => setTimeout(r, 0));
    expect(await read()).toEqual(bar('b'));
  });

  it('renders without a bar when the first ask fails or is too slow, then retries', async () => {
    let t = 0;
    const slow = vi.fn(() => new Promise<Announcement | null>(() => {}));
    const read = cachedAnnouncement(slow, 5, 1000, () => t);
    expect(await read()).toBeNull();
    const failing = vi.fn().mockRejectedValueOnce(new Error('down')).mockResolvedValue(bar('a'));
    const again = cachedAnnouncement(failing, 50, 1000, () => t);
    expect(await again()).toBeNull();
    t = 6000;
    expect(await again()).toEqual(bar('a'));
  });

  it('keeps the old answer when a refresh fails', async () => {
    const ask = vi.fn().mockResolvedValueOnce(bar('a')).mockRejectedValue(new Error('down'));
    let t = 0;
    const read = cachedAnnouncement(ask, 100, 1000, () => t);
    await read();
    t = 2000;
    await read();
    await new Promise((r) => setTimeout(r, 0));
    expect(await read()).toEqual(bar('a'));
  });
});
