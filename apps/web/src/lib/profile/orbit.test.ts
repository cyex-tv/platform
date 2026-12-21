import { describe, expect, it } from 'vitest';
import { advance, bounds, HALF_HEIGHT, seed, TURN_SECONDS } from './orbit';

describe('profile banner motion', () => {
  it('leaves room for the glow above the bottom edge even with a wrapped action row', () => {
    for (const h of [40, 80, 114]) {
      const { scale, halfWidth } = bounds(420, h);
      expect(HALF_HEIGHT * scale).toBeLessThan(h * 0.42);
      expect(halfWidth * scale).toBeLessThan(210);
    }
    expect(seed(bounds(80, 80).halfWidth)).toHaveLength(0);
  });

  it('separates approaching pieces and deflects a piece at the mark', () => {
    const [a, b] = seed(60);
    Object.assign(a, { x: 30, y: 0, vx: 1 });
    Object.assign(b, { x: 36, y: 0, vx: -1 });
    advance([a, b], 60, 0, 0);
    expect(a.vx).toBeLessThan(0);
    expect(b.vx).toBeGreaterThan(0);
    Object.assign(a, { x: 14, y: 3, vx: -1, vy: 0 });
    advance([a], 60, 0, 0);
    expect(a.vx).toBeGreaterThan(0);
  });

  it('keeps the whole silhouette inside the padded area through a full revolution', () => {
    const half = bounds(395, 112).halfWidth;
    const pieces = seed(half);
    let clearance = Infinity;
    for (let i = 0; i < TURN_SECONDS * 30; i++) {
      advance(pieces, half, 2 * Math.PI * i / (TURN_SECONDS * 30), 1 / 30);
      for (const o of pieces) {
        clearance = Math.min(clearance, half - Math.abs(o.x) - o.radius, HALF_HEIGHT - Math.abs(o.y) - o.radius);
      }
    }
    expect(clearance).toBeGreaterThan(-1e-8);
  });
});
