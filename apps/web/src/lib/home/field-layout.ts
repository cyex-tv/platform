// Where the pieces of the hero's backdrop go, whatever they are made of. Pure: tested.

export type Box = { left: number; top: number; right: number; bottom: number };

/** One piece: where it sits (x, y from -1 to 1 across the hero at its depth), how deep (z, 0 is
 * the logo's plane, negative is further), its size, and the turn it starts at. Which ones are lit
 * is chosen on screen (spread). */
export type Piece = { x: number; y: number; z: number; size: number; turn: [number, number, number] };

/** A small seeded random (mulberry32): the same field on every visit. */
function seeded(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const PIECES = 40;
/**
 * The field: PIECES spread evenly over the hero (a jittered grid, so no clumps and no holes), at
 * depths from just in front of the logo to far back, sizes from small to about twice that (spread
 * evenly on a log scale). Pieces that would land on the copy or the logo at the window's size are
 * hidden at run time (hiddenBy), and the lit ones are picked from the rest, spread apart (spread).
 */
export const FIELD: readonly Piece[] = (() => {
  const rand = seeded(20261129);
  const cols = 8;
  const rows = PIECES / cols;
  const out: Piece[] = [];
  for (let i = 0; i < PIECES; i++) {
    const c = i % cols;
    const r = Math.floor(i / cols);
    const x = -1 + ((c + 0.15 + rand() * 0.7) * 2) / cols;
    const y = -1 + ((r + 0.15 + rand() * 0.7) * 2) / rows;
    const z = 2 - rand() ** 1.4 * 64;
    const size = 0.14 * 2.4 ** rand();
    const turn: [number, number, number] = [rand() * 3 - 1.5, rand() * 3 - 1.5, rand() * 3 - 1.5];
    out.push({ x, y, z, size, turn });
  }
  return out;
})();

/**
 * Which of these points (on screen) to light: `k` of them, each as far as it can be from the ones
 * already picked (farthest-point sampling), starting from the first, so the lit pieces spread over
 * the whole hero whatever is hidden. Returns their indexes.
 */
export function spread(points: readonly { x: number; y: number }[], k: number): number[] {
  if (!points.length || k <= 0) return [];
  const picked = [0];
  const near = points.map((p) => Math.hypot(p.x - points[0].x, p.y - points[0].y));
  while (picked.length < Math.min(k, points.length)) {
    let best = -1;
    for (let i = 0; i < points.length; i++) if (!picked.includes(i) && (best < 0 || near[i] > near[best])) best = i;
    picked.push(best);
    for (let i = 0; i < points.length; i++) near[i] = Math.min(near[i], Math.hypot(points[i].x - points[best].x, points[i].y - points[best].y));
  }
  return picked;
}

/** How many of the near shown pieces are lit: about one in four, at least four. */
export const litCount = (shown: number) => Math.min(shown, Math.max(4, Math.round(shown / 4)));

/** Whether a piece drawn at (cx, cy) with this reach (px) would cover one of the boxes. */
export function hiddenBy(cx: number, cy: number, reach: number, boxes: readonly Box[]): boolean {
  return boxes.some((b) => cx + reach > b.left && cx - reach < b.right && cy + reach > b.top && cy - reach < b.bottom);
}
