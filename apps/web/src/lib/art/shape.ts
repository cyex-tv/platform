// What a 3D piece's geometry was drawn from, kept beside it (userData.shape), so a look that isn't a
// skin over the finished mesh can draw the same piece its own way: a solid (an outline with
// openings, so deep) or a sweep (a line, so thick). Corners the chrome rounds off for its highlights
// are kept as the corners they are: the other looks draw them sharp.
import type { BufferGeometry, Color, Path } from 'three';
import { Box3, Matrix4, Vector3 } from 'three';

export type P2 = readonly [number, number];
/** An outline (counter-clockwise) with openings, from z = 0 to `depth`. `at` puts it in its place. */
export type Solid = { outer: P2[]; holes: P2[][]; depth: number; at: Matrix4; /** See `glowing`. */ over?: boolean } & Cut;
/** `ridges`: a block whose edges are all cut alike (`cutRect`), a hair of light along each ridge. `mouth`: an opening in its front face (z = depth) into a hollow the light inside doesn't know of, so its walls stay as clear as a solid's. */
export type Cut = { ridges?: boolean; mouth?: P2[] };
/** A line with a square section, `radius` from its middle to a face. */
export type Sweep = { pts: Vector3[]; radius: number; closed: boolean; colors?: readonly Color[] };
type Shape = { solid?: Omit<Solid, 'at'>; sweep?: Sweep };

/** On a geometry only the chrome needs (a rounded end). */
export const NO_SHAPE = 'noShape';

const corners = new WeakMap<Path, P2[]>();
export const setCorners = <T extends Path>(p: T, pts: readonly P2[]): T => (corners.set(p, [...pts]), p);
export const cornersOf = (p: Path): P2[] | undefined => corners.get(p);

// --- Loops (pure: tested) --------------------------------------------------------------------------

const area = (l: readonly P2[]) => l.reduce((a, [x, y], i) => a + x * l[(i + 1) % l.length][1] - l[(i + 1) % l.length][0] * y, 0) / 2;

/** Without repeated points, counter-clockwise. */
export function tidy(l: readonly P2[]): P2[] {
  const out = l.filter(([x, y], i) => {
    const [a, b] = l[(i + l.length - 1) % l.length];
    return Math.hypot(x - a, y - b) > 1e-5;
  });
  return area(out) < 0 ? out.reverse() : out;
}

/** Without the points a straight line passes within `off` of: a curve keeps its shape on fewer. */
export function simpler(l: readonly P2[], off = 0.0025): P2[] {
  const out: P2[] = [];
  let from = l[0];
  for (let i = 1, start = 0; i <= l.length; i++) {
    const to = l[i % l.length];
    const next = l[(i + 1) % l.length];
    if (i === l.length) break;
    // Keep this point when leaving it out would move any point since the last kept one.
    const far = [];
    for (let k = start + 1; k <= i; k++) far.push(l[k]);
    const dx = next[0] - from[0];
    const dy = next[1] - from[1];
    const len = Math.hypot(dx, dy) || 1;
    if (far.some(([x, y]) => Math.abs((x - from[0]) * dy - (y - from[1]) * dx) / len > off)) {
      out.push(to);
      from = to;
      start = i;
    }
  }
  return out.length > 2 ? [l[0], ...out] : [...l];
}

/** A counter-clockwise loop moved inward by `t` (outward when negative), its corners mitred. */
export function inset(l: readonly P2[], t: number): P2[] {
  return l.map(([x, y], i) => {
    const [ax, ay] = l[(i + l.length - 1) % l.length];
    const [bx, by] = l[(i + 1) % l.length];
    const p = Math.hypot(x - ax, y - ay) || 1;
    const q = Math.hypot(bx - x, by - y) || 1;
    // The two sides' inward normals, and the corner on both moved sides.
    const n = [-(y - ay) / p, (x - ax) / p];
    const m = [-(by - y) / q, (bx - x) / q];
    const k = t / Math.max(0.2, 1 + n[0] * m[0] + n[1] * m[1]);
    return [x + (n[0] + m[0]) * k, y + (n[1] + m[1]) * k] as const;
  });
}

/** The cut along an edge of a solid (the sharp looks'), at most this share of its depth. */
export const CUT = 0.092;
export const CUT_SHARE = 0.28;

/**
 * A block's outline with its four corners cut as wide as the edges round its front and back are, so
 * all twelve of its edges are tapered alike and three cuts meet at every corner. Counter-clockwise.
 */
