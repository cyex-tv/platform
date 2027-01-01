// Points of light: every body is a bundle of fine filaments run along its faces, with beads of light
// on each. Nothing is rounded: outlines are mitred, a section is flat faces, and the brightest
// filaments are the edges themselves, so a piece reads as its corners. The filaments inside a face
// drift slowly and light travels along them; the edges stand still. What is off the lens's focus
// opens into soft discs. On white the same density is laid down as ink.
import {
  AddEquation,
  BufferGeometry,
  Color,
  CustomBlending,
  Float32BufferAttribute,
  Group,
  LineSegments,
  OneFactor,
  OneMinusSrcAlphaFactor,
  Points,
  ShaderMaterial,
  Vector2,
  type Object3D,
} from 'three';
import type { SharpLook } from '../look';
import { away, inset, rails, shapeOf, type P2, type Solid, type Sweep } from '../shape';

/** Between two filaments, two beads on one, and two bends of one (scene units). */
const GAP_1 = 0.0135;
const BEAD_1 = 0.03;
const STEP = 0.09;
/** No face carries more filaments than this from an edge inward; they spread out instead. */
const MOST = 20;
/** A wide face is only drawn this far in from its edges. */
const EDGE = 0.34;
/** Shorter outlines than this stand still. */
const SMALL = 1.2;

type P3 = readonly [number, number, number];
/** A filament: points with the way they drift; broken where `null`. */
type Filament = { pts: ({ p: P3; side: P3; s: number } | null)[]; edge: boolean };
type Cloud = { pos: number[]; side: number[]; info: number[]; hue: number[] };

const cloud = (): Cloud => ({ pos: [], side: [], info: [], hue: [] });
const mix = (a: P3, b: P3, k: number): P3 => [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];

/** Points on a loop no further apart than STEP, its corners kept; each knows the corner pair it is between. */
function walk(l: readonly P2[]): { i: number; k: number; s: number }[] {
  const lens = l.map(([x, y], i) => Math.hypot(l[(i + 1) % l.length][0] - x, l[(i + 1) % l.length][1] - y));
  const all = lens.reduce((a, b) => a + b, 0) || 1;
  const out: { i: number; k: number; s: number }[] = [];
  let done = 0;
  l.forEach((_, i) => {
    const n = Math.max(1, Math.ceil(lens[i] / STEP));
    for (let j = 0; j < n; j++) out.push({ i, k: j / n, s: (done + (lens[i] * j) / n) / all });
    done += lens[i];
  });
  return out;
}

const on = (l: readonly P2[], i: number, k: number): P2 => {
  const a = l[i];
  const b = l[(i + 1) % l.length];
  return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
};

function filaments({ outer, holes, depth }: Solid, GAP: number): Filament[] {
  const out: Filament[] = [];
  const loops = [outer, ...holes];
  for (const [n, l] of loops.entries()) {
    const way = n ? -1 : 1; // into the material
    const steps = walk(l);
    const still = l.reduce((a, [x, y], i) => a + Math.hypot(l[(i + 1) % l.length][0] - x, l[(i + 1) % l.length][1] - y), 0) < SMALL;
    const ring = (t: number, z: number, edge: boolean, drift: (p: P2, q: P2) => P3): Filament => {
      const at = t ? inset(l, t * way) : l;
      const deeper = inset(l, (t + 0.01) * way);
      const pts: Filament['pts'] = steps.map(({ i, k, s }) => {
        const p = on(at, i, k);
        if (t && away(p[0], p[1], loops) < t * 0.985) return null;
        return { p: [p[0], p[1], z], side: edge || still ? [0, 0, 0] : drift(p, on(deeper, i, k)), s };
      });
      if (pts[0]) pts.push({ ...pts[0], s: 1 });
      return { pts, edge };
    };
    // The cut faces along the outline: from the back edge to the front one.
    const rows = Math.max(1, Math.min(MOST * 2, Math.round(depth / GAP)));
    for (let r = 0; r <= rows; r++) {
      const u = (2 * r) / rows - 1;
      out.push(ring(0, (depth * r) / rows, r === 0 || r === rows, () => [0, 0, (1 - u * u) * Math.min(depth / 2, 0.06)]));
    }
    // The front and the back, from this edge to halfway to the next.
    let wall = 0;
    const probe = steps.filter((_, i) => i % Math.max(1, Math.floor(steps.length / 48)) === 0);
    for (let t = GAP; t < EDGE; t += GAP) {
      const at = inset(l, t * way);
      const kept = probe.filter(({ i, k }) => away(...on(at, i, k), loops) >= t * 0.985).length;
      if (kept < probe.length * 0.06) break;
      wall = t;
    }
    const gap = Math.max(GAP, wall / MOST);
    for (let t = gap; t <= wall; t += gap) {
      const amount = Math.min(wall, 0.055) * (1 - (1 - t / wall) ** 2) * 60;
      for (const z of [0, depth]) out.push(ring(t, z, false, (p, q) => [(q[0] - p[0]) * amount, (q[1] - p[1]) * amount, 0]));
    }
  }
  return out;
}

