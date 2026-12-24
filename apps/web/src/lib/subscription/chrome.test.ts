// @vitest-environment node
import { BufferGeometry, Color, Group, Mesh, Path, PerspectiveCamera, Shape, SphereGeometry, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';
import { BARS } from '$lib/home/logo';
import { frame as bar } from '$lib/home/logo-frame';
import { ChromeMaterial, NEON_MAX, asNeon, shift, thin, type NeonPath } from './chrome';
import { frame, line, roundRect } from './kit';
import { polished } from './polish';
import { SHOWCASE } from './showcase';

/** Whether any front-facing triangle covers the point (x, y), seen from the front. */
function covers(g: BufferGeometry, x: number, y: number): boolean {
  const at = g.getAttribute('position');
  const index = g.getIndex();
  const n = index ? index.count : at.count;
  const v = (i: number) => (index ? index.getX(i) : i);
  for (let i = 0; i < n; i += 3) {
    const p = [0, 1, 2].map((k) => [at.getX(v(i + k)) - x, at.getY(v(i + k)) - y]);
    const side = p.map(([ax, ay], k) => ax * p[(k + 1) % 3][1] - ay * p[(k + 1) % 3][0]);
    if (side.every((s) => s > 1e-9) || side.every((s) => s < -1e-9)) return true;
  }
  return false;
}

describe('metal frames', () => {
  it('keep their size and their opening whatever the edge is', () => {
    for (const bevel of [0.04, 0.07, 0.12]) {
      const g = frame(roundRect(new Shape(), 2, 2, 0.4), roundRect(new Path(), 1.4, 1.4, 0.2), 0.5, bevel);
      const { min, max } = g.boundingBox!;
      expect(max.x - min.x).toBeCloseTo(2.14, 2);
      expect(max.z - min.z).toBeCloseTo(0.64, 2);
      expect(covers(g, 0, 0)).toBe(false);
      expect(covers(g, 0.6, 0.6)).toBe(false); // near an inside corner too
      expect(covers(g, 0.85, 0)).toBe(true);
    }
  });

  it('are open in every front page picture', () => {
    for (const build of Object.values(SHOWCASE)) {
      const frames: BufferGeometry[] = [];
      const part = (g: BufferGeometry) => new Mesh(g);
      build({ root: new Group(), ink: (g) => (g.getAttribute('wall') && frames.push(g), new Mesh(g)), matte: part, neon: part, glass: part });
      expect(frames.length).toBeGreaterThan(0);
      for (const g of frames) {
        g.computeBoundingBox();
        const mid = g.boundingBox!.getCenter(new Vector3());
        expect(covers(g, mid.x, mid.y)).toBe(false);
      }
    }
  });

  it('know the wall across their opening, and that nothing is outside', () => {
    const b = BARS.find((x) => !x.lit)!;
    const g = polished(bar(b));
    const at = g.getAttribute('position');
    const normal = g.getAttribute('normal');
    const wall = g.getAttribute('wall');
    let inside = 0;
    for (let i = 0; i < at.count; i++) {
      if (normal.getY(i) > 0.99 && at.getY(i) < 0 && at.getY(i) > -b.h / 2 + 0.1) {
        inside++;
        expect(wall.getX(i)).toBeCloseTo(-at.getY(i) * 2, 1); // the floor looks up at the ceiling
      }
      if (normal.getY(i) > 0.99 && at.getY(i) > b.h / 2 - 0.1) expect(wall.getX(i)).toBe(0); // the top looks out
    }
    expect(inside).toBeGreaterThan(0);
  });
});

describe('the neon in the metal', () => {
  it('follows the neon where it is drawn, ends included', () => {
    const g = shift(line([[0, 0], [1, 0], [1, 1]], 0.05, true, 0, true), 2, 3);
    const { points, radius } = g.userData.neon as NeonPath;
    expect(radius).toBe(0.05);
    expect(points[0].toArray()).toEqual([2, 3, 0]);
    expect(points[points.length - 1].toArray()).toEqual([2, 3, 0]);
    expect(thin(Array.from({ length: 100 }, (_, i) => new Vector3(i, 0, 0)), 12).map((p) => p.x)).toEqual(expect.arrayContaining([0, 99]));
  });

  it('is put where the camera sees it, never more lines than the shader has room for', () => {
    const camera = new PerspectiveCamera();
    camera.position.z = 9;
    const points = Array.from({ length: 20 }, (_, i) => new Vector3(i, 0, 0));
    const neon = [0, 1].map(() => new Mesh(asNeon(new SphereGeometry(), points, 0.1)));
    neon[0].position.x = 1;
    const m = new ChromeMaterial();
    m.paint(false, { edge: new Color('#145aff'), core: new Color('#ffffff') });
    m.mirror([...neon, new Mesh(new SphereGeometry())]);
    m.track(camera);
    expect(m.uniforms.uCount.value).toBe(NEON_MAX);
    expect(m.uniforms.uFrom.value[0].toArray()).toEqual([1, 0, -9]);
    expect(m.defines.NEON).toBe(NEON_MAX);
  });
});

describe('silver', () => {
  const neon = { edge: new Color(0x145aff), core: new Color(0xffffff) };
  it('is only for dark: on white every piece stays black chrome', () => {
    const m = new ChromeMaterial({ bright: 1 });
    m.paint(false, neon);
    expect(m.uniforms.uBright.value).toBe(1);
    m.paint(true, neon);
    expect(m.uniforms.uBright.value).toBe(0);
  });
  it('leaves the other pieces black on dark', () => {
    const m = new ChromeMaterial();
    m.paint(false, neon);
    expect(m.uniforms.uBright.value).toBe(0);
  });
});
