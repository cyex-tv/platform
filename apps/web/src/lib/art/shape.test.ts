import { BoxGeometry, Path, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';
import { asSolid, asSweep, away, band, CUT, cutRect, flatten, inset, NO_SHAPE, rails, setCorners, shapeOf, simpler, tidy, wrapped, type P2 } from './shape';

const square = (h: number): P2[] => [[-h, -h], [h, -h], [h, h], [-h, h]];
const line = (...pts: [number, number, number][]) => pts.map((p) => new Vector3(...p));

describe('loops', () => {
  it('tidies: no repeated points, counter-clockwise', () => {
    expect(tidy([[0, 0], [0, 0], [0, 1], [1, 1], [1, 0]])).toEqual([[1, 0], [1, 1], [0, 1], [0, 0]]);
  });

  it('moves a square in and out with its corners kept square', () => {
    expect(inset(square(1), 0.25)).toEqual(square(0.75));
    expect(inset(square(1), -0.25)).toEqual(square(1.25));
  });

  it('drops only points a straight line passes', () => {
    expect(simpler([[0, 0], [0.5, 0], [1, 0], [1, 0.5], [1, 1], [0, 1]])).toEqual([[0, 0], [1, 0], [1, 1], [0, 1]]);
    const round = Array.from({ length: 200 }, (_, i): P2 => [Math.cos((i * Math.PI) / 100), Math.sin((i * Math.PI) / 100)]);
    const few = simpler(round);
    expect(few.length).toBeLessThan(80);
    for (const [x, y] of round) expect(away(x, y, [few])).toBeLessThan(0.006);
  });

  it('measures to the nearest side', () => {
    expect(away(0, 0.9, [square(1)])).toBeCloseTo(0.1);
    expect(away(0, 0.6, [square(1), square(0.5)])).toBeCloseTo(0.1);
  });

  it('makes a line thick: a frame when closed, square ends when open', () => {
    expect(band(square(1), 0.1, true)).toEqual({ outer: square(1.1), holes: [square(0.9)] });
    const { outer, holes } = band([[0, 0], [2, 0]], 0.1, false);
    expect(holes).toEqual([]);
    expect(Math.min(...outer.map((p) => p[0]))).toBeCloseTo(-0.1);
    expect(Math.max(...outer.map((p) => p[0]))).toBeCloseTo(2.1);
  });
});

describe('what a geometry was drawn from', () => {
  it('keeps the sharp corners the chrome rounds, grown to its finished edge, and follows the geometry', () => {
    const rounded = setCorners(new Path().absarc(0, 0, 1, 0, Math.PI * 2), square(1));
    const g = asSolid(new BoxGeometry(2.2, 2.2, 0.5), rounded, [setCorners(new Path(), square(0.5))], 0.5, 0.1);
    g.translate(3, 0, 0);
    const s = shapeOf(g)!;
    if (!('solid' in s)) throw new Error('no solid');
    expect(s.solid.outer).toEqual(square(1.1));
    expect(s.solid.holes).toEqual([square(0.4)]);
    const at = new Vector3().setFromMatrixPosition(s.solid.at);
    expect(at.x).toBeCloseTo(3);
    expect(at.z).toBeCloseTo(-0.25);
  });

  it('draws a flat line as a solid and leaves one that winds through space a line', () => {
    const flat = flatten({ pts: line([1, 0, 0], [1, 0, 2], [1, 2, 2]), radius: 0.1, closed: false })!;
    expect(flat.depth).toBeCloseTo(0.2);
    // The outline, put in place, lies on the plane x = 1.
    for (const [x, y] of flat.outer) expect(new Vector3(x, y, 0.1).applyMatrix4(flat.at).x).toBeCloseTo(1);
    const winding = line([0, 0, 0], [1, 1, 0], [1, 2, 1]);
    expect(flatten({ pts: winding, radius: 0.1, closed: false })).toBeNull();
    expect(shapeOf(asSweep(new BoxGeometry(1, 2, 1), winding, 0.1, false))).toHaveProperty('sweep');
  });

  it('draws nothing for a part only the chrome needs, and a cube for a ball', () => {
    const g = new BoxGeometry(1, 1, 1);
    expect(shapeOf(g)).toHaveProperty('solid.holes', []);
    g.userData[NO_SHAPE] = true;
    expect(shapeOf(g)).toBeNull();
  });

  it('gives a line four rails, each `radius` out on both axes', () => {
    for (const { at } of rails({ pts: line([0, 0, 0], [1, 0, 0], [2, 0, 1]), radius: 0.1, closed: false })) {
      expect(at).toHaveLength(4);
      expect(at[0].distanceTo(at[2])).toBeCloseTo(0.2 * Math.SQRT2);
    }
  });
});

describe('blocks with every edge cut', () => {
  it('cuts the four corners as wide as the edges round the front, and less on a thin block', () => {
    const at = cutRect(2, 1, 1);
    expect(at).toHaveLength(8);
    expect(at[0]).toEqual([-1 + CUT, -0.5]);
    expect(at[2]).toEqual([1, -0.5 + CUT]);
    expect(cutRect(2, 1, 0.1)[2][1]).toBeCloseTo(-0.5 + 0.028);
  });

  it('a ribbon lies equally far from the faces and from the cuts', () => {
    const block = cutRect(2, 1, 1);
    const ribbon = wrapped(2, 1, 0.03);
    for (let i = 0; i < 8; i++) {
      const [a, b, p] = [block[i], block[(i + 1) % 8], ribbon[i]];
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      expect(((b[1] - a[1]) * (p[0] - a[0]) - (b[0] - a[0]) * (p[1] - a[1])) / len).toBeCloseTo(0.03);
    }
  });
});
