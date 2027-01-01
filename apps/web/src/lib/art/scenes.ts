// The bigger scenes in a look that draws its own shapes (points of light, lit acrylic, crystal): the hero's
// logo and its backdrop, the campaign's gift box, the profile banner. They stand, move and make room
// exactly as the chrome ones do; only what they are made of differs.
import { BoxGeometry, Group, Matrix4, Mesh, MeshBasicMaterial, OrthographicCamera, PerspectiveCamera, Scene, Vector3, type Object3D } from 'three';
import { bowLoop, BOW_TURN, KNOT, type GiftArt, type P3 } from '$lib/campaigns/gift-shape';
import { FIELD, hiddenBy, litCount, spread, type Box, type Piece } from '$lib/home/field-layout';
import { BARS, CENTER, GRID, type Bar } from '$lib/home/logo';
import { pose, REST, strike } from '$lib/home/logo-motion';
import { spring, step } from '$lib/home/logo-spring';
import { advance, bounds, seed, tilt, TURN_SECONDS } from '$lib/profile/orbit';
import { Outline } from '$lib/profile/outline';
import { host, paint, prepare, webgl } from './host';
import type { SharpLook } from './look';
import { GAP, SLOW_GAP, ticker } from './pace';
import { cutRect, flatten, wrapped, type P2, type Solid } from './shape';

type Ready = { onReady?: () => void; onFail?: () => void; still?: boolean };

/** Scene units per unit of the logo's grid. */
const G = 0.148;
/** The bars' wall and depth, in grid units (the wall is the mark's own, as on the site's icon). */
const WALL = 2;
const DEPTH = 4.2;

const rect = (w: number, h: number): P2[] => [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]];
const block = (w: number, h: number, depth: number, wall = 0): Solid => ({
  outer: rect(w, h),
  holes: wall ? [rect(w - wall * 2, h - wall * 2)] : [],
  depth,
  at: new Matrix4().makeTranslation(0, 0, -depth / 2),
});
/** A block with all twelve edges cut alike. */
const whole = (w: number, h: number, depth: number): Solid => ({ ...block(w, h, depth), outer: cutRect(w, h, depth), ridges: true });
/** One of the logo's bars: open, square cornered, around its own middle. */
const bar = (b: Bar) => block(b.w * G, b.h * G, DEPTH * G, WALL * G);

// --- The hero's logo -------------------------------------------------------------------------------

export function logo(look: SharpLook, canvas: HTMLCanvasElement, box: HTMLElement, { onReady, onFail, still = false }: Ready) {
  const camera = new PerspectiveCamera(36, 1, 0.5, 60);
  const stage = new Group();
  const mark = new Group();
  stage.add(mark);
  let front: Object3D | null = null;
  // The hero scrolling away turns the logo further; a spring follows the scroll.
  const away = spring(0, 0.42, 0.9);
  let stale = true;
  const h = host({
    canvas, box, look, camera, still, fine: true, onReady, onFail,
    fit(w, hh) {
      stale = true;
      const need = (GRID * 1.14 * G) / Math.min(1, w / hh);
      camera.aspect = w / hh;
      camera.position.set(0, 0, need / 2 / Math.tan((36 * Math.PI) / 360));
    },
    pose(t, dt) {
      if (stale && !still) {
        stale = false;
        const r = box.getBoundingClientRect();
        away.target = Math.min(1, Math.max(0, -r.top / Math.max(1, r.height)));
        if (!t) away.value = away.target;
      }
      const p = still ? REST : pose(t, step(away, dt));
      stage.rotation.x = p.pitch;
      mark.rotation.y = p.yaw;
      mark.position.y = p.float * G;
      if (front) front.position.z = p.lift * G;
      return still ? 1 : strike(t);
    },
  });
  for (const b of BARS) {
    const o = look.solid(bar(b), b.lit);
    o.position.set((b.x + b.w / 2 - CENTER.x) * G, (CENTER.y - b.y - b.h / 2) * G, 0);
    if (b.lit) front = o;
    mark.add(o);
  }
  h.scene.add(stage);
  h.start();
  const onScroll = () => void (stale = true);
  if (!still) addEventListener('scroll', onScroll, { passive: true });
  return {
    dispose() {
      removeEventListener('scroll', onScroll);
      h.dispose();
    },
  };
}

