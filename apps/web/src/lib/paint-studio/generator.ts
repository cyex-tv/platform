// The paint generator: static gradients or animated pictures, fully random or from chosen colours
// with weights. Pure and seeded: the same settings and seed give the same paint.
//
// From colours, each colour's weight is its share of the paint: of the gradient's length (a band
// per colour, blends split evenly across the boundary) or, for palette layers, of the ramp the
// engine draws. Tonal variants (a little lighter or darker, a hue turned by a few degrees) may be
// added; no other hue ever is.
//
// Animated paints are composed in layers by a vibe (vibes.ts): a base that changes shape while it
// moves, at times a second field blended in, overlays (snow, leaves, sparkles, light) and effects.
// From colours the vibe gives the structure and the colours stay the chosen ones; at random it gives
// the colours too. Random static paints come from the engine's Surprise generator, or from the
// vibe's palettes when one is chosen.
import type { AnimDoc, Engine } from './engine/index.js';
import { hexToRgba, LIMITS, normHex, rgbaToHex, round4, type PaintKind, type PaintShape, type Shadow, type Stop } from './format';
import { engineShadows, importPaint } from './interop';
import { BASES, compose, pickVibe, vibePalette, VIBES, type Colours, type Rand, type Vibe } from './vibes';

export const GEN = {
  coloursMax: 5,
  /** Cycles per loop an animated layer may move at. */
  speedMin: 1,
  speedMax: 6,
  seedMax: 999_999,
  /** How far a tonal variant may go at full variation: lightness (0..1) and hue (degrees). */
  toneLight: 0.14,
  toneHue: 6,
} as const;

export type GenType = 'static' | 'animated';
export type GenMode = 'random' | 'colours';
export const STATIC_STYLES = ['any', 'linear', 'radial', 'stripes'] as const;
export const ANIM_STYLES = ['any', ...BASES] as const;
export type StaticStyle = (typeof STATIC_STYLES)[number];
export type AnimStyle = (typeof ANIM_STYLES)[number];
export type GenColour = { hex: string; weight: number };

export type GenSettings = {
  type: GenType;
  mode: GenMode;
  colours: GenColour[];
  style: StaticStyle | AnimStyle;
  /** The theme an animated paint (or a random one's colours) follows. */
  vibe: Vibe;
  /** 0 = hard bands, 100 = smooth blends. */
  softness: number;
  /** 0 = the exact colours, 100 = the widest tonal variants. */
  variation: number;
  /** Cycles per loop for animated layers, [min, max], whole numbers. */
  speed: [number, number];
  seed: number;
};

/** The gradient part of a static paint (everything but its name and picture). */
export type StaticLook = { kind: Exclude<PaintKind, 'IMAGE'>; angle: number; repeat: boolean; shape: PaintShape; color: string | null; stops: Stop[]; shadows: Shadow[] };
export type Generated =
  | { type: 'static'; seed: number; settings: GenSettings; look: StaticLook }
  | { type: 'animated'; seed: number; settings: GenSettings; doc: AnimDoc; colour: string };

export const defaultSettings = (): GenSettings => ({
  type: 'static',
  mode: 'colours',
  colours: [
    { hex: '#2FBF71', weight: 80 },
    { hex: '#2F6BFF', weight: 20 },
  ],
  style: 'any',
  vibe: 'any',
  softness: 60,
  variation: 30,
  speed: [1, 2],
  seed: 1,
});

// ---- seeds ----