function windings(sw: Sweep, GAP: number): Filament[] {
  const at = rails(sw);
  const n = at.length;
  const out: Filament[] = [];
  const rows = Math.max(2, Math.round((sw.radius * 2) / GAP));
  for (let f = 0; f < 4; f++)
    for (let r = 0; r < rows; r++) {
      const u = r / rows;
      const pts: Filament['pts'] = at.map((a, i) => {
        const [x, y] = [a.at[f], a.at[(f + 1) % 4]];
        const d = y.clone().sub(x).multiplyScalar(r ? u * (1 - u) * 0.8 : 0);
        const p = x.clone().lerp(y, u);
        return { p: [p.x, p.y, p.z], side: [d.x, d.y, d.z], s: i / (sw.closed ? n : n - 1) };
      });
      if (sw.closed) pts.push({ ...pts[0]!, s: 1 });
      out.push({ pts, edge: r === 0 });
    }
  return out;
}

const vertex = /* glsl */ `
  attribute vec3 aSide;
  attribute vec4 aInfo; // along it 0-1, which filament, its own light, 1 lit + 2 edge + 4 its own colour
  attribute vec3 aHue;
  uniform float uT, uPx, uFocus, uLens, uBead, uSpan, uLevel, uGain, uLitGain;
  uniform vec2 uFog;
  uniform vec3 uA, uA2, uB, uB2;
  varying vec4 vC;
  float bump(float x, float k) { return pow(.5 + .5 * cos(x), k); }
  void main() {
    float own = step(3.5, aInfo.w), edge = step(1.5, mod(aInfo.w, 4.)), lit = mod(aInfo.w, 2.);
    float f = 6.28318 * aInfo.x, th = aInfo.y;
    vec3 p = position + aSide * (.65 * sin(f * 2. + th + uT) + .35 * sin(f * 3. - th * 2. - uT * .7));
    vec4 mv = modelViewMatrix * vec4(p, 1.);
    float v = .30 + 1.25 * bump(f - th * .35 - uT * .8, 4.) + .55 * bump(f * 2. + th * .5 + uT * .3, 6.);
    v = mix(v, 1.15 + .9 * bump(f - uT * .8, 3.), edge) * aInfo.z;
    // Nearer is brighter, so a body's front stands before its back.
    float base = (modelViewMatrix * vec4(0., 0., 0., 1.)).z;
    float near = clamp((mv.z - base) * uSpan + .66, .14, 1.3);
    float hot = smoothstep(.5, 2.3, v);
    vec3 c = mix(mix(uA, uA2, hot), mix(uB, uB2, hot), lit);
    c = mix(c, mix(aHue, uA2, hot * uHot), own);
    float k = v * near * uGain * mix(1., uLitGain * uLevel, lit) * (1. - smoothstep(uFog.x, uFog.y, -mv.z));
    gl_Position = projectionMatrix * mv;
    #ifdef BEAD
      float persp = projectionMatrix[1][1] * uPx * .5;
      float deep = isOrthographic ? 1. : -mv.z;
      float core = persp * uBead * (.0062 + .0052 * hot * hot) * length(modelViewMatrix[0].xyz) / deep;
      float blur = isOrthographic ? 0. : persp * uLens * abs(-mv.z - uFocus) / (deep * uFocus);
      float size = max(1.7, core + blur);
      // The same light over a bigger disc.
      k *= min(1., (core * core + 2.2) / (size * size)) * .8 + .2 * min(1., core / size);
      gl_PointSize = size + .8;
    #endif
    vC = vec4(c, k);
  }
`;
const fragment = /* glsl */ `
  uniform float uInk;
  varying vec4 vC;
  void main() {
    float a = vC.a;
    #ifdef BEAD
      vec2 d = gl_PointCoord * 2. - 1.;
      a *= max(0., exp(-dot(d, d) * 2.6) - .07);
    #endif
    a = min(a, 1.);
    // On dark, light adds up; on white, ink covers.
    gl_FragColor = vec4(vC.rgb * a, a * mix(max(vC.r, max(vC.g, vC.b)), 1., uInk));
  }
`;

