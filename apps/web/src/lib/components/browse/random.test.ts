import { describe, expect, it, vi } from 'vitest';
import { randomEmoteId } from './random';

const ids = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `e${i}` }));

describe('randomEmoteId', () => {
  it('returns null for an empty catalog without a second request', async () => {
    const ask = vi.fn().mockResolvedValue({ total: 0, items: [] });
    expect(await randomEmoteId(ask)).toBeNull();
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it('picks a random page of the total, then a random emote on it', async () => {
    const ask = vi.fn(async (page: number, perPage: number) => (perPage === 1 ? { total: 250, items: ids(1) } : { total: 250, items: ids(50) }));
    expect(await randomEmoteId(ask, () => 0.99)).toBe('e49');
    expect(ask).toHaveBeenLastCalledWith(3, 100);
    expect(await randomEmoteId(ask, () => 0)).toBe('e0');
    expect(ask).toHaveBeenLastCalledWith(1, 100);
  });

  it('never asks past the deepest page the API serves', async () => {
    const ask = vi.fn(async (_p: number, perPage: number) => ({ total: 9_000_000, items: perPage === 1 ? ids(1) : ids(100) }));
    await randomEmoteId(ask, () => 0.999999);
    expect(ask).toHaveBeenLastCalledWith(1000, 100);
  });

  it('returns null when the chosen page came back empty', async () => {
    const ask = vi.fn(async (_p: number, perPage: number) => ({ total: 5, items: perPage === 1 ? ids(1) : [] }));
    expect(await randomEmoteId(ask)).toBeNull();
  });
});
