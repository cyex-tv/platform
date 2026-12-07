import { describe, expect, it, vi } from 'vitest';
import { createQueue, MAX_IN_FLIGHT, type Loader } from './animQueue';

// A loader that starts nothing by itself: the test settles each file when it chooses.
function harness(max?: number) {
  const started: string[] = [];
  const done = new Map<string, (ok: boolean) => void>();
  const load: Loader = (url, cb) => {
    started.push(url);
    done.set(url, cb);
  };
  return { q: createQueue(load, max), started, finish: (url: string, ok = true) => done.get(url)!(ok) };
}
const urls = (n: number) => Array.from({ length: n }, (_, i) => `https://cdn/${i}.webp`);

describe('animation queue', () => {
  it('has at most 4 downloads in flight and starts the next as one ends', () => {
    expect(MAX_IN_FLIGHT).toBe(4);
    const { q, started, finish } = harness();
    const all = urls(7);
    for (const u of all) q.want(u, () => {});
    expect(started).toEqual(all.slice(0, 4));
    expect(q.inFlight).toBe(4);
    finish(all[0]!);
    expect(started).toEqual(all.slice(0, 5));
    finish(all[1]!);
    finish(all[2]!);
    expect(started).toEqual(all.slice(0, 7));
    expect(q.inFlight).toBe(4);
  });

  it('serves tiles in the order they asked (the order they became visible)', () => {
    const { q, started, finish } = harness(1);
    const [a, b, c, d] = urls(4) as [string, string, string, string];
    for (const u of [a, b, c, d]) q.want(u, () => {});
    finish(a);
    finish(b);
    expect(started).toEqual([a, b, c]);
  });

  it('drops a tile that leaves before its turn, but not one already loading', () => {
    const { q, started, finish } = harness(1);
    const [a, b, c] = urls(3) as [string, string, string];
    const got: string[] = [];
    q.want(a, () => got.push('a'))();
    q.want(b, () => got.push('b'));
    const leaveC = q.want(c, () => got.push('c'));
    expect(started).toEqual([a]);
    leaveC();
    finish(a);
    expect(started).toEqual([a, b]);
    finish(b);
    expect(started).toEqual([a, b]);
    expect(got).toEqual(['b']);
    expect(q.inFlight).toBe(0);
  });

  it('shares one download between tiles that want the same file, and keeps it while one still waits', () => {
    const { q, started, finish } = harness(1);
    const [a, b] = urls(2) as [string, string];
    q.want(a, () => {});
    const one = vi.fn();
    const two = vi.fn();
    const leaveOne = q.want(b, one);
    q.want(b, two);
    leaveOne();
    finish(a);
    expect(started).toEqual([a, b]);
    finish(b);
    expect(one).not.toHaveBeenCalled();
    expect(two).toHaveBeenCalledOnce();
  });

  it('answers at once for a file that is loaded, and downloads it only once', () => {
    const { q, started, finish } = harness();
    const [a] = urls(1) as [string];
    q.want(a, () => {});
    finish(a);
    const again = vi.fn();
    q.want(a, again);
    expect(again).toHaveBeenCalledOnce();
    expect(started).toEqual([a]);
  });

  it('keeps the still when a file fails: no call back, no retry', () => {
    const { q, started, finish } = harness();
    const [a] = urls(1) as [string];
    const first = vi.fn();
    q.want(a, first);
    finish(a, false);
    const later = vi.fn();
    q.want(a, later);
    expect(first).not.toHaveBeenCalled();
    expect(later).not.toHaveBeenCalled();
    expect(started).toEqual([a]);
    expect(q.inFlight).toBe(0);
  });

  it('keeps going after a failure', () => {
    const { q, started, finish } = harness(1);
    const [a, b] = urls(2) as [string, string];
    const got = vi.fn();
    q.want(a, () => {});
    q.want(b, got);
    finish(a, false);
    expect(started).toEqual([a, b]);
    finish(b);
    expect(got).toHaveBeenCalledOnce();
  });
});
