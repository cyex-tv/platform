// The campaign's 3D object: an open gift box in polished metal (gunmetal on dark, black chrome on
// light, the same studio-lit metal as the subscription's artwork), wrapped in a neon ribbon in the
// accent, its lid floating above with a neon bow, and light coming out of the box. Seen from above
// and to the side; the lid bobs, the box sways slowly and a few sparks rise. Under reduced motion it
// is drawn once, standing still. It never follows the pointer.
//
// One box shows at a time (the pop-up, or the subscription page's offer), so it draws straight into
// its own canvas with its own WebGL context, given back when it goes. It draws only while on screen
// and the tab is visible. Loaded on its own (dynamic import from GiftArt, capable devices only), so
// three.js stays out of the page's first bundle.
import {
  AgXToneMapping,
  AmbientLight,
  BackSide,
  BoxGeometry,
  CatmullRomCurve3,
  Color,
  DataTexture,
  DirectionalLight,
  DoubleSide,
  ExtrudeGeometry,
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
  Sprite,
  SpriteMaterial,
  SRGBColorSpace,
  TubeGeometry,
  Vector3,
  WebGLRenderer,
  type BufferGeometry,
  type Material,
} from 'three';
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

/** The box's walls: a square outline with its inside cut out, standing `height` tall from y = 0. */
function walls(size: number, wall: number, height: number): ExtrudeGeometry {
  const outline = roundRect(new Shape(), size, size, 0.16);
  outline.holes.push(roundRect(new Path(), size - wall * 2, size - wall * 2, 0.08));
  const b = 0.05;
  const g = new ExtrudeGeometry(outline, { depth: height - b * 2, bevelEnabled: true, bevelThickness: b, bevelSize: b, bevelSegments: 6, curveSegments: 16 });
  g.rotateX(-Math.PI / 2);
  g.translate(0, b, 0);
  return g;
}

function tube(pts: readonly P3[], radius: number, closed: boolean, sharp = true): TubeGeometry {
  const curve = new CatmullRomCurve3(
    pts.map(([x, y, z]) => new Vector3(x, y, z)),
    closed,
    'catmullrom',
    sharp ? 0.02 : 0.5,
  );
  return new TubeGeometry(curve, Math.max(64, pts.length * (sharp ? 24 : 4)), radius, 10, closed);
}

/** A soft round light, white with the light in its alpha. */
function hazeTexture(n = 64): DataTexture {
  const data = new Uint8Array(n * n * 4);
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++) {
      const dx = (x + 0.5) / n - 0.5;
      const dy = (y + 0.5) / n - 0.5;
      const i = (y * n + x) * 4;
      data[i] = data[i + 1] = data[i + 2] = 255;
      data[i + 3] = Math.round(255 * Math.max(0, Math.exp(-(dx * dx + dy * dy) * 14) - 0.03));
    }
  const t = new DataTexture(data, n, n);
  t.needsUpdate = true;
  return t;
}

