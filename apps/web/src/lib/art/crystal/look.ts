// Crystal: every body is one clear, hard-edged prism, and the light really goes through it. For each
// pixel the ray enters a face, bends, bounces off the insides (walls, 45 degree cut edges, front and
// back) and leaves into a studio of a few hard lights. Red bends less than blue, so the edges break
// the light into colours. A lit part has a line of light running inside its walls, and a glow round it.
//
// The outlines the rays run into are kept in one texture (four texels an edge: the edge, the same
// edge on the face, the line of light beside it, what way it looks), so any piece works, bent or open.
// An outline of many edges (a round coin, GitHub's cat) also keeps boxes round every eight in a row:
// a ray skips the edges of a box it misses, which leaves the picture as it is at a fraction of the work.
import {
  BackSide,
  BoxGeometry,
  BufferGeometry,
  Color,
  CustomBlending,
  DataTexture,
  Float32BufferAttribute,
  FloatType,
  FrontSide,
  GLSL3,
  Group,
  Matrix4,
  Mesh,
  NoBlending,
  OneFactor,
  OneMinusSrcAlphaFactor,
  RGBAFormat,
  ShaderMaterial,
  ShapeUtils,
  Vector2,
  Vector3,
  type Object3D,
} from 'three';
import type { SharpLook } from '../look';
import { slowness } from '../pace';
import { partsOf } from '../parts';
import { CUT, CUT_SHARE, inset, rails, reach, type P2, type Solid, type Sweep } from '../shape';

/** How far inside its walls a lit part's light runs, and how far its glow reaches (scene units). */
const CORE = 0.148;
const AIR = 0.62;
/** How far in front of a part a glow laid over its background starts (`glowing`). */
const OVER = 0.2;
/** The outlines' texture: texels across (four an edge), and rows. */
const WIDE = 256;
const ROWS = 64;
/** How many edges fit. */
export const ROOM = (WIDE * ROWS) / 4;
/** Edges to a box, and the rows the boxes take after the edges (two texels each: the edges', their lines of light's). */
export const RUN = 8;
const BOXES = (ROOM / RUN) * 2 / WIDE;

/** Colours a ray is split into, and how often it may bounce; the first is the finest. */
const STEPS = [[6, 11], [4, 8], [3, 6], [3, 4]] as const;
/** The banner draws every 33 ms on purpose; only frames well past that are slow. */
const SLOW_MS = 42;

const vertex = /* glsl */ `
  in vec4 aSolid; // first edge, how many, depth, cut
  in vec4 aInfo;  // lit, which part (0 a prism, 1 a rod), across a rod's face -1 to 1 (a prism: 1 for light along all its ridges), has its own colour
  in vec3 aHue;
  out vec3 vL, vRay, vN, vHue;
  flat out vec4 vS, vI;
  out float vAcross, vFar;
  flat out vec3 vX, vY, vZ, vO; // the part's own axes and origin, as the eye sees them
  flat out float vScale;
  void main() {
    vec4 mv = modelViewMatrix * vec4(position, 1.);
    mat4 back = inverse(modelViewMatrix);
    vL = position;
    vRay = isOrthographic ? (back * vec4(0., 0., -1., 0.)).xyz : position - (back * vec4(0., 0., 0., 1.)).xyz;
    vN = normal;
    vS = aSolid; vI = aInfo; vHue = aHue; vAcross = aInfo.z;
    vScale = length(modelViewMatrix[0].xyz);
    vX = modelViewMatrix[0].xyz / vScale; vY = modelViewMatrix[1].xyz / vScale; vZ = modelViewMatrix[2].xyz / vScale; vO = modelViewMatrix[3].xyz;
    vFar = -mv.z;
    gl_Position = projectionMatrix * mv;
  }
`;

