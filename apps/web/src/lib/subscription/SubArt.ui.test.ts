// The 3D piece in the page: the picture floats where the live one isn't shown, and a live one that
// fails comes back.
import { render } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import SubArt from './SubArt.svelte';

type Opts = { onReady(): void; onFail(): void };
const h = vi.hoisted(() => ({ mounts: [] as { o: Opts; dispose: () => void }[], able: true, load: vi.fn() }));
vi.mock('$lib/art/load', () => ({ loadPieces: () => h.load() }));
vi.mock('$lib/home/settle', () => ({ settled: () => Promise.resolve() }));
vi.mock('$lib/home/capable', () => ({ capable: () => h.able, readEnv: () => ({}), motionReduced: () => false }));

let wide = true;
const flush = () => vi.advanceTimersByTimeAsync(0);

describe('SubArt', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    h.mounts.length = 0;
    h.able = wide = true;
    h.load.mockReset();
    h.load.mockImplementation(async () => ({
      mountArt: (_c: unknown, _k: unknown, o: Opts) => {
        const m = { o, dispose: vi.fn() };
        h.mounts.push(m);
        return { ...m, level() {}, burst() {} };
      },
    }));
    vi.stubGlobal('matchMedia', (q: string) => ({ matches: q.includes('min-width') ? wide : false, addEventListener() {}, removeEventListener() {} }));
    vi.stubGlobal('IntersectionObserver', undefined);
    delete (window as Partial<typeof window>).IntersectionObserver;
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });
  const has = (c: HTMLElement, s: string) => !!c.querySelector(s);

  it('comes back after its graphics context was lost, the picture floating meanwhile', async () => {
    const { container } = render(SubArt, { kind: 'coin' });
    await flush();
    h.mounts[0].o.onReady();
    await flush();
    expect([has(container, '.live'), has(container, '.floats')]).toEqual([true, false]);
    h.mounts[0].o.onFail();
    await flush();
    expect(h.mounts[0].dispose).toHaveBeenCalled();
    expect([has(container, '.live'), has(container, '.floats')]).toEqual([false, true]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.mounts).toHaveLength(2);
    h.mounts[1].o.onReady();
    await flush();
    expect([has(container, '.live'), has(container, '.floats')]).toEqual([true, false]);
  });

  it('tries again when its files didn’t load, and stops after a few', async () => {
    h.load.mockImplementation(() => Promise.reject(new Error('offline')));
    const { container } = render(SubArt, { kind: 'coin' });
    await vi.advanceTimersByTimeAsync(600_000);
    expect(h.load).toHaveBeenCalledTimes(4);
    expect(has(container, '.floats')).toBe(true);
  });

  it('floats its picture on phones and weak devices, without asking for the 3D', async () => {
    wide = false;
    const phone = render(SubArt, { kind: 'coin' });
    await flush();
    expect(has(phone.container, '.floats')).toBe(true);
    wide = true;
    h.able = false;
    const weak = render(SubArt, { kind: 'coin' });
    await vi.advanceTimersByTimeAsync(60_000);
    expect(has(weak.container, '.floats')).toBe(true);
    expect(h.load).not.toHaveBeenCalled();
  });
});
