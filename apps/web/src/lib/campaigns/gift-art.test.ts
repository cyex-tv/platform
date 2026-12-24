// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { bandPoints, bowPoints, ribbonPoints, spark } from './gift-shape';

describe('the gift box’s shapes', () => {
  it('the bow is a figure eight: through the knot twice, loops rising at the ends', () => {
    const b = bowPoints(0.6, 0.3, 0.4, 48);
    expect(b).toHaveLength(48);
    const [x0, y0] = b[0];
    expect(x0).toBeCloseTo(0.6);
    expect(y0).toBeCloseTo(0.4);
    const mid = b[12]; // a quarter round: the knot
    expect(Math.hypot(mid[0], mid[1], mid[2])).toBeCloseTo(0);
    for (const [x, y] of b) expect(y).toBeCloseTo(0.4 * (x / 0.6) ** 2);
  });

  it('the ribbon runs up one side, under the box and up the other, open at the top', () => {
    expect(ribbonPoints(1, 2, 'x')).toEqual([[-1, 2, 0], [-1, 0, 0], [1, 0, 0], [1, 2, 0]]);
    expect(ribbonPoints(1, 2, 'z')).toEqual([[0, 2, -1], [0, 0, -1], [0, 0, 1], [0, 2, 1]]);
    expect(bandPoints(1, -0.2, 0.2, 'x')).toHaveLength(4);
  });

  it('sparks rise out of the box and fade at both ends of their run', () => {
    const a = spark(0, 4, 0);
    const b = spark(0, 4, 1.6);
    expect(b.y).toBeGreaterThan(a.y);
    expect(a.light).toBeCloseTo(0);
    expect(b.light).toBeCloseTo(1);
    for (let t = 0; t < 10; t += 0.37) {
      const s = spark(1, 4, t);
      expect(s.light).toBeGreaterThanOrEqual(0);
      expect(s.light).toBeLessThanOrEqual(1);
    }
  });
});