const common = /* glsl */ `
  precision highp sampler2D;
  uniform sampler2D uEdges;
  uniform float uLight, uLevel;
  uniform vec2 uFog;
  uniform vec3 uAccent;
  in vec3 vL, vRay, vN, vHue;
  flat in vec4 vS, vI;
  in float vAcross, vFar;
  flat in vec3 vX, vY, vZ, vO;
  flat in float vScale;
  out vec4 o;
  const float UNIT = 6.757; // the look was drawn on the logo's grid: its units in a scene unit
  vec4 texel(int i, int k) { int n = i * 4 + k; return texelFetch(uEdges, ivec2(n % ${WIDE}, n / ${WIDE}), 0); }
  /** Boxes are only kept for outlines of more edges than one holds. */
  bool many() { return vS.y > ${RUN}.5; }
  vec4 box(int i, int k) { int n = i / ${RUN} * 2 + k; return texelFetch(uEdges, ivec2(n % ${WIDE}, ${ROWS} + n / ${WIDE}), 0); }
  vec3 over(vec3 d) { return 1. / mix(d, vec3(1e-12), equal(d, vec3(0.))); }
  /** Whether a ray (inv: one over its direction) comes within r of the lines of light in a box, no further than far along it. */
  bool passes(vec3 p, vec3 inv, vec4 b, float z, float r, float far) {
    vec3 s = (vec3(b.xy, z) - r - p) * inv, e = (vec3(b.zw, z) + r - p) * inv, lo = min(s, e), hi = max(s, e);
    return max(max(lo.x, lo.y), max(lo.z, 0.)) <= min(min(hi.x, hi.y), min(hi.z, far));
  }
  /** How near (squared) a ray passes a line, looking no further than far along it. */
  float near2(vec3 p, vec3 d, vec3 a, vec3 b, float far) {
    vec3 u = b - a, w = p - a;
    float ud = dot(u, d), uu = dot(u, u), k = uu - ud * ud;
    float s = clamp(k > 1e-6 ? (dot(u, w) - ud * dot(d, w)) / k : 0., 0., 1.);
    float t = clamp(dot(a + u * s - p, d), 0., far);
    s = clamp((dot(p + d * t - a, u)) / max(uu, 1e-8), 0., 1.);
    vec3 q = a + u * s - p - d * t;
    return dot(q, q);
  }
`;

