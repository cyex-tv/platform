// @vitest-environment node
import { ExtrudeGeometry, Shape } from 'three';
import { describe, expect, it } from 'vitest';
import { polished } from './polish';

describe('polished metal', () => {
  const disc = new Shape();
  disc.absarc(0, 0, 1, 0, Math.PI * 2, false);
  const g = polished(new ExtrudeGeometry(disc, { depth: 0.5, bevelEnabled: false, curveSegments: 48 }));
  const at = g.getAttribute('position');
  const n = g.getAttribute('normal');

  it('is smooth round a curved side: every point there faces straight out from the middle', () => {
    let side = 0;
    for (let i = 0; i < at.count; i++) {
      if (Math.abs(n.getZ(i)) > 0.5) continue;
      side++;
      expect(n.getX(i)).toBeCloseTo(at.getX(i), 1);
      expect(n.getY(i)).toBeCloseTo(at.getY(i), 1);
    }
    expect(side).toBeGreaterThan(100);
  });

  it('keeps the front and back flat, and the size it was given', () => {
    const flat = Array.from({ length: at.count }, (_, i) => n.getZ(i)).filter((z) => Math.abs(z) > 0.5);
    expect(flat.length).toBeGreaterThan(50);
    expect(flat.every((z) => Math.abs(z) === 1)).toBe(true);
    expect(g.boundingBox!.max.x).toBeCloseTo(1);
    expect(g.boundingBox!.max.z).toBeCloseTo(0.5);
  });
});
