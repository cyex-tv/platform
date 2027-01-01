// The gift box's lines, as pure functions: every look draws the same box.

export type GiftArt = { dispose(): void };

export type P3 = readonly [number, number, number];

/** One of a bow's two loops, leaning out from the knot with straight edges; `side` 1 or -1. Every gift on the site wears this bow, its knot a small block on its corner. */
export const bowLoop = (side: number): P3[] => [[side * 0.06, 0, 0], [side * 0.3, 0.42, 0], [side * 0.78, 0.36, 0], [side * 0.62, 0.02, 0]];
export const KNOT = 0.24;
/** How far the bow is turned towards the viewer. */
export const BOW_TURN = Math.PI / 5;

/**
 * A ribbon round a box's sides and under it, in the plane of one axis: up one side, across the
 * bottom, up the other, open at the top (under the lid). `w` is the half width it wraps, `h` the
 * height, `axis` which way it runs across the bottom.
 */
export function ribbonPoints(w: number, h: number, axis: 'x' | 'z'): P3[] {
  const at = (a: number, y: number): P3 => (axis === 'x' ? [a, y, 0] : [0, y, a]);
  return [at(-w, h), at(-w, 0), at(w, 0), at(w, h)];
}

/** A closed band round the lid, under it and over its top, in the plane of one axis. */
export function bandPoints(w: number, bottom: number, top: number, axis: 'x' | 'z'): P3[] {
  const at = (a: number, y: number): P3 => (axis === 'x' ? [a, y, 0] : [0, y, a]);
  return [at(-w, bottom), at(w, bottom), at(w, top), at(-w, top)];
}