const fragment = /* glsl */ `
  ${common}
  uniform vec3 uBack, uLampA, uLampB;
  uniform float uLamp;
  uniform int uSplit, uBounces;

  float panel(vec3 d, vec3 c, vec3 up, vec2 s, float soft) {
    c = normalize(c);
    vec3 x = normalize(cross(up, c)), y = cross(c, x);
    float k = dot(d, c);
    if (k <= 0.) return 0.;
    vec2 e = smoothstep(s + soft, s - soft, abs(vec2(dot(d, x), dot(d, y)) / k));
    return e.x * e.y;
  }
  vec3 random3(vec3 p) { p = fract(p * vec3(.1031, .1030, .0973)); p += dot(p, p.yxz + 33.33); return fract((p.xxy + p.yxx) * p.zyx); }

  // The studio, as the eye sees it: tall hard lights at the sides, a wide one above, a few small ones.
  vec3 studio(vec3 d) {
    float top = panel(d, vec3(-.3, 1., .45), vec3(0., 0., 1.), vec2(.75, .4), .06), left = panel(d, vec3(-1., .15, .35), vec3(0., 1., 0.), vec2(.16, 1.1), .04),
      right = panel(d, vec3(1., .1, .1), vec3(0., 1., 0.), vec2(.1, .9), .03), back = panel(d, vec3(.35, .45, -1.), vec3(0., 1., 0.), vec2(.12, .5), .03),
      low = panel(d, vec3(.2, -1., .3), vec3(0., 0., 1.), vec2(.7, .16), .06), front = panel(d, vec3(.5, .35, 1.), vec3(0., 1., 0.), vec2(.22, .22), .03);
    // Each fades out at its own sides: cut off hard, one across a whole face is a line through it.
    vec3 cell = d * 4.5 + 7., r = random3(floor(cell)), side = abs(fract(cell) - .5);
    float spark = step(.8, r.x) * smoothstep(.5, .3, max(side.x, max(side.y, side.z))), through = smoothstep(.8, .97, -d.z);
    if (uLight < .5) {
      vec3 c = mix(vec3(.011, .017, .038), vec3(.095, .16, .36), smoothstep(-1., 1., d.y)) + vec3(.10, .16, .34) * pow(max(0., 1. - abs(d.y - .15) * 1.6), 2.);
      c += vec3(.92, .96, 1.) * (top * 1.9 + left * 2.4 + back * 2.6 + front * 1.5) + vec3(.35, .55, 1.) * (right * 2.6 + low * .9) + mix(vec3(.4, .6, 1.), vec3(1.), r.y) * spark * (.2 + r.z * .8);
      return mix(c, uBack * .6, through * .8);
    }
    vec3 c = mix(vec3(.62, .70, .84), vec3(1.), smoothstep(-.7, .7, d.y));
    c = mix(c, vec3(.10, .14, .24), clamp(left * .85 + right * .85 + back * .9 + low * .6, 0., 1.));
    c = mix(mix(c, vec3(1.), top), vec3(.28, .38, .58), spark * r.y * .7);
    return mix(c, uBack, through * .8);
  }
  vec3 seen(vec3 v) { return vX * v.x + vY * v.y + vZ * v.z; }
  /** What a ray leaving the body meets: the studio, and the lit part beside it. */
  vec3 outside(vec3 p, vec3 d) {
    vec3 e = seen(d), c = studio(e);
    if (uLamp > .5 && vI.x < .5) {
      float g = exp(-near2(vO + seen(p) * vScale, e, uLampA, uLampB, 1e3) * 14.) * uLevel;
      c = uLight > .5 ? mix(c, uAccent, min(1., g) * .75) : c + (uAccent * 1.6 + .25 * g) * g;
    }
    return c;
  }

  /** From a point inside along d: how far to the surface, and which way that looks. */
  float surface(vec3 p, vec3 d, out vec3 n) {
    // The end on its own line: a loop that declares two counters is broken by some browsers' shader translators (ANGLE).
    float depth = vS.z, cut = vS.w, best = 1e5;
    n = vec3(0., 0., d.z < 0. ? -1. : 1.);
    if (abs(d.z) > 1e-6) best = ((d.z > 0. ? depth : 0.) - p.z) / d.z;
    int from = int(vS.x + .5), to = from + int(vS.y + .5);
    vec2 inv = over(d).xy;
    for (int c = from; c < to; c += ${RUN}) {
      if (many()) {
        vec4 b = box(c, 0);
        vec2 s = (b.xy - p.xy) * inv, e = (b.zw - p.xy) * inv, lo = min(s, e), hi = max(s, e);
        if (max(max(lo.x, lo.y), 0.) > min(min(hi.x, hi.y), best)) continue;
      }
      int end = min(c + ${RUN}, to);
      for (int i = c; i < end; i++) {
        vec4 w = texel(i, 3);
        vec2 m = w.xy, along = vec2(-m.y, m.x);
        float dr = dot(d.xy, m);
        vec4 e = texel(i, 0);
        float r = dot(p.xy - e.xy, m);
        // Not even near this edge before it is out elsewhere.
        if (max(r, r + dr * best) < -cut - 1e-3) continue;
        if (dr > 1e-6) {
          float t = -r / dr, z = p.z + d.z * t, u = dot(p.xy + d.xy * t - e.xy, along);
          if (t > 1e-5 && t < best && z >= cut && z <= depth - cut && u >= -1e-4 && u <= w.z + 1e-4) { best = t; n = vec3(m, 0.); }
        }
        vec4 f = texel(i, 1);
        for (int k = 0; k < 2; k++) {
          float s = k == 0 ? 1. : -1., g = dr + s * d.z;
          if (g <= 1e-6) continue;
          float edge = k == 0 ? depth - cut : cut, t = -(r + s * (p.z - edge)) / g;
          if (t < 1e-5 || t >= best) continue;
          float up = s * (p.z + d.z * t - edge) / cut;
          if (up < -1e-3 || up > 1.001) continue;
          vec2 q = p.xy + d.xy * t;
          if (dot(q - mix(e.xy, f.xy, up), along) >= -1e-4 && dot(q - mix(e.zw, f.zw, up), along) <= 1e-4) { best = t; n = vec3(m, s) * .70710678; }
        }
      }
    }
    return max(best, 0.);
  }
  /** How near (squared, on the logo's grid) this stretch of a ray passes the line of light inside; past 5 none of it shows. */
  float core(vec3 p, vec3 d, float far) {
    float best = 5. / (UNIT * UNIT), z = vS.z * .5;
    int from = int(vS.x + .5), to = from + int(vS.y + .5);
    vec3 inv = over(d);
    for (int a = from; a < to; a += ${RUN}) {
      if (many() && !passes(p, inv, box(a, 1), z, sqrt(best), far)) continue;
      int end = min(a + ${RUN}, to);
      for (int i = a; i < end; i++) {
        vec4 c = texel(i, 2);
        best = min(best, near2(p, d, vec3(c.xy, z), vec3(c.zw, z), far) * texel(i, 3).w);
      }
    }
    return best * UNIT * UNIT; // (texel 3's w: a thin wall holds a thinner line)
  }
  float fresnel(float c, float ior) { float r = (1. - ior) / (1. + ior); r *= r; return r + (1. - r) * pow(1. - clamp(c, 0., 1.), 5.); }

  vec3 through(vec3 p, vec3 ray, vec3 n, float ior) {
    float lit = vI.x, left = 1.;
    vec3 d = refract(ray, n, 1. / ior), sum = vec3(0.), clear = vec3(1.);
    vec3 dims = uLight > .5 ? mix(vec3(.018, .011, .004), (1. - uAccent) * .34 + vec3(.03, .02, .012), lit) : mix(vec3(.034, .020, .006), (1. - uAccent) * .19, lit);
    p -= n * 1e-4;
    for (int b = 0; b < uBounces; b++) {
      vec3 m;
      float t = surface(p, d, m);
      if (t > 1e4) break;
      if (lit > .5 && b < 5) {
        float e = core(p, d, t);
        sum += clear * left * uLevel * (uLight < .5 ? uAccent * .62 * exp(-e * 2.2) + mix(uAccent, vec3(1.), .6) * .75 * exp(-e * 22.) : uAccent * .16 * exp(-e * 2.) + mix(uAccent, vec3(1.), .5) * .22 * exp(-e * 24.));
      }
      clear *= exp(-dims * t * UNIT);
      p += d * t;
      vec3 out_ = refract(d, -m, ior);
      float f = dot(out_, out_) < .5 ? 1. : fresnel(dot(out_, m), ior);
      if (f < 1.) sum += clear * left * (1. - f) * outside(p, out_);
      left *= f;
      if (left < .02) return sum;
      d = reflect(d, m);
      p -= m * 1e-4;
    }
    return sum + clear * left * (uLight > .5 ? vec3(.62, .71, .86) : vec3(.04, .065, .15));
  }

  void main() {
    vec3 ray = normalize(vRay), n = normalize(vN), col;
    vec3 tone = mix(uAccent, vHue, vI.w);
    float ior = 1.55, line, lit = vI.x;
    if (dot(ray, n) > -.001) n = normalize(n - ray * (dot(ray, n) + .001));
    float f = fresnel(-dot(ray, n), ior), hair = max(.0082, fwidth(vL.z) + fwidth(vL.x) + fwidth(vL.y));
    if (vI.y < .5) {
      col = vec3(0.);
      vec3 all = vec3(0.);
      for (int s = 0; s < uSplit; s++) {
        float w = (float(s) + .5) / float(uSplit);
        vec3 k = max(vec3(0.), 1. - abs(w - vec3(.16, .5, .84)) * 2.9);
        all += k;
        col += k * through(vL, ray, n, ior + (w - .5) * .13);
      }
      col /= all;
      // The ridges, where two faces meet: a hair of light.
      float cut = vS.w, z = min(vL.z, vS.z - vL.z), flat_ = abs(n.z);
      float d = flat_ > .9 ? 1. : flat_ < .1 ? abs(z - cut) : min(z, cut - z);
      if (flat_ > .9) {
        int from = int(vS.x + .5), to = from + int(vS.y + .5);
        for (int c = from; c < to; c += ${RUN}) {
          if (many()) { vec4 b = box(c, 0); if (any(lessThan(vL.xy, b.xy - hair)) || any(greaterThan(vL.xy, b.zw + hair))) continue; }
          int end = min(c + ${RUN}, to);
          for (int i = c; i < end; i++) { vec4 e = texel(i, 1); vec2 u = e.zw - e.xy, q = vL.xy - e.xy; d = min(d, length(q - u * clamp(dot(q, u) / max(dot(u, u), 1e-8), 0., 1.))); }
        }
      }
      if (vI.z > .5 && flat_ < .9) {
        // The ridges at this side's two ends; on a cut edge they lean in with it.
        float up = flat_ < .1 ? 0. : clamp((cut - z) / cut, 0., 1.);
        int from = int(vS.x + .5), to = from + int(vS.y + .5);
        for (int i = from; i < to; i++) {
          vec2 m = texel(i, 3).xy;
          if (dot(normalize(n.xy), m) < .99) continue;
          vec4 e = texel(i, 0), g = texel(i, 1);
          vec2 along = vec2(-m.y, m.x);
          d = min(d, min(abs(dot(vL.xy - mix(e.xy, g.xy, up), along)), abs(dot(vL.xy - mix(e.zw, g.zw, up), along))));
        }
      }
      line = smoothstep(hair, 0., d);
    } else {
      // A rod too thin and winding to trace: light down its middle, the studio on its faces.
      float mid = exp(-vAcross * vAcross * 5.), rim = smoothstep(.72, 1., abs(vAcross));
      vec3 inside = studio(seen(refract(ray, n, 1. / ior)));
      col = lit > .5 || vI.w > .5
        ? (uLight > .5 ? mix(tone, vec3(1.), mid * .3) * (1. - rim * .22) : (tone * (.62 + .6 * mid) + .1 * mid * mid) * uLevel) + inside * tone * .16
        : inside * .8;
      line = rim * .7;
    }
    col = col * (1. - f) + f * outside(vL, reflect(ray, n));
    if (uLight > .5) {
      col = pow(max(col, 0.), vec3(1.12));
      col = mix(col, mix(vec3(.24, .34, .56), tone * .5, lit), line * mix(.55, .8, lit));
      col = mix(vec3(dot(col, vec3(.3, .6, .1))), col, 1.25);
    } else {
      col += mix(vec3(.55, .7, 1.), tone + .35, lit) * line * mix(.72, .5, lit);
      col *= 1.15;
      col /= 1. + max(max(col.r, col.g), col.b) * .28;
      col = pow(clamp(col, 0., 1.), vec3(.8));
    }
    float shown = 1. - smoothstep(uFog.x, uFog.y, vFar);
    o = vec4(clamp(col, 0., 1.) * shown, shown);
  }
`;

