// The subscription's and the front page's 3D pieces, as shapes: one per benefit, a star for the
// subscription itself, the logos the front page links to. What they are made of is the look's
// (art.ts: chrome; lib/art: points of light, lit acrylic, crystal).
import {
  CatmullRomCurve3,
  Color,
  ExtrudeGeometry,
  Float32BufferAttribute,
  Group,
  Path,
  Shape,
  SphereGeometry,
  TubeGeometry,
  Vector3,
  type BufferGeometry,
  type Object3D,
} from 'three';
import { bowLoop, BOW_TURN, KNOT, type P3 } from '$lib/campaigns/gift-shape';
import { BARS, CENTER } from '$lib/home/logo';
import { asCut, asSolid, asSweep, cutRect, glowing, inset, NO_SHAPE, setCorners, tidy, wrapped, type P2 } from '$lib/art/shape';
import { OUTLINES, runs, soften, type Brand, type Step } from './brands';
import { asNeon, thin } from './chrome';
import { arcPoints, BEVEL_STEPS, circle, DEPTH, frame, line, polygon, polygonPoints, roundRect, run, starPoints, withHole, type Build, type Parts, type Pt } from './kit';
import { polished } from './polish';
import { SHOWCASE, type ShowcaseKind } from './showcase';

export type ArtKind = 'star' | 'emotes' | 'picture' | 'badge' | 'paint' | 'coin' | 'gift' | 'move' | 'import' | Brand | ShowcaseKind;

/** Parts that go along a way one after another, evenly spread, each once in `every` seconds. `pose` puts one at `u` (0 its start, 1 its end, where it can't be seen); the first stands at `from` in the resting pose. */
export type Flow = { items: readonly Object3D[]; every: number; from: number; pose: (item: Object3D, u: number, clear?: boolean) => void };
type Moving = Parts & { flow?: Flow };

/** A solid block, all its edges cut alike, its middle at the origin. `round`: the chrome's corners. */
function block(w: number, h: number, depth: number, { b = 0.04, round = 0.02, mouth }: { b?: number; round?: number; mouth?: P2[] } = {}): BufferGeometry {
  const outline = roundRect(new Shape(), w - b * 2, h - b * 2, round);
  // Right through: what is inside (walls of its own, seen from above) hides that it has no floor. A hair wider than them, so no two faces lie in one plane.
  if (mouth) withHole(outline, polygon(new Path(), inset(mouth, -b - 0.02)));
  const g = new ExtrudeGeometry(outline, { depth: depth - b * 2, bevelEnabled: true, bevelThickness: b, bevelSize: b, bevelSegments: BEVEL_STEPS });
  g.translate(0, 0, b - depth / 2);
  const pts = cutRect(w, h, depth);
  return asCut(asSolid(polished(g), setCorners(polygon(new Path(), pts), pts), [], depth), { ridges: true, mouth });
}

// --- The pieces ----------------------------------------------------------------------------------

function star(b: Build): Parts {
  b.root.add(b.ink(frame(polygon(new Shape(), starPoints(1.62, 0.72)), polygon(new Path(), starPoints(1.08, 0.48)), DEPTH + 0.1, 0.13, 24, 0.085)));
  b.root.add(b.neon(line(starPoints(0.62, 0.275), 0.07, true, 0, true)));
  // Two small frames drift around it, like the pieces around the hero's logo.
  const orbit = new Group();
  const small = frame(roundRect(new Shape(), 0.74, 0.74, 0.2), roundRect(new Path(), 0.46, 0.46, 0.1), 0.2, 0.06, 24, 0.02);
  const a = b.ink(small, 'silver');
  a.position.set(1.45, 1.28, -0.6);
  a.scale.setScalar(0.8); // small and near enough that the picture's edge never cuts it off
  a.rotation.set(0.25, 0.5, 0.3);
  const c = b.ink(small, 'silver');
  c.position.set(-1.9, -1.2, 0.5);
  c.rotation.set(-0.2, 0.3, -0.4);
  c.scale.setScalar(0.72);
  orbit.add(a, c);
  b.root.add(orbit);
  return { orbit, turn: [a, c] };
}

