// The chrome every 3D piece is made of (black, or silver on dark where a piece has to stand out): the subscription's artwork, the front page's pictures,
// the hero's logo and the pieces around it, and the campaign's gift box.
//
// A mirror is only as good as what it shows, so the studio it reflects is worked out in the shader
// instead of being read from a small blurred picture: soft boxes with a hard edge and a gradient
// inside, a horizon with a dark floor under it, thin strips. Every edge is widened to the size of a
// pixel's own reflection (fwidth), so a highlight on a thin rounded edge stays an even line and never
// crawls as the piece turns. The room is close (uNear), so a flat face shows a sweep of light across
// it and not one even grey.
//
// Two things in the scene show in the metal too: the neon, found per pixel as the reflected ray's
// nearest distance to its lines, and the wall across an opening (the `wall` attribute, polish.ts),
// so the inside of a frame mirrors itself and grows dark with depth.
import { Color, ShaderMaterial, Vector3, type BufferGeometry, type Camera, type Mesh } from 'three';

/** The most neon line pieces one material reflects. */
export const NEON_MAX = 24;

/** A neon line as its corners, in its geometry's own space; kept on the geometry (userData.neon). */
export type NeonPath = { points: readonly Vector3[]; radius: number; /** Its own colour at each point, instead of the neon's. */ colors?: readonly Color[] };

