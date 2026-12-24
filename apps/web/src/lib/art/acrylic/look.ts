// Lit acrylic: a body is a stack of thin clear sheets with a gap between them. Light runs inside
// each sheet and leaves where it is cut, so every edge draws the outline: a hard bright line, and a
// glow that dies away into the sheet. The front sheet is the brightest; the ones behind it are seen
// through frost, so their lines are softer the further back they are. Nothing is rounded.
import {
  BufferGeometry,
  Color,
  CustomBlending,
  DoubleSide,
  Float32BufferAttribute,
  Group,
  Mesh,
  OneFactor,
  OneMinusSrcAlphaFactor,
  ShaderMaterial,
  ShapeUtils,
  Vector2,
  type Object3D,
} from 'three';
import type { SharpLook } from '../look';
import { away, inset, rails, shapeOf, type P2, type Solid, type Sweep } from '../shape';

/** A sheet's own thickness, and roughly how far apart two are (scene units). */
const SHEET = 0.045;
const APART = 0.15;
/** How far the light reaches into a sheet, and into the air round it. */
const INTO = 0.2;
const AIR = 0.13;

const FACE = 0;
const GLOW = 1;
const CUT = 2;
const HAZE = 3;

type Parts = { pos: number[]; nor: number[]; info: number[]; hue: number[] };

const vertex = /* glsl */ `
  attribute vec4 aInfo; // how far from the edge 0-1, how far forward in the stack 0-1, which part, 1 lit + 2 its own colour
  attribute vec3 aHue;
  varying vec3 vN, vV, vHue;
  varying vec4 vI;
  varying float vFar;
  void main() {
    vec4 mv = modelViewMatrix * vec4(position, 1.);
    vN = normalize(normalMatrix * normal);
    vV = isOrthographic ? vec3(0., 0., 1.) : normalize(-mv.xyz);
    // Turned round, the back of the stack is its front.
    vec3 ahead = normalize(normalMatrix * vec3(0., 0., 1.));
    vI = aInfo;
    vI.y = mix(1. - aInfo.y, aInfo.y, smoothstep(-.25, .25, dot(ahead, vV)));
    vHue = aHue;
    vFar = -mv.z;
    gl_Position = projectionMatrix * mv;
  }
`;
const fragment = /* glsl */ `
  uniform float uLight, uLevel;
  uniform vec2 uFog;
  uniform vec3 uEdge, uGlow, uBody, uLitEdge, uLitGlow, uLitBody;
  varying vec3 vN, vV, vHue;
  varying vec4 vI;
  varying float vFar;
  float box(vec2 p, vec2 at, vec2 half_, float soft) {
    vec2 d = smoothstep(half_ + soft, half_ - soft, abs(p - at));
    return d.x * d.y;
  }
  void main() {
    float lit = mod(vI.w, 2.), own = step(1.5, vI.w), k = vI.y;
    vec3 edge = mix(uEdge, uLitEdge, lit), glow = mix(uGlow, uLitGlow, lit), body = mix(uBody, uLitBody, lit);
    edge = mix(edge, mix(vHue, vec3(1.), .35 * (1. - uLight)), own); glow = mix(glow, vHue, own); body = mix(body, vHue * mix(.5, 1., uLight), own);
    float power = mix(.30, 1., k * k) * mix(1., uLevel, lit);
    float frost = mix(1., .0, k); // how much of the stack's frost lies in front
    vec3 c; float a;
    if (vI.z < .5) {
      // The clear middle: a breath of colour, and a soft box sliding over it as it turns.
      vec3 r = reflect(-vV, normalize(gl_FrontFacing ? vN : -vN));
      float sheen = box(r.xy, vec2(-.62, .34), vec2(.16, .5), .16) + .5 * box(r.xy, vec2(.55, .1), vec2(.05, .7), .06);
      a = mix(.16, .15, uLight) + lit * mix(.14, .22, uLight) + own * .2;
      c = body * a + mix(vec3(.55, .72, 1.), vec3(1.), uLight) * sheen * mix(.10, .5, uLight) * mix(.4, 1., k);
      a += sheen * mix(.06, .5, uLight);
    } else if (vI.z < 1.5) {
      float d = vI.x;
      float line = exp(-d * mix(30., 9., frost)) * mix(.85, .42, frost);
      float run = pow(1. - d, 2.) * exp(-d * 2.2) * mix(.42, .30, frost);
      c = (edge * line + glow * run) * power;
      a = clamp((line + run) * power, 0., 1.);
    } else if (vI.z < 2.5) {
      // The cut: where the light comes out. A cut that faces the eye is seen brightest.
      float face = .55 + .45 * abs(dot(normalize(vN), vV));
      a = power * mix(.62, 1., 1. - frost) * face * mix(1., .9, uLight);
      c = mix(edge, glow, frost * .6) * a;
    } else {
      float d = vI.x;
      float air = pow(1. - d, 2.6) * mix(.10, .20, frost) * power * mix(1., .45, uLight);
      c = glow * air; a = air * mix(.25, 1., uLight);
    }
    float seen = 1. - smoothstep(uFog.x, uFog.y, vFar);
    c *= seen; a *= seen;
    // On dark the light adds up; on white the coloured sheet covers.
    gl_FragColor = vec4(c, clamp(max(a * mix(.55, 1., uLight), mix(max(c.r, max(c.g, c.b)), 0., uLight)), 0., 1.));
  }
`;