// The glow in the air round a lit part: how near the look past it comes to its line of light.
const airFragment = /* glsl */ `
  ${common}
  void main() {
    vec3 ray = normalize(vRay), from = vL - ray * 40.;
    // As far as a glow reaches: its wall is one of the grid's units at most.
    float best = pow(${AIR} + 1. / UNIT, 2.), wall = 0., z = vS.z * .5;
    int a = int(vS.x + .5), b = a + int(vS.y + .5);
    vec3 inv = over(ray);
    for (int k = a; k < b; k += ${RUN}) {
      if (many() && !passes(from, inv, box(k, 1), z, sqrt(best), 1e3)) continue;
      int end = min(k + ${RUN}, b);
      for (int i = k; i < end; i++) {
        vec4 c = texel(i, 2);
        float e = near2(from, ray, vec3(c.xy, z), vec3(c.zw, z), 1e3);
        if (e < best) { best = e; wall = 1. / sqrt(texel(i, 3).w); }
      }
    }
    // Counted from the part's own surface; a thin part gives less of it.
    float d = max(0., sqrt(best) * UNIT - wall), g = (exp(-d * .75) * .34 + exp(-d * 2.2) * .42) * mix(.75, 1., wall) * uLevel;
    float end = 1. - clamp(d / ${(AIR * 6.757).toFixed(3)}, 0., 1.);
    g *= end * end * (1. - smoothstep(uFog.x, uFog.y, vFar)) * mix(.72, .62, uLight);
    o = vec4(uAccent * g, uLight > .5 ? g : g * max(uAccent.r, max(uAccent.g, uAccent.b)));
  }
`;