/** A small seeded generator (mulberry32): numbers in [0, 1). */
export function rng(seed: number): () => number {
  let a = seed >>> 0 || 1;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
export const randomSeed = () => 1 + Math.floor(Math.random() * GEN.seedMax);
/** A seed typed by a person: a whole number from 1 to 999.999, or null. */
export function parseSeed(text: string): number | null {
  const n = Number(String(text).replace(/[.\s]/g, ''));
  return Number.isInteger(n) && n >= 1 && n <= GEN.seedMax ? n : null;
}

function kit(seed: number): Rand {
  const f = rng(seed);
  return {
    f,
    between: (a, b) => a + (b - a) * f(),
    int: (a, b) => a + Math.floor((b - a + 1) * f()),
    pick: (xs) => xs[Math.floor(f() * xs.length)],
    chance: (p) => f() < p,
  };
}

// ---- weights ----

/** Weights as fractions summing to 1. Negative or missing weights count as 0; all zero means equal shares. */
export function normaliseWeights(weights: number[]): number[] {
  const w = weights.map((x) => (Number.isFinite(x) && x > 0 ? x : 0));
  const total = w.reduce((s, x) => s + x, 0);
  if (!w.length) return [];
  return total > 0 ? w.map((x) => x / total) : w.map(() => 1 / w.length);
}

/** Whole percentages that sum to exactly 100 (largest remainder), for showing weights. */
export function percentages(weights: number[]): number[] {
  const f = normaliseWeights(weights).map((x) => x * 100);
  const out = f.map(Math.floor);
  let left = 100 - out.reduce((s, x) => s + x, 0);
  const order = f.map((x, i) => ({ i, r: x - Math.floor(x) })).sort((a, b) => b.r - a.r || a.i - b.i);
  for (let k = 0; left > 0 && order.length; k = (k + 1) % order.length, left--) out[order[k].i]++;
  return out;
}

// ---- colour ----

export function hexToHsl(hex: string): [number, number, number] {
  const [r8, g8, b8] = hexToRgba(hex);
  const r = r8 / 255, g = g8 / 255, b = b8 / 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, s, l];
}
export function hslToHex(h: number, s: number, l: number): string {
  const hh = (((h % 360) + 360) % 360) / 360;
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q;
  const ch = (t: number) => {
    t = ((t % 1) + 1) % 1;
    const v = t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p;
    return v * 255;
  };
  return rgbaToHex(ch(hh + 1 / 3), ch(hh), ch(hh - 1 / 3));
}

/** A tonal variant: `amount` -1..1 moves lightness down or up, `turn` -1..1 the hue a few degrees. */
export function tone(hex: string, amount: number, turn = 0): string {
  const [h, s, l] = hexToHsl(hex);
  const l2 = Math.min(0.95, Math.max(0.06, l + amount * GEN.toneLight));
  return hslToHex(h + turn * GEN.toneHue, s, l2);
}

// ---- the ramp: one band per colour, sized by weight ----

export type Ramp = { stops: Stop[]; sources: number[] };
type Band = { src: number; width: number };

/** The bands in a seeded order; the heaviest colour is sometimes split to both ends (same share). */
function bandsOf(weights: number[], r: Rand, maxBands: number): Band[] {
  const w = normaliseWeights(weights);
  const bands: Band[] = w.map((width, src) => ({ src, width })).filter((b) => b.width > 0);
  for (let i = bands.length - 1; i > 0; i--) {
    const j = Math.floor(r.f() * (i + 1));
    [bands[i], bands[j]] = [bands[j], bands[i]];
  }
  if (bands.length >= 2 && bands.length < maxBands && r.chance(0.4)) {
    const heavy = bands.reduce((a, b) => (b.width > a.width ? b : a));
    if (heavy.width >= 0.35) {
      const rest = bands.filter((b) => b !== heavy);
      const half = heavy.width / 2;
      return [{ src: heavy.src, width: half }, ...rest, { src: heavy.src, width: half }];
    }
  }
  return bands;
}

/**
 * Two stops per band (the band's colour held, in two tones when `variation` > 0), blends of
 * `softness` across each boundary, centred on it so each colour keeps its share.
 */
export function ramp(colours: GenColour[], opts: { softness: number; variation: number; maxStops: number }, r: Rand | number): Ramp {
  const rand = typeof r === 'number' ? kit(r) : r;
  const hexes = colours.map((c) => normHex(c.hex)?.slice(0, 7) ?? '#000000');
  const bands = bandsOf(colours.map((c) => c.weight), rand, Math.max(1, Math.floor(opts.maxStops / 2)));
  const soft = Math.min(1, Math.max(0, opts.softness / 100));
  const vary = Math.min(1, Math.max(0, opts.variation / 100));
  const stops: Stop[] = [];
  const sources: number[] = [];
  if (!bands.length) return { stops: [{ at: 0, color: '#000000' }, { at: 1, color: '#000000' }], sources: [0, 0] };
  // a single colour still needs some tone to be a gradient at all
  const v = bands.length === 1 ? Math.max(vary, 0.35) : vary;
  let start = 0;
  bands.forEach((b, i) => {
    const end = i === bands.length - 1 ? 1 : start + b.width;
    const tIn = i === 0 ? 0 : soft * Math.min(b.width, bands[i - 1].width);
    const tOut = i === bands.length - 1 ? 0 : soft * Math.min(b.width, bands[i + 1].width);
    const a0 = start + tIn / 2, a1 = end - tOut / 2;
    const dir = rand.chance(0.5) ? 1 : -1;
    const depth = v * rand.between(0.5, 1);
    const turn = v * rand.between(-1, 1);
    const hex = hexes[b.src];
    stops.push({ at: a0, color: v ? tone(hex, -dir * depth, -turn / 2) : hex }, { at: a1, color: v ? tone(hex, dir * depth, turn / 2) : hex });
    sources.push(b.src, b.src);
    start = end;
  });
  let last = 0;
  for (const s of stops) {
    s.at = Math.max(last, round4(Math.min(1, Math.max(0, s.at))));
    last = s.at;
  }
  return { stops, sources };
}

