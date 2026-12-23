// The subscription's 3D artwork: one piece per benefit and a star for the subscription itself, in
// polished metal (gunmetal on dark, black chrome on light, mirroring a dark studio ringed with strip
// lights). Each piece is an open frame around a neon line in the accent, which lights the frame's inner faces (no
// haze behind it: a flat glow card cut through the metal as the piece turned). Seen from above
// and to the side so tops and sides show; it sways and floats slowly, and
// stands still under reduced motion. It never follows the pointer.
//
// Every piece on a page shares one WebGL context: each is drawn into a corner of one hidden canvas
// and copied to its own 2D canvas, so five pieces cost one context, one studio room and one loop.
// Pieces off screen aren't drawn, and the loop stops when none moves. Loaded on its own (dynamic
// import from SubArt, capable devices only), so three.js stays out of the page's first bundle.
import {
  AgXToneMapping,
  AmbientLight,
  BackSide,
  BoxGeometry,
  CatmullRomCurve3,
  Color,
  DirectionalLight,
  DoubleSide,
  ExtrudeGeometry,
  Float32BufferAttribute,
  Group,
  Mesh,
  MeshBasicMaterial,
  MeshPhysicalMaterial,
  Path,
  PerspectiveCamera,
  PlaneGeometry,
  PMREMGenerator,
  PointLight,
  Scene,
  Shape,
  SphereGeometry,
  SRGBColorSpace,
  TubeGeometry,
  Vector2,
  Vector3,
  WebGLRenderer,
  type BufferGeometry,
  type Material,
  type Texture,
} from 'three';
import { BARS, CENTER } from '$lib/home/logo';
import { OUTLINES, runs, soften, type Brand, type Step } from './brands';
import { polished } from './polish';

export type ArtKind = 'star' | 'emotes' | 'picture' | 'badge' | 'paint' | 'coin' | 'gift' | Brand;
export type Art = {
  dispose(): void;
  /** How brightly the neon burns: 1 at rest, more when something is ready, less when it can't be used. */
  level(n: number): void;
  /** A success: one quick turn and a flash of light that fades (only the light under reduced motion). */
  burst(): void;
};
type Options = { still?: boolean; onReady?: () => void; onFail?: () => void };

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const isLight = () => document.documentElement.dataset.theme === 'light';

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

function polygon<T extends Path>(p: T, pts: readonly Pt[]): T {
  pts.forEach(([x, y], i) => (i ? p.lineTo(x, y) : p.moveTo(x, y)));
  p.closePath();
  return p;
}

function roundRect<T extends Path>(p: T, w: number, h: number, r: number): T {
  const x = -w / 2;
  const y = -h / 2;
  p.moveTo(x + r, y);
  p.lineTo(x + w - r, y);
  p.quadraticCurveTo(x + w, y, x + w, y + r);
  p.lineTo(x + w, y + h - r);
  p.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  p.lineTo(x + r, y + h);
  p.quadraticCurveTo(x, y + h, x, y + h - r);
  p.lineTo(x, y + r);
  p.quadraticCurveTo(x, y, x + r, y);
  return p;
}

/** An open frame: the outline with its opening cut out, as deep as `depth`, its edges rounded. */
function frame(outline: Shape, opening: Path, depth: number, bevel = 0.07, bends = 20): BufferGeometry {
  outline.holes.push(opening);
  const g = new ExtrudeGeometry(outline, { depth, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 8, curveSegments: bends });
  g.translate(0, 0, -depth / 2);
  return polished(g);
}

/** A neon line through the points (flat, at depth z), closed or open. */
function line(pts: readonly Pt[], radius: number, closed: boolean, z = 0, sharp = false): TubeGeometry {
  const curve = new CatmullRomCurve3(
    pts.map(([x, y]) => new Vector3(x, y, z)),
    closed,
    'catmullrom',
    sharp ? 0.02 : 0.5,
  );
  return new TubeGeometry(curve, Math.max(48, pts.length * (sharp ? 14 : 6)), radius, 12, closed);
}