type V = readonly [number, number, number];

/** `fine`: the first of STEPS to use (0 the finest). */
export function crystal(fine = 0): SharpLook {
  const geos: BufferGeometry[] = [];
  const edges = new Float32Array(WIDE * (ROWS + BOXES) * 4);
  const map = new DataTexture(edges, WIDE, ROWS + BOXES, RGBAFormat, FloatType);
  let used = 0;
  const u = {
    uEdges: { value: map }, uLight: { value: 0 }, uLevel: { value: 1 }, uFog: { value: new Vector2(1e5, 1e6) }, uAccent: { value: new Color() }, uBack: { value: new Color() },
    uLamp: { value: 0 }, uLampA: { value: new Vector3() }, uLampB: { value: new Vector3() }, uSplit: { value: 6 }, uBounces: { value: 11 },
  };
  const body = new ShaderMaterial({ glslVersion: GLSL3, vertexShader: vertex, fragmentShader: fragment, uniforms: u, side: FrontSide, blending: NoBlending });
  const air = new ShaderMaterial({
    glslVersion: GLSL3, vertexShader: vertex, fragmentShader: airFragment, uniforms: u, side: BackSide, transparent: true, depthWrite: false,
    blending: CustomBlending, blendSrc: OneFactor, blendDst: OneMinusSrcAlphaFactor,
  });

  // The same glow laid over what is behind it (shape.ts `glowing`).
  const over = new ShaderMaterial({
    glslVersion: GLSL3, vertexShader: vertex, fragmentShader: airFragment, uniforms: u, side: FrontSide, transparent: true, depthWrite: false,
    blending: CustomBlending, blendSrc: OneFactor, blendDst: OneMinusSrcAlphaFactor,
  });

  let step = 0;
  const settle = (n: number) => {
    step = n;
    [u.uSplit.value, u.uBounces.value] = STEPS[n];
  };
  settle(fine);

  const lamps: { mesh: Mesh; a: Vector3; b: Vector3; size: number }[] = [];

  function finish(g: BufferGeometry, data: { pos: number[]; nor: number[]; info: number[]; hue: number[] }, solid: readonly number[]) {
    const n = data.pos.length / 3;
    g.setAttribute('position', new Float32BufferAttribute(data.pos, 3));
    g.setAttribute('normal', new Float32BufferAttribute(data.nor, 3));
    g.setAttribute('aInfo', new Float32BufferAttribute(data.info, 4));
    g.setAttribute('aHue', new Float32BufferAttribute(data.hue, 3));
    g.setAttribute('aSolid', new Float32BufferAttribute(Array.from({ length: n }, () => solid).flat(), 4));
    geos.push(g);
    return new Mesh(g, body);
  }

  /** The boxes round the edges from `first` on, a hair wider than they are. */
  function boxes(first: number) {
    for (let run = first; run < used; run += RUN)
      for (const [k, points] of [[0, [0, 2, 4, 6]], [1, [8, 10]]] as const) {
        const b = [Infinity, Infinity, -Infinity, -Infinity];
        for (let i = run; i < Math.min(run + RUN, used); i++)
          for (const at of points)
            for (const axis of [0, 1]) {
              const v = edges[i * 16 + at + axis];
              b[axis] = Math.min(b[axis], v - 1e-3);
              b[axis + 2] = Math.max(b[axis + 2], v + 1e-3);
            }
        edges.set(b, (WIDE * ROWS + (run / RUN) * 2 + k) * 4);
      }
  }

  function solid({ outer, holes, depth, at, over: laid, ridges = false, mouth }: Solid, lit: boolean): Object3D {
    const loops = [outer, ...holes];
    const cut = Math.min(CUT, depth * CUT_SHARE, ...loops.map((l, i) => reach(l, i ? -1 : 1, loops, CUT * 2.4) * 0.42));
    // Boxes start on their own eight.
    if (loops.flat().length > RUN) used = Math.ceil(used / RUN) * RUN;
    const first = used;
    const faces: P2[][] = [];
    const pos: number[] = [];
    const nor: number[] = [];
    const quad = (a: V, b: V, c: V, d: V, n: V) => {
      pos.push(...a, ...b, ...c, ...a, ...c, ...d);
      for (let i = 0; i < 6; i++) nor.push(...n);
    };
    loops.forEach((l, i) => {
      const way = i ? -1 : 1;
      const face = inset(l, cut * way);
      const wall = reach(l, way, loops, CORE);
      const light = inset(l, wall * way);
      const thin = Math.min(9, (CORE / wall) ** 2);
      faces.push(face);
      l.forEach((_, j) => {
        const k = (j + 1) % l.length;
        // Always with the body on the left, so an opening's edges run the other way.
        const [s, e] = i ? [k, j] : [j, k];
        const [a, b, fa, fb, ca, cb] = [l[s], l[e], face[s], face[e], light[s], light[e]];
        const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
        const n = [(b[1] - a[1]) / len, -(b[0] - a[0]) / len];
        if (used < ROOM) edges.set([...a, ...b, ...fa, ...fb, ...ca, ...cb, n[0], n[1], len, thin], used++ * 16);
        const p = (q: P2, z: number): V => [q[0], q[1], z];
        const h = Math.SQRT1_2;
        quad(p(a, cut), p(b, cut), p(b, depth - cut), p(a, depth - cut), [n[0], n[1], 0]);
        quad(p(a, depth - cut), p(b, depth - cut), p(fb, depth), p(fa, depth), [n[0] * h, n[1] * h, h]);
        quad(p(fa, 0), p(fb, 0), p(b, cut), p(a, cut), [n[0] * h, n[1] * h, -h]);
      });
    });
    if (used - first > RUN) boxes(first);
    map.needsUpdate = true;
    const v2 = (l: P2[]) => l.map(([x, y]) => new Vector2(x, y));
    /** The flat ends: the front at z = depth, the back at 0. */
    const cap = (openings: P2[][], front: boolean) => {
      const flat = [faces[0], ...openings].flat();
      for (const [a, b, c] of ShapeUtils.triangulateShape(v2(faces[0]), openings.map(v2))) {
        const up = (flat[b][0] - flat[a][0]) * (flat[c][1] - flat[a][1]) - (flat[b][1] - flat[a][1]) * (flat[c][0] - flat[a][0]) > 0;
        for (const i of up === front ? [a, b, c] : [a, c, b]) pos.push(flat[i][0], flat[i][1], front ? depth : 0), nor.push(0, 0, front ? 1 : -1);
      }
    };
    cap(mouth ? [...faces.slice(1), mouth] : faces.slice(1), true);
    cap(faces.slice(1), false);
    const n = pos.length / 3;
    const of = [first, used - first, depth, cut];
    const fill = (k: number, v: readonly number[]) => Array.from({ length: k }, () => v).flat();
    const m = finish(new BufferGeometry(), { pos, nor, info: fill(n, [Number(lit), 0, Number(ridges), 0]), hue: fill(n, [0, 0, 0]) }, of);
    m.applyMatrix4(at);
    const group = new Group();
    group.add(m);
    if (lit) {
      m.geometry.computeBoundingBox();
      const { min, max } = m.geometry.boundingBox!;
      const [w, h] = [max.x - min.x, max.y - min.y];
      // Laid over what is behind it, the glow's front stays close: it must not reach through a wall in front.
      const front = laid ? OVER : AIR;
      const box = new BoxGeometry(w + AIR * 2, h + AIR * 2, depth + AIR + front).translate((min.x + max.x) / 2, (min.y + max.y) / 2, (depth + front - AIR) / 2);
      const count = box.getAttribute('position').count;
      box.setAttribute('aSolid', new Float32BufferAttribute(fill(count, of), 4));
      box.setAttribute('aInfo', new Float32BufferAttribute(fill(count, [1, 0, 0, 0]), 4));
      box.setAttribute('aHue', new Float32BufferAttribute(fill(count, [0, 0, 0]), 3));
      geos.push(box);
      const glow = new Mesh(box, laid ? over : air);
      glow.applyMatrix4(at);
      group.add(glow);
      // A long part's middle line: what the parts beside it take its light from.
      const [cx, cy, z] = [(min.x + max.x) / 2, (min.y + max.y) / 2, depth / 2];
      const r = Math.max(0, Math.abs(w - h) / 2);
      if (Math.max(w, h) > Math.min(w, h) * 2.2) lamps.push({ mesh: m, size: w * h, a: new Vector3(cx - (w > h ? r : 0), cy - (w > h ? 0 : r), z), b: new Vector3(cx + (w > h ? r : 0), cy + (w > h ? 0 : r), z) });
    }
    return group;
  }

  /** A line winding through space: a square rod with light down its middle. */
  function sweep(sw: Sweep, lit: boolean): Object3D {
    const pos: number[] = [];
    const nor: number[] = [];
    const info: number[] = [];
    const hue: number[] = [];
    const r = rails(sw);
    const n = r.length;
    const tint = (i: number): V => {
      if (!sw.colors) return [0, 0, 0];
      const x = Math.min(0.9999, i / (n - 1)) * (sw.colors.length - 1);
      const c = sw.colors[Math.floor(x)].clone().lerp(sw.colors[Math.floor(x) + 1], x % 1).convertLinearToSRGB();
      return [c.r, c.g, c.b];
    };
    const [a, b, c] = [new Vector3(), new Vector3(), new Vector3()];
    const tri = (p: [Vector3, number, V][], out: Vector3) => {
      // Front faces only: wound to look outward.
      const turned = a.subVectors(p[1][0], p[0][0]).cross(b.subVectors(p[2][0], p[0][0])).dot(out) < 0;
      for (const [at, across, h] of turned ? [p[0], p[2], p[1]] : p) {
        pos.push(at.x, at.y, at.z);
        nor.push(out.x, out.y, out.z);
        info.push(Number(lit), 1, across, sw.colors ? 1 : 0);
        hue.push(...h);
      }
    };
    for (let i = 0; i < (sw.closed ? n : n - 1); i++) {
      const j = (i + 1) % n;
      for (let f = 0; f < 4; f++) {
        const e = (f + 1) % 4;
        const [h, k] = [tint(i), tint(j)];
        const q: [Vector3, number, V][] = [[r[i].at[f], -1, h], [r[j].at[f], -1, k], [r[j].at[e], 1, k], [r[i].at[e], 1, h]];
        const out = c.copy(r[i].out[f]);
        tri([q[0], q[1], q[2]], out);
        tri([q[0], q[2], q[3]], out);
      }
    }
    if (!sw.closed)
      for (const i of [0, n - 1]) {
        const along = c.subVectors(sw.pts[i], sw.pts[i ? i - 1 : 1]).normalize();
        const q = r[i].at.map((at): [Vector3, number, V] => [at, 0, tint(i)]);
        tri([q[0], q[1], q[2]], along);
        tri([q[0], q[2], q[3]], along);
      }
    return finish(new BufferGeometry(), { pos, nor, info, hue }, [0, 0, 1, 1]);
  }

  /** Whether a part stands in the scene right now (parts are also made only to be copied). */
  const stands = (o: Object3D) => {
    let at: Object3D = o;
    for (; at.parent; at = at.parent) if (!at.visible) return false;
    return (at as Object3D & { isScene?: boolean }).isScene === true;
  };
  const view = new Matrix4();
  let before = 0;
  const slow = slowness(SLOW_MS);

  return {
    build: partsOf(solid, sweep),
    solid,
    sweep,
    fog: (near, far) => u.uFog.value.set(near, far),
    paint(light, accent) {
      u.uLight.value = light ? 1 : 0;
      u.uAccent.value.copy(accent).convertLinearToSRGB();
      u.uBack.value.setRGB(...(light ? [1, 1, 1] : [0.031, 0.035, 0.047]) as [number, number, number]);
    },
    frame({ level, flash, camera }) {
      u.uLevel.value = level * (1 + flash * 0.6);
      // The largest lit part lights its neighbours.
      let lamp: (typeof lamps)[number] | null = null;
      for (const l of lamps) if ((!lamp || l.size > lamp.size) && stands(l.mesh)) lamp = l;
      u.uLamp.value = lamp ? 1 : 0;
      if (lamp) {
        lamp.mesh.updateWorldMatrix(true, false);
        camera.updateMatrixWorld();
        view.copy(camera.matrixWorld).invert().multiply(lamp.mesh.matrixWorld);
        u.uLampA.value.copy(lamp.a).applyMatrix4(view);
        u.uLampB.value.copy(lamp.b).applyMatrix4(view);
      }
      // Frames keep running long: a coarser picture, for good.
      const now = performance.now();
      const heavy = slow(now - before);
      before = now;
      if (heavy && step < STEPS.length - 1) settle(step + 1);
    },
    dispose() {
      for (const g of geos) g.dispose();
      map.dispose();
      body.dispose();
      air.dispose();
      over.dispose();
    },
  };
}
