// The campaign's 3D object: an open gift box in the site's black chrome
// (subscription/chrome.ts), wrapped in a neon ribbon in the
// accent, its lid floating above with a neon bow, and light coming out of the box. Seen from above
// and to the side; the lid bobs, the box sways slowly and a few sparks rise. Under reduced motion it
// is drawn once, standing still. It never follows the pointer.
//
// One box shows at a time (the pop-up, or the subscription page's offer), so it draws straight into
// its own canvas with its own WebGL context, given back when it goes. It draws only while on screen
// and the tab is visible. Loaded on its own (dynamic import from GiftArt, capable devices only), so
// three.js stays out of the page's first bundle.
import {
  CatmullRomCurve3,
  Color,
  ExtrudeGeometry,
  Group,
  Mesh,
  MeshBasicMaterial,
  Path,
  PerspectiveCamera,
  Scene,
  Shape,
  SphereGeometry,
  SRGBColorSpace,
  Vector3,
  WebGLRenderer,
  type BufferGeometry,
  type Material,
} from 'three';
import { asNeon, ChromeMaterial, thin } from '$lib/subscription/chrome';
import { rod } from '$lib/subscription/kit';
import { NeonMaterial, neonColors } from '$lib/subscription/neon';
import { polished } from '$lib/subscription/polish';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';

export type GiftArt = { dispose(): void };
type Options = { still?: boolean; onReady?: () => void; onFail?: () => void };

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const isLight = () => document.documentElement.dataset.theme === 'light';

// --- Shapes (pure: tested) -----------------------------------------------------------------------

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

// --- Geometry ------------------------------------------------------------------------------------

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

/** The box's walls: a square outline with its inside cut out, `height` deep from z = 0 (the box stands it up). */
function walls(size: number, wall: number, height: number): BufferGeometry {
  const outline = roundRect(new Shape(), size, size, 0.16);
  outline.holes.push(roundRect(new Path(), size - wall * 2, size - wall * 2, 0.08));
  const b = 0.05;
  const raw = new ExtrudeGeometry(outline, { depth: height - b * 2, bevelEnabled: true, bevelThickness: b, bevelSize: b, bevelSegments: 6, curveSegments: 16 });
  return polished(raw).translate(0, 0, b);
}

function tube(pts: readonly P3[], radius: number, closed: boolean, sharp = true): BufferGeometry {
  const curve = new CatmullRomCurve3(
    pts.map(([x, y, z]) => new Vector3(x, y, z)),
    closed,
    'catmullrom',
    sharp ? 0.02 : 0.5,
  );
  const line = closed ? [...curve.points, curve.points[0]] : curve.points;
  return asNeon(rod(curve, Math.max(64, pts.length * (sharp ? 24 : 4)), radius, closed), thin(line, 8), radius);
}

// --- The box -------------------------------------------------------------------------------------

const FOV = 26;
const SIZE = 1.9; // the box's width and depth
const HEIGHT = 1.3; // its walls
const LID = 0.36; // the lid's height
const LIFT = 0.5; // how far the lid floats over the box
const SPARKS = 4;