/** A straight neon run between points in space (for bands that wrap a solid, not lie in one plane). */
function run(pts: readonly (readonly [number, number, number])[], radius: number, closed = false): TubeGeometry {
  const curve = new CatmullRomCurve3(pts.map(([x, y, z]) => new Vector3(x, y, z)), closed, 'catmullrom', 0.02);
  return new TubeGeometry(curve, Math.max(48, pts.length * 14), radius, 12, closed);
}

/**
 * What the metal reflects: a dark photo studio with a few soft boxes (2026/12/05). A bright room
 * makes metal an even grey; it reads as metal when most of what it mirrors is dark and the lights
 * are few, large and bright. Returns the scene and the way to free it.
 */
function studio(): { scene: Scene; dispose: () => void } {
  const scene = new Scene();
  const made: (BufferGeometry | Material)[] = [];
  const add = (g: BufferGeometry, light: number, at: [number, number, number], tint = 0xffffff) => {
    const m = new MeshBasicMaterial({ color: new Color(tint).multiplyScalar(light), side: DoubleSide });
    const mesh = new Mesh(g, m);
    mesh.position.set(...at);
    mesh.lookAt(0, 0, 0);
    made.push(g, m);
    scene.add(mesh);
  };
  const walls = new BoxGeometry(40, 40, 40);
  const dark = new MeshBasicMaterial({ color: 0x3b3f4a, side: BackSide });
  made.push(walls, dark);
  scene.add(new Mesh(walls, dark));
  add(new PlaneGeometry(14, 5), 9, [0, 12, 3], 0xfff4e8); // the key, overhead
  // Tall strips all the way round, unevenly bright: a flat face mirrors only a small patch of the
  // room, so there has to be an edge of light in every patch for it to read as polished, and the
  // edges sweep across the faces as the piece sways.
  const STRIPS = [6, 1.2, 3.2, 0.7, 5, 1.6, 2.6, 0.9, 4.2, 1.1, 3.6, 0.8];
  STRIPS.forEach((light, i) => {
    const a = ((i * 30 + 12) * Math.PI) / 180;
    add(new PlaneGeometry(i % 2 ? 3.4 : 2, 15), light, [Math.sin(a) * 14, i % 3 ? 1 : 3, Math.cos(a) * 14], i % 4 === 2 ? 0xe6eeff : 0xffffff);
  });
  add(new PlaneGeometry(24, 24), 0.12, [0, -12, 0]); // the floor's bounce
  return { scene, dispose: () => made.forEach((x) => x.dispose()) };
}

// --- The shared context ----------------------------------------------------------------------------

type View = {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
  scene: Scene;
  camera: PerspectiveCamera;
  root: Group;
  /** Moves the piece to its pose at time t (seconds). */
  pose: (t: number) => void;
  /** Colours and light for the theme in use. */
  paint: () => void;
  still: boolean;
  seen: boolean;
  dirty: boolean;
  ready: boolean;
  onReady?: () => void;
  onFail?: () => void;
  geos: BufferGeometry[];
  mats: Material[];
  stop: () => void;
};

type Shared = { renderer: WebGLRenderer; env: Texture; views: Set<View>; raf: number; size: Vector2; theme: MutationObserver };
let shared: Shared | null = null;

function open(): Shared {
  if (shared) return shared;
  const canvas = document.createElement('canvas');
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  renderer.setPixelRatio(1); // the views size their own pixels
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.toneMapping = AgXToneMapping;
  renderer.setClearColor(0x000000, 0);
  renderer.setScissorTest(true);
  const pmrem = new PMREMGenerator(renderer);
  const room = studio();
  const env = pmrem.fromScene(room.scene, 0.01).texture;
  room.dispose();
  pmrem.dispose();
  // The theme changed: every piece takes its new colours and is drawn again.
  const theme = new MutationObserver(() => {
    for (const v of s.views) {
      v.paint();
      v.dirty = true;
    }
    kick();
  });
  theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-platform', 'class', 'style'] });
  const s: Shared = { renderer, env, views: new Set(), raf: 0, size: new Vector2(), theme };
  canvas.addEventListener('webglcontextlost', () => {
    for (const v of [...s.views]) v.onFail?.();
  });
  document.addEventListener('visibilitychange', kick);
  shared = s;
  return s;
}