/** What the metal mirrors: a dark room with a key light overhead and uneven strips round it. */
function studio(): { scene: Scene; dispose: () => void } {
  const scene = new Scene();
  const made: (BufferGeometry | Material)[] = [];
  const add = (g: BufferGeometry, light: number, at: [number, number, number]) => {
    const m = new MeshBasicMaterial({ color: new Color(0xffffff).multiplyScalar(light), side: DoubleSide });
    const mesh = new Mesh(g, m);
    mesh.position.set(...at);
    mesh.lookAt(0, 0, 0);
    made.push(g, m);
    scene.add(mesh);
  };
  const room = new BoxGeometry(40, 40, 40);
  const dark = new MeshBasicMaterial({ color: 0x3b3f4a, side: BackSide });
  made.push(room, dark);
  scene.add(new Mesh(room, dark));
  add(new PlaneGeometry(14, 5), 9, [0, 12, 3]);
  [5, 1.1, 3, 0.8, 4.4, 1.4, 2.4, 0.9, 3.8, 1.2].forEach((light, i) => {
    const a = ((i * 36 + 8) * Math.PI) / 180;
    add(new PlaneGeometry(i % 2 ? 3.2 : 2, 15), light, [Math.sin(a) * 14, i % 3 ? 1 : 3, Math.cos(a) * 14]);
  });
  add(new PlaneGeometry(24, 24), 0.12, [0, -12, 0]);
  return { scene, dispose: () => made.forEach((x) => x.dispose()) };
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
  renderer.toneMapping = AgXToneMapping;
  renderer.setClearColor(0x000000, 0);

  const geos: BufferGeometry[] = [];
  const mats: Material[] = [];
  const g = <T extends BufferGeometry>(x: T) => (geos.push(x), x);
  const m = <T extends Material>(x: T) => (mats.push(x), x);

  const pmrem = new PMREMGenerator(renderer);
  const room = studio();
  const env = pmrem.fromScene(room.scene, 0.01).texture;
  room.dispose();
  pmrem.dispose();
  const haze = hazeTexture();

  const scene = new Scene();
  scene.environment = env;
  const camera = new PerspectiveCamera(FOV, 1, 1, 40);
  camera.position.set(0, 0, 10.6);

  // Polished metal under a clear coat; the neon isn't tone mapped (AgX would pull the accent toward cyan).
  const ink = m(new MeshPhysicalMaterial({ metalness: 1, roughness: 0.16, clearcoat: 1, clearcoatRoughness: 0.04 }));
  ink.envMap = env;
  const glow = m(new MeshBasicMaterial({ toneMapped: false }));
  const sparkMat = m(new MeshBasicMaterial({ toneMapped: false, transparent: true, depthWrite: false }));
  const hazeMat = m(new SpriteMaterial({ map: haze, transparent: true, depthWrite: false, toneMapped: false }));

  const ambient = new AmbientLight(0xffffff, 0.05);
  const key = new DirectionalLight(0xfff6ec, 1.4);
  key.position.set(-14, 26, 18);
  const rim = new DirectionalLight(0xffffff, 1.3);
  rim.position.set(12, 6, -14);
  scene.add(ambient, key, rim);

  const root = new Group();
  root.position.y = -1.05;
  scene.add(root);

  // The box: walls and a floor, the ribbon up its sides and under it.
  const box = new Group();
  box.add(new Mesh(g(walls(SIZE, 0.16, HEIGHT)), ink));
  const floor = new Mesh(g(new RoundedBoxGeometry(SIZE - 0.1, 0.12, SIZE - 0.1, 3, 0.05)), ink);
  floor.position.y = 0.06;
  box.add(floor);
  const out = SIZE / 2 + 0.06;
  box.add(new Mesh(g(tube(ribbonPoints(out, HEIGHT + 0.02, 'x'), 0.05, false)), glow));
  box.add(new Mesh(g(tube(ribbonPoints(out, HEIGHT + 0.02, 'z'), 0.05, false)), glow));
  root.add(box);

  // The light inside, on the inner walls and the lid's underside, and its haze over the mouth.
  const inner = new PointLight(0xffffff, 0, 0, 2);
  inner.position.set(0, HEIGHT * 0.7, 0);
  const halo = new Sprite(hazeMat);
  halo.position.set(0, HEIGHT + 0.2, -0.3);
  halo.scale.set(3.6, 3.6, 1);
  halo.renderOrder = -1;
  root.add(inner, halo);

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
    const markInk = new Color(css('--mark-ink') || (light ? '#1b1c20' : '#e8e8ea'));
    ink.color.copy(markInk).multiplyScalar(light ? 2.4 : 0.82);
    ink.roughness = light ? 0.2 : 0.16;
    scene.environmentIntensity = light ? 1.25 : 1;
    key.intensity = light ? 1.2 : 0.6;
    ambient.intensity = light ? 0.15 : 0.05;
    glow.color.copy(accent).lerp(new Color(0xffffff), light ? 0.1 : 0.3);
    for (const s of sparks) (s.material as MeshBasicMaterial).color.copy(glow.color);
    hazeMat.color.copy(accent);
    hazeMat.opacity = light ? 0.24 : 0.5;
    inner.color.copy(accent);
    inner.intensity = light ? 3 : 9;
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
    const dpr = Math.min(devicePixelRatio || 1, 2);
    const w = Math.round(canvas.clientWidth * dpr);
    const h = Math.round(canvas.clientHeight * dpr);
    if (w && h) {
      if (canvas.width !== w || canvas.height !== h) renderer.setSize(w, h, false);
      camera.aspect = w / h;
      // The box fills the shorter side: on a tall canvas the lens keeps its width.
      camera.fov = w >= h ? FOV : (2 * Math.atan(Math.tan((FOV * Math.PI) / 360) * (h / w)) * 180) / Math.PI;
      camera.updateProjectionMatrix();
      pose(still ? 0 : now / 1000);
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
      env.dispose();
      haze.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