export function acrylic(): SharpLook {
  const geos: BufferGeometry[] = [];
  const color = () => ({ value: new Color() });
  const u = { uLight: { value: 0 }, uLevel: { value: 1 }, uFog: { value: new Vector2(1e5, 1e6) }, uEdge: color(), uGlow: color(), uBody: color(), uLitEdge: color(), uLitGlow: color(), uLitBody: color() };
  const mat = new ShaderMaterial({
    vertexShader: vertex,
    fragmentShader: fragment,
    uniforms: u,
    side: DoubleSide,
    transparent: true,
    depthWrite: false,
    blending: CustomBlending,
    blendSrc: OneFactor,
    blendDst: OneMinusSrcAlphaFactor,
  });

  const fresh = (): Parts => ({ pos: [], nor: [], info: [], hue: [] });
  type V = readonly [number, number, number];
  const point = (p: Parts, at: V, n: V, d: number, k: number, part: number, kind: number, hue: V = [0, 0, 0]) => {
    p.pos.push(...at);
    p.nor.push(...n);
    p.info.push(d, k, part, kind);
    p.hue.push(...hue);
  };
  /** Four corners, two of them (a, b) on the edge. */
  const quad = (p: Parts, a: V, b: V, c: V, d: V, n: V, from: number, to: number, k: number, part: number, kind: number, ha?: V, hb?: V) => {
    point(p, a, n, from, k, part, kind, ha); point(p, b, n, from, k, part, kind, hb); point(p, c, n, to, k, part, kind, hb);
    point(p, a, n, from, k, part, kind, ha); point(p, c, n, to, k, part, kind, hb); point(p, d, n, to, k, part, kind, ha);
  };
  const mesh = (p: Parts): Mesh => {
    const g = new BufferGeometry();
    g.setAttribute('position', new Float32BufferAttribute(p.pos, 3));
    g.setAttribute('normal', new Float32BufferAttribute(p.nor, 3));
    g.setAttribute('aInfo', new Float32BufferAttribute(p.info, 4));
    g.setAttribute('aHue', new Float32BufferAttribute(p.hue, 3));
    geos.push(g);
    return new Mesh(g, mat);
  };

  /** How far a glow can run in from each corner before it meets the one from across. */
  const reach = (l: readonly P2[], way: number, loops: readonly (readonly P2[])[], most: number) => {
    let t = most;
    for (; t > 0.02; t *= 0.8) {
      const at = inset(l, t * way);
      if (at.every(([x, y], i) => {
        const [bx, by] = at[(i + 1) % at.length];
        return away((x + bx) / 2, (y + by) / 2, loops) >= t * 0.9;
      })) break;
    }
    return t;
  };

  function solid({ outer, holes, depth, at }: Solid, lit: boolean): Object3D {
    const p = fresh();
    const kind = lit ? 1 : 0;
    const loops = [outer, ...holes];
    const n = Math.max(1, Math.min(5, Math.round(depth / APART) + 1));
    const thick = Math.min(SHEET, depth / (n * 1.6));
    const fill = ShapeUtils.triangulateShape(outer.map(([x, y]) => new Vector2(x, y)), holes.map((h) => h.map(([x, y]) => new Vector2(x, y))));
    const all = loops.flat();
    // How far a line across the wall is from both sides: the glow stops halfway.
    const strips = loops.map((l, i) => {
      const way = i ? -1 : 1;
      const into = reach(l, way, loops, INTO);
      const out = reach(l, -way, loops, AIR);
      return { l, into: inset(l, into * way), k: into / INTO, air: inset(l, -out * way) };
    });
    for (let s = 0; s < n; s++) {
      const k = n === 1 ? 1 : s / (n - 1);
      const z = n === 1 ? depth - thick : (depth - thick) * k;
      const top = z + thick;
      for (const t of fill) for (const i of t) point(p, [all[i][0], all[i][1], top], [0, 0, 1], 1, k, FACE, kind);
      for (const { l, into, k: deep, air } of strips)
        for (let i = 0; i < l.length; i++) {
          const j = (i + 1) % l.length;
          const [a, b] = [l[i], l[j]];
          const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
          const side: V = [(b[1] - a[1]) / len, -(b[0] - a[0]) / len, 0];
          quad(p, [a[0], a[1], z], [b[0], b[1], z], [b[0], b[1], top], [a[0], a[1], top], side, 0, 0, k, CUT, kind);
          quad(p, [a[0], a[1], top], [b[0], b[1], top], [into[j][0], into[j][1], top], [into[i][0], into[i][1], top], [0, 0, 1], 0, deep, k, GLOW, kind);
          quad(p, [a[0], a[1], top], [b[0], b[1], top], [air[j][0], air[j][1], top], [air[i][0], air[i][1], top], [0, 0, 1], 0, 1, k, HAZE, kind);
        }
    }
    const m = mesh(p);
    m.applyMatrix4(at);
    const g = new Group();
    g.add(m);
    return g;
  }

  /** A line winding through space: a square rod, lit from inside. */
  function sweep(sw: Sweep, lit: boolean): Object3D {
    const p = fresh();
    const r = rails(sw);
    const kind = (lit ? 1 : 0) + (sw.colors ? 2 : 0);
    const n = r.length;
    const hue = (i: number): V | undefined => {
      if (!sw.colors) return undefined;
      const x = Math.min(0.9999, i / (n - 1)) * (sw.colors.length - 1);
      const c = sw.colors[Math.floor(x)].clone().lerp(sw.colors[Math.floor(x) + 1], x % 1).convertLinearToSRGB();
      return [c.r, c.g, c.b];
    };
    for (let i = 0; i < (sw.closed ? n : n - 1); i++) {
      const j = (i + 1) % n;
      for (let f = 0; f < 4; f++) {
        const e = (f + 1) % 4;
        const nor = r[i].out[f].toArray() as unknown as V;
        const [a, b] = [r[i].at[f], r[j].at[f]];
        const [d, c] = [r[i].at[e], r[j].at[e]];
        const am = a.clone().lerp(d, 0.5).toArray() as unknown as V;
        const bm = b.clone().lerp(c, 0.5).toArray() as unknown as V;
        const v = (q: typeof a) => q.toArray() as unknown as V;
        // Each face from both its edges to its middle.
        quad(p, v(a), v(b), bm, am, nor, 0, 0.45, 0.85, GLOW, kind, hue(i), hue(j));
        quad(p, v(d), v(c), bm, am, nor, 0, 0.45, 0.85, GLOW, kind, hue(i), hue(j));
        quad(p, v(a), v(b), v(c), v(d), nor, 1, 1, 0.85, FACE, kind, hue(i), hue(j));
      }
    }
    return mesh(p);
  }

  const known = new Map<BufferGeometry, Object3D[]>();
  const part = (g: BufferGeometry, lit: boolean): Object3D => {
    const had = known.get(g)?.[Number(lit)];
    if (had) return had.clone();
    const shape = shapeOf(g);
    const o = !shape ? new Group() : 'solid' in shape ? solid(shape.solid, lit) : sweep(shape.sweep, lit);
    const pair = known.get(g) ?? [];
    pair[Number(lit)] = o;
    known.set(g, pair);
    g.dispose();
    return o;
  };

  return {
    build: { ink: (g) => part(g, false), matte: (g) => part(g, false), neon: (g) => part(g, true), glass: (g) => part(g, true) },
    solid,
    sweep,
    fog: (near, far) => u.uFog.value.set(near, far),
    paint(light, accent) {
      const a = accent.clone().convertLinearToSRGB();
      u.uLight.value = light ? 1 : 0;
      if (light) {
        u.uEdge.value.setRGB(0.3, 0.42, 0.74);
        u.uGlow.value.setRGB(0.5, 0.64, 0.95);
        u.uBody.value.setRGB(0.76, 0.84, 0.97);
        u.uLitEdge.value.copy(a).multiplyScalar(0.74);
        u.uLitGlow.value.copy(a).multiplyScalar(0.92);
        u.uLitBody.value.copy(a).lerp(new Color(1, 1, 1), 0.25);
      } else {
        u.uEdge.value.setRGB(0.86, 0.94, 1);
        u.uGlow.value.setRGB(0.32, 0.52, 1);
        u.uBody.value.setRGB(0.05, 0.08, 0.18);
        u.uLitEdge.value.copy(a).lerp(new Color(0.75, 0.93, 1), 0.68);
        u.uLitGlow.value.copy(a);
        u.uLitBody.value.copy(a).multiplyScalar(0.55);
      }
    },
    frame({ level, flash }) {
      u.uLevel.value = level * (1 + flash * 0.6);
    },
    dispose() {
      for (const g of geos) g.dispose();
      mat.dispose();
    },
  };
}
