// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { arcPoints, polygonPoints, starPoints } from './art';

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
});