const fragment = /* glsl */ `
  uniform mat4 modelViewMatrix;
  uniform float uNear;    // how much the reflection shifts across a piece: 1 / the room's size
  uniform float uSide;    // 1, or -1 for a room the other way round (the hero turns the other way)
  uniform float uToe;     // how deep the darks are pressed: deeper on white, where grey metal looks dull
  uniform float uAim;     // where the panel on the left stands, so it lies across the faces at rest
  uniform float uBright;  // 0 the dark room, 1 a white one: silver chrome instead of black
  uniform vec3 uTint;
  uniform vec3 uFloor;
  uniform vec3 uGround;   // the colour a satin part has of its own
  uniform vec3 uNeonEdge;
  uniform vec3 uNeonCore;
  uniform float uNeonLevel;
  uniform float uRadius;  // the neon's thickness
  uniform float uSpread;  // how far its light reaches
  uniform vec3 uFrom[NEON];
  uniform vec3 uTo[NEON];
  uniform vec3 uHue[NEON];
  uniform float uPool;    // how strongly the neon's light lies on a satin ground
  uniform int uCount;
  centroid varying vec3 vNormal;
  centroid varying vec3 vAt;
  centroid varying vec3 vObj;
  centroid varying vec3 vObjNormal;
  varying vec3 vWall;
  varying vec3 vSlope; // the normal again, not centroid: only this one's differences between pixels are sound
  #ifdef FOG
    uniform vec3 uFog;
    uniform vec2 uFogRange;
  #endif

  // How much of [lo, hi] a pixel \`w\` wide at x covers: a soft step that keeps thin lines' light even.
  float cover(float x, float lo, float hi, float w) {
    return clamp((min(x + w, hi) - max(x - w, lo)) / (2.0 * w), 0.0, 1.0);
  }

  // A soft box facing the piece from direction n, half sizes \`s\`: x runs along u, y along v.
  // Returns how much of it is seen, and where across it (0 to 1) the ray lands.
  vec3 box(vec3 d, vec3 n, vec3 u, vec3 v, vec2 s, float w) {
    float k = dot(d, n);
    if (k < 0.05) return vec3(0.0);
    vec2 p = vec2(dot(d, u), dot(d, v)) / k;
    float e = w / k + 0.004;
    return vec3(cover(p.x, -s.x, s.x, e) * cover(p.y, -s.y, s.y, e), clamp(p / s * 0.5 + 0.5, 0.0, 1.0));
  }

  // A light's shape across it: sharp where it starts, fading out over its width.
  float fall(float x) { return (1.0 - x) * (1.0 - x); }

  vec3 studio(vec3 d, float w) {
    d.x *= uSide;
    d = normalize(d);
    // The room: near black, a glow gathering above the horizon, and a floor that starts dark there.
    float up = d.y + 0.10 + d.x * 0.10;
    float sky = smoothstep(-w - 0.008, w + 0.008, up);
    float rise = max(up, 0.0);
    vec3 c = mix(uFloor * (0.25 + 1.5 * smoothstep(0.0, -0.9, up)), vec3(0.012, 0.014, 0.018) + vec3(0.150, 0.162, 0.190) * exp(-rise * 6.5), sky);
    vec3 b;
    // Behind and above: the big one the tops mirror, brightest at its far edge.
    b = box(d, vec3(0.0, 0.5547, -0.8321), vec3(1.0, 0.0, 0.0), vec3(0.0, 0.8321, 0.5547), vec2(1.3, 0.30), w);
    c += b.x * mix(0.14, 2.1, b.z * b.z * b.z) * mix(0.55, 1.0, b.y) * vec3(0.97, 0.985, 1.0);
    // Low on the left: a slanted panel and a thin line beside it, so light lies across the faces.
    const vec3 N = vec3(-0.8242, -0.4254, 0.3738);
    const vec3 U = vec3(0.2146, 0.3767, 0.9011);
    const vec3 V = vec3(-0.5241, 0.8230, -0.2192);
    // Both grow out of the dark and sink back into it: a hard-edged band would look printed on.
    b = box(d - U * uAim, N, U, V, vec2(0.150, 1.6), w);
    float bell = smoothstep(0.0, 0.22, b.y) * fall(max(b.y - 0.22, 0.0) / 0.78);
    c += b.x * 2.3 * bell * bell * mix(0.25, 1.0, b.z) * vec3(0.93, 0.965, 1.0);
    b = box(d + U * (0.215 - uAim), N, U, V, vec2(0.030, 1.6), w);
    c += b.x * 0.6 * sin(3.1416 * b.y) * mix(0.25, 1.0, b.z);
    // Right: a tall window the sides mirror, dark at one side.
    b = box(d, vec3(0.8321, 0.0, -0.5547), vec3(0.5547, 0.0, 0.8321), vec3(0.0, 1.0, 0.0), vec2(0.30, 1.1), w);
    c += b.x * (0.05 + 2.0 * fall(1.0 - b.y)) * vec3(0.95, 0.975, 1.0);
    // Overhead, in front: the line of light along every top edge.
    b = box(d, vec3(0.0, 0.8944, 0.4472), vec3(1.0, 0.0, 0.0), vec3(0.0, -0.4472, 0.8944), vec2(1.8, 0.26), w);
    c += b.x * mix(1.6, 5.0, b.z) * vec3(1.0, 0.99, 0.97);
    // Left and a little behind: a line down each rounded edge. A face turned all the way there meets it
    // too, so it is narrow and soft: a sweep across the face, never a white one.
    b = box(d, vec3(-0.9806, 0.0, -0.1961), vec3(0.1961, 0.0, -0.9806), vec3(0.0, 1.0, 0.0), vec2(0.13, 0.9), w);
    c += b.x * 1.7 * pow(sin(3.1416 * b.y), 3.0) * mix(0.35, 1.0, b.z);
    // Low in front, thin and cool: it draws the bottom edges, which would sink into a dark page.
    b = box(d, vec3(0.0, -0.9285, 0.3714), vec3(1.0, 0.0, 0.0), vec3(0.0, 0.3714, 0.9285), vec2(2.4, 0.16), w);
    c += b.x * 0.9 * sin(3.1416 * b.z) * vec3(0.86, 0.92, 1.0);
    // Right, in front, thin.
    b = box(d, vec3(0.8, 0.1, 0.5916), vec3(-0.5946, 0.0, 0.8040), vec3(-0.0804, 0.9950, -0.0595), vec2(0.08, 0.9), w);
    c += b.x * 2.2;
    if (uBright > 0.0) {
      // The white room: light all round, over a floor that falls dark towards a crisp horizon.
      float white = mix(mix(0.03, 1.35, smoothstep(0.0, -0.40, up)), mix(0.55, 1.7, smoothstep(0.0, 0.75, up)), sky);
      // Six dark screens stand all round it (0.95493 is six in a full turn), leaning, each sharp on one side and thinning out to the
      // other, so one crosses every face however the piece turns; one more hangs overhead for the edges.
      float level = max(1.0 - d.y * d.y, 1e-3);
      float turn = atan(d.x, d.z) * 0.95493 + d.y * 0.9 + 0.40 - 0.20 * uSide;
      float e = min(w * 0.95493 / sqrt(level) + 0.01, 0.5);
      float x = fract(turn);
      float screen = (1.0 - smoothstep(0.0, 0.55, x)) * smoothstep(0.0, e, x) + smoothstep(1.0 - e, 1.0, x) * 0.5;
      white *= 1.0 - 0.94 * min(screen, 1.0) * smoothstep(0.0, 0.35, level);
      b = box(d, vec3(0.0, 0.7071, 0.7071), vec3(1.0, 0.0, 0.0), vec3(0.0, -0.7071, 0.7071), vec2(2.2, 0.15), w);
      white *= 1.0 - 0.95 * b.x;
      b = box(d, vec3(0.0, 0.5547, -0.8321), vec3(1.0, 0.0, 0.0), vec3(0.0, 0.8321, 0.5547), vec2(1.6, 0.34), w);
      white *= 1.0 - 0.55 * b.x * fall(b.z);
      c = mix(c, white * vec3(1.18, 1.21, 1.26), uBright);
    }
    return c;
  }

  // The neon as the metal shows it: the ray's nearest distance to each line, then its core and its light.
  vec3 neon(vec3 p, vec3 r, float w) {
    float near = 1e3;
    float at = 0.0;
    vec3 hue = uNeonEdge;
    for (int i = 0; i < NEON; i++) {
      if (i >= uCount) break;
      vec3 d = uTo[i] - uFrom[i];
      vec3 q = p - uFrom[i];
      float b = dot(r, d);
      float c = dot(d, d);
      float f = dot(r, q);
      float e = dot(d, q);
      float s = clamp((e - b * f) / max(c - b * b, 1e-5), 0.0, 1.0);
      float t = max(s * b - f, 0.0);
      s = clamp((e + t * b) / c, 0.0, 1.0);
      float l = length(q + r * t - d * s);
      if (l < near) { near = l; at = t; hue = uHue[i]; }
    }
    float soft = uRadius * 0.25 + w * at;
    float core = 1.0 - smoothstep(uRadius - soft, uRadius + soft, near);
    float hot = 1.0 - smoothstep(0.0, uRadius * 0.75 + soft, near);
    float air = uSpread / (uSpread + near);
    return mix(hue, uNeonCore, hot) * core * 0.9 + hue * air * air * air * 0.55;
  }

  // A satin ground mirrors nothing: its own colour, and the neon's light pooling on it.
  vec3 satin(vec3 p) {
    float near = 1e3;
    for (int i = 0; i < NEON; i++) {
      if (i >= uCount) break;
      vec3 d = uTo[i] - uFrom[i];
      near = min(near, length(p - uFrom[i] - d * clamp(dot(p - uFrom[i], d) / dot(d, d), 0.0, 1.0)));
    }
    float air = uSpread / (uSpread + near);
    return mix(uGround, uNeonEdge, min(air * air * uPool * uNeonLevel, 0.9));
  }

  void main() {
    vec3 n = normalize(vNormal);
    if (!gl_FrontFacing) n = -n;
    vec3 v = normalize(vAt);
    vec3 r = reflect(v, n);
    // A mirror doubles every turn of the surface.
    vec3 slope = normalize(vSlope);
    #ifdef SATIN
      gl_FragColor = vec4(satin(vAt), 1.0);
      #include <colorspace_fragment>
      return;
    #endif
    float w = min(1.3 * (length(dFdx(slope)) + length(dFdy(slope))) + 0.004, 0.6);
    // Across an opening the ray may meet the frame's own other wall: it goes on from there.
    float shut = 0.0;
    vec3 r2 = r;
    vec3 on = normalize(vObjNormal);
    float lean = length(on.xy);
    if (vWall.x > 0.0 && lean > 0.2) {
      vec2 out2 = on.xy / lean;
      vec3 ro = normalize(r * mat3(modelViewMatrix));
      float k = max(dot(ro.xy, out2), 1e-3);
      float z = vObj.z + ro.z * vWall.x / k;
      float e = 0.06 * (vWall.z - vWall.y) + w * vWall.x / k;
      shut = smoothstep(vWall.y - e, vWall.y + e, z) * (1.0 - smoothstep(vWall.z - e, vWall.z + e, z));
      vec3 side = normalize(mat3(modelViewMatrix) * vec3(out2, 0.0));
      r2 = r - 2.0 * dot(r, side) * side;
    }
    vec3 here = vec3(vAt.xy * uNear, 0.0);
    vec3 c = vec3(0.0);
    if (shut < 0.995) c = studio(r + here, w) * (1.0 - shut);
    if (shut > 0.005) c += studio(r2 + here, w * 1.5) * 0.42 * shut;
    float edge = 1.0 - clamp(-dot(v, n), 0.0, 1.0);
    vec3 metal = mix(uTint, vec3(1.0), edge * edge * edge * edge * edge);
    c *= metal;
    if (uCount > 0) {
      vec3 lit = neon(vAt, r, w) * uNeonLevel * mix(metal, vec3(1.0), 0.35);
      // On silver the neon's light has to take the white's place, or it would drown in it.
      c = c * (1.0 - uBright * min(max(lit.r, max(lit.g, lit.b)) * 2.4, 0.95)) + lit * (1.0 + 0.6 * uBright);
    }
    // Deep blacks, then straight up to white with a short shoulder.
    float lum = max(max(c.r, c.g), max(c.b, 1e-4));
    c *= lum / (lum + uToe);
    c = 1.0 - exp(-c * 1.55);
    #ifdef FOG
      c = mix(c, uFog, smoothstep(uFogRange.x, uFogRange.y, -vAt.z));
    #endif
    gl_FragColor = vec4(c, 1.0);
    #include <colorspace_fragment>
  }
`;

