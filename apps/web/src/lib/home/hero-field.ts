// The hero's backdrop: pieces of the logo scattered through the space around the copy and the 3D
// logo, at different depths: deep open frames (the mark's bars) and short solid bars in the
// unlit bars' satin, and two frames lit in the accent like the logo's middle bar. Far ones fade into
// the page (fog in the page's own colour), so the field reads as depth, not clutter. Each turns and
// floats slowly on its own; scrolling moves the camera a little, so near pieces pass faster than far
// ones. It stays background: small, dim, and drawn at part strength (HeroField). Like the logo, it
// never follows the pointer.
//
// Where they go is fixed (FIELD), in the hero's own proportions: around the edges and the gaps,
// never behind the headline or the logo. Loaded on its own after the page settles, on capable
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
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

export type Field = { dispose(): void };
type Options = { onReady: () => void; onFail: () => void; still?: boolean };

type Kind = 'frame' | 'lit' | 'bar';
/** One piece: where it sits (x, y from -1 to 1 across the hero at its depth), how deep (z, 0 is
 * the logo's plane, negative is further), its size, and the turn it starts at. */
export type Piece = { kind: Kind; x: number; y: number; z: number; size: number; turn: [number, number, number] };

// Around the copy (left half, middle band) and the logo (right of centre): the corners, the top and
// bottom edges, the gutter between them, and a few far back behind everything.
export const FIELD: readonly Piece[] = [
  { kind: 'frame', x: -0.88, y: 0.7, z: -18, size: 0.36, turn: [0.5, -0.6, 0.3] },
  { kind: 'bar', x: -0.5, y: 0.86, z: -8, size: 0.25, turn: [0.2, 0.8, -0.4] },
  { kind: 'lit', x: -0.66, y: -0.78, z: -10, size: 0.3, turn: [0.6, 0.5, -0.25] },
  { kind: 'bar', x: -0.95, y: -0.25, z: -30, size: 0.36, turn: [-0.3, 0.4, 0.9] },
  { kind: 'frame', x: -0.18, y: 0.84, z: -36, size: 0.4, turn: [0.9, 0.3, -0.2] },
  { kind: 'bar', x: 0.03, y: -0.66, z: -2, size: 0.19, turn: [0.4, -0.5, 0.6] },
  { kind: 'frame', x: -0.24, y: -0.9, z: -22, size: 0.32, turn: [-0.5, -0.7, 0.2] },
  { kind: 'bar', x: 0.9, y: 0.8, z: -14, size: 0.29, turn: [0.3, 0.2, -0.8] },
  { kind: 'frame', x: 0.93, y: -0.6, z: -6, size: 0.35, turn: [0.4, -0.9, -0.35] },
  { kind: 'lit', x: 0.3, y: 0.88, z: -44, size: 0.4, turn: [0.7, -0.3, 0.15] },
  { kind: 'bar', x: 0.64, y: -0.88, z: -16, size: 0.24, turn: [-0.6, 0.3, 0.4] },
  { kind: 'frame', x: 0.04, y: 0.32, z: -70, size: 0.43, turn: [0.3, 0.6, 0.1] },
];

const FOV = 30;
const CAM_Z = 60;
const RADIUS = 0.4;
const SEGMENTS = 3;

/** A rounded box: true normals all round, so its long flat faces shade evenly (an extruded shape's
 * long faces are two thin triangles whose lighting didn't match, which showed as a seam). */
const box = (w: number, h: number, d: number) => new RoundedBoxGeometry(w, h, d, SEGMENTS, RADIUS);

/** An open bar like the logo's: four rounded sides around a hole, centred on its middle. */
function frameGeo(w: number, h: number, stroke: number, depth: number): BufferGeometry {
  const top = box(w, stroke, depth).translate(0, (h - stroke) / 2, 0);
  const bottom = box(w, stroke, depth).translate(0, -(h - stroke) / 2, 0);
  const left = box(stroke, h - stroke * 2 + RADIUS * 2, depth).translate(-(w - stroke) / 2, 0, 0);
  const right = box(stroke, h - stroke * 2 + RADIUS * 2, depth).translate((w - stroke) / 2, 0, 0);
  const parts = [top, bottom, left, right];
  const g = mergeGeometries(parts)!;
  for (const p of parts) p.dispose();
  return g;
}

/** A short solid bar with the same rounded edge. */
const barGeo = (w: number, h: number, depth: number): BufferGeometry => box(w, h, depth);

/** A soft round light, white with the light in its alpha: the lit frames' haze. */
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

export function mountField(canvas: HTMLCanvasElement, host: HTMLElement, { onReady, onFail, still = false }: Options): Field {
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 1.5));
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.toneMapping = AgXToneMapping;
  renderer.setClearColor(0x000000, 0);

  const scene = new Scene();
  const camera = new PerspectiveCamera(FOV, 1, 1, 200);
  camera.position.set(0, 0, CAM_Z);
  scene.fog = new Fog(0x000000, CAM_Z - 14, CAM_Z + 62);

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

  const frameG = geo(frameGeo(16, 6, 1.4, 4));
  const barG = geo(barGeo(9, 3, 3));

  type Live = { piece: Piece; group: Group; spin: [number, number, number]; phase: number };
  const pieces: Live[] = FIELD.map((p, i) => {
    const group = new Group();
    const mesh = new Mesh(p.kind === 'bar' ? barG : frameG, p.kind === 'lit' ? lit : ink);
    group.add(mesh);
    if (p.kind === 'lit') {
      const s = new Sprite(glow);
      s.scale.set(34, 22, 1);
      s.position.z = -3;
      group.add(s);
    }
    group.scale.setScalar(p.size);
    group.rotation.set(...p.turn);
    scene.add(group);
    // Each its own slow turn (a few degrees a second) and float.
    const sign = i % 2 ? -1 : 1;
    return { piece: p, group, spin: [0.05 * sign, 0.08 * -sign, 0.03 * sign], phase: i * 1.7 };
  });

  // The theme's colours: the unlit bars in the mark's ink, the lit ones in the accent, and the fog
  // in the page's ground so far pieces sink into it.
  function paint() {
    const light = isLight();
    ink.color.set(css('--mark-ink') || (light ? '#15171c' : '#e8e8ea'));
    ink.envMapIntensity = light ? 0.5 : 0.25;
    const accent = new Color(css('--accent') || '#145aff');
    lit.color.copy(accent);
    lit.emissive.copy(accent);
    lit.emissiveIntensity = light ? 0.3 : 0.45;
    glow.color.copy(accent);
    glow.opacity = light ? 0.08 : 0.14;
    glow.blending = light ? NormalBlending : AdditiveBlending;
    glow.needsUpdate = true;
    (scene.fog as Fog).color.set(css('--bg') || (light ? '#ffffff' : '#08090c'));
    key.intensity = light ? 0.9 : 0.75;
    ambient.intensity = light ? 0.55 : 0.2;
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
    for (const { piece, group } of pieces) {
      const hh = half * (CAM_Z - piece.z);
      const hw = hh * (w / h);
      group.userData.base = { x: piece.x * hw, y: piece.y * hh };
      group.position.set(piece.x * hw, piece.y * hh, piece.z);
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
    for (const { group, spin, phase } of pieces) {
      const base = group.userData.base as { x: number; y: number } | undefined;
      if (!base) continue;
      group.rotation.x += spin[0] * (still ? 0 : 1 / 60);
      group.rotation.y += spin[1] * (still ? 0 : 1 / 60);
      group.rotation.z += spin[2] * (still ? 0 : 1 / 60);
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
