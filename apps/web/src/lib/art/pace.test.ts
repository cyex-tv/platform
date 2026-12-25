import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fineRatios, ratioFor } from './host';
import { GAP, SLOW_GAP, overdue, slowness, ticker } from './pace';

describe('ticker', () => {
  let now = 0;
  let asked: FrameRequestCallback[] = [];
  let timers: (() => void)[] = [];
  beforeEach(() => {
    now = 1000;
    asked = [];
    timers = [];
    vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => asked.push(f));
    vi.stubGlobal('cancelAnimationFrame', () => (asked = []));
    vi.stubGlobal('window', { setTimeout: (f: () => void, ms: number) => timers.push(() => now >= due && f()) && (due = now + ms) && timers.length });
    vi.stubGlobal('clearTimeout', () => (timers = []));
    vi.stubGlobal('performance', { now: () => now });
  });
  afterEach(() => vi.unstubAllGlobals());
  let due = 0;

  /** A second on a screen of this many Hz: pictures drawn, and frames asked for. */
  function second(hz: number, gap: number) {
    let drawn = 0;
    let frames = 0;
    const t = ticker(gap, () => {
      drawn++;
      t.next();
    });
    t.next();
    for (let i = 0; i < hz; i++) {
      // Timers run between two frames, a millisecond at a time.
      for (let ms = 0; ms < 1000 / hz; ms++) {
        const [mine] = [timers];
        if (mine.length && now + ms >= due) {
          timers = [];
          const was = now;
          now += ms;
          mine[0]();
          now = was;
        }
      }
      now += 1000 / hz;
      const run = asked;
      asked = [];
      frames += run.length;
      for (const f of run) f(now);
    }
    return { drawn, frames };
  }

  it('draws every frame of a 60 Hz screen', () => {
    expect(second(60, GAP)).toEqual({ drawn: 60, frames: 60 });
  });
  it.each([144, 240, 360])('draws 60 to 75 a second at %i Hz and asks for few frames more', (hz) => {
    const { drawn, frames } = second(hz, GAP);
    expect(drawn).toBeGreaterThanOrEqual(58);
    expect(drawn).toBeLessThanOrEqual(76);
    expect(frames).toBeLessThan(drawn * 2.1);
  });
  it.each([60, 75, 144])('draws 30 to 37 a second where things move slowly at %i Hz', (hz) => {
    const { drawn, frames } = second(hz, SLOW_GAP);
    expect(drawn).toBeGreaterThanOrEqual(28);
    expect(drawn).toBeLessThanOrEqual(38);
    expect(frames).toBeLessThan(drawn * 2.1);
  });
  it('asks once however often it is told to, and stops', () => {
    const picture = vi.fn();
    const t = ticker(GAP, picture);
    t.next();
    t.next();
    expect(asked).toHaveLength(1);
    t.stop();
    expect(asked).toHaveLength(0);
    t.next();
    expect(asked).toHaveLength(1);
  });
});

describe('a device that cannot keep up', () => {
  const after = (says: (ms: number) => boolean, ms: number, most = 500) => {
    for (let i = 1; i <= most; i++) if (says(ms)) return i;
    return null;
  };
  it('goes coarser only after many slow frames', () => {
    expect(after(slowness(42), 50)).toBe(15);
    expect(after(slowness(42), 33)).toBeNull();
    const says = slowness(42);
    for (let i = 0; i < 50; i++) expect([5000, 17, 17].some((ms) => says(ms))).toBe(false); // pauses
  });
  it('gives up the finer picture at once when far too slow, never for a busy moment', () => {
    expect(after(overdue(26), 200)).toBe(2);
    expect(after(overdue(26), 34)).toBeGreaterThan(30);
    expect(after(overdue(26), 17)).toBeNull();
    const says = overdue(26);
    expect([130, 17, 17, 90, 17].some((ms) => says(ms))).toBe(false);
  });
});

describe('how fine the main picture is drawn', () => {
  const first = (dpr: number, side: number) => {
    const { steps, start } = fineRatios(dpr, side, side);
    return steps[start];
  };
  it('has exactly two pixels for each of an ordinary screen', () => {
    expect([1, 1.25, 1.5].map((d) => first(d, 580))).toEqual([2, 2.5, 3]);
  });
  it('never has fewer pixels than a dense or zoomed screen', () => {
    expect(first(2, 580)).toBe(2);
    expect(first(3, 340)).toBe(3);
    expect(first(4.45, 240)).toBe(4.45);
  });
  it('stays within what a graphics card can take, and only gets coarser', () => {
    for (const dpr of [0, 0.5, 1, 1.75, 2, 3, 5, 8])
      for (const side of [240, 340, 580, 660]) {
        const { steps, start } = fineRatios(dpr, side, side);
        expect(steps).toEqual([...steps].sort((a, b) => b - a));
        expect((side * steps[0]) ** 2).toBeLessThanOrEqual(6e6);
        expect((side * steps[start]) ** 2).toBeLessThanOrEqual(3.1e6 + 1);
      }
  });
  it('is one and a half to two elsewhere', () => {
    expect([0, 1, 1.75, 3].map(ratioFor)).toEqual([1.5, 1.5, 1.75, 2]);
  });
});
