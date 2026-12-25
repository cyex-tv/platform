import { visitorBuckets } from './visitor';

export type Rendered = { revision: string; image: Uint8Array; etag: string; signature: string; renderedAt: number };
type Entry = { value: Rendered | null; created: number; ttl: number };

// Per web process. The URL revision can request a refresh but cannot create cache entries
// or bypass the per-id cooldown. A short queue also bounds API reads for made-up ids, and each
// visitor gets only a part of it, so the others still see their previews.
export function cardCache(now = Date.now, capacity = 16 * 1024 * 1024) {
  const cache = new Map<string, Entry>();
  const pending = new Map<string, Promise<Entry>>();
  let bytes = 0;
  let tail = Promise.resolve();
  let tokens = 6;
  let tick = now();
  const visitors = visitorBuckets(3, 4000, now);
  const waiting = new Map<string, number>();
  function drop(key: string) {
    bytes -= cache.get(key)?.value?.image.byteLength ?? 0;
    cache.delete(key);
  }
  return (key: string, version: string, visitor: string, load: (previous?: Rendered | null) => Promise<Rendered | null>) => {
    const time = now();
    const old = cache.get(key);
    if (old && time - old.created < old.ttl &&
        (!old.value || old.value.revision === version || time - old.created < 60_000)) {
      cache.delete(key);
      cache.set(key, old);
      return Promise.resolve(old);
    }
    const same = pending.get(key);
    if (same) return same;
    tokens = Math.min(6, tokens + Math.max(0, time - tick) / 2000);
    tick = time;
    const mine = waiting.get(visitor) ?? 0;
    if (pending.size >= 3 || tokens < 1 || mine >= 2 || !visitors(visitor)) return null;
    tokens--;
    waiting.set(visitor, mine + 1);
    const job = tail.then(async () => {
      if (now() - time > 3000) throw new Error('Card queue expired');
      const value = await load(old?.value);
      const entry = { value, created: now(), ttl: value && key.startsWith('profile/') ? 900_000 : 60_000 };
      drop(key);
      bytes += value?.image.byteLength ?? 0;
      cache.set(key, entry);
      while (bytes > capacity || cache.size > 512) drop(cache.keys().next().value!);
      return entry;
    }).finally(() => {
      pending.delete(key);
      const left = (waiting.get(visitor) ?? 1) - 1;
      if (left > 0) waiting.set(visitor, left);
      else waiting.delete(visitor);
    });
    tail = job.then(() => {}, () => {});
    pending.set(key, job);
    return job;
  };
}
