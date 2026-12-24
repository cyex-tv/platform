import { Float32BufferAttribute, Vector3, type BufferGeometry, type ExtrudeGeometry } from 'three';

/**
 * An extruded shape (still facing z) shaded as polished metal: smooth over curves and sharp at
 * corners, so a rounded side mirrors the lights as one sheet and not in ridges, while the front and
 * back stay truly flat. Takes `raw` over.
 */
export function polished(raw: ExtrudeGeometry): BufferGeometry {
  const g = raw.index ? raw.toNonIndexed() : raw.clone();
  raw.dispose();
  smooth(g, Math.cos(0.5));
  g.computeBoundingBox();
  const { min, max } = g.boundingBox!;
  const at = g.getAttribute('position');
  const normal = g.getAttribute('normal');
  for (let i = 0; i < at.count; i += 3) {
    for (const [z, way] of [[max.z, 1], [min.z, -1]]) {
      if ([0, 1, 2].every((k) => Math.abs(at.getZ(i + k) - z) < 1e-4)) for (let k = 0; k < 3; k++) normal.setXYZ(i + k, 0, 0, way);
    }
  }
  return walled(g);
}

/**
 * Each corner's normal is the mean of the faces that meet there and turn less than the crease (its
 * cosine), each counted by its angle at the corner. By angle and not by area, so the way a strip is
 * cut into triangles leaves no ripple in a line of light running round a curve.
 */
function smooth(g: BufferGeometry, crease: number) {
  const at = g.getAttribute('position');
  const n = at.count;
  const face = new Float32Array(n * 3); // the face's normal, at each of its corners
  const angle = new Float32Array(n);
  const near = new Map<string, number[]>();
  const p = [new Vector3(), new Vector3(), new Vector3()];
  const u = new Vector3();
  const v = new Vector3();
  for (let i = 0; i < n; i += 3) {
    for (let k = 0; k < 3; k++) p[k].fromBufferAttribute(at, i + k);
    const flat = u.subVectors(p[1], p[0]).cross(v.subVectors(p[2], p[0])).normalize();
    for (let k = 0; k < 3; k++) flat.toArray(face, (i + k) * 3);
    for (let k = 0; k < 3; k++) {
      const q = p[k];
      u.subVectors(p[(k + 1) % 3], q);
      v.subVectors(p[(k + 2) % 3], q);
      angle[i + k] = u.lengthSq() && v.lengthSq() ? u.angleTo(v) : 0;
      const key = `${Math.round(q.x * 1e4)},${Math.round(q.y * 1e4)},${Math.round(q.z * 1e4)}`;
      const list = near.get(key);
      if (list) list.push(i + k);
      else near.set(key, [i + k]);
    }
  }
  const out = new Float32Array(n * 3);
  for (const list of near.values()) {
    for (const i of list) {
      u.set(0, 0, 0);
      v.fromArray(face, i * 3);
      for (const j of list) {
        const x = face[j * 3];
        const y = face[j * 3 + 1];
        const z = face[j * 3 + 2];
        if (v.x * x + v.y * y + v.z * z <= crease) continue;
        u.x += x * angle[j];
        u.y += y * angle[j];
        u.z += z * angle[j];
      }
      if (!u.lengthSq()) u.copy(v);
      u.normalize().toArray(out, i * 3);
    }
  }
  g.setAttribute('normal', new Float32BufferAttribute(out, 3));
}

/**
 * Tells each point how far across the opening the frame's own next wall is, and between which depths
 * that wall runs (`wall`: distance, back, front; a distance of 0 is none), so the metal can mirror
 * itself in there (chrome.ts). Worked out flat: a shape extruded along z has the same outline all the way.
 */
export function walled<T extends BufferGeometry>(g: T): T {
  g.computeBoundingBox();
  const { min, max } = g.boundingBox!;
  const at = g.getAttribute('position');
  const normal = g.getAttribute('normal');
  // The outline: every straight side wall seen from the front is one line.
  const edges = new Map<string, [number, number, number, number]>();
  const key = (n: number) => Math.round(n * 1e4);
  for (let i = 0; i < at.count; i += 3) {
    if ([0, 1, 2].some((k) => Math.abs(normal.getZ(i + k)) > 0.35)) continue;
    let far = [0, 0, 0, 0, 0];
    for (const [a, b] of [[0, 1], [1, 2], [2, 0]]) {
      const l = Math.hypot(at.getX(i + a) - at.getX(i + b), at.getY(i + a) - at.getY(i + b));
      if (l > far[0]) far = [l, at.getX(i + a), at.getY(i + a), at.getX(i + b), at.getY(i + b)];
    }
    if (far[0] < 1e-5) continue;
    const [, x1, y1, x2, y2] = far;
    const ends = [`${key(x1)},${key(y1)}`, `${key(x2)},${key(y2)}`].sort().join(' ');
    edges.set(ends, [x1, y1, x2, y2]);
  }
  const lines = new Float64Array([...edges.values()].flat()); // x1, y1, x2, y2 of each
  const reach = Math.hypot(max.x - min.x, max.y - min.y);
  const known = new Map<string, number>();
  const across = (x: number, y: number, dx: number, dy: number): number => {
    const id = `${key(x)},${key(y)},${Math.round(dx * 100)},${Math.round(dy * 100)}`;
    const was = known.get(id);
    if (was !== undefined) return was;
    let best = Infinity;
    for (let i = 0; i < lines.length; i += 4) {
      const x1 = lines[i];
      const y1 = lines[i + 1];
      const ex = lines[i + 2] - x1;
      const ey = lines[i + 3] - y1;
      const det = ex * dy - ey * dx;
      if (Math.abs(det) < 1e-9) continue;
      const t = (ex * (y1 - y) - ey * (x1 - x)) / det;
      const s = (dx * (y1 - y) - dy * (x1 - x)) / det;
      if (t > reach * 0.02 && s >= -1e-3 && s <= 1.001 && t < best) best = t;
    }
    const d = best < Infinity ? best : 0;
    known.set(id, d);
    return d;
  };
  const wall = new Float32Array(at.count * 3);
  for (let i = 0; i < at.count; i++) {
    const nx = normal.getX(i);
    const ny = normal.getY(i);
    const lean = Math.hypot(nx, ny);
    wall.set([lean > 0.2 ? across(at.getX(i), at.getY(i), nx / lean, ny / lean) : 0, min.z, max.z], i * 3);
  }
  // A side that sees a wall at one end and none at the other counts as open: no half shadows.
  for (let i = 0; i < at.count; i += 3) {
    if ([0, 1, 2].some((k) => !wall[(i + k) * 3])) for (let k = 0; k < 3; k++) wall[(i + k) * 3] = 0;
  }
  g.setAttribute('wall', new Float32BufferAttribute(wall, 3));
  return g;
}