/** Each source colour's share of a ramp's length: held spans fully, blends split half and half. */
export function rampShares(rp: Ramp, count: number): number[] {
  const out = new Array(count).fill(0);
  const { stops, sources } = rp;
  if (stops.length) {
    out[sources[0]] += stops[0].at;
    out[sources[sources.length - 1]] += 1 - stops[stops.length - 1].at;
  }
  for (let i = 0; i < stops.length - 1; i++) {
    const len = stops[i + 1].at - stops[i].at;
    out[sources[i]] += len / 2;
    out[sources[i + 1]] += len / 2;
  }
  return out;
}

// ---- static ----

const ANGLES = [0, 45, 90, 115, 135, 160, 180, 225, 270];

function staticFromColours(s: GenSettings, r: Rand): StaticLook {
  const style = s.style === 'any' || !(STATIC_STYLES as readonly string[]).includes(s.style) ? r.pick(['linear', 'linear', 'radial', 'stripes'] as const) : (s.style as StaticStyle);
  const stripes = style === 'stripes';
  const rp = ramp(s.colours, { softness: stripes ? Math.min(s.softness, 25) : s.softness, variation: s.variation, maxStops: LIMITS.stopsMax }, r);
  let stops = rp.stops;
  if (stripes) {
    const len = r.pick([0.2, 0.25, 1 / 3, 0.5]);
    stops = stops.map((st) => ({ at: round4(st.at * len), color: st.color }));
  }
  const heaviest = s.colours[normaliseWeights(s.colours.map((c) => c.weight)).reduce((bi, x, i, a) => (x > a[bi] ? i : bi), 0)];
  return {
    kind: style === 'radial' ? 'RADIAL_GRADIENT' : 'LINEAR_GRADIENT',
    angle: style === 'radial' ? 90 : r.chance(0.7) ? r.pick(ANGLES) : r.int(0, 359),
    repeat: stripes,
    shape: style === 'radial' && r.chance(0.5) ? 'ELLIPSE' : 'CIRCLE',
    color: normHex(heaviest?.hex)?.slice(0, 7) ?? null,
    stops,
    shadows: [],
  };
}

function staticRandom(s: GenSettings, PL: Engine): StaticLook {
  if (s.vibe !== 'any') {
    const r = kit(s.seed);
    return staticFromColours({ ...s, colours: randomColours(vibePalette(s.vibe, r), r), style: 'any', softness: r.int(40, 90), variation: r.int(10, 40) }, r);
  }
  const make = (PL as unknown as { Surprise: { makeStatic(seed: number): unknown } }).Surprise.makeStatic;
  for (let i = 0; i < 12; i++) {
    const res = importPaint(make(s.seed + i * 7919));
    if (res.paint.kind !== 'IMAGE' && res.paint.stops.length <= LIMITS.stopsMax && res.warnings.length === 0) {
      const p = res.paint;
      return { kind: p.kind as StaticLook['kind'], angle: p.angle, repeat: p.repeat, shape: p.shape, color: p.stops[0]?.color.slice(0, 7) ?? null, stops: p.stops, shadows: p.shadows };
    }
  }
  return staticFromColours({ ...s, colours: [{ hex: '#FF7A45', weight: 50 }, { hex: '#8F5BFF', weight: 50 }] }, kit(s.seed));
}

// ---- animated ----

const rd = (v: number, step = 0.01) => Math.round(v / step) * step;
const engineStops = (stops: Stop[]) => stops.map((s) => ({ at: s.at, color: s.color.slice(0, 7).toLowerCase(), a: 1 }));
const lc = (hex: string) => hex.slice(0, 7).toLowerCase();
/** The same hue and saturation at another lightness. */
const tint = (hex: string, l: number) => {
  const [h, s] = hexToHsl(hex);
  return lc(hslToHex(h, s, l));
};

