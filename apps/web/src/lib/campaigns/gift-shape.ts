// The gift box's lines and sparks, as pure functions: every look draws the same box.

export type GiftArt = { dispose(): void };

export type P3 = readonly [number, number, number];

/** A bow's two loops as one closed line over the lid: a figure eight whose loops rise at their ends. */
export function bowPoints(width: number, depth: number, rise: number, n = 48): P3[] {
  return Array.from({ length: n }, (_, i) => {
    const t = (i / n) * Math.PI * 2;
    const c = Math.cos(t);
    return [c * width, rise * c * c, Math.sin(t) * c * depth] as const;
  });
}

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

/** Where spark `i` of `n` is at time t (seconds): rising from the box's mouth, a cycle each 3.2 s, and how bright. */
export function spark(i: number, n: number, t: number): { x: number; y: number; z: number; light: number } {
  const k = (t / 3.2 + i / n) % 1;
  const a = (i / n) * Math.PI * 2 + 0.6;
  return { x: Math.cos(a) * 0.42 * (1 - k * 0.4), y: 0.2 + k * 1.9, z: Math.sin(a) * 0.42 * (1 - k * 0.4), light: Math.sin(k * Math.PI) };
}
