// The front page's six pictures, in the same metal and neon as the rest of the artwork: each a thing
// cyex.tv does, drawn as open frames on one 120 x 80 grid (as the flat drawings before them were),
// with exactly one lit part, a step in front of the metal.
import { Group, Path, Shape, SphereGeometry, Vector3, type BufferGeometry, type Object3D } from 'three';
import { asSweep, cornersOf, setCorners } from '$lib/art/shape';
import { DECK_PANES } from '$lib/home/showcase-geometry';
import { soften } from './brands';
import { shift } from './chrome';
import { arcPoints, frame, line, polygon, polygonPoints, roundRect, run, type Build, type Parts, type Pt } from './kit';

export type ShowcaseKind = 'extension' | 'deck' | 'api' | 'cosmetics' | 'personal' | 'modifiers';

const U = 0.036; // scene units per grid unit
const X = (x: number) => (x - 60) * U;
const Y = (y: number) => (40 - y) * U;

/** An open frame at a place on the grid, `wall` grid units thick. */
function box(x: number, y: number, w: number, h: number, wall: number, depth: number, round = 2): BufferGeometry {
  const b = wall * U * 0.36; // nearly round: a line of light runs along every edge
  const W = w * U - b * 2;
  const H = h * U - b * 2;
  // The face between the two rounded edges is thin; its corners share one centre.
  const corner = Math.max(0.02, round * U - b);
  const inner = Math.max(0.01, corner - (wall * U - b * 2));
  const g = frame(roundRect(new Shape(), W, H, corner), roundRect(new Path(), w * U - wall * U * 2 + b * 2, h * U - wall * U * 2 + b * 2, inner), depth, b, 12, b);
  return g.translate(X(x + w / 2), Y(y + h / 2), 0);
}

/** A solid bar (a line of text, a divider): a rounded metal rod. */
const bar = (from: Pt, to: Pt, r = 1.1): BufferGeometry => run([[X(from[0]), Y(from[1]), 0], [X(to[0]), Y(to[1]), 0]], r * U);

function add(b: Build, m: Object3D, z = 0): Object3D {
  m.position.z = z;
  b.root.add(m);
  return m;
}

/** A neon tube round a closed path, `r` grid units thick: evenly spaced points keep its bends even. */
function loop(path: Path, r: number): BufferGeometry {
  const pts = path.getSpacedPoints(120).slice(0, -1);
  const g = line(pts.map(({ x, y }) => [x, y] as const), r * U, true);
  const sharp = cornersOf(path);
  return sharp ? asSweep(g, sharp.map(([x, y]) => new Vector3(x, y, 0)), r * U, true) : g;
}

/** The lit frame: a tube, so its core shows from every side. Drawn within the same edges a box has. */
const tube = (x: number, y: number, w: number, h: number, r: number, round = 2.8): BufferGeometry =>
  shift(loop(roundRect(new Path(), (w - r * 2) * U, (h - r * 2) * U, round * U), r), X(x + w / 2), Y(y + h / 2));

/** The lit frame in its place, forward of the metal. */
function lit(b: Build, x: number, y: number, w: number, h: number, z: number, r = 1.6): Object3D {
  const m = add(b, b.neon(tube(x, y, w, h, r)), z);
  return m;
}

/** A sticker's face in a square: two eyes and a smile, as wide as the square is. */
function face(b: Build, x: number, y: number, w: number, h: number, z: number, part: (g: BufferGeometry) => Object3D) {
  const g = new Group();
  g.position.set(X(x + w / 2), Y(y + h / 2), z);
  const r = h * U * 0.055;
  for (const side of [-1, 1]) {
    const eye = part(new SphereGeometry(r * 1.25, 14, 10));
    eye.position.set(side * w * U * 0.15, h * U * 0.11, 0);
    g.add(eye);
  }
  g.add(part(line(arcPoints(0, 0, h * U * 0.21, 205, 335, 14).map(([px, py]) => [(px * w) / h, py] as const), r, false)));
  b.root.add(g);
}

function extension(b: Build): Parts {
  // A browser window; in its chat the logo's three bars, the middle one lit.
  add(b, b.ink(box(11, 7, 98, 66, 3.4, 0.4, 5)));
  add(b, b.ink(bar([14, 21], [106, 21], 1)));
  for (const x of [23, 30, 37]) {
    const dot = b.ink(new SphereGeometry(1.7 * U, 16, 12));
    dot.position.set(X(x), Y(14.5), 0.1);
    b.root.add(dot);
  }
  add(b, b.ink(box(25, 27, 42, 10, 2.2, 0.16)), 0.06);
  add(b, b.ink(box(25, 53, 42, 10, 2.2, 0.16)), 0.06);
  lit(b, 39, 40, 52, 10, 0.12, 1.5);
  return {};
}

