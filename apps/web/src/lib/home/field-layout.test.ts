import { describe, expect, it } from 'vitest';
import { FIELD, PIECES, hiddenBy, litCount, spread } from './field-layout';

describe('the hero backdrop', () => {
  it('is the same seeded field every time, every piece inside the hero', () => {
    expect(FIELD).toHaveLength(PIECES);
    for (const p of FIELD) {
      expect(Math.abs(p.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(p.y)).toBeLessThanOrEqual(1);
      expect(p.z).toBeLessThanOrEqual(2);
      expect(p.z).toBeGreaterThanOrEqual(-62);
    }
  });

  it('spreads evenly: a piece in every eighth of the width, top half and bottom half', () => {
    for (let c = 0; c < 8; c++) {
      const col = FIELD.filter((p) => p.x >= -1 + c / 4 && p.x < -1 + (c + 1) / 4);
      expect(col.some((p) => p.y > 0)).toBe(true);
      expect(col.some((p) => p.y < 0)).toBe(true);
    }
  });

  it('varies in size (the largest over twice the smallest)', () => {
    const sizes = FIELD.map((p) => p.size);
    expect(Math.max(...sizes) / Math.min(...sizes)).toBeGreaterThan(2);
  });

  it('lights pieces spread apart: one in each corner of a grid before any two side by side', () => {
    // A 5 by 5 grid of points with the corners at the far ends.
    const pts = Array.from({ length: 25 }, (_, i) => ({ x: (i % 5) * 100, y: Math.floor(i / 5) * 100 }));
    const lit = spread(pts, 4).map((i) => pts[i]);
    expect(lit).toEqual(expect.arrayContaining([{ x: 0, y: 0 }, { x: 400, y: 400 }, { x: 400, y: 0 }, { x: 0, y: 400 }]));
    const five = spread(pts, 5).map((i) => pts[i]);
    expect(five[4]).toEqual({ x: 200, y: 200 });
    expect(spread([], 3)).toEqual([]);
    expect(spread(pts, 0)).toEqual([]);
  });

  it('lights about one in four of the near shown pieces, at least four', () => {
    expect(litCount(24)).toBe(6);
    expect(litCount(20)).toBe(5);
    expect(litCount(10)).toBe(4);
    expect(litCount(2)).toBe(2);
  });

  it('hides a piece whose reach touches the copy or the logo, and only those', () => {
    const copy = { left: 100, top: 100, right: 500, bottom: 300 };
    expect(hiddenBy(300, 200, 10, [copy])).toBe(true);
    expect(hiddenBy(90, 200, 20, [copy])).toBe(true); // reaches over its edge
    expect(hiddenBy(60, 200, 20, [copy])).toBe(false);
    expect(hiddenBy(300, 360, 40, [copy])).toBe(false);
    expect(hiddenBy(300, 200, 10, [])).toBe(false);
  });
});