function close() {
  const s = shared;
  if (!s || s.views.size) return;
  cancelAnimationFrame(s.raf);
  document.removeEventListener('visibilitychange', kick);
  s.theme.disconnect();
  s.env.dispose();
  s.renderer.dispose();
  s.renderer.forceContextLoss();
  shared = null;
}

function kick() {
  if (shared && !shared.raf && !document.hidden) shared.raf = requestAnimationFrame(loop);
}

function loop(now: number) {
  const s = shared;
  if (!s) return;
  s.raf = 0;
  let moving = false;
  for (const v of s.views) {
    if (!v.seen || (v.still && !v.dirty)) continue;
    draw(s, v, now / 1000);
    if (!v.still) moving = true;
  }
  if (moving) kick();
}

function draw(s: Shared, v: View, t: number) {
  const dpr = Math.min(devicePixelRatio || 1, 2);
  const w = Math.round(v.canvas.clientWidth * dpr);
  const h = Math.round(v.canvas.clientHeight * dpr);
  if (!w || !h) return;
  if (v.canvas.width !== w || v.canvas.height !== h) {
    v.canvas.width = w;
    v.canvas.height = h;
  }
  const r = s.renderer;
  r.getSize(s.size);
  if (s.size.x < w || s.size.y < h) r.setSize(Math.max(s.size.x, w), Math.max(s.size.y, h), false);
  r.setViewport(0, 0, w, h);
  r.setScissor(0, 0, w, h);
  v.camera.aspect = w / h;
  // A piece fills the shorter side: on a wide canvas the lens keeps its height, on a tall one its width.
  v.camera.fov = w >= h ? FOV : (2 * Math.atan(Math.tan((FOV * Math.PI) / 360) * (h / w)) * 180) / Math.PI;
  v.camera.updateProjectionMatrix();
  v.pose(v.still ? 0 : t);
  r.render(v.scene, v.camera);
  // The view sits in the hidden canvas's bottom left corner (WebGL counts from the bottom).
  v.ctx.clearRect(0, 0, w, h);
  v.ctx.drawImage(r.domElement, 0, r.domElement.height - h, w, h, 0, 0, w, h);
  v.dirty = false;
  if (!v.ready) {
    v.ready = true;
    v.onReady?.();
  }
}

// --- The pieces ----------------------------------------------------------------------------------

const FOV = 26;
const CAM_Z = 9.2;
const DEPTH = 0.5;

type Build = {
  /** Polymer parts, drawn with the ink material. */
  ink: (g: BufferGeometry) => Mesh;
  /** A matte ground for relief (the coin's face): dark on dark, pale on light, as the mark's own ground. */
  matte: (g: BufferGeometry) => Mesh;
  /** A neon part: gives light, in the accent (or its own colours when the geometry carries them). */
  neon: (g: BufferGeometry, own?: boolean) => Mesh;
  /** The neon's light on the polymer around it. */
  lamp: (x: number, y: number, z: number, size?: number) => void;
  root: Group;
};

/** What turns besides the whole piece, by name. */
type Parts = { orbit?: Group; turn?: Mesh[] };

function star(b: Build): Parts {
  b.root.add(b.ink(frame(polygon(new Shape(), starPoints(1.62, 0.72)), polygon(new Path(), starPoints(1.08, 0.48)), DEPTH + 0.1, 0.085)));
  b.root.add(b.neon(line(starPoints(0.62, 0.275), 0.07, true, 0, true)));
  b.lamp(0, 0, 0.1, 4.6);
  // Two small frames drift around it, like the pieces around the hero's logo.
  const orbit = new Group();
  const small = frame(roundRect(new Shape(), 0.74, 0.74, 0.2), roundRect(new Path(), 0.46, 0.46, 0.1), 0.2, 0.02);
  const a = b.ink(small);
  a.position.set(1.9, 1.2, -0.6);
  a.rotation.set(0.25, 0.5, 0.3);
  const c = b.ink(small);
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
  b.lamp(-at, at, 0.05, 2.4);
  b.lamp(at, -at, 0.05, 2.4);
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
  b.lamp(0, -0.1, 0.1, 4);
  return { orbit };
}

