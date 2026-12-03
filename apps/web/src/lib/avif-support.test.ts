import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Mod = typeof import('./avif-support');

class FakeImage {
  static outcome: 'load' | 'error' | 'throw' = 'load';
  static made = 0;
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  width = 1;
  height = 1;
  constructor() {
    FakeImage.made++;
    if (FakeImage.outcome === 'throw') throw new Error('no Image');
  }
  set src(_v: string) {
    queueMicrotask(() => (FakeImage.outcome === 'load' ? this.onload?.() : this.onerror?.()));
  }
}

function storage(initial: Record<string, string> = {}, broken = false) {
  const data = { ...initial };
  return {
    data,
    getItem: (k: string) => {
      if (broken) throw new Error('blocked');
      return data[k] ?? null;
    },
    setItem: (k: string, v: string) => {
      if (broken) throw new Error('blocked');
      data[k] = v;
    },
  };
}

async function load(store: ReturnType<typeof storage>): Promise<Mod> {
  vi.resetModules();
  vi.stubGlobal('window', {});
  vi.stubGlobal('localStorage', store);
  vi.stubGlobal('Image', FakeImage);
  return import('./avif-support');
}

describe('avif support', () => {
  beforeEach(() => {
    FakeImage.outcome = 'load';
    FakeImage.made = 0;
  });
  afterEach(() => vi.unstubAllGlobals());

  it('is no until known: unknown, not armed, and on the server', async () => {
    const m = await load(storage());
    expect(m.avifSupported()).toBe(false);
    vi.unstubAllGlobals();
    vi.resetModules();
    const server = await import('./avif-support');
    expect(server.avifSupported()).toBe(false);
    await expect(server.checkAvif()).resolves.toBe(false);
    expect(FakeImage.made).toBe(0);
  });

  it('says yes after the probe decodes, remembers it, and checks only once', async () => {
    const s = storage();
    const m = await load(s);
    m.resetAvifForTests(false, true);
    const [a, b] = await Promise.all([m.checkAvif(), m.checkAvif()]);
    expect([a, b]).toEqual([true, true]);
    expect(FakeImage.made).toBe(1);
    expect(m.avifSupported()).toBe(true);
    expect(s.data['cyex.avif']).toBe('1');
  });

  it('says no when the probe fails to decode, and remembers that', async () => {
    FakeImage.outcome = 'error';
    const s = storage({ 'cyex.avif': '1' });
    const m = await load(s);
    await expect(m.checkAvif()).resolves.toBe(false);
    m.resetAvifForTests(false, true); // armed
    expect(m.avifSupported()).toBe(false);
    expect(s.data['cyex.avif']).toBe('0');
  });

  it('knows from storage before the check, once armed', async () => {
    vi.useFakeTimers();
    const m = await load(storage({ 'cyex.avif': '1' }));
    expect(m.avifSupported()).toBe(false); // not armed: the first render stays WebP
    m.startAvif();
    vi.runAllTimers();
    expect(m.avifSupported()).toBe(true);
    vi.useRealTimers();
  });

  it('survives storage that throws', async () => {
    const m = await load(storage({}, true));
    expect(m.avifSupported()).toBe(false);
    await expect(m.checkAvif()).resolves.toBe(true);
  });

  it('counts a constructor failure as no', async () => {
    FakeImage.outcome = 'throw';
    const m = await load(storage());
    await expect(m.checkAvif()).resolves.toBe(false);
  });
});