const vertex = /* glsl */ `
  attribute vec3 wall;
  centroid varying vec3 vNormal;
  centroid varying vec3 vAt;
  centroid varying vec3 vObj;
  centroid varying vec3 vObjNormal;
  varying vec3 vWall;
  varying vec3 vSlope; // the normal again, not centroid: only this one's differences between pixels are sound
  void main() {
    vec4 at = modelViewMatrix * vec4(position, 1.0);
    vNormal = normalMatrix * normal;
    vAt = at.xyz;
    vObj = position;
    vObjNormal = normal;
    vWall = wall;
    vSlope = vNormal;
    gl_Position = projectionMatrix * at;
  }
`;

type Options = {
  /** How large the piece is in scene units, against the small pieces' (about 3 across): it scales the room. */
  size?: number;
  /** The room the other way round, for a piece that rests turned to the right. */
  mirrored?: boolean;
  /** Satin instead of polished (a ground the polished parts stand out on). */
  satin?: boolean;
  /** Flat marks on a satin ground: silver on dark, black on white, so they always stand out. */
  marks?: boolean;
  /** How much of the white room it mirrors on dark, 0 to 1: silver, for what would sink into the page. On white it stays black. */
  bright?: number;
  /** Sinks into the page with distance. */
  fog?: { near: number; far: number };
};

