// The hero's backdrop: pieces of the logo scattered through the space around the copy and the 3D
// logo, at different depths: the mark's bars as solid pieces, in the logo's own proportions (the
// filled cyex mark: 15 by 6, the lit one 18 by 6, as deep as they are tall, the same rounded edge), the unlit ones
// in their satin and two lit in the accent like the logo's middle bar. Far ones fade into
// the page (fog in the page's own colour), so the field reads as depth, not clutter. Each turns and
// floats slowly on its own; scrolling moves the camera a little, so near pieces pass faster than far
// ones. It stays background through its size, depth and fog, while drawn as crisply as the logo. Like the logo, it
// never follows the pointer.
//
// Where they go is fixed (FIELD, seeded), spread over the whole hero; the ones that would land on
// the headline or the logo at the window's size are hidden, so wide screens fill up beside them. Loaded on its own after the page settles, on capable
// devices only (HeroField.svelte); under reduced motion it draws one still frame. It draws only
// while the hero is on screen and the tab is visible, and gives everything back on dispose.
import {
  AdditiveBlending,
  AgXToneMapping,
  AmbientLight,
  Color,
  DataTexture,
  DirectionalLight,
  Fog,
  Group,
  Mesh,
  MeshPhysicalMaterial,
  NormalBlending,
  PerspectiveCamera,
  PMREMGenerator,
  Scene,
  Sprite,
  SpriteMaterial,
  SRGBColorSpace,
  WebGLRenderer,
  type BufferGeometry,
  type Material,
} from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { BARS } from './logo';

export type Field = { dispose(): void };
/** Boxes on the page (relative to the field) that no near piece may sit over: the copy and the logo. */
type Options = { onReady: () => void; onFail: () => void; still?: boolean; avoid?: () => Box[] };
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

const FOV = 30;
const CAM_Z = 60;
const RADIUS = 0.46; // the logo's bevel
const SEGMENTS = 3;

/** One piece: a solid rounded bar, one body with true normals all round (an extruded frame showed a
 * seam on its long faces, and a frame joined from four boxes showed grooves at its corners). */
const bar = (w: number, h: number, d: number): BufferGeometry => new RoundedBoxGeometry(w, h, d, SEGMENTS, RADIUS);

/** A soft round light, white with the light in its alpha: the lit rods' haze. */
function haze(n = 64): DataTexture {
  const data = new Uint8Array(n * n * 4);
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++) {
      const dx = (x + 0.5) / n - 0.5;
      const dy = (y + 0.5) / n - 0.5;
      const i = (y * n + x) * 4;
      data[i] = data[i + 1] = data[i + 2] = 255;
      data[i + 3] = Math.round(255 * Math.max(0, Math.exp(-(dx * dx + dy * dy) * 16) - 0.02));
    }
  const t = new DataTexture(data, n, n);
  t.needsUpdate = true;
  return t;
}

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const isLight = () => document.documentElement.dataset.theme === 'light';