/** `coarse`: that many times fewer filaments and beads, each bigger, for pieces shown small. `lens`: how fast things go soft off the focus. `bright`: more or less light than usual. */
export function dots({ coarse = 1, lens = 0.085, bright = 1 } = {}): SharpLook {
  const GAP = GAP_1 * coarse;
  const BEAD = BEAD_1 * coarse;
  const geos: BufferGeometry[] = [];
  const u = {
    uT: { value: 0 }, uPx: { value: 1 }, uFocus: { value: 9 }, uLens: { value: lens }, uBead: { value: 0.6 + 0.4 * coarse }, uSpan: { value: 0.6 }, uLevel: { value: 1 },
    uLitGain: { value: 1.4 }, uFog: { value: new Vector2(1e5, 1e6) }, uInk: { value: 0 }, uHot: { value: 0.5 },
    uA: { value: new Color() }, uA2: { value: new Color() }, uB: { value: new Color() }, uB2: { value: new Color() },
  };
  const gain = { bead: { value: 1 }, line: { value: 1 } };
  const material = (bead: boolean) =>
    new ShaderMaterial({
      vertexShader: vertex.replace('uniform vec2 uFog;', 'uniform vec2 uFog; uniform float uHot;'),
      fragmentShader: fragment,
      uniforms: { ...u, uGain: bead ? gain.bead : gain.line },
      defines: bead ? { BEAD: 1 } : {},
      transparent: true,
      depthTest: false,
      depthWrite: false,
      blending: CustomBlending,
      blendEquation: AddEquation,
      blendSrc: OneFactor,
      blendDst: OneFactor,
    });
  const mats = [material(false), material(true)];

  let seed = 7;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  let count = 0;

  function draw(list: Filament[], lit: boolean, colors?: Sweep['colors']): Group {
    const lines = cloud();
    const beads = cloud();
    const id = count++;
    const hueAt = (s: number): P3 => {
      if (!colors) return [0, 0, 0];
      const x = Math.min(0.9999, s) * (colors.length - 1);
      const c = colors[Math.floor(x)].clone().lerp(colors[Math.floor(x) + 1], x % 1).convertLinearToSRGB();
      return [c.r, c.g, c.b];
    };
    const put = (c: Cloud, p: P3, side: P3, s: number, th: number, own: number, kind: number) => {
      c.pos.push(...p);
      c.side.push(...side);
      c.info.push(s, th, own, kind);
      c.hue.push(...hueAt(s));
    };
    list.forEach(({ pts, edge }, n) => {
      const own = edge ? 1.15 : 0.55 + 0.75 * rnd();
      const kind = (lit ? 1 : 0) + (edge ? 2 : 0) + (colors ? 4 : 0);
      const th = n * 0.42 + id * 1.9;
      const gap = BEAD * (edge ? 0.62 : 1);
      let left = ((n * 0.618034) % 1) * gap;
      for (let i = 1; i < pts.length; i++) {
        const a = pts[i - 1];
        const b = pts[i];
        if (!a || !b) continue;
        put(lines, a.p, a.side, a.s, th, own, kind);
        put(lines, b.p, b.side, b.s, th, own, kind);
        const len = Math.hypot(b.p[0] - a.p[0], b.p[1] - a.p[1], b.p[2] - a.p[2]);
        for (; left < len; left += gap) {
          const k = left / len;
          put(beads, mix(a.p, b.p, k), mix(a.side, b.side, k), a.s + (b.s - a.s) * k, th, own, kind);
        }
        left -= len;
      }
    });
    const group = new Group();
    for (const [i, c] of [lines, beads].entries()) {
      const g = new BufferGeometry();
      g.setAttribute('position', new Float32BufferAttribute(c.pos, 3));
      g.setAttribute('aSide', new Float32BufferAttribute(c.side, 3));
      g.setAttribute('aInfo', new Float32BufferAttribute(c.info, 4));
      g.setAttribute('aHue', new Float32BufferAttribute(c.hue, 3));
      geos.push(g);
      const o = i ? new Points(g, mats[1]) : new LineSegments(g, mats[0]);
      o.frustumCulled = false;
      group.add(o);
    }
    return group;
  }

  const solid = (s: Solid, lit: boolean): Object3D => {
    const inner = draw(filaments(s, GAP), lit);
    inner.applyMatrix4(s.at);
    const g = new Group();
    g.add(inner);
    return g;
  };
  const sweep = (s: Sweep, lit: boolean): Object3D => draw(windings(s, GAP), lit, s.colors);
  // The same geometry again (an eye, a slot): drawn once, shown twice.
  const known = new Map<BufferGeometry, [Object3D, Object3D]>();
  const part = (g: BufferGeometry, lit: boolean): Object3D => {
    const had = known.get(g)?.[lit ? 1 : 0];
    if (had) return had.clone();
    const shape = shapeOf(g);
    const o = !shape ? new Group() : 'solid' in shape ? solid(shape.solid, lit) : sweep(shape.sweep, lit);
    const pair = known.get(g) ?? ([] as unknown as [Object3D, Object3D]);
    pair[lit ? 1 : 0] = o;
    known.set(g, pair);
    g.dispose();
    return o;
  };

  return {
    clear: true,
    build: { ink: (g) => part(g, false), matte: (g) => part(g, false), neon: (g) => part(g, true), glass: (g) => part(g, true) },
    solid,
    sweep,
    fog: (near, far) => u.uFog.value.set(near, far),
    paint(light, accent) {
      const a = accent.clone().convertLinearToSRGB();
      const set = (c: Color, r: number, g: number, b: number) => c.setRGB(r, g, b);
      if (light) {
        set(u.uA.value, 0.27, 0.35, 0.62);
        set(u.uA2.value, 0.09, 0.14, 0.34);
        u.uB.value.copy(a).multiplyScalar(0.86);
        u.uB2.value.copy(a).multiplyScalar(0.7);
      } else {
        set(u.uA.value, 0.36, 0.53, 0.95);
        set(u.uA2.value, 0.74, 0.88, 1);
        u.uB.value.copy(a);
        u.uB2.value.copy(a).lerp(new Color(0.62, 0.86, 1), 0.55);
      }
      u.uInk.value = light ? 1 : 0;
      u.uHot.value = light ? 0.12 : 0.45;
      gain.bead.value = (light ? 1.05 : 1.2) * bright;
      gain.line.value = 0.2 * bright;
      u.uLitGain.value = light ? 1.35 : 1.45;
      for (const m of mats) m.blendDst = light ? OneMinusSrcAlphaFactor : OneFactor;
    },
    frame({ t, level, flash, camera, height }) {
      u.uT.value = 3 + t;
      u.uPx.value = height;
      u.uLevel.value = level * (1 + flash * 0.6);
      u.uFocus.value = Math.max(1, camera.position.length() - 0.45);
    },
    dispose() {
      for (const g of geos) g.dispose();
      for (const m of mats) m.dispose();
    },
  };
}