export const cutRect = (w: number, h: number, depth: number): P2[] => eight(w, h, Math.min(CUT, depth * CUT_SHARE));

/** A band round a block whose edges are cut, `off` from its faces and from its cuts alike. From the lower left, counter-clockwise: bottom, right, top, left. */
export const wrapped = (w: number, h: number, off: number): P2[] => eight(w + off * 2, h + off * 2, CUT + off * (2 - Math.SQRT2));

/** A rectangle with its corners cut off by `c`. */
function eight(w: number, h: number, c: number): P2[] {
  const [x, y] = [w / 2, h / 2];
  return [[-x + c, -y], [x - c, -y], [x, -y + c], [x, y - c], [x - c, y], [-x + c, y], [-x, y - c], [-x, -y + c]];
}

/** How far a point is from the nearest of these loops. */
export function away(x: number, y: number, loops: readonly (readonly P2[])[]): number {
  let best = Infinity;
  for (const l of loops)
    for (let i = 0; i < l.length; i++) {
      const [ax, ay] = l[i];
      const [bx, by] = l[(i + 1) % l.length];
      const dx = bx - ax;
      const dy = by - ay;
      const u = Math.min(1, Math.max(0, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)));
      best = Math.min(best, Math.hypot(x - ax - dx * u, y - ay - dy * u));
    }
  return best;
}

/** How far (at most `most`) a loop can move by `way` before it meets another of the loops coming from across. */
export function reach(l: readonly P2[], way: number, loops: readonly (readonly P2[])[], most: number): number {
  let t = most;
  for (; t > 0.02; t *= 0.8) {
    const at = inset(l, t * way);
    if (at.every(([x, y], i) => {
      const [bx, by] = at[(i + 1) % at.length];
      return away((x + bx) / 2, (y + by) / 2, loops) >= t * 0.9;
    })) break;
  }
  return t;
}

/** A flat line made `r` thick on both sides: a frame when closed, a bar with square ends when open. */
export function band(pts: readonly P2[], r: number, closed: boolean): { outer: P2[]; holes: P2[][] } {
  if (closed) {
    const l = tidy(pts);
    return { outer: inset(l, -r), holes: [inset(l, r)] };
  }
  const n = pts.length;
  const side = (s: number): P2[] =>
    pts.map(([x, y], i) => {
      const [ax, ay] = pts[Math.max(0, i - 1)];
      const [bx, by] = pts[Math.min(n - 1, i + 1)];
      const p = Math.hypot(x - ax, y - ay);
      const q = Math.hypot(bx - x, by - y);
      const u = p ? [(x - ax) / p, (y - ay) / p] : [(bx - x) / q, (by - y) / q];
      const v = q ? [(bx - x) / q, (by - y) / q] : u;
      const k = (s * r) / Math.max(0.3, 1 + u[0] * v[0] + u[1] * v[1]);
      const end = i === 0 ? -r : i === n - 1 ? r : 0;
      return [x - (u[1] + v[1]) * k + u[0] * end, y + (u[0] + v[0]) * k + u[1] * end] as const;
    });
  return { outer: tidy([...side(-1), ...side(1).reverse()]), holes: [] };
}

// --- Keeping and reading ---------------------------------------------------------------------------

const flat = (p: Path, bends: number): P2[] => {
  const sharp = cornersOf(p);
  return sharp ? tidy(sharp) : simpler(tidy(p.getPoints(Math.max(4, Math.round(bends))).map(({ x, y }) => [x, y] as const)));
};

/** Notes a solid on its geometry. `grow`: how far the finished edge reaches past the outline, into the openings too. */
export function asSolid<T extends BufferGeometry>(g: T, outline: Path, holes: readonly Path[], depth: number, grow = 0, bends = 24): T {
  g.userData.shape = { solid: { outer: inset(flat(outline, bends), -grow), holes: holes.map((h) => inset(flat(h, bends), grow)), depth } } satisfies Shape;
  return g;
}

export function asSweep<T extends BufferGeometry>(g: T, pts: readonly Vector3[], radius: number, closed: boolean, colors?: readonly Color[]): T {
  g.userData.shape = { sweep: { pts: pts.map((p) => p.clone()), radius, closed, colors } } satisfies Shape;
  return g;
}

