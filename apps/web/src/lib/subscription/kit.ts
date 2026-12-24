// The tools the 3D artwork is made with (art.ts, showcase.ts): outlines, open metal frames and neon
// rods. Shapes only: what they look like (metal, neon, light) is art.ts's.
import { CatmullRomCurve3, ExtrudeGeometry, SphereGeometry, TubeGeometry, Vector3, type BufferGeometry, type Group, type Object3D, type Path, type Shape } from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import { asSolid, asSweep, setCorners } from '$lib/art/shape';
import { asNeon, thin } from './chrome';
import { polished } from './polish';

/** Strips in a rounded edge. Few: it is shaded smooth, and strips thinner than a pixel break its line of light up. */
export const BEVEL_STEPS = 5;

/** How deep a piece's frame is. */
export const DEPTH = 0.5;

export type Build = {
  /** Metal parts: the black chrome (chrome.ts). */
  /** `marks`: flat marks on a matte ground. `silver`: small loose pieces, brighter on dark so they don't sink into it. */
  ink: (g: BufferGeometry, finish?: 'marks' | 'silver') => Object3D;
  /** A matte ground for relief (the coin's face): dark on dark, pale on light, as the mark's own ground. */
  matte: (g: BufferGeometry) => Object3D;
  /** A neon part: gives light, in the accent with a bright core (or its own colours when the geometry carries them). */
  neon: (g: BufferGeometry, own?: boolean) => Object3D;
  /** A flat lit face, in the accent all over (a core has nowhere to run on one). */
  glass: (g: BufferGeometry) => Object3D;
  root: Group;
};

/** What turns besides the whole piece, by name. */
export type Parts = { orbit?: Group; turn?: Object3D[]; /** Glides from side to side, this far each way. */ glide?: { mesh: Object3D; by: number } };

// --- Outlines (pure: tested) ---------------------------------------------------------------------

export type Pt = readonly [number, number];

/** A star's corners, the first one straight up: `points` tips at `outer`, the notches between at `inner`. */
export function starPoints(outer: number, inner: number, points = 5): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i < points * 2; i++) {
    const r = i % 2 ? inner : outer;
    const a = Math.PI / 2 + (i * Math.PI) / points;
    out.push([Math.cos(a) * r, Math.sin(a) * r]);
  }
  return out;
}

/** A regular polygon's corners, the first one straight up. */
export function polygonPoints(radius: number, sides: number): Pt[] {
  return Array.from({ length: sides }, (_, i) => {
    const a = Math.PI / 2 + (i * 2 * Math.PI) / sides;
    return [Math.cos(a) * radius, Math.sin(a) * radius] as const;
  });
}

/** Points along an arc of a circle, angles in degrees counted from the x axis. */
export function arcPoints(cx: number, cy: number, radius: number, from: number, to: number, n = 24): Pt[] {
  return Array.from({ length: n + 1 }, (_, i) => {
    const a = ((from + ((to - from) * i) / n) * Math.PI) / 180;
    return [cx + Math.cos(a) * radius, cy + Math.sin(a) * radius] as const;
  });
}

// --- Geometry ------------------------------------------------------------------------------------

export function polygon<T extends Path>(p: T, pts: readonly Pt[]): T {
  pts.forEach(([x, y], i) => (i ? p.lineTo(x, y) : p.moveTo(x, y)));
  p.closePath();
  return p;
}

/** How far along its handle a corner's curve pulls: between a circle's (0.55) and a point (1). */
const SOFT = 0.72;

/** A rounded rectangle whose corners ease into the sides, so a line of light runs round them without a kink. */
export function roundRect<T extends Path>(p: T, w: number, h: number, r: number): T {
  const x = w / 2;
  const y = h / 2;
  // An eased corner starts earlier than a circle's would, where there is room.
  const e = Math.min(r * 1.22, x, y);
  const k = e * SOFT;
  p.moveTo(-x + e, -y);
  p.lineTo(x - e, -y);
  p.bezierCurveTo(x - e + k, -y, x, -y + e - k, x, -y + e);
  p.lineTo(x, y - e);
  p.bezierCurveTo(x, y - e + k, x - e + k, y, x - e, y);
  p.lineTo(-x + e, y);
  p.bezierCurveTo(-x + e - k, y, -x, y - e + k, -x, y - e);
  p.lineTo(-x, -y + e);
  p.bezierCurveTo(-x, -y + e - k, -x + e - k, -y, -x + e, -y);
  return setCorners(p, [[-x, -y], [x, -y], [x, y], [-x, y]]);
}

/**
 * An open frame: the outline with its opening cut out, as deep as `depth`, its edges rounded. `grow`
 * is how far the metal reaches past the outline (into the opening too); a rounder edge than that is
 * taken out of the frame's face, so its size stays.
 */
export function frame(outline: Shape, opening: Path, depth: number, bevel = 0.12, bends = 24, grow = 0.07): BufferGeometry {
  outline.holes.push(opening);
  const g = new ExtrudeGeometry(outline, { depth: depth - (bevel - grow) * 2, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelOffset: grow - bevel, bevelSegments: BEVEL_STEPS, curveSegments: bends });
  g.translate(0, 0, (bevel - grow) - depth / 2);
  return asSolid(polished(g), outline, [opening], depth, grow, bends);
}

/** A tube along a curve, its open ends closed with a half ball each, as a bent glass tube ends. */
export function rod(curve: CatmullRomCurve3, segments: number, radius: number, closed: boolean): BufferGeometry {
  const tube = new TubeGeometry(curve, segments, radius, 16, closed);
  if (closed) return tube;
  const parts: BufferGeometry[] = [tube];
  for (const at of [0, 1]) {
    const p = curve.getPoint(at);
    parts.push(new SphereGeometry(radius, 14, 10).translate(p.x, p.y, p.z));
  }
  const whole = mergeGeometries(parts);
  parts.forEach((g) => g.dispose());
  return whole;
}

/** A neon line through the points (flat, at depth z), closed or open. */
export function line(pts: readonly Pt[], radius: number, closed: boolean, z = 0, sharp = false): BufferGeometry {
  const curve = new CatmullRomCurve3(
    pts.map(([x, y]) => new Vector3(x, y, z)),
    closed,
    'catmullrom',
    sharp ? 0.02 : 0.5,
  );
  return asSweep(asNeon(rod(curve, Math.max(48, pts.length * (sharp ? 14 : 6)), radius, closed), corners(curve.points, closed), radius), curve.points, radius, closed);
}

/** A straight neon run between points in space (for bands that wrap a solid, not lie in one plane). */
export function run(pts: readonly (readonly [number, number, number])[], radius: number, closed = false): BufferGeometry {
  const curve = new CatmullRomCurve3(pts.map(([x, y, z]) => new Vector3(x, y, z)), closed, 'catmullrom', 0.02);
  return asSweep(asNeon(rod(curve, Math.max(48, pts.length * 14), radius, closed), corners(curve.points, closed), radius), curve.points, radius, closed);
}

/** What the metal mirrors of a line: its own corners, or a dozen points along a long one. */
const corners = (pts: readonly Vector3[], closed: boolean) => thin(closed ? [...pts, pts[0]] : pts, 12);

export function circle<T extends Path>(p: T, r: number, clockwise = false): T {
  p.absarc(0, 0, r, 0, Math.PI * 2, clockwise);
  return p;
}

export function withHole(outline: Shape, hole: Path): Shape {
  outline.holes.push(hole);
  return outline;
}