/** A weighted palette for the engine: each colour's weight is its `w`, split into two tones when varied. */
function paletteOf(colours: GenColour[], variation: number, softness: number, o: { loop?: boolean; byLight?: boolean }, r: Rand) {
  const w = normaliseWeights(colours.map((c) => c.weight));
  const v = Math.min(1, Math.max(0, variation / 100));
  const out: { c: string; a: number; w: number }[] = [];
  colours.forEach((c, i) => {
    if (!(w[i] > 0)) return;
    const hex = lc(normHex(c.hex) ?? '#000000');
    if (v > 0) {
      const d = v * r.between(0.5, 1), t = v * r.between(-1, 1);
      out.push({ c: lc(tone(hex, -d, -t / 2)), a: 1, w: w[i] / 2 }, { c: lc(tone(hex, d, t / 2)), a: 1, w: w[i] / 2 });
    } else out.push({ c: hex, a: 1, w: w[i] });
  });
  if (o.byLight) out.sort((a, b) => hexToHsl(a.c)[2] - hexToHsl(b.c)[2]);
  else
    for (let i = out.length - 1; i > 0; i--) {
      const j = Math.floor(r.f() * (i + 1));
      [out[i], out[j]] = [out[j], out[i]];
    }
  return { colors: out, blend: Math.min(1, Math.max(0, softness / 100)), loop: !!o.loop };
}

/** What a vibe draws with, from colours and their weights. Every colour is a tone of one of them. */
function coloursOf(s: GenSettings, colours: GenColour[], chosen: boolean, r: Rand): Colours {
  const used = colours.filter((c, i) => normaliseWeights(colours.map((x) => x.weight))[i] > 0);
  const hexes = (used.length ? used : colours).map((c) => lc(normHex(c.hex) ?? '#000000'));
  const byL = [...hexes].sort((a, b) => hexToHsl(a)[2] - hexToHsl(b)[2]);
  const accent = [...hexes].sort((a, b) => hexToHsl(b)[1] - hexToHsl(a)[1])[0];
  return {
    pal: (o = {}) => paletteOf(colours, s.variation, s.softness, o, r),
    palOf: (hs) => ({ colors: hs.map((c) => ({ c: lc(c), a: 1, w: 1 })), blend: 1, loop: false }),
    stops: () => engineStops(ramp(colours, { softness: s.softness, variation: s.variation, maxStops: 12 }, r).stops),
    hexes,
    light: tint(byL[byL.length - 1], Math.max(0.82, hexToHsl(byL[byL.length - 1])[2])),
    dark: tint(byL[0], Math.min(0.14, hexToHsl(byL[0])[2])),
    accent,
    glow: tint(accent, 0.94),
    tints: hexes.map((h) => tint(h, Math.max(0.72, Math.min(0.88, hexToHsl(h)[2] + 0.25)))),
    chosen,
  };
}

/** The darkest of the colours, for a drop shadow. */
const coloursDark = (cs: GenColour[]) => [...cs].sort((a, b) => hexToHsl(a.hex)[2] - hexToHsl(b.hex)[2])[0].hex;

/** Random weights for a palette's colours. */
const randomColours = (hexes: string[], r: Rand): GenColour[] => hexes.map((hex) => ({ hex: hex.toUpperCase(), weight: r.int(30, 100) }));

function docOf(c: ReturnType<typeof compose>): AnimDoc {
  return { name: 'Generated paint', width: 256, height: 64, fps: 25, duration: c.duration, layers: c.layers, effects: c.effects, shadows: c.shadows, groups: [] } as unknown as AnimDoc;
}
const animStyle = (s: GenSettings) => ((BASES as readonly string[]).includes(s.style) ? (s.style as (typeof BASES)[number]) : 'any');

function animatedFromColours(s: GenSettings, r: Rand): { doc: AnimDoc; colour: string } {
  const made = compose({ vibe: s.vibe, style: animStyle(s), speed: s.speed, colours: coloursOf(s, s.colours, true, r) }, r);
  const heaviest = normaliseWeights(s.colours.map((c) => c.weight)).reduce((bi, x, i, a) => (x > a[bi] ? i : bi), 0);
  return { doc: docOf(made), colour: (normHex(s.colours[heaviest]?.hex) ?? '#FFFFFF').slice(0, 7) };
}

/** The params of a layer type that move it (the engine marks them "Cycles per loop"). */
export function speedKeys(PL: Engine, type: string): string[] {
  const def = PL.LAYERS[type] ?? PL.EFFECTS[type];
  return (def?.params ?? []).filter((d) => d.t === 'range' && d.hint === 'Cycles per loop').map((d) => d.k);
}