function badge(b: Build): Parts {
  // A chat badge: a hexagon, and in it a neon chevron pair (a rank).
  b.root.add(b.ink(frame(polygon(new Shape(), polygonPoints(1.5, 6)), polygon(new Path(), polygonPoints(1.06, 6)), DEPTH)));
  const chevron = (y: number): Pt[] => [[-0.42, y - 0.2], [0, y + 0.2], [0.42, y - 0.2]];
  b.root.add(b.neon(line(chevron(0.26), 0.062, false, 0, true)));
  b.root.add(b.neon(line(chevron(-0.2), 0.062, false, 0, true)));
  b.lamp(0, 0, 0.1, 3.8);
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
  const stops = [new Color(css('--accent') || '#145aff'), new Color('#9b5cff'), new Color('#ff5cae')];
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
  b.root.add(b.neon(g, true));
  // Round ends, in the colour the stroke has there.
  const cap = new SphereGeometry(0.085, 14, 10);
  [pts[0], pts[pts.length - 1]].forEach((at, i) => {
    const end = cap.clone();
    const k = stops[i ? stops.length - 1 : 0];
    end.setAttribute('color', new Float32BufferAttribute(Array.from({ length: end.getAttribute('position').count }, () => [k.r, k.g, k.b]).flat(), 3));
    const m = b.neon(end, true);
    m.position.copy(at);
    b.root.add(m);
  });
  cap.dispose();
  b.lamp(0, 0, 0.2, 4);
  return {};
}

function circle<T extends Path>(p: T, r: number, clockwise = false): T {
  p.absarc(0, 0, r, 0, Math.PI * 2, clockwise);
  return p;
}

function coin(b: Build): Parts {
  // The subscription's emblem: a coin's rim around a recessed face, and on the face the cyex mark in
  // low relief, drawn as the site's own mark draws it (components/Mark.svelte, logo.ts): three open,
  // square-cornered bars on the 32 grid, the middle one offset right and lit, with clear gaps
  // between them. The relief is shallow, so seen at an angle no side wall closes those gaps.
  b.root.add(b.ink(frame(circle(new Shape(), 1.66), circle(new Path(), 1.3, true), DEPTH + 0.14, 0.1, 96)));
  const face = new ExtrudeGeometry(circle(new Shape(), 1.34), { depth: 0.08, bevelEnabled: false, curveSegments: 96 });
  face.translate(0, 0, -0.3);
  // The face is a matte ground, so the polished bars stand out on it as the mark's bars do on the page.
  b.root.add(b.matte(face));
  const s = 0.074; // grid units to scene units: the mark is 25 units wide, 1,85 here
  const wall = 1.4 * s; // the mark's outline at full size (Mark.svelte: 1,4 grid units)
  const rect = <T extends Path>(p: T, w: number, h: number) => polygon(p, [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]]);
  const relief = 0.09;
  for (const bar of BARS) {
    const w = bar.w * s;
    const h = bar.h * s;
    const g = new ExtrudeGeometry(withHole(rect(new Shape(), w, h), rect(new Path(), w - wall * 2, h - wall * 2)), { depth: relief, bevelEnabled: false });
    const m = bar.lit ? b.neon(g) : b.ink(g);
    m.position.set((bar.x + bar.w / 2 - CENTER.x) * s, -(bar.y + bar.h / 2 - CENTER.y) * s, -0.22);
    b.root.add(m);
    if (bar.lit) b.lamp(m.position.x, m.position.y, -0.1, 2.6);
  }
  return {};
}

function withHole(outline: Shape, hole: Path): Shape {
  outline.holes.push(hole);
  return outline;
}

