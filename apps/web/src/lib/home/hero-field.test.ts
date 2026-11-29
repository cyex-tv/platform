import { describe, expect, it } from 'vitest';
import { FIELD, PIECES, hiddenBy } from './hero-field';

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

  it('varies in size (the largest over twice the smallest) and lights a few, never most', () => {
    const sizes = FIELD.map((p) => p.size);
    expect(Math.max(...sizes) / Math.min(...sizes)).toBeGreaterThan(2);
    const lit = FIELD.filter((p) => p.kind === 'lit').length;
    expect(lit).toBeGreaterThanOrEqual(3);
    expect(lit).toBeLessThanOrEqual(PIECES / 5);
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