export class ChromeMaterial extends ShaderMaterial {
  private sources: readonly Mesh[] = [];
  private marks: boolean;
  private bright: number;
  declare defines: Record<string, string | number>;

  constructor({ size = 1, mirrored = false, satin = false, marks = false, bright = 0, fog }: Options = {}) {
    super({
      defines: { NEON: NEON_MAX, ...(fog ? { FOG: '' } : {}), ...(satin ? { SATIN: '' } : {}) },
      toneMapped: false,
      uniforms: {
        uNear: { value: 0.13 / size },
        uSide: { value: mirrored ? -1 : 1 },
        uAim: { value: mirrored ? 0.09 : 0 },
        uToe: { value: 0 },
        uBright: { value: 0 },
        uPool: { value: 0 },
        uHue: { value: Array.from({ length: NEON_MAX }, () => new Color()) },
        uTint: { value: new Color() },
        uGround: { value: new Color() },
        uFloor: { value: new Color() },
        uNeonEdge: { value: new Color() },
        uNeonCore: { value: new Color() },
        uNeonLevel: { value: 1 },
        uRadius: { value: 0.06 * size },
        uSpread: { value: 0.3 * size },
        uFrom: { value: Array.from({ length: NEON_MAX }, () => new Vector3()) },
        uTo: { value: Array.from({ length: NEON_MAX }, () => new Vector3()) },
        uCount: { value: 0 },
        uFog: { value: new Color() },
        uFogRange: { value: { x: fog?.near ?? 0, y: fog?.far ?? 1 } },
      },
      vertexShader: vertex,
      fragmentShader: fragment,
    });
    this.marks = marks;
    this.bright = marks ? 0.8 : bright;
  }

