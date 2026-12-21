import type { BufferGeometry, Mesh } from 'three';

type Point = { x: number; y: number };
const vertices = new WeakMap<BufferGeometry, (Point & { z: number })[]>();

// Share the actual bevel vertices across instances. Ignore the decorative glow.
function corners(geometry: BufferGeometry) {
  const existing = vertices.get(geometry);
  if (existing) return existing;
  const p = geometry.getAttribute('position');
  const unique = new Map<string, Point & { z: number }>();
  for (let i = 0; i < p.count; i++) {
    const x = p.getX(i), y = p.getY(i), z = p.getZ(i);
    unique.set([x, y, z].join(), { x, y, z });
  }
  const points = [...unique.values()];
  vertices.set(geometry, points);
  return points;
}

function cross(a: Point, b: Point, c: Point) {
  return (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
}

// Orthographic camera looking down Z. Keep the outline relative to the centre
// so moving a piece during collision resolution never invalidates its shape.
export class Outline {
  x = 0;
  y = 0;
  halfWidth = 0;
  halfHeight = 0;
  private readonly local;
  private readonly points;
  private readonly hull: Point[] = [];

  constructor(readonly mesh: Mesh) {
    this.local = corners(mesh.geometry);
    this.points = this.local.map(() => ({ x: 0, y: 0 }));
  }

  project() {
    this.mesh.updateWorldMatrix(true, false);
    const m = this.mesh.matrixWorld.elements;
    this.x = m[12];
    this.y = m[13];
    this.halfWidth = this.halfHeight = this.hull.length = 0;
    for (let i = 0; i < this.local.length; i++) {
      const { x, y, z } = this.local[i], p = this.points[i];
      p.x = m[0] * x + m[4] * y + m[8] * z;
      p.y = m[1] * x + m[5] * y + m[9] * z;
      this.halfWidth = Math.max(this.halfWidth, Math.abs(p.x));
      this.halfHeight = Math.max(this.halfHeight, Math.abs(p.y));
    }
  }

  // Only build the two convex chains when bounding boxes actually overlap.
  polygon() {
    const h = this.hull;
    if (h.length) return h;
    const points = this.points.sort((a, b) => a.x - b.x || a.y - b.y);
    for (const direction of [1, -1]) {
      const start = h.length;
      for (let i = 0; i < points.length; i++) {
        const p = points[direction === 1 ? i : points.length - 1 - i];
        while (h.length >= start + 2 && cross(h[h.length - 2], h[h.length - 1], p) <= 0) h.pop();
        h.push(p);
      }
      h.pop();
    }
    return h;
  }
}

function extent(points: Point[], x: number, y: number) {
  let furthest = 0;
  for (const p of points) furthest = Math.max(furthest, p.x * x + p.y * y);
  return furthest;
}

// Each frame is centrally symmetric. Test both sets of edge normals and
// separate along the shallowest one. Each bar of the logo is independent.
export function contact(a: Outline, b: Outline) {
  const dx = a.x - b.x, dy = a.y - b.y;
  if (Math.abs(dx) >= a.halfWidth + b.halfWidth || Math.abs(dy) >= a.halfHeight + b.halfHeight) return;
  const first = a.polygon(), second = b.polygon();
  let depth = Infinity, nx = 0, ny = 0;
  for (const poly of [first, second]) {
    let prev = poly[poly.length - 1];
    for (const p of poly) {
      const x = p.y - prev.y, y = prev.x - p.x;
      prev = p;
      const distance = dx * x + dy * y;
      const overlap = extent(first, x, y) + extent(second, x, y) - Math.abs(distance);
      if (overlap <= 0) return;
      const length = Math.hypot(x, y);
      if (overlap < depth * length) {
        depth = overlap / length;
        const sign = distance < 0 ? -1 : 1;
        nx = sign * x / length;
        ny = sign * y / length;
      }
    }
  }
  return { nx, ny, depth };
}
