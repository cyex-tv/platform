// Where the 3D pieces (pieces.ts) stand, whatever they are made of: seen from above and to the side
// so tops and sides show, swaying and floating slowly; standing still under reduced motion. They
// never follow the pointer.
//
// Every piece on a page shares one WebGL context: each is drawn into a corner of one hidden canvas
// and copied to its own 2D canvas, so five pieces cost one context and one loop.
// A piece near the screen is drawn once, so it is there when it scrolls in; it moves only while on
// screen, at most about 60 times a second, and the loop stops when none moves. Loaded on its own (dynamic
// import from SubArt, capable devices only), so three.js stays out of the page's first bundle.
import { Color, Group, PerspectiveCamera, Scene, SRGBColorSpace, Vector2, WebGLRenderer } from 'three';
import { prepare, ratioFor } from '$lib/art/host';
import type { Look } from '$lib/art/look';
import { GAP, ticker } from '$lib/art/pace';
import { FIT, PIECES, type ArtKind } from './pieces';
import { SHOWCASE } from './showcase';

export type Art = {
  dispose(): void;
  /** How brightly the neon burns: 1 at rest, more when something is ready, less when it can't be used. */
  level(n: number): void;
  /** A success: one quick turn and a flash of light that fades (only the light under reduced motion). */
  burst(): void;
};
export type Options = { still?: boolean; onReady?: () => void; onFail?: () => void };

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const isLight = () => document.documentElement.dataset.theme === 'light';

const FOV = 26;
const CAM_Z = 9.2;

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
  /** The picture's height in pixels. */
  height: number;
  still: boolean;
  /** About to scroll in: its picture has to be there. */
  near: boolean;
  /** On screen: it moves. */
  seen: boolean;
  dirty: boolean;
  /** Its shaders are built. */
  warm: boolean;
  ready: boolean;
  onReady?: () => void;
  onFail?: () => void;
  stop: () => void;
};

/** The longest step a piece's clock takes between two pictures (s): after a pause it goes on from the picture it left, and on a device that draws only a few a second it still moves. */
const STEP = 0.1;

type Shared = { renderer: WebGLRenderer; views: Set<View>; frames: ReturnType<typeof ticker>; size: Vector2; theme: MutationObserver };
let shared: Shared | null = null;

function open(): Shared {
  if (shared) return shared;
  const canvas = document.createElement('canvas');
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  renderer.setPixelRatio(1); // the views size their own pixels
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.setClearColor(0x000000, 0);
  renderer.setScissorTest(true);
  // The theme changed: every piece takes its new colours and is drawn again.
  const theme = new MutationObserver(() => {
    for (const v of s.views) {
      v.paint();
      v.dirty = true;
    }
    kick();
  });
  theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-platform', 'class', 'style'] });
  const s: Shared = { renderer, views: new Set(), frames: ticker(GAP, loop), size: new Vector2(), theme };
  // The browser took the context back (the graphics card was reset, too many pages use it). It is of
  // no more use: whoever starts again gets a new one.
  canvas.addEventListener('webglcontextlost', () => {
    if (shared !== s) return;
    end(s, true);
    for (const v of [...s.views]) v.onFail?.();
  });
  document.addEventListener('visibilitychange', kick);
  window.addEventListener('pageshow', kick);
  shared = s;
  return s;
}

/** `lost`: the browser took the context already, there is none to give back. */
function end(s: Shared, lost = false) {
  if (shared !== s) return;
  shared = null;
  s.frames.stop();
  document.removeEventListener('visibilitychange', kick);
  window.removeEventListener('pageshow', kick);
  s.theme.disconnect();
  s.renderer.dispose();
  if (!lost) s.renderer.forceContextLoss();
}

function kick() {
  if (shared && !document.hidden) shared.frames.next();
}

function loop(now: number) {
  const s = shared;
  if (!s) return;
  let moving = false;
  for (const v of s.views) {
    const moves = v.seen && !v.still;
    if (!v.warm || !(moves || (v.near && v.dirty))) continue;
    try {
      draw(s, v, now / 1000);
      if (moves) moving = true;
    } catch {
      // One piece that can't be drawn doesn't hold up the others.
      s.views.delete(v);
      v.onFail?.();
    }
  }
  if (moving) kick();
}

