import { expect, it, vi } from 'vitest';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { cardCache } from './card-cache';
import { cardStore } from './card-store';

const value = { image: new Uint8Array(3), etag: 'one', revision: 'a', signature: 'one', renderedAt: 0 };

it('checks emote flags at 60 seconds, invalidates changed profiles and expires unchanged profiles at 15 minutes', async () => {
  let now = 0;
  const cache = cardCache(() => now);
  const load = vi.fn(async () => value);
  await cache('emote/1', 'a', load);
  await cache('profile/2', 'a', load);
  now = 59_999;
  await cache('emote/1', 'a', load);
  expect(load).toHaveBeenCalledTimes(2);
  now++;
  expect((await cache('emote/1', 'a', async () => null))?.value).toBeNull();
  await cache('profile/2', 'a', load);
  expect(load).toHaveBeenCalledTimes(2);
  await cache('profile/2', 'b', load);
  expect(load).toHaveBeenCalledTimes(3);
  now += 900_000;
  await cache('profile/2', 'a', load);
  expect(load).toHaveBeenCalledTimes(4);
});

it('coalesces repeat hits, limits unique misses, and evicts by bytes', async () => {
  let now = 0;
  const cache = cardCache(() => now, 6);
  const load = vi.fn(async () => value);
  const first = cache('emote/1', 'a', load);
  for (let i = 0; i < 10000; i++) expect(cache('emote/1', 'a', load) === first).toBe(true);
  await first;
  const burst = [];
  for (let i = 0; i < 120000; i++) {
    const key = (i < 100000 ? 'emote/' : 'profile/') + (i + 2);
    const result = cache(key, 'a', load);
    if (result) burst.push(result);
  }
  await Promise.all(burst);
  expect(burst).toHaveLength(3);
  expect(load).toHaveBeenCalledTimes(4);
  now += 2000;
  await cache('emote/1', 'a', load);
  expect(load).toHaveBeenCalledTimes(5);
});

it('reuses matching disk entries and bounds cold starts even on a completely cold catalog', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'card-test-'));
  try {
    let now = 0;
    const store = cardStore(dir, () => now, () => false);
    const render = vi.fn(async () => Buffer.from('sample'));
    await store('same', render);
    await store('same', render);
    expect(render).toHaveBeenCalledTimes(1);
    for (let i = 0; i < 3; i++) await store('new' + i, render);
    await expect(store('unseen', render)).rejects.toThrow('busy');
    now += 6000;
    await store('unseen', render);
    expect(render).toHaveBeenCalledTimes(5);
    expect((await cardStore(dir, () => now, () => true)('unseen', render)).toString()).toBe('sample');
    now += 3600000;
    await store('unseen', render);
    expect(render).toHaveBeenCalledTimes(6);
  } finally {
    await rm(dir, { recursive: true });
  }
});