function emotes(b: Build): Parts {
  // A set: four slots, one holding an emote and one a plus (there is room for more).
  const slot = frame(roundRect(new Shape(), 1.22, 1.22, 0.32), roundRect(new Path(), 0.84, 0.84, 0.16), 0.36);
  const at = 0.69;
  for (const [x, y] of [[-at, at], [at, at], [-at, -at], [at, -at]] as const) {
    const m = b.ink(slot);
    m.position.set(x, y, 0);
    b.root.add(m);
  }
  const face = new Group();
  face.position.set(-at, at, 0);
  const eye = new SphereGeometry(0.06, 16, 12);
  const l = b.neon(eye);
  l.position.set(-0.15, 0.1, 0);
  const r = b.neon(eye);
  r.position.set(0.15, 0.1, 0);
  face.add(l, r, b.neon(line(arcPoints(0, 0.03, 0.21, 205, 335, 16), 0.042, false)));
  const plus = new Group();
  plus.position.set(at, -at, 0);
  plus.add(b.neon(line([[-0.19, 0], [0.19, 0]], 0.042, false)), b.neon(line([[0, -0.19], [0, 0.19]], 0.042, false)));
  b.root.add(face, plus);
  return {};
}

function picture(b: Build): Parts {
  // A profile picture's rounded square, and in it a person drawn in neon; a second line runs round
  // them, because the picture moves.
  b.root.add(b.ink(frame(roundRect(new Shape(), 2.5, 2.5, 0.66), roundRect(new Path(), 1.86, 1.86, 0.36), DEPTH)));
  b.root.add(b.neon(line(arcPoints(0, 0.3, 0.3, 0, 360, 28).slice(0, -1), 0.055, true)));
  b.root.add(b.neon(line(arcPoints(0, -0.86, 0.66, 28, 152, 20), 0.055, false)));
  const ring = b.neon(line(arcPoints(0, 0, 1.68, 40, 110, 20), 0.035, false));
  const ring2 = b.neon(line(arcPoints(0, 0, 1.68, 220, 290, 20), 0.035, false));
  const orbit = new Group();
  orbit.add(ring, ring2);
  orbit.position.z = -0.1;
  b.root.add(orbit);
  return { orbit };
}

function badge(b: Build): Parts {
  // A chat badge: a hexagon, and in it a neon chevron pair (a rank).
  b.root.add(b.ink(frame(polygon(new Shape(), polygonPoints(1.5, 6)), polygon(new Path(), polygonPoints(1.06, 6)), DEPTH)));
  const chevron = (y: number): Pt[] => [[-0.42, y - 0.2], [0, y + 0.2], [0.42, y - 0.2]];
  b.root.add(b.neon(line(chevron(0.26), 0.062, false, 0, true)));
  b.root.add(b.neon(line(chevron(-0.2), 0.062, false, 0, true)));
  return {};
}