  /** The metal and the neon's colours for the theme in use. */
  paint(light: boolean, neon: { edge: Color; core: Color }) {
    const u = this.uniforms;
    if (this.marks) u.uAim.value = light ? 0.5 : 0;
    u.uToe.value = light ? 0.42 : 0.02;
    u.uBright.value = light ? 0 : this.bright;
    u.uTint.value.set(light ? (this.marks ? 0x4a4c52 : 0xb4b7be) : 0xd4d7de);
    u.uGround.value.set(light ? 0xe3e5ea : 0x05070d);
    u.uPool.value = light ? 0.55 : 0.8;
    u.uFloor.value.set(light ? 0x1a1b1f : 0x1e2129);
    u.uNeonEdge.value.copy(neon.edge);
    u.uNeonCore.value.copy(neon.core);
  }

  /** How brightly the neon burns in the metal. */
  set level(n: number) {
    this.uniforms.uNeonLevel.value = n;
  }

  set fogColor(c: Color) {
    this.uniforms.uFog.value.copy(c);
  }

  /** What to mirror: neon meshes whose geometry carries its line (asNeon); others are left out. */
  mirror(meshes: readonly Mesh[]) {
    this.sources = meshes.filter((m) => m.geometry.userData.neon);
    // The shader looks at as many lines as there are, no more.
    const lines = this.sources.reduce((n, m) => n + (m.geometry.userData.neon as NeonPath).points.length - 1, 0);
    this.defines.NEON = Math.min(NEON_MAX, Math.max(1, lines));
    this.needsUpdate = true;
  }

  /** Puts the neon where it is now, as the camera sees it. Before each draw. */
  track(camera: Camera) {
    const { uFrom, uTo, uHue, uCount, uRadius, uNeonEdge } = this.uniforms;
    camera.updateMatrixWorld();
    let n = 0;
    for (const m of this.sources) {
      const { points, radius, colors } = m.geometry.userData.neon as NeonPath;
      m.updateWorldMatrix(true, false);
      if (!n) uRadius.value = radius * m.matrixWorld.getMaxScaleOnAxis();
      for (let i = 1; i < points.length && n < NEON_MAX; i++, n++) {
        uFrom.value[n].copy(points[i - 1]).applyMatrix4(m.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
        uTo.value[n].copy(points[i]).applyMatrix4(m.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
        uHue.value[n].copy(colors?.[i] ?? uNeonEdge.value);
      }
    }
    uCount.value = n;
  }
}

/** A line thinned to at most \`most\` pieces, for the reflection: evenly spaced along what it was. */
export function thin(points: readonly Vector3[], most: number): Vector3[] {
  if (points.length <= most + 1) return points.map((p) => p.clone());
  return Array.from({ length: most + 1 }, (_, i) => points[Math.round((i * (points.length - 1)) / most)].clone());
}

/** Marks a geometry as neon, so the metal beside it mirrors it. */
export function asNeon<T extends BufferGeometry>(g: T, points: readonly Vector3[], radius: number, colors?: readonly Color[]): T {
  g.userData.neon = { points, radius, colors } satisfies NeonPath;
  return g;
}

/** Moves a neon geometry and its line together. */
export function shift<T extends BufferGeometry>(g: T, x: number, y: number, z = 0): T {
  g.translate(x, y, z);
  const neon = g.userData.neon as NeonPath | undefined;
  if (neon) g.userData.neon = { ...neon, points: neon.points.map((p) => p.clone().add(new Vector3(x, y, z))) };
  return g;
}