function gift(b: Build): Parts {
  // A gift box: a metal box and its lid, a neon ribbon wrapped round it both ways (so it reads as a
  // ribbon from every side the box turns to, not a stripe lit through one face), a band round the
  // lid, and a bow where the ribbons cross on top.
  const body = new ExtrudeGeometry(roundRect(new Shape(), 1.9, 1.5, 0.1), { depth: 1.5, bevelEnabled: true, bevelThickness: 0.06, bevelSize: 0.06, bevelSegments: 6 });
  body.translate(0, -0.35, -0.75);
  const lid = new ExtrudeGeometry(roundRect(new Shape(), 2.16, 0.42, 0.08), { depth: 1.74, bevelEnabled: true, bevelThickness: 0.05, bevelSize: 0.05, bevelSegments: 6 });
  lid.translate(0, 0.66, -0.87);
  b.root.add(b.ink(polished(body)), b.ink(polished(lid)));
  // The box's faces sit at x ±1.01 and z ±0.81, the lid's at x ±1.13, z ±0.92 and y 0.92 on top.
  for (const s of [1, -1]) {
    b.root.add(b.neon(run([[0, -1.14, s * 0.84], [0, 0.4, s * 0.84]], 0.05))); // front and back
    b.root.add(b.neon(run([[0, 0.48, s * 0.95], [0, 0.9, s * 0.95]], 0.05)));
    b.root.add(b.neon(run([[s * 1.04, -1.14, 0], [s * 1.04, 0.4, 0]], 0.05))); // the sides
    b.root.add(b.neon(run([[s * 1.16, 0.48, 0], [s * 1.16, 0.9, 0]], 0.05)));
  }
  b.root.add(b.neon(run([[0, 0.95, -0.95], [0, 0.95, 0.95]], 0.05)), b.neon(run([[-1.16, 0.95, 0], [1.16, 0.95, 0]], 0.05)));
  b.root.add(b.neon(run([[-1.16, 0.66, 0.95], [1.16, 0.66, 0.95], [1.16, 0.66, -0.95], [-1.16, 0.66, -0.95]], 0.045, true)));
  const bow = new Group();
  bow.position.set(0, 0.98, 0);
  // Two loops leaning out from a knot, each a teardrop: wide at the far end, pinched at the knot.
  const loop = (side: number): Pt[] =>
    Array.from({ length: 25 }, (_, i) => {
      const a = (i / 24) * Math.PI * 2;
      const r = 0.36 * Math.sin(a / 2);
      return [side * r * (1 + Math.cos(a - Math.PI)) * 0.9, 0.05 + r * Math.sin(a) * 0.55 + r * 0.35] as const;
    });
  bow.add(b.neon(line(loop(1), 0.05, true)), b.neon(line(loop(-1), 0.05, true)));
  b.root.add(bow);
  b.lamp(0, 0.6, 0.9, 3.6);
  return { orbit: bow as Group };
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
  const flat = new ExtrudeGeometry(shape, { depth: DEPTH, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelOffset: -bevel, bevelSegments: 8, curveSegments: bends });
  flat.translate(0, 0, -DEPTH / 2);
  b.root.add(b.ink(polished(flat)));
  return openings;
}

/** A lit plate filling an opening, just behind the metal's face so it shows from the side too. */
function lit(b: Build, opening: readonly Step[]): Mesh {
  const g = new ExtrudeGeometry(trace(new Shape(), opening), { depth: 0.16, bevelEnabled: false, curveSegments: 16 });
  g.translate(0, 0, 0.04);
  return b.neon(g);
}

function xBrand(b: Build): Parts {
  // The X, its wide stroke open as the logo draws it, and lit.
  const [stroke] = logo(b, 'x', 0.05);
  b.root.add(lit(b, stroke));
  // The lamps sit deep inside, so they light the opening's walls and leave no glare on the face.
  b.lamp(0, 0, -0.35);
  return {};
}

function discord(b: Build): Parts {
  // Discord's face with lit eyes.
  for (const eye of logo(b, 'discord', 0.05, 0.07)) b.root.add(lit(b, eye));
  b.lamp(-0.51, -0.12, -0.35);
  b.lamp(0.51, -0.12, -0.35);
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
  const inset = pts.map((p, i): Pt => {
    const a = pts[Math.max(0, i - 1)];
    const z = pts[Math.min(pts.length - 1, i + 1)];
    const len = Math.hypot(z.x - a.x, z.y - a.y) || 1;
    return [p.x + ((z.y - a.y) / len) * IN, p.y - ((z.x - a.x) / len) * IN];
  }).filter(([x, y]) => pts.every((p) => Math.hypot(p.x - x, p.y - y) > IN * 0.97));
  const cat = b.neon(line(inset, 0.045, false));
  const cap = new SphereGeometry(0.045, 14, 10);
  for (const [x, y] of [inset[0], inset[inset.length - 1]]) {
    const end = b.neon(cap);
    end.position.set(x, y, 0);
    cat.add(end);
  }
  cat.position.z = 0.1;
  b.root.add(cat);
  b.lamp(0, -0.1, -0.25);
  return {};
}