// --- The hero's backdrop ---------------------------------------------------------------------------

const FIELD_FOV = 30;
const FIELD_Z = 60;

export function field(look: SharpLook, canvas: HTMLCanvasElement, box: HTMLElement, { onReady, onFail, still = false, avoid }: Ready & { avoid?: () => Box[] }) {
  const camera = new PerspectiveCamera(FIELD_FOV, 1, 1, 200);
  look.fog(FIELD_Z - 12, FIELD_Z + 70);
  const plain = look.solid(bar(BARS.find((b) => !b.lit)!), false);
  const lit = look.solid(bar(BARS.find((b) => b.lit)!), true);
  type Live = { p: Piece; body: Group; off: Object3D; on: Object3D; x: number; y: number };
  const pieces = FIELD.map((p): Live => {
    const body = new Group();
    const off = plain.clone();
    const on = lit.clone();
    body.add(off, on);
    body.scale.setScalar(p.size / G);
    return { p, body, off, on, x: 0, y: 0 };
  });
  let height = 1;
  let drawnAt = -1;
  const h = host({
    canvas, box, look, camera, still,
    // The pieces drift by a tenth of a pixel a frame: only scrolling needs every picture.
    gap: () => (scrollY === drawnAt ? SLOW_GAP : GAP),
    onReady, onFail,
    fit(w, hh) {
      height = hh;
      camera.aspect = w / hh;
      const half = Math.tan((FIELD_FOV * Math.PI) / 360);
      const boxes = avoid?.() ?? [];
      const at = new Map<Live, { x: number; y: number }>();
      for (const l of pieces) {
        const tall = half * (FIELD_Z - l.p.z);
        l.x = l.p.x * tall * (w / hh);
        l.y = l.p.y * tall;
        const cx = ((l.p.x + 1) / 2) * w;
        const cy = ((1 - l.p.y) / 2) * hh;
        at.set(l, { x: cx, y: cy });
        l.body.visible = !hiddenBy(cx, cy, ((9 * l.p.size) / tall) * (hh / 2) + 12, boxes);
      }
      // A few of the near ones shown are lit, spread over the hero.
      const near = pieces.filter((l) => l.body.visible && l.p.z > -34);
      const lights = new Set(spread(near.map((l) => at.get(l)!), litCount(near.length)).map((i) => near[i]));
      for (const l of pieces) {
        l.on.visible = lights.has(l);
        l.off.visible = !l.on.visible;
      }
    },
    pose(t) {
      drawnAt = scrollY;
      camera.position.set(0, (-Math.min(scrollY, height) / height) * 6, FIELD_Z);
      pieces.forEach(({ p, body, x, y }, i) => {
        const way = i % 2 ? -1 : 1;
        body.rotation.set(p.turn[0] + 0.05 * way * t, p.turn[1] - 0.08 * way * t, p.turn[2] + 0.03 * way * t);
        body.position.set(x + Math.cos(t * 0.3 + i * 1.7) * 0.4, y + Math.sin(t * 0.4 + i * 1.7) * 0.8, p.z);
      });
    },
  });
  for (const l of pieces) h.scene.add(l.body);
  h.start();
  const onScroll = () => void h.redraw();
  if (still) addEventListener('scroll', onScroll, { passive: true });
  return {
    dispose() {
      removeEventListener('scroll', onScroll);
      h.dispose();
    },
  };
}

// --- The gift box ----------------------------------------------------------------------------------

const SIZE = 1.9;
const HEIGHT = 1.3;
const LID = 0.36;
const LIFT = 0.5;