export function mountGift(canvas: HTMLCanvasElement, { still = false, onReady, onFail }: Options = {}): GiftArt {
  let renderer: WebGLRenderer;
  try {
    renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  } catch {
    onFail?.();
    return { dispose() {} };
  }
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.setClearColor(0x000000, 0);

  const geos: BufferGeometry[] = [];
  const mats: Material[] = [];
  const g = <T extends BufferGeometry>(x: T) => (geos.push(x), x);
  const m = <T extends Material>(x: T) => (mats.push(x), x);

  const scene = new Scene();
  const camera = new PerspectiveCamera(FOV, 1, 1, 40);
  camera.position.set(0, 0, 10.6);

  // The site's black chrome; it mirrors the ribbon and the bow.
  const ink = m(new ChromeMaterial());
  const glow = m(new NeonMaterial());
  const sparkMat = m(new MeshBasicMaterial({ toneMapped: false, transparent: true, depthWrite: false }));

  const root = new Group();
  root.position.y = -1.05;
  scene.add(root);

  // The box: walls and a floor, the ribbon up its sides and under it.
  const box = new Group();
  const sides = new Mesh(g(walls(SIZE, 0.16, HEIGHT)), ink);
  sides.rotation.x = -Math.PI / 2;
  box.add(sides);
  const floor = new Mesh(g(new RoundedBoxGeometry(SIZE - 0.1, 0.12, SIZE - 0.1, 3, 0.05)), ink);
  floor.position.y = 0.06;
  box.add(floor);
  const out = SIZE / 2 + 0.06;
  box.add(new Mesh(g(tube(ribbonPoints(out, HEIGHT + 0.02, 'x'), 0.05, false)), glow));
  box.add(new Mesh(g(tube(ribbonPoints(out, HEIGHT + 0.02, 'z'), 0.05, false)), glow));
  root.add(box);

  // The lid, floating: a slab with the ribbon round it and the bow on top.
  const lid = new Group();
  lid.add(new Mesh(g(new RoundedBoxGeometry(SIZE + 0.18, LID, SIZE + 0.18, 4, 0.08)), ink));
  const lw = (SIZE + 0.18) / 2 + 0.05;
  lid.add(new Mesh(g(tube(bandPoints(lw, -LID / 2 - 0.01, LID / 2 + 0.05, 'x'), 0.05, true)), glow));
  lid.add(new Mesh(g(tube(bandPoints(lw, -LID / 2 - 0.01, LID / 2 + 0.05, 'z'), 0.05, true)), glow));
  const bow = new Mesh(g(tube(bowPoints(0.62, 0.34, 0.46), 0.055, true, false)), glow);
  bow.position.y = LID / 2 + 0.05;
  bow.rotation.y = Math.PI / 4;
  const knot = new Mesh(g(new SphereGeometry(0.11, 16, 12)), glow);
  knot.position.y = LID / 2 + 0.08;
  lid.add(bow, knot);
  root.add(lid);
  const tubes: Mesh[] = [];
  root.traverse((o) => o instanceof Mesh && o.material === glow && tubes.push(o));
  ink.mirror(tubes);

  // Sparks rising out of the box.
  const sparkGeo = g(new SphereGeometry(0.045, 10, 8));
  const sparks = Array.from({ length: SPARKS }, () => {
    const s = new Mesh(sparkGeo, sparkMat.clone());
    mats.push(s.material);
    root.add(s);
    return s;
  });

  function paint() {
    const light = isLight();
    const accent = new Color(css('--accent') || (light ? '#14e6ff' : '#145aff'));
    const neon = neonColors(accent, light);
    glow.edge = neon.edge;
    glow.core = neon.core;
    ink.paint(light, neon);
    for (const s of sparks) (s.material as MeshBasicMaterial).color.copy(neon.face);
  }

  function pose(t: number) {
    // From above and to the side, a slow sway; the lid bobs and tilts over the mouth.
    root.rotation.set(0.42 + Math.sin(t * 0.5) * 0.04, -0.62 + Math.sin(t * 0.33) * 0.22, Math.sin(t * 0.27) * 0.025);
    lid.position.y = HEIGHT + LIFT + LID / 2 + Math.sin(t * 1.1) * 0.08;
    lid.rotation.set(0.06 + Math.sin(t * 0.9) * 0.03, Math.sin(t * 0.4) * 0.12, -0.1 + Math.sin(t * 0.7) * 0.04);
    sparks.forEach((s, i) => {
      // Still: spread up the column, as if caught in the moment.
      const p = spark(i, SPARKS, still ? 0.9 : t);
      s.position.set(p.x, HEIGHT * 0.6 + p.y * 0.5, p.z);
      (s.material as MeshBasicMaterial).opacity = p.light;
      s.scale.setScalar(0.6 + p.light * 0.6);
    });
  }

  let raf = 0;
  let seen = false;
  let dirty = true;
  let ready = false;
  let gone = false;

  function draw(now: number) {
    raf = 0;
    if (gone) return;
    // Never under one and a half pixels per point: on an ordinary screen that smooths the thin edges.
    const dpr = Math.min(Math.max(devicePixelRatio || 1, 1.5), 2);
    const w = Math.round(canvas.clientWidth * dpr);
    const h = Math.round(canvas.clientHeight * dpr);
    if (w && h) {
      if (canvas.width !== w || canvas.height !== h) renderer.setSize(w, h, false);
      camera.aspect = w / h;
      // The box fills the shorter side: on a tall canvas the lens keeps its width.
      camera.fov = w >= h ? FOV : (2 * Math.atan(Math.tan((FOV * Math.PI) / 360) * (h / w)) * 180) / Math.PI;
      camera.updateProjectionMatrix();
      pose(still ? 0 : now / 1000);
      ink.track(camera);
      renderer.render(scene, camera);
      dirty = false;
      if (!ready) {
        ready = true;
        onReady?.();
      }
    }
    if (!still) kick();
  }
  function kick() {
    if (!raf && !gone && seen && !document.hidden && (dirty || !still)) raf = requestAnimationFrame(draw);
  }
  const redraw = () => {
    dirty = true;
    kick();
  };

  paint();
  const theme = new MutationObserver(() => {
    paint();
    redraw();
  });
  theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'class', 'style'] });
  const io = new IntersectionObserver(([e]) => {
    seen = e.isIntersecting;
    if (seen) redraw();
  });
  io.observe(canvas);
  const ro = new ResizeObserver(redraw);
  ro.observe(canvas);
  document.addEventListener('visibilitychange', redraw);
  const lost = (e: Event) => {
    e.preventDefault();
    onFail?.();
  };
  canvas.addEventListener('webglcontextlost', lost);

  return {
    dispose() {
      gone = true;
      cancelAnimationFrame(raf);
      theme.disconnect();
      io.disconnect();
      ro.disconnect();
      document.removeEventListener('visibilitychange', redraw);
      canvas.removeEventListener('webglcontextlost', lost);
      for (const x of geos) x.dispose();
      for (const x of mats) x.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