/** A lit part standing close before a solid one, which would hide its glow: the glow is laid over it. */
export function glowing<T extends BufferGeometry>(g: T): T {
  g.userData.over = true;
  return g;
}

export function asCut<T extends BufferGeometry>(g: T, cut: Cut): T {
  g.userData.cut = cut;
  return g;
}

const SWAP = {
  z: new Matrix4(),
  // A line lying in a plane of constant x or y: drawn flat, then stood up.
  x: new Matrix4().makeBasis(new Vector3(0, 0, 1), new Vector3(0, 1, 0), new Vector3(-1, 0, 0)),
  y: new Matrix4().makeBasis(new Vector3(1, 0, 0), new Vector3(0, 0, 1), new Vector3(0, -1, 0)),
};

/** A sweep that lies flat, as a solid as deep as it is thick; null when it winds through space. */
export function flatten({ pts, radius, closed }: Sweep): Solid | null {
  const same = (k: 'x' | 'y' | 'z') => pts.every((p) => Math.abs(p[k] - pts[0][k]) < 1e-4);
  const axis = same('z') ? 'z' : same('x') ? 'x' : same('y') ? 'y' : null;
  if (!axis) return null;
  const on = pts.map((p): P2 => (axis === 'z' ? [p.x, p.y] : axis === 'x' ? [p.z, p.y] : [p.x, p.z]));
  const at = new Matrix4().makeTranslation(axis === 'x' ? pts[0].x : 0, axis === 'y' ? pts[0].y : 0, axis === 'z' ? pts[0].z : 0);
  at.multiply(SWAP[axis]).multiply(new Matrix4().makeTranslation(0, 0, -radius));
  return { ...band(on, radius, closed), depth: radius * 2, at };
}

/** What to draw for a geometry: its solid or its winding line, where the geometry has since been moved to. */
export function shapeOf(g: BufferGeometry): { solid: Solid } | { sweep: Sweep } | null {
  if (g.userData[NO_SHAPE]) return null;
  g.computeBoundingBox();
  const here = g.boundingBox!.getCenter(new Vector3());
  const kept = g.userData.shape as Shape | undefined;
  if (kept?.sweep) {
    const was = new Box3().setFromPoints(kept.sweep.pts).getCenter(new Vector3());
    const by = here.sub(was);
    const sweep = { ...kept.sweep, pts: kept.sweep.pts.map((p) => p.clone().add(by)) };
    const solid = flatten(sweep);
    return solid && !sweep.colors ? { solid: { ...solid, over: !!g.userData.over } } : { sweep };
  }
  if (kept?.solid) {
    const { outer, depth } = kept.solid;
    const box = new Box3().setFromPoints(outer.map(([x, y]) => new Vector3(x, y, 0)));
    const was = box.getCenter(new Vector3()).setZ(depth / 2);
    return { solid: { ...kept.solid, at: new Matrix4().makeTranslation(here.sub(was)), over: !!g.userData.over, ...(g.userData.cut as Cut | undefined) } };
  }
  // A ball (an eye, a dot): a small cube.
  const size = g.boundingBox!.getSize(new Vector3());
  const h = size.x * 0.46;
  return { solid: { outer: [[-h, -h], [h, -h], [h, h], [-h, h]], holes: [], depth: h * 2, at: new Matrix4().makeTranslation(here.x, here.y, here.z - h) } };
}

/** The four rails of a sweep's square section at each of its points, going round; `sides`: which way each face looks. */
export function rails({ pts, radius, closed }: Sweep): { at: Vector3[]; out: Vector3[] }[] {
  const n = pts.length;
  const up = new Vector3(0, 0, 1);
  return pts.map((p, i) => {
    const a = closed ? pts[(i + n - 1) % n] : pts[Math.max(0, i - 1)];
    const b = closed ? pts[(i + 1) % n] : pts[Math.min(n - 1, i + 1)];
    const along = new Vector3().subVectors(b, a).normalize();
    const side = new Vector3().crossVectors(up, along);
    if (side.lengthSq() < 1e-6) side.set(1, 0, 0);
    side.normalize();
    const top = new Vector3().crossVectors(along, side);
    const at = [[1, -1], [1, 1], [-1, 1], [-1, -1]].map(([s, t]) => p.clone().addScaledVector(side, s * radius).addScaledVector(top, t * radius));
    return { at, out: [side.clone(), top.clone(), side.clone().negate(), top.clone().negate()] };
  });
}
