// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { arcPoints, polygonPoints, starPoints, ticketPoints } from './art';

const len = ([x, y]: readonly [number, number]) => Math.hypot(x, y);

describe('the artwork’s outlines', () => {
  it('a star has a tip straight up and alternates tips and notches', () => {
    const s = starPoints(2, 1);
    expect(s).toHaveLength(10);
    expect(s[0][0]).toBeCloseTo(0);
    expect(s[0][1]).toBeCloseTo(2);
    s.forEach((p, i) => expect(len(p)).toBeCloseTo(i % 2 ? 1 : 2));
  });

  it('a polygon’s corners sit on its circle, the first one up', () => {
    const h = polygonPoints(1.5, 6);
    expect(h).toHaveLength(6);
    expect(h[0][1]).toBeCloseTo(1.5);
    h.forEach((p) => expect(len(p)).toBeCloseTo(1.5));
  });

  it('an arc runs from its first angle to its last', () => {
    const a = arcPoints(1, 1, 2, 0, 90, 4);
    expect(a).toHaveLength(5);
    expect(a[0]).toEqual([3, 1]);
    expect(a[4][0]).toBeCloseTo(1);
    expect(a[4][1]).toBeCloseTo(3);
  });

  it('a ticket keeps its size and has a notch cut into each side', () => {
    const t = ticketPoints(4, 2, 0.5, 4);
    expect(Math.max(...t.map(([x]) => x))).toBeCloseTo(2);
    expect(Math.min(...t.map(([, y]) => y))).toBeCloseTo(-1);
    // The deepest point of each notch sits half a notch in from its side, on the middle line.
    expect(t.some(([x, y]) => Math.abs(x - 1.5) < 1e-9 && Math.abs(y) < 1e-9)).toBe(true);
    expect(t.some(([x, y]) => Math.abs(x + 1.5) < 1e-9 && Math.abs(y) < 1e-9)).toBe(true);
  });
});