function deck(b: Build): Parts {
  // The app: a channel list beside four equal panes, the one playing lit.
  add(b, b.ink(box(7, 5, 104, 70, 3.4, 0.4, 5)));
  add(b, b.ink(bar([32, 9], [32, 71], 1)));
  for (const y of [18, 26, 34]) add(b, b.ink(bar([18, y], [26.5, y], 1.2)), 0.08);
  for (const p of DECK_PANES) {
    if (p.lit) lit(b, p.x, p.y, p.w, p.h, 0.12, 1.7);
    else add(b, b.ink(box(p.x, p.y, p.w, p.h, 2.2, 0.16)), 0.06);
  }
  return {};
}

/** The API picture's rails (their middles), and the lit frame between them, on the grid. */
export const RAILS = [28.5, 51.5] as const;
export const CARRIAGE = { x: 49, y: 32, w: 22, h: 16, by: 0.3 } as const;

function api(b: Build): Parts {
  // Two ends of a request joined by two rails, and between the rails the lit frame going back and
  // forth: it never touches or crosses what it runs along.
  for (const x of [5, 81]) {
    add(b, b.ink(box(x, 20, 34, 40, 3.2, 0.4, 4)));
    for (const [y, w] of [[32, 16], [40, 11], [48, 14]]) add(b, b.ink(bar([x + 10, y], [x + 10 + w, y], 1.2)), 0.08);
  }
  for (const y of RAILS) add(b, b.ink(bar([39, y], [81, y], 1)));
  const travel = new Group();
  travel.add(b.neon(tube(CARRIAGE.x, CARRIAGE.y, CARRIAGE.w, CARRIAGE.h, 1.9)));
  b.root.add(travel);
  return { glide: { mesh: travel, by: CARRIAGE.by } };
}

function cosmetics(b: Build): Parts {
  // Two name plates: the front one with a lit badge, another behind it.
  add(b, b.ink(box(24, 44, 88, 26, 3, 0.26, 6)), -0.42);
  add(b, b.ink(bar([52, 57], [92, 57], 1.6)), -0.42);
  add(b, b.ink(box(34, 51, 12, 12, 2.2, 0.16)), -0.42);
  add(b, b.ink(box(8, 11, 94, 30, 3.2, 0.36, 7)), 0.22);
  add(b, b.ink(bar([46, 26], [88, 26], 2)), 0.22);
  const hexagon = setCorners(polygon(new Path(), soften(polygonPoints(8.4 * U, 6), 2 * U, true)), polygonPoints(8.4 * U, 6));
  add(b, b.neon(shift(loop(hexagon, 1.4), X(29), Y(26))), 0.24);
  add(b, b.neon(new SphereGeometry(2 * U, 18, 14).translate(X(29), Y(26), 0)), 0.24);
  return {};
}

function personal(b: Build): Parts {
  // Three chats, one in front of the other; the emote you carry into each is lit in the front one.
  add(b, b.ink(box(36, 3, 78, 46, 3, 0.18, 4)), -0.7);
  add(b, b.ink(box(22, 15, 78, 46, 3, 0.18, 4)), -0.2);
  add(b, b.ink(box(8, 27, 78, 46, 3.2, 0.24, 4)), 0.34);
  add(b, b.ink(bar([18, 43], [42, 43], 1.6)), 0.34);
  add(b, b.ink(bar([18, 61], [58, 61], 1.6)), 0.34);
  lit(b, 50, 33, 22, 22, 0.5, 1.6);
  face(b, 50, 33, 22, 22, 0.5, b.neon);
  return {};
}

function modifiers(b: Build): Parts {
  // An emote, a plus, and the same emote made wide and lit: Name+w.
  add(b, b.ink(box(2, 25, 30, 30, 3, 0.36, 6)));
  face(b, 2, 25, 30, 30, 0.05, b.ink);
  add(b, b.ink(bar([39, 40], [51, 40], 1.6)));
  add(b, b.ink(bar([45, 34], [45, 46], 1.6)));
  lit(b, 58, 25, 60, 30, 0.12, 2.1);
  face(b, 58, 25, 60, 30, 0.12, b.neon);
  return {};
}

export const SHOWCASE: Record<ShowcaseKind, (b: Build) => Parts> = { extension, deck, api, cosmetics, personal, modifiers };