function paint(b: Build): Parts {
  // A name plate with a stroke of paint running through it, from behind on the left to in front on
  // the right, in a paint's colours.
  b.root.add(b.ink(frame(roundRect(new Shape(), 2.9, 1.3, 0.65), roundRect(new Path(), 2.36, 0.76, 0.38), DEPTH)));
  const pts = Array.from({ length: 13 }, (_, i) => {
    const x = -1.8 + (i * 3.6) / 12;
    return new Vector3(x, Math.sin(x * 2.3) * 0.2, Math.sin((x / 1.8) * (Math.PI / 2)) * 0.62);
  });
  const g = new TubeGeometry(new CatmullRomCurve3(pts), 96, 0.085, 14, false);
  // Along its length: the accent, then violet, then pink.
  const stops = [new Color(getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#145aff'), new Color('#9b5cff'), new Color('#ff5cae')];
  const uv = g.getAttribute('uv');
  const colors: number[] = [];
  const c = new Color();
  for (let i = 0; i < uv.count; i++) {
    const u = uv.getX(i) * (stops.length - 1);
    const k = Math.min(stops.length - 2, Math.floor(u));
    c.copy(stops[k]).lerp(stops[k + 1], u - k);
    colors.push(c.r, c.g, c.b);
  }
  g.setAttribute('color', new Float32BufferAttribute(colors, 3));
  const course = thin(pts, 12);
  const hues = course.map((_, i) => {
    const u = (i / (course.length - 1)) * (stops.length - 1);
    const k = Math.min(stops.length - 2, Math.floor(u));
    return stops[k].clone().lerp(stops[k + 1], u - k);
  });
  b.root.add(b.neon(asSweep(asNeon(g, course, 0.085, hues), course, 0.085, false, hues), true));
  // Round ends, in the colour the stroke has there.
  const cap = new SphereGeometry(0.085, 14, 10);
  [pts[0], pts[pts.length - 1]].forEach((at, i) => {
    const end = cap.clone();
    end.userData[NO_SHAPE] = true; // the sharp looks end square
    const k = stops[i ? stops.length - 1 : 0];
    end.setAttribute('color', new Float32BufferAttribute(Array.from({ length: end.getAttribute('position').count }, () => [k.r, k.g, k.b]).flat(), 3));
    const m = b.neon(end, true);
    m.position.copy(at);
    b.root.add(m);
  });
  cap.dispose();
  return {};
}

function coin(b: Build): Parts {
  // The subscription's emblem: a coin's rim around a recessed face, and on the face the cyex mark in
  // low relief, drawn as the site's own mark draws it (components/Mark.svelte, logo.ts): three open,
  // square-cornered bars on the 32 grid, the middle one offset right and lit, with clear gaps
  // between them. The relief is shallow, so seen at an angle no side wall closes those gaps.
  b.root.add(b.ink(frame(circle(new Shape(), 1.66), circle(new Path(), 1.3, true), DEPTH + 0.14, 0.15, 96, 0.1)));
  const face = new ExtrudeGeometry(circle(new Shape(), 1.34), { depth: 0.08, bevelEnabled: false, curveSegments: 96 });
  face.translate(0, 0, -0.3);
  // The face is a matte ground, so the polished bars stand out on it as the mark's bars do on the page.
  b.root.add(b.matte(asSolid(polished(face), circle(new Shape(), 1.34), [], 0.08)));
  const s = 0.074; // grid units to scene units: the mark is 25 units wide, 1,85 here
  const wall = 1.4 * s; // the mark's outline at full size (Mark.svelte: 1,4 grid units)
  const rect = <T extends Path>(p: T, w: number, h: number) => polygon(p, [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]]);
  const relief = 0.09;
  for (const bar of BARS) {
    const w = bar.w * s;
    const h = bar.h * s;
    const g = asSolid(new ExtrudeGeometry(withHole(rect(new Shape(), w, h), rect(new Path(), w - wall * 2, h - wall * 2)), { depth: relief, bevelEnabled: false }), rect(new Path(), w, h), [rect(new Path(), w - wall * 2, h - wall * 2)], relief);
    // The lit bar's light on the face: the middle of its wall.
    const [mx, my] = [(w - wall) / 2, (h - wall) / 2];
    if (bar.lit) asNeon(g, [[-mx, -my], [mx, -my], [mx, my], [-mx, my], [-mx, -my]].map(([x, y]) => new Vector3(x, y, relief)), wall / 2);
    const m = bar.lit ? b.glass(g) : b.ink(g, 'marks');
    m.position.set((bar.x + bar.w / 2 - CENTER.x) * s, -(bar.y + bar.h / 2 - CENTER.y) * s, -0.22);
    b.root.add(m);
  }
  return {};
}

function gift(b: Build): Parts {
  // A gift box: a metal box and its lid, a neon ribbon wrapped round it both ways (so it reads as a
  // ribbon from every side the box turns to, not a stripe lit through one face), and a bow where
  // the ribbons cross on top.
  const body = b.ink(block(2.02, 1.62, 1.62, { b: 0.06, round: 0.1 }));
  body.position.y = -0.35;
  const lid = b.ink(block(2.26, 0.52, 1.84, { round: 0.08 }));
  lid.position.y = 0.66;
  b.root.add(body, lid);
  // Two ribbons, each one piece: up the box's side, out round the lid's overhang, over the top and
  // down again, following every cut edge. They cross on top, under the knot, a hair apart.
  for (const [size, lidSize, off, at] of [
    [2.02, 2.26, 0.03, ([x, y]: P2): P3 => [x, y, 0]],
    [1.62, 1.84, 0.036, ([z, y]: P2): P3 => [0, y, z]],
  ] as const) {
    const box = wrapped(size, 1.62, off).map(([x, y]): P2 => [x, y - 0.35]);
    const top = wrapped(lidSize, 0.52, off).map(([x, y]): P2 => [x, y + 0.66]);
    const [b0, b1, r0] = box;
    const [, u1, v0, v1, t1, t0, l0, l1] = top;
    // Where the box's side meets the lid's lower cut.
    const turn = u1[1] + r0[0] - u1[0];
    b.root.add(b.neon(run([b0, b1, r0, [r0[0], turn] as P2, v0, v1, t1, t0, l0, l1, [-r0[0], turn] as P2, box[7]].map(at), 0.05, true)));
  }
  const bow = new Group();
  bow.position.set(0, 0.97, 0);
  bow.rotation.y = BOW_TURN;
  for (const s of [1, -1]) bow.add(b.neon(run(bowLoop(s), 0.05, true)));
  const knot = b.neon(block(KNOT, KNOT, KNOT));
  knot.position.y = 0.05;
  knot.rotation.y = Math.PI / 4 - BOW_TURN;
  bow.add(knot);
  b.root.add(bow);
  return { orbit: bow as Group };
}

function move(b: Build): Parts {
  // Moving a subscription: a payment card, its chip and its number in metal, and two neon arrows
  // going round it. They clear the card's corners at every angle.
  b.root.add(b.ink(frame(roundRect(new Shape(), 2.36, 1.52, 0.2), roundRect(new Path(), 1.98, 1.14, 0.08), DEPTH)));
  const chip = b.ink(frame(roundRect(new Shape(), 0.42, 0.34, 0.06), roundRect(new Path(), 0.22, 0.14, 0.03), 0.14, 0.03, 12, 0.02));
  chip.position.set(-0.6, 0.2, 0.06);
  b.root.add(chip);
  for (const [from, to] of [[-0.78, -0.3], [-0.12, 0.36]] as const) b.root.add(b.ink(run([[from, -0.28, 0.06], [to, -0.28, 0.06]], 0.045)));
  const orbit = new Group();
  const R = 1.72;
  for (const start of [0, 180]) {
    const head = start + 28;
    orbit.add(b.neon(line(arcPoints(0, 0, R, start + 150, head, 40), 0.06, false)));
    // The head: two strokes back from the tip, along the way it goes (clockwise) and to the sides.
    const a = (head * Math.PI) / 180;
    const [nx, ny] = [Math.cos(a), Math.sin(a)];
    const at = (back: number, side: number): Pt => [nx * (R + side) - ny * back, ny * (R + side) + nx * back];
    orbit.add(b.neon(line([at(0.34, 0.3), at(-0.05, 0), at(0.34, -0.3)], 0.06, false, 0, true)));
  }
  b.root.add(orbit);
  return { orbit };
}

/** The import piece's box, and the way the emotes take into it (scene units). */
export const BOX = { w: 2.7, h: 1.34, d: 1.5, wall: 0.2, y: -1.02 } as const;
export const TILE = 1.06;
const WAY = new CatmullRomCurve3([[-5.3, 0.1], [-3.3, 0.72], [-1.8, 1.16], [-0.62, 1.28], [0, 0.82], [0, 0.2], [0, -0.5], [0, -1.34]].map(([x, y]) => new Vector3(x, y, 0)), false, 'centripetal');
const ease = (x: number) => {
  const k = Math.min(1, Math.max(0, x));
  return k * k * (3 - 2 * k);
};

/** An emote on its way: in from outside the picture, over the rim, upright, and down into the box until its walls hide all of it. It is never faded or shrunk: it starts and ends out of sight. `clear`: walls that can't hide it, so it goes on down, through the box's floor: only what is above the floor is left of it. */
export function flyIn(m: Object3D, u: number, clear = false) {
  m.position.copy(WAY.getPointAt(u));
  m.scale.y = 1;
  if (clear) {
    const floor = BOX.y - BOX.h / 2 + 0.04;
    const top = m.position.y + TILE / 2 - ease((u - 0.8) / 0.2) * 0.9;
    const left = Math.max(0.001, Math.min(1, (top - floor) / TILE));
    m.scale.y = left;
    m.position.y = top - (TILE * left) / 2;
  }
  const lean = 1 - ease((u - 0.2) / 0.4);
  m.rotation.set(-0.2 * lean, 0.5 * lean, 0.2 * lean);
}

function bring(b: Build): Moving {
  // Emotes coming to cyex.tv: an open box with a lit rim, the site's mark on its front with the
  // middle bar lit (logo.ts, as on the coin), and three emotes coming over one after another and
  // down into it. The box is one body: walls of their own would double every corner, and light
  // caught in thin ones flashes as they turn. Inside it, four plates are the hollow's walls.
  const { w, h, d, wall, y } = BOX;
  const [mx, mz] = [w / 2 - wall, d / 2 - wall];
  const body = b.ink(block(w, d, h, { mouth: [[-mx, -mz], [mx, -mz], [mx, mz], [-mx, mz]] }));
  body.rotation.x = -Math.PI / 2;
  body.position.y = y;
  b.root.add(body);
  const thick = 0.1;
  const long = block(w - wall, h - 0.1, thick);
  const short = block(d - wall, h - 0.1, thick);
  for (const s of [1, -1]) {
    const back = b.ink(long);
    back.position.set(0, y, s * (mz + thick / 2));
    const side = b.ink(short);
    side.position.set(s * (mx + thick / 2), y, 0);
    side.rotation.y = Math.PI / 2;
    b.root.add(back, side);
  }
  const top = y + h / 2 + 0.03;
  b.root.add(b.neon(run([[-mx, top, mz], [mx, top, mz], [mx, top, -mz], [-mx, top, -mz]], 0.05, true)));
  const u = 0.044; // grid units to scene units
  for (const bar of BARS) {
    const [bw, bh, t] = [bar.w * u, bar.h * u, 1.5 * u];
    const rect = <T extends Path>(p: T, x: number, v: number) => polygon(p, [[-x / 2, -v / 2], [x / 2, -v / 2], [x / 2, v / 2], [-x / 2, v / 2]]);
    const depth = 0.08;
    const g = asSolid(new ExtrudeGeometry(withHole(rect(new Shape(), bw, bh), rect(new Path(), bw - t * 2, bh - t * 2)), { depth, bevelEnabled: false }), rect(new Path(), bw, bh), [rect(new Path(), bw - t * 2, bh - t * 2)], depth);
    const [ex, my] = [(bw - t) / 2, (bh - t) / 2];
    if (bar.lit) asNeon(g, [[-ex, -my], [ex, -my], [ex, my], [-ex, my], [-ex, -my]].map(([x, v]) => new Vector3(x, v, depth)), t / 2);
    const m = bar.lit ? b.glass(glowing(g)) : b.ink(g, 'marks');
    m.position.set((bar.x + bar.w / 2 - CENTER.x) * u, y - (bar.y + bar.h / 2 - CENTER.y) * u, d / 2 + 0.01);
    b.root.add(m);
  }
  // Each emote has a face of its own: a smile, a wink, a surprise.
  const tile = block(TILE, TILE, 0.22);
  const Z = 0.17; // the face floats just in front of its tile
  const dot = new SphereGeometry(0.09, 18, 14);
  const eye = (x: number) => {
    const m = b.neon(dot);
    m.position.set(x, 0.15, Z);
    return m;
  };
  const stroke = (pts: readonly Pt[], r: number, closed = false) => b.neon(glowing(line(pts, r, closed, Z)));
  const smile = () => stroke(arcPoints(0, 0.05, 0.31, 205, 335, 20), 0.052);
  const faces = [
    () => [eye(-0.2), eye(0.2), smile()],
    () => [eye(-0.2), stroke([[0.11, 0.15], [0.3, 0.15]], 0.05), smile()],
    () => [eye(-0.2), eye(0.2), stroke(arcPoints(0, -0.15, 0.12, 0, 360, 16).slice(0, -1), 0.05, true)],
  ];
  const items = faces.map((face) => {
    const m = new Group();
    m.add(b.ink(tile, 'silver'), ...face());
    b.root.add(m);
    return m;
  });
  return { flow: { items, every: 18, from: 0.15, pose: flyIn } };
}

// --- Logos (the front page's links) ---

const GRID_UNIT = 0.128; // scene units per unit of the logos' 24 grid

function trace<T extends Path>(p: T, steps: readonly Step[]): T {
  for (const { to, at } of steps) {
    if (to === 'M') p.moveTo(at[0], at[1]);
    else if (to === 'L') p.lineTo(at[0], at[1]);
    else p.bezierCurveTo(at[0], at[1], at[2], at[3], at[4], at[5]);
  }
  return p;
}

/** A logo in polished metal, as deep as the other pieces; its openings stay open. `round` takes the points off its corners. */
function logo(b: Build, brand: Brand, bevel: number, round = 0): Step[][] {
  const [outline, ...openings] = runs(OUTLINES[brand], GRID_UNIT);
  const bends = brand === 'github' ? 36 : 20;
  const whole = trace(new Shape(), outline);
  const shape = round ? polygon(new Shape(), soften(whole.getPoints(bends).map(({ x, y }) => [x, y] as const), round, true)) : whole;
  shape.holes.push(...openings.map((o) => trace(new Path(), o)));
  // The rounding eats into the outline and never grows it, so narrow gaps stay open.
  const flat = new ExtrudeGeometry(shape, { depth: DEPTH, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelOffset: -bevel, bevelSegments: BEVEL_STEPS, curveSegments: bends });
  flat.translate(0, 0, -DEPTH / 2);
  b.root.add(b.ink(asSolid(polished(flat), whole, openings.map((o) => trace(new Path(), o)), DEPTH, 0, bends / 2)));
  return openings;
}

/** A lit plate filling an opening, just behind the metal's face so it shows from the side too. */
function lit(b: Build, opening: readonly Step[]): Object3D {
  const g = asSolid(new ExtrudeGeometry(trace(new Shape(), opening), { depth: 0.16, bevelEnabled: false, curveSegments: 16 }), trace(new Path(), opening), [], 0.16);
  g.translate(0, 0, 0.04);
  return b.glass(g);
}

function xBrand(b: Build): Parts {
  // The X, its wide stroke open as the logo draws it, and lit.
  const [stroke] = logo(b, 'x', 0.05);
  b.root.add(lit(b, stroke));
  return {};
}

function discord(b: Build): Parts {
  // Discord's face, its eyes open, and a neon line running round inside each of them, as round the
  // cat in GitHub's disc: thin, in from the metal's edge, the middle left empty.
  for (const eye of logo(b, 'discord', 0.05, 0.07)) {
    const edge = tidy(trace(new Path(), eye).getSpacedPoints(48).map(({ x, y }) => [x, y] as const));
    const ring = b.neon(line(inset(edge, 0.075), 0.03, true));
    ring.position.z = 0.1;
    b.root.add(ring);
  }
  return {};
}

function github(b: Build): Parts {
  // GitHub's disc with the cat cut out of it, and a neon line running round inside the cut.
  logo(b, 'github', 0.05, 0.07);
  const [outline] = runs(OUTLINES.github, GRID_UNIT);
  // The cat's head: the steps from the left of its neck, over the ears, to the right of it.
  const head = new Path();
  const [from, ...rest] = outline.slice(CAT[0], CAT[1]);
  head.moveTo(from.at[4], from.at[5]);
  trace(head, rest);
  // Its corners are eased first, so the line runs round the ears in even curves.
  const eased = polygon(new Path(), soften(head.getPoints(24).map(({ x, y }) => [x, y] as const), 0.16, false));
  eased.curves.pop(); // polygon closes it; the neck stays open
  const pts = eased.getSpacedPoints(160);
  // In from the metal's edge, square to it. In the ears' tips those lines cross; what lands nearer
  // the edge than the rest is left out, so the neon turns there in one clean corner.
  const IN = 0.13;
  const inner = pts.map((p, i): Pt => {
    const a = pts[Math.max(0, i - 1)];
    const z = pts[Math.min(pts.length - 1, i + 1)];
    const len = Math.hypot(z.x - a.x, z.y - a.y) || 1;
    return [p.x + ((z.y - a.y) / len) * IN, p.y - ((z.x - a.x) / len) * IN];
  }).filter(([x, y]) => pts.every((p) => Math.hypot(p.x - x, p.y - y) > IN * 0.97));
  const cat = b.neon(line(inner, 0.045, false));
  cat.position.z = 0.1;
  b.root.add(cat);
  return {};
}

/** Which steps of GitHub's outline draw the cat's head (the first gives the start). */
const CAT = [10, 21] as const;

export const PIECES: Record<ArtKind, (b: Build) => Moving> = { star, emotes, picture, badge, paint, coin, gift, x: xBrand, discord, github, ...SHOWCASE, move, import: bring };
/** How large each piece is drawn, so all of them fill their box alike. */
export const FIT: Record<ArtKind, number> = { star: 0.92, emotes: 1.14, picture: 1.04, badge: 1.2, paint: 1.16, coin: 1.02, gift: 0.96, x: 0.98, discord: 1.02, github: 1, extension: 1.1, deck: 1.06, api: 1.22, cosmetics: 1.2, personal: 1.08, modifiers: 1.26, move: 0.98, import: 0.92 };