/** Which steps of GitHub's outline draw the cat's head (the first gives the start). */
const CAT = [10, 21] as const;

const PIECES: Record<ArtKind, (b: Build) => Parts> = { star, emotes, picture, badge, paint, coin, gift, x: xBrand, discord, github };
/** How large each piece is drawn, so all of them fill their box alike. */
const FIT: Record<ArtKind, number> = { star: 0.92, emotes: 1.14, picture: 1.04, badge: 1.2, paint: 1.16, coin: 1.02, gift: 0.96, x: 0.98, discord: 1.02, github: 1 };

const BURST = 1.1; // seconds a success takes
const easeOut = (x: number) => 1 - Math.pow(1 - Math.min(1, Math.max(0, x)), 3);

export function mountArt(canvas: HTMLCanvasElement, kind: ArtKind, { still = false, onReady, onFail }: Options = {}): Art {
  const ctx = canvas.getContext('2d');
  if (!ctx) {
    onFail?.();
    return { dispose() {}, level() {}, burst() {} };
  }
  const s = open();
  // A logo starts in its still image's pose and moves on from there, so one fades into the other.
  const fromStill = kind in OUTLINES;
  let started = 0;
  const phase = Math.random() * 120;
  const pace = 0.85 + Math.random() * 0.3;
  const scene = new Scene();
  scene.environment = s.env;
  const camera = new PerspectiveCamera(FOV, 1, 1, 40);
  camera.position.set(0, 0, CAM_Z);

  const geos: BufferGeometry[] = [];
  const mats: Material[] = [];
  const own = <T extends Material>(m: T) => (mats.push(m), m);
  const keep = <T extends BufferGeometry>(g: T) => (geos.includes(g) || geos.push(g), g);

  // Polished metal under a clear coat (2026/12/05, shinier than the logo's polymer): the studio room
  // shows in it as crisp highlights along the rounded edges. Caps and sides share one material.
  const ink = own(new MeshPhysicalMaterial({ metalness: 1, roughness: 0.16, clearcoat: 1, clearcoatRoughness: 0.04 }));
  ink.envMap = s.env;
  const matte = own(new MeshPhysicalMaterial({ metalness: 0.2, roughness: 0.62 }));
  matte.envMap = s.env;
  // Not tone mapped: AgX would pull the accent toward cyan.
  const glow = own(new MeshBasicMaterial({ toneMapped: false }));
  const glowOwn = own(new MeshBasicMaterial({ toneMapped: false, vertexColors: true }));

  // The neon's brightness: `level` set by the page, `burstAt` the moment of a success (seconds).
  let level = 1;
  let burstAt = -1e9;
  let lampBase = 7;
  const glowBase = new Color();
  const white = new Color(0xffffff);
  const boost = () => {
    const since = performance.now() / 1000 - burstAt;
    const flash = since < BURST * 2 ? 1.4 * (1 - easeOut(since / (BURST * 2))) : 0;
    // Under reduced motion a success stays lit instead of flashing.
    return level + (still && since < 1e8 ? 0.6 : flash);
  };
  const ambient = new AmbientLight(0xffffff, 0.05);
  const key = new DirectionalLight(0xfff6ec, 1.6);
  key.position.set(-14, 26, 18);
  const fill = new DirectionalLight(0xe8eeff, 0.35);
  fill.position.set(16, -10, 12);
  const rim = new DirectionalLight(0xffffff, 1.5);
  rim.position.set(12, 6, -14);
  scene.add(ambient, key, fill, rim);

  const root = new Group();
  root.scale.setScalar(FIT[kind]);
  scene.add(root);
  const lamps: PointLight[] = [];
  const parts = PIECES[kind]({
    root,
    ink: (g) => new Mesh(keep(g), ink),
    matte: (g) => new Mesh(keep(g), matte),
    neon: (g, mine = false) => new Mesh(keep(g), mine ? glowOwn : glow),
    lamp: (x, y, z) => {
      const lamp = new PointLight(0xffffff, 0, 0, 2);
      lamp.position.set(x, y, z + 0.25);
      lamps.push(lamp);
      root.add(lamp);
    },
  });

  const view: View = {
    canvas,
    ctx,
    scene,
    camera,
    root,
    still,
    seen: false,
    dirty: true,
    ready: false,
    onReady,
    onFail,
    geos,
    mats,
    stop: () => {},
    paint() {
      const light = isLight();
      const accent = new Color(css('--accent') || (light ? '#14e6ff' : '#145aff'));
      const markInk = new Color(css('--mark-ink') || (light ? '#1b1c20' : '#e8e8ea'));
      // Gunmetal on dark, black chrome on light: the shape is in what it reflects, and the neon's
      // light shows on it.
      ink.color.copy(markInk).multiplyScalar(light ? 2.4 : 0.82);
      ink.roughness = light ? 0.2 : 0.16;
      ink.envMapIntensity = 1;
      matte.color.set(light ? 0xdfe1e6 : 0x16171c);
      matte.envMapIntensity = light ? 0.8 : 0.35;
      scene.environmentIntensity = light ? 1.25 : 1;
      key.intensity = light ? 1.2 : 0.6;
      rim.intensity = light ? 1 : 1.2;
      ambient.intensity = light ? 0.15 : 0.05;
      // The line itself is the accent lifted toward white, as a lit tube reads.
      glowBase.copy(accent).lerp(white, light ? 0.1 : 0.3);
      glow.color.copy(glowBase);
      lampBase = light ? 1.4 : 7;
      for (const l of lamps) {
        l.color.copy(accent);
        l.intensity = lampBase;
      }
    },
    pose(now) {
      // From above and to the side; a slow sway and float around that. The coin swings wider, so its
      // rim catches the light; a success turns the piece once. Each piece keeps its own clock (a random
      // start and a slightly different pace), so pieces side by side never move in step.
      if (fromStill && now) started ||= now;
      const t = now === 0 ? 0 : fromStill ? (now - started) * pace * (kind === 'discord' ? -1 : 1) : now * pace + phase;
      const k = boost();
      glow.color.copy(glowBase).lerp(white, Math.min(0.6, Math.max(0, k - 1) * 0.4));
      for (const l of lamps) l.intensity = lampBase * k;
      const turn = still ? 0 : easeOut((performance.now() / 1000 - burstAt) / BURST) * Math.PI * 2;
      const swing = kind === 'coin' ? 0.42 : 0.26;
      root.rotation.set(0.3 + Math.sin(t * 0.5) * 0.05, -0.52 + Math.sin(t * 0.36) * swing + (turn < Math.PI * 2 ? turn : 0), Math.sin(t * 0.27) * 0.03);
      root.position.y = Math.sin(t * 0.7) * 0.07;
      if (parts.orbit) parts.orbit.rotation.z = kind === 'picture' ? -t * 0.5 : kind === 'gift' ? Math.sin(t * 0.8) * 0.06 : Math.sin(t * 0.22) * 0.2;
      parts.turn?.forEach((m, i) => (m.rotation.z = (i ? -0.4 : 0.3) + Math.sin(t * 0.4 + i * 2) * 0.25));
    },
  };
  view.paint();

  // Only what is on screen is drawn.
  const io = new IntersectionObserver(([e]) => {
    view.seen = e.isIntersecting;
    if (view.seen) {
      view.dirty = true;
      kick();
    }
  }, { rootMargin: '240px' });
  io.observe(canvas);
  const ro = new ResizeObserver(() => {
    view.dirty = true;
    kick();
  });
  ro.observe(canvas);
  view.stop = () => {
    io.disconnect();
    ro.disconnect();
  };
  s.views.add(view);
  kick();

  const redraw = () => {
    view.dirty = true;
    kick();
  };
  return {
    level(n) {
      if (n === level) return;
      level = n;
      redraw();
    },
    burst() {
      burstAt = performance.now() / 1000;
      redraw();
      // A still piece is drawn once more when the flash would have ended (it stays lit: see boost).
    },
    dispose() {
      view.stop();
      s.views.delete(view);
      for (const g of geos) g.dispose();
      for (const m of mats) m.dispose();
      close();
    },
  };
}