function draw(s: Shared, v: View, t: number) {
  const dpr = ratioFor(devicePixelRatio);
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
  v.height = h;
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

const BURST = 1.1; // seconds a success takes
const easeOut = (x: number) => 1 - Math.pow(1 - Math.min(1, Math.max(0, x)), 3);

export function mountPiece(makeLook: () => Look, canvas: HTMLCanvasElement, kind: ArtKind, { still = false, onReady, onFail }: Options = {}): Art {
  const ctx = canvas.getContext('2d');
  if (!ctx) {
    onFail?.();
    return { dispose() {}, level() {}, burst() {} };
  }
  // A piece starts in its still picture's pose and moves on from there, so one fades into the other.
  // Every second kind turns the other way first, so pieces side by side don't move in step.
  const way = Object.keys(PIECES).indexOf(kind) % 2 ? -1 : 1;
  let clock = 0;
  let last = 0;
  const pace = 0.85 + Math.random() * 0.3;
  const scene = new Scene();
  const camera = new PerspectiveCamera(FOV, 1, 1, 40);
  camera.position.set(0, 0, CAM_Z);

  const look = makeLook();

  // The neon's brightness: `level` set by the page, `burstAt` the moment of a success (seconds).
  let level = 1;
  let burstAt = -1e9;
  const boost = () => {
    const since = performance.now() / 1000 - burstAt;
    const flash = since < BURST * 2 ? 1.4 * (1 - easeOut(since / (BURST * 2))) : 0;
    // Under reduced motion a success stays lit instead of flashing.
    return level + (still && since < 1e8 ? 0.6 : flash);
  };
  const root = new Group();
  root.scale.setScalar(FIT[kind]);
  scene.add(root);
  const parts = PIECES[kind]({ root, ...look.build });
  look.built?.();

  const view: View = {
    canvas,
    ctx,
    scene,
    camera,
    root,
    height: 1,
    still,
    near: false,
    seen: false,
    dirty: true,
    warm: false,
    ready: false,
    onReady,
    onFail,
    stop: () => {},
    paint() {
      const light = isLight();
      look.paint(light, new Color(css('--accent') || (light ? '#14e6ff' : '#145aff')));
    },
    pose(now) {
      // From above and to the side; a slow sway and float around that. The coin swings wider, so its
      // rim catches the light; a success turns the piece once. Each piece keeps its own clock (a random
      // start and a slightly different pace), so pieces side by side never move in step.
      // The clock stands still while the piece is off screen, so it goes on from the picture it left.
      if (last) clock += Math.min(STEP, Math.max(0, now - last));
      last = now;
      const t = clock * pace * way;
      const k = boost();
      const flash = Math.min(0.6, Math.max(0, k - 1) * 0.4);
      const turn = still ? 0 : easeOut((performance.now() / 1000 - burstAt) / BURST) * Math.PI * 2;
      const swing = kind === 'coin' ? 0.42 : kind in SHOWCASE ? 0.17 : 0.26;
      root.rotation.set(0.3 + Math.sin(t * 0.5) * 0.05, -0.52 + Math.sin(t * 0.32) * swing + (turn < Math.PI * 2 ? turn : 0), Math.sin(t * 0.27) * 0.03);
      root.position.y = Math.sin(t * 0.7) * 0.07;
      if (parts.orbit) parts.orbit.rotation.z = kind === 'move' ? -Math.abs(t) * 0.45 : kind === 'picture' ? -t * 0.5 : kind === 'gift' ? Math.sin(t * 0.8) * 0.06 : Math.sin(t * 0.22) * 0.2;
      if (parts.glide) parts.glide.mesh.position.x = Math.sin(t * 0.9) * parts.glide.by;
      const { flow } = parts;
      flow?.items.forEach((m, i) => flow.pose(m, (flow.from + i / flow.items.length + Math.abs(t) / flow.every) % 1, look.clear));
      parts.turn?.forEach((m, i) => (m.rotation.z = (i ? -0.4 : 0.3) + Math.sin(t * 0.4 + i * 2) * 0.25));
      look.frame({ t: Math.abs(t), level: k, flash, camera, height: view.height });
    },
  };
  view.paint();
  // Last of what can go wrong: a piece that can't be built leaves no open context behind.
  let s: Shared;
  try {
    s = open();
  } catch (e) {
    look.dispose();
    throw e;
  }

  const comes = new IntersectionObserver((seen) => {
    view.near = seen[seen.length - 1].isIntersecting;
    if (!view.near) return;
    view.dirty = true;
    kick();
  }, { rootMargin: '240px' });
  const shows = new IntersectionObserver((seen) => {
    view.seen = seen[seen.length - 1].isIntersecting;
    if (view.seen) kick();
  });
  comes.observe(canvas);
  shows.observe(canvas);
  const ro = new ResizeObserver(() => {
    view.dirty = true;
    kick();
  });
  ro.observe(canvas);
  view.stop = () => {
    comes.disconnect();
    shows.disconnect();
    ro.disconnect();
  };
  s.views.add(view);
  void prepare(s.renderer, scene, camera).then(() => {
    view.warm = true;
    kick();
  });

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
      look.dispose();
      if (!s.views.size) end(s);
    },
  };
}
