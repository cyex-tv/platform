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
  await cache('emote/1', 'a', 'me', load);
  await cache('profile/2', 'a', 'me', load);
  now = 59_999;
  await cache('emote/1', 'a', 'me', load);
  expect(load).toHaveBeenCalledTimes(2);
  now++;
  expect((await cache('emote/1', 'a', 'me', async () => null))?.value).toBeNull();
  await cache('profile/2', 'a', 'me', load);
  expect(load).toHaveBeenCalledTimes(2);
  await cache('profile/2', 'b', 'me', load);
  expect(load).toHaveBeenCalledTimes(3);
  now += 900_000;
  await cache('profile/2', 'a', 'me', load);
  expect(load).toHaveBeenCalledTimes(4);
});

it('coalesces repeat hits, limits unique misses, and evicts by bytes', async () => {
  let now = 0;
  const cache = cardCache(() => now, 6);
  const load = vi.fn(async () => value);
  const first = cache('emote/1', 'a', 'me', load);
  for (let i = 0; i < 10000; i++) expect(cache('emote/1', 'a', 'me', load) === first).toBe(true);
  await first;
  const burst = [];
  for (let i = 0; i < 120000; i++) {
    const key = (i < 100000 ? 'emote/' : 'profile/') + (i + 2);
    const result = cache(key, 'a', String(i), load);
    if (result) burst.push(result);
  }
  await Promise.all(burst);
  expect(burst).toHaveLength(3);
  expect(load).toHaveBeenCalledTimes(4);
  now += 2000;
  await cache('emote/1', 'a', 'me', load);
  expect(load).toHaveBeenCalledTimes(5);
});

it('reuses matching disk entries and bounds cold starts even on a completely cold catalog', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'card-test-'));
  try {
    let now = 0;
    const store = cardStore(dir, () => now, () => false);
    const render = vi.fn(async () => Buffer.from('sample'));
    await store('same', 'me', render);
    await store('same', 'me', render);
    expect(render).toHaveBeenCalledTimes(1);
    for (let i = 0; i < 3; i++) await store('new' + i, 'other' + i, render);
    await expect(store('unseen', 'me', render)).rejects.toThrow('busy');
    now += 6000;
    await store('unseen', 'me', render);
    expect(render).toHaveBeenCalledTimes(5);
    expect((await cardStore(dir, () => now, () => true)('unseen', 'me', render)).toString()).toBe('sample');
    now += 3600000;
    await store('unseen', 'me', render);
    expect(render).toHaveBeenCalledTimes(6);
  } finally {
    await rm(dir, { recursive: true });
  }
});

it('keeps room for others when one visitor asks for many cards', async () => {
  let now = 0;
  const cache = cardCache(() => now);
  const load = vi.fn(async () => value);
  // Two at a time from one visitor; the third place in the queue is someone else's.
  const mine = [0, 1, 2].map(i => cache('emote/' + i, 'a', 'me', load));
  const other = cache('emote/10', 'a', 'other', load);
  expect(mine.map(Boolean)).toEqual([true, true, false]);
  expect(other).not.toBeNull();
  await Promise.all([...mine, other]);
  // Over time as well: the visitor runs out, the shared limit doesn't.
  let served = 0;
  for (let i = 20; i < 80; i++) {
    now += 2000;
    const job = cache('emote/' + i, 'a', 'me', load);
    if (job) served++;
    await job;
  }
  expect(served).toBeLessThan(35);
  expect(await cache('emote/11', 'a', 'other', load)).not.toBeNull();
});

it('keeps cold renders for others when one visitor uses up their own', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'card-test-'));
  try {
    const store = cardStore(dir, () => 0, () => false);
    const render = async () => Buffer.from('sample');
    for (let i = 0; i < 3; i++) await store('mine' + i, 'me', render);
    await expect(store('mine3', 'me', render)).rejects.toThrow('busy');
    expect((await store('theirs', 'other', render)).toString()).toBe('sample');
  } finally {
    await rm(dir, { recursive: true });
  }
});
