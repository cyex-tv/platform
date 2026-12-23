// The outlines of the logos the front page links to (simple-icons, CC0; the same marks as Icon.svelte),
// written with only M, L, C and Z in absolute numbers on the 24 grid, so art.ts can extrude them
// without an SVG parser. In each, the first run is the outline and the rest are its openings.
export type Brand = 'x' | 'discord' | 'github';

export const OUTLINES: Record<Brand, string> = {
  x: 'M18.901 1.153L22.581 1.153L14.541 10.343L24 22.846L16.594 22.846L10.794 15.262L4.156 22.846L0.474 22.846L9.074 13.016L0 1.154L7.594 1.154L12.837 8.086ZM17.61 20.644L19.649 20.644L6.486 3.24L4.298 3.24Z',
  // Its corners are single points here: the original rounds each with curves a hundredth of a unit
  // long, and rounding the metal's edges over those folds the face into itself.
  discord: 'M20.35 4.39C18.761 3.656 17.119 3.147 15.39 2.855C15.143 3.267 14.909 3.756 14.745 4.142C12.926 3.866 11.077 3.866 9.258 4.142C9.075 3.714 8.87 3.297 8.61 2.855C6.875 3.146 5.233 3.655 3.65 4.39C0.533 9.046 -0.32 13.58 0.11 18.09C1.942 19.456 3.968 20.481 6.175 21.15C6.669 20.486 7.081 19.821 7.45 19.05C6.745 18.769 6.119 18.47 5.48 18.06C5.638 17.95 5.764 17.82 5.935 17.68C9.89 19.488 14.142 19.488 18.065 17.68C18.223 17.803 18.349 17.92 18.52 18.06C17.871 18.473 17.244 18.771 16.55 19.05C16.916 19.82 17.328 20.484 17.825 21.15C20.023 20.482 22.053 19.457 23.89 18.09C24.399 12.882 23.061 8.385 20.35 4.39ZM8.02 15.33C6.837 15.33 5.863 14.245 5.863 12.911C5.863 11.578 6.819 10.492 8.02 10.492C9.23 10.492 10.196 11.588 10.177 12.912C10.177 14.245 9.221 15.33 8.02 15.33ZM15.995 15.33C14.812 15.33 13.838 14.245 13.838 12.911C13.838 11.578 14.793 10.492 15.995 10.492C17.205 10.492 18.171 11.588 18.152 12.912C18.152 14.245 17.206 15.33 15.995 15.33Z',
  github: 'M12 0.297C5.37 0.297 0 5.67 0 12.297C0 17.6 3.438 22.097 8.205 23.682C8.805 23.795 9.025 23.424 9.025 23.105C9.025 22.82 9.015 22.065 9.01 21.065C5.672 21.789 4.968 19.455 4.968 19.455C4.422 18.07 3.633 17.7 3.633 17.7C2.546 16.956 3.717 16.971 3.717 16.971C4.922 17.055 5.555 18.207 5.555 18.207C6.625 20.042 8.364 19.512 9.05 19.205C9.158 18.429 9.467 17.9 9.81 17.6C7.145 17.3 4.344 16.268 4.344 11.67C4.344 10.36 4.809 9.29 5.579 8.45C5.444 8.147 5.039 6.927 5.684 5.274C5.684 5.274 6.689 4.952 8.984 6.504C9.944 6.237 10.964 6.105 11.984 6.099C13.004 6.105 14.024 6.237 14.984 6.504C17.264 4.952 18.269 5.274 18.269 5.274C18.914 6.927 18.509 8.147 18.389 8.45C19.154 9.29 19.619 10.36 19.619 11.67C19.619 16.28 16.814 17.295 14.144 17.59C14.564 17.95 14.954 18.686 14.954 19.81C14.954 21.416 14.939 22.706 14.939 23.096C14.939 23.411 15.149 23.786 15.764 23.666C20.565 22.092 24 17.592 24 12.297C24 5.67 18.627 0.297 12 0.297Z',
};

export type Step = { to: 'M' | 'L' | 'C'; at: number[] };

/**
 * An outline as closed runs of steps, centred on the origin with y up (SVG's y runs down) and
 * `scale` scene units per grid unit.
 */
export function runs(path: string, scale: number): Step[][] {
  return path
    .split('Z')
    .filter(Boolean)
    .map((run) =>
      [...run.matchAll(/([MLC])([^MLC]*)/g)].map(([, to, nums]) => ({
        to: to as Step['to'],
        at: nums.trim().split(' ').map((n, i) => (Number(n) - 12) * (i % 2 ? -scale : scale)),
      })),
    );
}

export type Point = readonly [number, number];

/**
 * A line's sharp corners (a turn of 35° or more) taken off with a small curve, up to `reach` along
 * the line on each side and never more than 45% of the way to the next corner. The rest is kept.
 */
export function soften(line: readonly Point[], reach: number, closed: boolean): Point[] {
  const mix = (a: Point, b: Point, k: number): Point => [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
  const far = (a: Point, b: Point) => Math.hypot(b[0] - a[0], b[1] - a[1]);
  let pts = line.filter((p, i) => !i || far(p, line[i - 1]) > 1e-6);
  if (closed) {
    if (far(pts[0], pts[pts.length - 1]) < 1e-6) pts = pts.slice(0, -1);
    // Start in the middle of the longest side, so no corner sits on the seam.
    const at = pts.reduce((best, _, i) => (far(pts[i], pts[(i + 1) % pts.length]) > far(pts[best], pts[(best + 1) % pts.length]) ? i : best), 0);
    const start = mix(pts[at], pts[(at + 1) % pts.length], 0.5);
    pts = [start, ...pts.slice(at + 1), ...pts.slice(0, at + 1), start];
  }
  const along = [0];
  for (let i = 1; i < pts.length; i++) along.push(along[i - 1] + far(pts[i - 1], pts[i]));
  const end = along[along.length - 1];
  const point = (d: number): Point => {
    const i = Math.max(1, along.findIndex((a) => a >= d));
    return mix(pts[i - 1], pts[i], (d - along[i - 1]) / (along[i] - along[i - 1]));
  };
  const corners = pts.flatMap((p, i) => {
    if (!i || i === pts.length - 1) return [];
    const [a, b] = [pts[i - 1], pts[i + 1]];
    const turn = Math.atan2(p[1] - a[1], p[0] - a[0]) - Math.atan2(b[1] - p[1], b[0] - p[0]);
    return Math.cos(turn) < Math.cos((35 * Math.PI) / 180) ? [i] : [];
  });
  const cuts = corners.map((i, n) => {
    const before = along[i] - (n ? along[corners[n - 1]] : 0);
    const after = (n < corners.length - 1 ? along[corners[n + 1]] : end) - along[i];
    const r = Math.min(reach, before * 0.45, after * 0.45);
    return { i, from: along[i] - r, to: along[i] + r };
  });
  const out: Point[] = [];
  let next = 0;
  pts.forEach((p, i) => {
    while (next < cuts.length && cuts[next].to < along[i]) next++;
    const cut = cuts[next];
    if (!cut || along[i] < cut.from) return void out.push(p);
    if (cut.i !== i) return;
    const [a, b] = [point(cut.from), point(cut.to)];
    for (let k = 0; k <= 6; k++) out.push(mix(mix(a, p, k / 6), mix(p, b, k / 6), k / 6));
  });
  return closed ? out.slice(0, -1) : out;
}