export function mountField(canvas: HTMLCanvasElement, host: HTMLElement, { onReady, onFail, still = false, avoid }: Options): Field {
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  // As sharp as the logo: the screen's own pixel density, up to 2.
  renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 2));
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.toneMapping = AgXToneMapping;
  renderer.setClearColor(0x000000, 0);

  const scene = new Scene();
  const camera = new PerspectiveCamera(FOV, 1, 1, 200);
  camera.position.set(0, 0, CAM_Z);
  scene.fog = new Fog(0x000000, CAM_Z - 12, CAM_Z + 76);

  const geos: BufferGeometry[] = [];
  const mats: Material[] = [];
  const own = <T extends Material>(m: T) => (mats.push(m), m);
  const geo = <T extends BufferGeometry>(g: T) => (geos.push(g), g);

  const pmrem = new PMREMGenerator(renderer);
  const room = new RoomEnvironment();
  const env = pmrem.fromScene(room, 0.04).texture;
  room.dispose();
  pmrem.dispose();
  scene.environment = env;

  const ink = own(new MeshPhysicalMaterial({ metalness: 0, roughness: 0.45, clearcoat: 0.6, clearcoatRoughness: 0.15 }));
  const lit = own(new MeshPhysicalMaterial({ metalness: 0, roughness: 0.3, toneMapped: false }));
  const dot = haze();
  const glow = own(new SpriteMaterial({ map: dot, transparent: true, depthWrite: false }));
  const ambient = new AmbientLight(0xffffff, 0.4);
  const key = new DirectionalLight(0xffffff, 1.6);
  key.position.set(-30, 40, 50);
  const rim = new DirectionalLight(0xffffff, 0.8);
  rim.position.set(40, -20, -30);
  scene.add(ambient, key, rim);

  // The logo's bars (logo.ts): the unlit ones and the lit middle one, as deep as the logo's.
  const inkBar = BARS.find((b) => !b.lit)!;
  const litBar = BARS.find((b) => b.lit)!;
  // As deep as they are tall, so every piece shows the same thickness whichever side turns to you.
  const barG = geo(bar(inkBar.w, inkBar.h, inkBar.h));
  const litG = geo(bar(litBar.w, litBar.h, litBar.h));

  // Each piece: a holder that floats (and carries the lit ones' glow, which never turns: a flat
  // image turning with the bar would cut through its faces and show a line), and inside it the bar,
  // which turns.
  type Live = { piece: Piece; group: Group; body: Group; mesh: Mesh; halo: Sprite; spin: [number, number, number]; phase: number };
  const pieces: Live[] = FIELD.map((p, i) => {
    const group = new Group();
    const body = new Group();
    const mesh = new Mesh(barG, ink);
    body.add(mesh);
    body.rotation.set(...p.turn);
    group.add(body);
    // The glow, shown when the piece is lit.
    const halo = new Sprite(glow);
    halo.scale.set(34, 22, 1);
    // Further back than the bar reaches at any turn (half its diagonal is under 10).
    halo.position.z = -11;
    halo.visible = false;
    group.add(halo);
    group.scale.setScalar(p.size);
    scene.add(group);
    // Each its own slow turn (a few degrees a second) and float.
    const sign = i % 2 ? -1 : 1;
    return { piece: p, group, body, mesh, halo, spin: [0.05 * sign, 0.08 * -sign, 0.03 * sign], phase: i * 1.7 };
  });

  // The theme's colours: the unlit bars in the mark's ink, the lit ones in the accent, and the fog
  // in the page's ground so far pieces sink into it.
  function paint() {
    const light = isLight();
    ink.color.set(css('--mark-ink') || (light ? '#15171c' : '#e8e8ea'));
    ink.envMapIntensity = light ? 0.7 : 0.5;
    const accent = new Color(css('--accent') || '#145aff');
    lit.color.copy(accent);
    lit.emissive.copy(accent);
    lit.emissiveIntensity = light ? 0.35 : 0.6;
    glow.color.copy(accent);
    glow.opacity = light ? 0.1 : 0.18;
    glow.blending = light ? NormalBlending : AdditiveBlending;
    glow.needsUpdate = true;
    (scene.fog as Fog).color.set(css('--bg') || (light ? '#ffffff' : '#08090c'));
    key.intensity = light ? 1.1 : 1.2;
    ambient.intensity = light ? 0.58 : 0.24;
  }
  paint();
  const themeWatch = new MutationObserver(() => {
    paint();
    draw(clock);
  });
  themeWatch.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });

  // Placement follows the hero's shape: x and y are fractions of what the camera sees at each depth.
  let w = 0;
  let h = 0;
  function place() {
    const half = Math.tan(((FOV / 2) * Math.PI) / 180);
    const boxes = avoid?.() ?? [];
    for (const { piece, group } of pieces) {
      const hh = half * (CAM_Z - piece.z);
      const hw = hh * (w / h);
      group.userData.base = { x: piece.x * hw, y: piece.y * hh };
      group.position.set(piece.x * hw, piece.y * hh, piece.z);
      // Its reach on screen: half its longest side at its size and depth, plus room for its float.
      const reach = ((9 * piece.size) / hh) * (h / 2) + 12;
      const cx = ((piece.x + 1) / 2) * w;
      const cy = ((1 - piece.y) / 2) * h;
      group.visible = !hiddenBy(cx, cy, reach, boxes);
      group.userData.screen = { x: cx, y: cy };
    }
    // Light a few of the shown ones, spread over the hero: the lit bar's shape, the accent, a glow.
    // Only near enough ones (far ones sink into the fog, and a lit one there reads as a dark smudge).
    const shown = pieces.filter((l) => l.group.visible && l.piece.z > -34);
    const lights = new Set(spread(shown.map((l) => l.group.userData.screen as { x: number; y: number }), litCount(shown.length)).map((i) => shown[i]));
    for (const l of pieces) {
      const on = lights.has(l);
      l.mesh.geometry = on ? litG : barG;
      l.mesh.material = on ? lit : ink;
      l.halo.visible = on;
    }
  }
  function resize() {
    const r = host.getBoundingClientRect();
    if (!r.width || !r.height) return;
    w = r.width;
    h = r.height;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    place();
  }

  let clock = 0;
  function draw(t: number) {
    // Scrolling the hero away lifts the camera a little: near pieces pass faster than far ones.
    const scroll = Math.min(scrollY, h) / Math.max(h, 1);
    camera.position.y = -scroll * 6;
    for (const { group, body, spin, phase } of pieces) {
      const base = group.userData.base as { x: number; y: number } | undefined;
      if (!base) continue;
      body.rotation.x += spin[0] * (still ? 0 : 1 / 60);
      body.rotation.y += spin[1] * (still ? 0 : 1 / 60);
      body.rotation.z += spin[2] * (still ? 0 : 1 / 60);
      group.position.y = base.y + Math.sin(t * 0.4 + phase) * 0.8;
      group.position.x = base.x + Math.cos(t * 0.3 + phase) * 0.4;
    }
    renderer.render(scene, camera);
  }

  let raf = 0;
  let last = 0;
  let onScreen = true;
  let ready = false;
  const loop = (now: number) => {
    raf = 0;
    const dt = last ? Math.min((now - last) / 1000, 0.05) : 0;
    last = now;
    clock += dt;
    draw(clock);
    if (!ready) {
      ready = true;
      onReady();
    }
    if (!still && onScreen && !document.hidden) raf = requestAnimationFrame(loop);
  };
  const run = () => {
    if (!raf && (!still || !ready)) {
      last = 0;
      raf = requestAnimationFrame(loop);
    }
  };

  const ro = new ResizeObserver(() => {
    resize();
    if (still && ready) draw(clock);
  });
  ro.observe(host);
  const io = new IntersectionObserver(([e]) => {
    onScreen = e.isIntersecting;
    if (onScreen) run();
  });
  io.observe(host);
  const onVisible = () => !document.hidden && onScreen && run();
  document.addEventListener('visibilitychange', onVisible);
  const onScroll = () => still && ready && draw(clock);
  addEventListener('scroll', onScroll, { passive: true });
  const lost = (e: Event) => {
    e.preventDefault();
    onFail();
  };
  canvas.addEventListener('webglcontextlost', lost);

  try {
    resize();
    run();
  } catch {
    onFail();
  }

  return {
    dispose() {
      cancelAnimationFrame(raf);
      ro.disconnect();
      io.disconnect();
      themeWatch.disconnect();
      document.removeEventListener('visibilitychange', onVisible);
      removeEventListener('scroll', onScroll);
      canvas.removeEventListener('webglcontextlost', lost);
      for (const g of geos) g.dispose();
      for (const m of mats) m.dispose();
      dot.dispose();
      env.dispose();
      renderer.dispose();
    },
  };
}
