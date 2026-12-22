// @ts-nocheck
/* Pack: Living motion. Layers whose shapes change while they move: they grow, fold, split and merge
   over the loop instead of one picture sliding across the paint. Each reads noise with time as a
   third axis (PL.fbm3, which wraps), or moves its parts on whole-cycle paths, so every loop is seamless.
   Same contracts as library.js. */
export default function install(PL) {
  'use strict';
  const { TAU, clamp, fract, mix, smoothstep, wrap, lutAt, hash2, fbm3, evoPeriod, evoZ } = PL;
  const P = PL.P;
  const { colorPrep } = PL.fx;
  const add = (store, id, def) => { if (store[id]) throw new Error('Duplicate layer or effect id: ' + id); def.id = id; def.pack = 'motion'; store[id] = def; };
  const layer = (id, def) => add(PL.LAYERS, id, def);
  const CAT = 'Living motion';
  if (!PL.LAYER_CATS.includes(CAT)) PL.LAYER_CATS.push(CAT);

  const evolve = (d) => P.range('evolve', 'Churn', 0, 1, 0.05, d, 'How much the shapes change over a loop');
  // Time coordinate for this frame, cached on p (t is the same for a whole frame).
  const zOf = (t, p) => {
    if (p._zt !== t) { p._zt = t; p._pz = evoPeriod(Math.max(0.05, p.evolve)); p._z = evoZ(t, p.speed || 1, p._pz); }
    return p._z;
  };
  const tmp = [0, 0, 0, 0];

  // ---- molten metal: a melting surface whose ripples rise, fold and merge, lit as polished metal ----
  layer('molten', {
    name: 'Molten metal', cat: CAT, desc: 'Liquid metal that really melts: its ripples swell, fold and merge while it reflects the light.',
    tags: ['liquid metal', 'chrome', 'mercury', 'molten', 'metal', 'silver', 'gold', 'melt', 'reflective'],
    params: [P.pal('chrome'), P.int('sx', 'Scale x', 1, 16, 4), P.int('sy', 'Scale y', 1, 8, 2), P.range('melt', 'Melt', 0, 2, 0.05, 0.9), P.range('bump', 'Depth', 0.1, 2, 0.05, 0.8), P.range('shine', 'Highlights', 0, 1, 0.01, 0.7), P.range('light', 'Light angle', 0, 360, 1, 300), evolve(0.6), P.speed(1), P.seed(71)],
    prepare(p) { const a = (p.light * Math.PI) / 180; const lx = Math.cos(a) * 0.6, ly = Math.sin(a) * 0.6; p._L = [lx, ly, 0.53]; },
    sample(u, v, t, p, o) {
      const z = zOf(t, p), pz = p._pz, sx = p.sx, sy = p.sy;
      const h = (x, y) => {
        const q = fbm3(x, y, z, sx, sy, pz, 2, p.seed);
        return fbm3(x + p.melt * 1.6 * q, y + p.melt * q, z, sx, sy, pz, 3, p.seed + 3);
      };
      const x = u * sx, y = v * sy, e = 0.04;
      const h0 = h(x, y), hx = h(x + e, y), hy = h(x, y + e);
      // surface normal from the slope, then the view ray reflected off it
      let nx = -((hx - h0) / e) * p.bump * 0.35, ny = -((hy - h0) / e) * p.bump * 0.35;
      const nl = 1 / Math.hypot(nx, ny, 1); nx *= nl; ny *= nl; const nz = nl;
      const rx = 2 * nx * nz, ry = 2 * ny * nz, rz = 2 * nz * nz - 1;
      lutAt(p._stops, clamp(0.5 + ry * 0.9 + (h0 - 0.5) * 0.5 + (v - 0.5) * 0.35), o);
      const L = p._L, s = Math.max(0, rx * L[0] + ry * L[1] + rz * L[2]);
      const spec = Math.pow(s, 28) * p.shine * 1.4, rim = clamp(nz, 0.55, 1); // steep slopes turn darker
      for (let k = 0; k < 3; k++) o[k] = clamp(o[k] * rim + spec);
      return o;
    },
  });

  // ---- lava lamp: blobs that drift, swell, merge and split ----
  layer('lavaLamp', {
    name: 'Lava lamp', cat: CAT, desc: 'Soft blobs that drift, swell, melt into each other and pull apart again.',
    tags: ['lava lamp', 'blobs', 'metaballs', 'goo', 'retro', 'liquid', 'chill'],
    params: [P.pal('lava'), P.color('bg', 'Background', '#1a0710'), P.range('bgAlpha', 'Background opacity', 0, 1, 0.01, 1), P.int('count', 'Blobs', 2, 24, 8), P.range('size', 'Size', 0.1, 0.8, 0.01, 0.32), P.range('goo', 'Softness', 0.02, 0.6, 0.01, 0.18), P.range('glow', 'Glow', 0, 1, 0.01, 0.4), P.speed(1), P.seed(73)],
    prepare(p) {
      colorPrep(['bg'])(p);
      const n = p.count, B = [];
      for (let i = 0; i < n; i++) {
        const r = (k) => hash2(i, k, p.seed);
        B.push({ x0: (i + 0.5) / n, rx: 0.6 / n + r(1) * 0.9 / n, fx: 1 + Math.floor(r(2) * 2), px: r(3), fy: 1 + Math.floor(r(4) * 2), py: r(5), r: p.size * (0.65 + r(6) * 0.6), pr: r(7), c: n === 1 ? 0.5 : i / (n - 1) });
      }
      p._B = B; p._bt = -1;
    },
    sample(u, v, t, p, o, c) {
      const B = p._B;
      if (p._bt !== t) {
        p._bt = t; const sp = p.speed || 1;
        for (const b of B) {
          b.x = b.x0 + b.rx * Math.sin(TAU * (t * sp * b.fx + b.px));
          b.y = 0.5 + 0.38 * Math.sin(TAU * (t * sp * b.fy + b.py));
          const rr = b.r * (1 + 0.28 * Math.sin(TAU * (t * sp + b.pr)));
          b.r2 = rr * rr;
        }
      }
      const A = c.A || 1;
      let f = 0, cw = 0;
      for (const b of B) {
        let dx = (u - b.x) * A; const hw = A / 2; if (dx > hw) dx -= A; else if (dx < -hw) dx += A; // wraps round the paint
        const dy = v - b.y, w = b.r2 / (dx * dx + dy * dy + 1e-4);
        f += w; cw += w * b.c;
      }
      const inside = smoothstep(1 - p.goo, 1 + p.goo, f);
      lutAt(p._stops, clamp(cw / f), tmp);
      const core = clamp((f - 1) * 0.5); // brighter towards the middle of each blob
      for (let k = 0; k < 3; k++) tmp[k] = clamp(tmp[k] * (0.78 + 0.32 * core));
      const halo = p.glow * smoothstep(0.25, 1, f) * (1 - inside);
      const bgA = p.bgAlpha;
      for (let k = 0; k < 3; k++) o[k] = mix(mix(p._bg[k], tmp[k], halo), tmp[k], inside);
      o[3] = clamp(mix(Math.max(bgA, halo), 1, inside));
      return o;
    },
  });

  // ---- ink: fluid marbling from noise warped by noise warped by noise ----
  layer('ink', {
    name: 'Flowing ink', cat: CAT, desc: 'Colours swirl and fold into each other like ink in water, always changing shape.',
    tags: ['ink', 'marble', 'fluid', 'swirl', 'paint', 'smoke', 'liquid', 'psychedelic'],
    params: [P.pal('dusk'), P.int('sx', 'Scale x', 1, 16, 3), P.int('sy', 'Scale y', 1, 8, 1), P.range('warp', 'Swirl', 0, 6, 0.1, 2.6), P.range('contrast', 'Contrast', 0.5, 3, 0.05, 1.3), evolve(0.6), P.speed(1), P.seed(79)],
    sample(u, v, t, p, o) {
      const z = zOf(t, p), pz = p._pz, sx = p.sx, sy = p.sy, x = u * sx, y = v * sy, w = p.warp;
      const qx = fbm3(x, y, z, sx, sy, pz, 2, p.seed), qy = fbm3(x + 5.2, y + 1.3, z, sx, sy, pz, 2, p.seed + 1);
      const rx = fbm3(x + w * qx + 1.7, y + w * qy + 9.2, z, sx, sy, pz, 2, p.seed + 2);
      const ry = fbm3(x + w * qx + 8.3, y + w * qy + 2.8, z, sx, sy, pz, 2, p.seed + 3);
      const f = fbm3(x + w * rx, y + w * ry, z, sx, sy, pz, 3, p.seed + 4);
      return lutAt(p._stops, clamp((f + 0.35 * (rx - 0.5) - 0.5) * p.contrast * 1.6 + 0.5), o);
    },
  });

  // ---- living cells: a cellular pattern whose cells grow, shrink and trade places ----
  layer('livingCells', {
    name: 'Living cells', cat: CAT, desc: 'Cells that breathe: each grows and shrinks as its neighbours push on it. Crystal, bubbles or stained glass.',
    tags: ['cells', 'voronoi', 'crystal', 'stained glass', 'bubbles', 'organic', 'scales', 'ice'],
    params: [P.pal('icyLake'), P.select('mode', 'Look', [['glass', 'Stained glass'], ['crystal', 'Crystal'], ['bubbles', 'Bubbles']], 'glass'), P.color('edgeColor', 'Edge colour', '#ffffff'), P.range('edge', 'Edge width', 0, 0.3, 0.005, 0.05), P.int('cx', 'Cells across', 2, 64, 14), P.int('cy', 'Cells down', 1, 16, 3), P.range('wobble', 'Movement', 0, 0.5, 0.01, 0.32), P.speed(1), P.int('shift', 'Colour shifts per loop', 0, 4, 0), P.seed(83)],
    prepare: colorPrep(['edgeColor']),
    sample(u, v, t, p, o) {
      const x = u * p.cx, y = v * p.cy, ix = Math.floor(x), iy = Math.floor(y), sp = p.speed || 1;
      let f1 = 9, f2 = 9, id = 0;
      for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) {
        const gx = ix + i, gy = iy + j, wx = wrap(gx, p.cx), wy = gy;
        const h1 = hash2(wx, wy, p.seed), h2 = hash2(wx, wy, p.seed + 7), h3 = hash2(wx, wy, p.seed + 11);
        const k = 1 + Math.floor(h3 * 2);
        const px = gx + 0.5 + p.wobble * Math.sin(TAU * (t * sp * k + h1)), py = gy + 0.5 + p.wobble * Math.cos(TAU * (t * sp * k + h2));
        const d = Math.hypot(x - px, y - py);
        if (d < f1) { f2 = f1; f1 = d; id = h3; } else if (d < f2) f2 = d;
      }
      const ci = fract(id + t * p.shift);
      if (p.mode === 'bubbles') {
        lutAt(p._stops, clamp(f1 * 1.1), o);
        const ring = smoothstep(0.35, 0.5, f1) * (1 - smoothstep(0.5, 0.62, f1));
        for (let k = 0; k < 3; k++) o[k] = mix(o[k], p._edgeColor[k], ring * 0.6);
        return o;
      }
      lutAt(p._stops, ci, o);
      if (p.mode === 'crystal') { const s = 0.75 + 0.5 * (0.5 - f1); for (let k = 0; k < 3; k++) o[k] = clamp(o[k] * s); }
      const m = 1 - smoothstep(p.edge * 0.5, p.edge * 0.5 + 0.04, f2 - f1);
      for (let k = 0; k < 3; k++) o[k] = mix(o[k], p._edgeColor[k], m);
      return o;
    },
  });

  // ---- caustics: the bright web of light at the bottom of a pool, always reforming ----
  layer('liveCaustics', {
    name: 'Pool light', cat: CAT, desc: 'The web of light on the floor of a pool: its lines bend, break and join again.',
    tags: ['caustics', 'water', 'pool', 'ocean', 'underwater', 'summer', 'light'],
    params: [P.pal('ocean'), P.color('lightColor', 'Light', '#eaffff'), P.int('sx', 'Scale x', 1, 24, 6), P.int('sy', 'Scale y', 1, 8, 2), P.range('sharp', 'Sharpness', 1, 16, 0.5, 5), P.range('intensity', 'Brightness', 0, 2, 0.05, 1), evolve(0.7), P.speed(1), P.seed(89)],
    prepare: colorPrep(['lightColor']),
    sample(u, v, t, p, o) {
      const z = zOf(t, p), pz = p._pz, x = u * p.sx, y = v * p.sy;
      const a = fbm3(x, y, z, p.sx, p.sy, pz, 3, p.seed), b = fbm3(x + 3.1, y + 7.7, z, p.sx, p.sy, pz, 3, p.seed + 5);
      const r1 = 1 - Math.abs(a * 2 - 1), r2 = 1 - Math.abs(b * 2 - 1);
      const web = Math.pow(clamp(r1 * r2 * 1.15), p.sharp) * p.intensity;
      lutAt(p._stops, clamp(0.25 + 0.5 * v + (a - 0.5) * 0.4), o);
      for (let k = 0; k < 3; k++) o[k] = clamp(o[k] + p._lightColor[k] * web);
      return o;
    },
  });

  // ---- glowing gas that billows and folds ----
  layer('gasCloud', {
    name: 'Glowing gas', cat: CAT, desc: 'Glowing gas clouds that billow and fold in on themselves.',
    tags: ['nebula', 'space', 'galaxy', 'cosmic', 'gas', 'clouds', 'night', 'dreamy'],
    params: [P.pal('galaxy'), P.int('sx', 'Scale x', 1, 16, 4), P.int('sy', 'Scale y', 1, 8, 2), P.range('warp', 'Billow', 0, 3, 0.05, 1.2), P.range('glow', 'Glow', 0, 2, 0.05, 1), P.range('dark', 'Dark gaps', 0, 1, 0.01, 0.45), evolve(0.6), P.speed(1), P.seed(97)],
    sample(u, v, t, p, o) {
      const z = zOf(t, p), pz = p._pz, x = u * p.sx, y = v * p.sy;
      const q = fbm3(x, y, z, p.sx, p.sy, pz, 2, p.seed);
      const n = fbm3(x + p.warp * q, y - p.warp * q * 0.6, z, p.sx, p.sy, pz, 4, p.seed + 2);
      const d = fbm3(x * 2 + 1.3, y * 2, z, p.sx * 2, p.sy * 2, pz, 2, p.seed + 9);
      lutAt(p._stops, clamp((n - 0.25) * 1.6), o);
      const lum = clamp(Math.pow(clamp(n * 1.25), 1.6) * p.glow * (1 - p.dark * smoothstep(0.45, 0.7, d)) * 1.4);
      for (let k = 0; k < 3; k++) o[k] = clamp(o[k] * lum + lum * lum * 0.25);
      return o;
    },
  });
}