/** Every moving param of every layer and effect brought inside the speed range (0 stays 0). */
export function clampSpeeds(doc: AnimDoc, range: [number, number], PL: Engine): AnimDoc {
  const lo = Math.max(GEN.speedMin, Math.min(range[0], range[1])), hi = Math.min(GEN.speedMax, Math.max(range[0], range[1]));
  for (const item of [...doc.layers, ...doc.effects]) {
    for (const k of speedKeys(PL, item.type)) {
      const v = item.params[k];
      if (typeof v === 'number' && v !== 0) item.params[k] = Math.sign(v) * Math.min(hi, Math.max(lo, Math.round(Math.abs(v))));
    }
  }
  return doc;
}

/** Random colours (the vibe's, or a colour-harmony palette for any vibe) and a readable composition of them. */
function animatedRandom(s: GenSettings, PL: Engine): { doc: AnimDoc; colour: string } {
  const r = kit(s.seed);
  const S = PL.Surprise;
  let best: { doc: AnimDoc; colour: string; pen: number } | null = null;
  for (let i = 0; i < 4; i++) {
    const vibe = pickVibe(s.vibe, r);
    const hexes = s.vibe === 'any' && r.chance(0.35) ? S.makePalette(r.int(1, 999_999)).hexes : vibePalette(vibe, r);
    const colours = randomColours(hexes, r);
    const t = { ...s, softness: r.int(50, 95), variation: r.int(10, 40) };
    const made = compose({ vibe, style: animStyle(s), speed: s.speed, colours: { ...coloursOf(t, colours, false, r) } }, r);
    const doc = PL.Engine.sanitizeDoc(docOf(made)).doc;
    if (r.chance(0.35)) doc.shadows = [{ x_offset: 0, y_offset: 1, radius: 0, color: PL.hexAlphaToDec(coloursDark(colours), 0.9) }];
    // readable under a name: not too dark or too light, and mostly opaque
    const m = S.measure(doc);
    const pen = !m ? Infinity : Math.max(0, 0.25 - m.luma, m.luma - 0.92) + Math.max(0, 0.6 - m.alpha);
    const heaviest = colours.reduce((bi, c, j, a) => (c.weight > a[bi].weight ? j : bi), 0);
    if (!best || pen < best.pen) best = { doc, colour: colours[heaviest].hex.slice(0, 7), pen };
    if (pen === 0) break;
  }
  return { doc: best!.doc, colour: best!.colour };
}

// ---- the one entry point ----

/** Cleans settings: up to five colours with valid hex, weights 0..100, whole speeds in range. */
export function cleanSettings(s: GenSettings): GenSettings {
  const colours = s.colours
    .slice(0, GEN.coloursMax)
    .map((c) => ({ hex: (normHex(c.hex) ?? '#000000').slice(0, 7), weight: Math.min(100, Math.max(0, Math.round(Number(c.weight) || 0))) }));
  const a = Math.round(Math.min(GEN.speedMax, Math.max(GEN.speedMin, s.speed[0]))), b = Math.round(Math.min(GEN.speedMax, Math.max(GEN.speedMin, s.speed[1])));
  return {
    ...s,
    colours: colours.length ? colours : defaultSettings().colours,
    vibe: (VIBES as readonly string[]).includes(s.vibe) ? s.vibe : 'any',
    softness: Math.min(100, Math.max(0, s.softness)),
    variation: Math.min(100, Math.max(0, s.variation)),
    speed: [Math.min(a, b), Math.max(a, b)],
    seed: Math.min(GEN.seedMax, Math.max(1, Math.round(s.seed) || 1)),
  };
}

/**
 * A paint from settings. From colours it needs nothing else; random paints need the engine
 * (its Surprise generator), and animated ones are cleaned by it when it is given.
 */
export function generate(settings: GenSettings, PL?: Engine | null): Generated {
  const s = cleanSettings(settings);
  if (s.mode === 'random' && !PL) throw new Error('Random paints need the paint engine.');
  if (s.type === 'static') return { type: 'static', seed: s.seed, settings: s, look: s.mode === 'random' ? staticRandom(s, PL!) : staticFromColours(s, kit(s.seed)) };
  const made = s.mode === 'random' ? animatedRandom(s, PL!) : animatedFromColours(s, kit(s.seed));
  // the engine fills in every param a layer didn't set; speeds it filled in are brought into the range too
  const doc = PL ? clampSpeeds(PL.Engine.sanitizeDoc(made.doc).doc, s.speed, PL) : made.doc;
  return { type: 'animated', seed: s.seed, settings: s, doc, colour: made.colour };
}

/** The shadows of a generated animated paint, in the studio's form. */
export const generatedShadows = (g: Generated): Shadow[] => (g.type === 'animated' ? engineShadows(g.doc.shadows) : g.look.shadows);
