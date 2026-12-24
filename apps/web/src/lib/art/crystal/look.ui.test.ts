import { Group, Matrix4, Mesh, Vector3, type ShaderMaterial } from 'three';
import { describe, expect, it } from 'vitest';
import { PIECES, type ArtKind } from '../../subscription/pieces';
import type { P2 } from '../shape';
import { crystal, ROOM } from './look';

const square = (h: number): P2[] => [[-h, -h], [h, -h], [h, h], [-h, h]];
const ring = { outer: square(1), holes: [square(0.5)], depth: 0.6, at: new Matrix4() };
const meshes = (o: Group) => {
  const all: Mesh[] = [];
  o.traverse((m) => m instanceof Mesh && all.push(m));
  return all;
};
/** Four numbers of the outlines' texture: texel k of edge i. */
const texel = (m: Mesh, i: number, k: number) => [...((m.material as ShaderMaterial).uniforms.uEdges.value.image.data as Float32Array).slice((i * 4 + k) * 4, (i * 4 + k) * 4 + 4)];

describe('crystal', () => {
  it('is a closed body whose faces all look outward', () => {
    const [m] = meshes(crystal().solid(ring, false) as Group);
    const p = m.geometry.getAttribute('position');
    const n = m.geometry.getAttribute('normal');
    const at = (i: number) => new Vector3().fromBufferAttribute(p, i);
    let volume = 0;
    for (let i = 0; i < p.count; i += 3) {
      const [a, b, c] = [at(i), at(i + 1), at(i + 2)];
      const face = b.clone().sub(a).cross(c.clone().sub(a)).normalize();
      expect(face.dot(new Vector3().fromBufferAttribute(n, i))).toBeCloseTo(1, 4);
      volume += a.dot(b.cross(c)) / 6;
    }
    // The ring's full volume is 1.8: the cut edges take a little.
    expect(volume).toBeGreaterThan(1.6);
    expect(volume).toBeLessThan(1.8);
  });

  it('keeps each edge with the body behind it, also round an opening', () => {
    const [m] = meshes(crystal().solid(ring, false) as Group);
    for (let i = 0; i < 8; i++) {
      const [ax, ay, bx, by] = texel(m, i, 0);
      const [nx, ny, length] = texel(m, i, 3);
      const out = (ax + bx) * nx + (ay + by) * ny; // away from the middle, or towards it round the opening
      expect(Math.sign(out)).toBe(i < 4 ? 1 : -1);
      expect(length).toBeCloseTo(i < 4 ? 2 : 1, 5);
    }
  });

  it('gives only lit parts a glow', () => {
    const look = crystal();
    expect(meshes(look.solid(ring, false) as Group)).toHaveLength(1);
    expect(meshes(look.solid(ring, true) as Group)).toHaveLength(2);
  });

  it.each(Object.keys(PIECES) as ArtKind[])('has room for every edge of the %s piece', (kind) => {
    const root = new Group();
    const look = crystal();
    PIECES[kind]({ root, ...look.build });
    let last = 0;
    for (const m of meshes(root)) {
      const s = m.geometry.getAttribute('aSolid');
      expect(Number.isFinite(m.geometry.getAttribute('position').getX(0))).toBe(true);
      last = Math.max(last, s.getX(0) + s.getY(0));
    }
    expect(last).toBeGreaterThan(0);
    expect(last).toBeLessThan(ROOM);
    look.dispose();
  });
});