export function gift(look: SharpLook, canvas: HTMLCanvasElement, { still = false, onReady, onFail }: Ready = {}): GiftArt {
  const camera = new PerspectiveCamera(26, 1, 1, 40);
  camera.position.set(0, 0, 10.6);
  const root = new Group();
  root.position.y = -1.05;
  const lid = new Group();
  // Drawn flat, then laid down: its depth is its height.
  const laid = (s: Solid, y: number) => {
    const o = look.solid(s, false);
    o.rotation.x = -Math.PI / 2;
    o.position.y = y;
    return o;
  };
  const line = (pts: readonly P3[], closed: boolean, radius = 0.05) => {
    const s = { pts: pts.map((p) => new Vector3(...p)), radius, closed };
    const flat = flatten(s);
    return flat ? look.solid(flat, true) : look.sweep(s, true);
  };
  // One body with a hollow, its mouth lit: four walls of their own would double every corner.
  const mouth = SIZE / 2 - 0.24;
  root.add(laid({ ...whole(SIZE, SIZE, HEIGHT), mouth: [[-mouth, -mouth], [mouth, -mouth], [mouth, mouth], [-mouth, mouth]] }, HEIGHT / 2));
  const inner = look.solid(whole(SIZE - 0.2, HEIGHT - 0.1, 0.1), false);
  for (let i = 0; i < 4; i++) {
    const side = new Group();
    const w = inner.clone();
    w.position.set(0, HEIGHT / 2, mouth + 0.05);
    side.add(w);
    side.rotation.y = (i * Math.PI) / 2;
    root.add(side);
  }
  const rim = HEIGHT + 0.03;
  root.add(line([[-mouth, rim, mouth], [mouth, rim, mouth], [mouth, rim, -mouth], [-mouth, rim, -mouth]], true));
  // Ribbons follow the outline they are wrapped round, over its cut edges too: round the box, each end flush against the lit rim (half its width and its own away), and all the way round the lid. The two that cross lie a hair apart.
  const from = mouth + 0.1;
  for (const [off, at] of [[0.03, ([x, y]: P2): P3 => [x, y, 0]], [0.036, ([z, y]: P2): P3 => [0, y, z]]] as const) {
    const [b0, b1, r0, r1, t1, t0, l0, l1] = wrapped(SIZE, HEIGHT, off);
    root.add(line([[-from, t0[1]] as P2, t0, l0, l1, b0, b1, r0, r1, t1, [from, t1[1]] as P2].map(([x, y]) => at([x, y + HEIGHT / 2])), false));
    lid.add(line(wrapped(SIZE + 0.18, LID, off).map(at), true));
  }
  lid.add(laid(whole(SIZE + 0.18, SIZE + 0.18, LID), 0));
  // Two square-cornered loops leaning out from the knot.
  const bow = new Group();
  for (const s of [1, -1]) bow.add(line(bowLoop(s), true));
  bow.position.y = LID / 2 + 0.05;
  bow.rotation.y = BOW_TURN;
  const knot = look.solid(whole(KNOT, KNOT, KNOT), true);
  knot.position.y = LID / 2 + 0.1;
  knot.rotation.y = Math.PI / 4;
  lid.add(bow, knot);
  root.add(lid);

  const h = host({
    canvas, box: canvas, look, camera, still, onReady, onFail,
    fit(w, hh) {
      camera.aspect = w / hh;
      // The box fills the shorter side: on a tall canvas the lens keeps its width.
      camera.fov = w >= hh ? 26 : (2 * Math.atan(Math.tan((26 * Math.PI) / 360) * (hh / w)) * 180) / Math.PI;
    },
    pose(t) {
      root.rotation.set(0.42 + Math.sin(t * 0.5) * 0.04, -0.62 + Math.sin(t * 0.33) * 0.22, Math.sin(t * 0.27) * 0.025);
      lid.position.y = HEIGHT + LIFT + LID / 2 + Math.sin(t * 1.1) * 0.08;
      lid.rotation.set(0.06 + Math.sin(t * 0.9) * 0.03, Math.sin(t * 0.4) * 0.12, -0.1 + Math.sin(t * 0.7) * 0.04);
    },
  });
  h.scene.add(root);
  h.start();
  return { dispose: h.dispose };
}

// --- The profile banner ----------------------------------------------------------------------------

/** `small`: what the little pieces around the mark are drawn in. */
export function banner(look: SharpLook, canvas: HTMLCanvasElement, small: SharpLook = look) {
  const looks = [...new Set([look, small])];
  const renderer = webgl(canvas);
  const scene = new Scene();
  const camera = new OrthographicCamera(-16, 16, 16, -16, 0.1, 250);
  camera.position.z = 100;
  const bars = [BARS[0], BARS[1]];
  const drawn = (l: SharpLook) => bars.map((b, i) => l.solid(bar(b), i === 1));
  const large = drawn(look);
  const little = small === look ? large : drawn(small);
  // What pieces bump into each other with: the bar's own box, never drawn.
  const boxes = bars.map((b) => new BoxGeometry(b.w, b.h, DEPTH));
  const hidden = new MeshBasicMaterial({ visible: false });
  const make = (parent: Object3D, on: boolean, shapes: Object3D[]) => {
    const mesh = new Mesh(boxes[Number(on)], hidden);
    const o = shapes[Number(on)].clone();
    o.scale.setScalar(1 / G);
    mesh.add(o);
    parent.add(mesh);
    return mesh;
  };
  const model = new Group();
  const axle = new Group();
  scene.add(model);
  model.add(axle);
  model.rotation.z = tilt;
  const mark = BARS.map((b) => {
    const mesh = make(axle, b.lit, large);
    mesh.position.set(b.x + b.w / 2 - CENTER.x, CENTER.y - b.y - b.h / 2, 0);
    return new Outline(mesh);
  });

  let pieces: ReturnType<typeof seed> = [];
  let half = 0;
  let elapsed = 0;
  let prev = 0;
  let warm = false;
  function draw(dt: number) {
    if (!warm) return;
    elapsed += dt;
    axle.rotation.y = 0.36 + (elapsed * 2 * Math.PI) / TURN_SECONDS;
    advance(pieces, half, mark, elapsed, dt);
    for (const l of looks) l.frame({ t: elapsed, level: 1, flash: 0, camera, height: canvas.height });
    renderer.render(scene, camera);
  }
  const frames = ticker(SLOW_GAP, (now) => {
    draw(prev ? Math.min(0.065, (now - prev) / 1000) : 0);
    prev = now;
    frames.next();
  });
  const colours = () => {
    looks.forEach(paint);
    draw(0);
  };
  const theme = new MutationObserver(colours);
  theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  colours();
  const ready = prepare(renderer, scene, camera).then(() => {
    warm = true;
    draw(0);
  });
  return {
    /** The first picture is there. */
    ready,
    resize(w: number, h: number) {
      const area = bounds(w, h);
      if (!area.scale) return;
      const dpi = Math.min(2, devicePixelRatio * 1.6);
      renderer.setSize(Math.ceil(w * dpi), Math.ceil(h * dpi), false);
      camera.right = w / (2 * area.scale);
      camera.left = -camera.right;
      camera.top = h / (2 * area.scale);
      camera.bottom = -camera.top;
      camera.updateProjectionMatrix();
      half = area.halfWidth;
      for (const { shape } of pieces) scene.remove(shape.mesh);
      pieces = seed(half, (on) => make(scene, on, little));
      draw(0);
    },
    run(playing: boolean) {
      frames.stop();
      prev = 0;
      if (playing) frames.next();
    },
    dispose() {
      frames.stop();
      theme.disconnect();
      for (const l of looks) l.dispose();
      hidden.dispose();
      for (const b of boxes) b.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
