// Vibes for the paint generator: a theme (winter, autumn, chill, neon, …) decides what an animated
// paint is made of. Each vibe has its own colour palettes (used when the colours are random), a pool
// of base layers that change shape while they move, overlays on top (snow, leaves, petals, embers,
// sparkles, light), effects and textures, and a tempo. A paint is composed in layers: a base, at times
// a second field blended into it, 0 to 3 overlays and 0 to 2 effects, all picked by weight from the
// vibe. Pure and seeded: the caller passes the random source.
import type { EngineShadow } from './engine/index.js';

export const VIBES = ['any', 'chill', 'dreamy', 'winter', 'spring', 'summer', 'autumn', 'night', 'galaxy', 'ocean', 'forest', 'storm', 'fire', 'neon', 'candy', 'retro', 'luxury'] as const;
export type Vibe = (typeof VIBES)[number];
export const VIBE_LABEL: Record<Vibe, string> = {
  any: 'Any', chill: 'Chill', dreamy: 'Dreamy', winter: 'Winter', spring: 'Spring', summer: 'Summer', autumn: 'Autumn', night: 'Night', galaxy: 'Galaxy',
  ocean: 'Ocean', forest: 'Forest', storm: 'Storm', fire: 'Fire', neon: 'Neon', candy: 'Candy', retro: 'Retro', luxury: 'Luxury',
};

/** Base layers, by the name the generator's Style menu uses. Every one changes shape while it moves. */
export const BASES = ['molten', 'ink', 'lava', 'cells', 'caustics', 'gas', 'clouds', 'smoke', 'silk', 'marble', 'mesh', 'plasma', 'aurora', 'storm', 'waves', 'linear', 'radial', 'conic', 'stripes'] as const;
export type Base = (typeof BASES)[number];
export const BASE_LABEL: Record<Base, string> = {
  molten: 'Molten metal', ink: 'Flowing ink', lava: 'Lava lamp', cells: 'Living cells', caustics: 'Pool light', gas: 'Glowing gas', clouds: 'Clouds', smoke: 'Smoke',
  silk: 'Silk', marble: 'Marble', mesh: 'Mesh', plasma: 'Plasma', aurora: 'Aurora', storm: 'Storm clouds', waves: 'Waves', linear: 'Linear', radial: 'Radial', conic: 'Conic', stripes: 'Stripes',
};

export type Rand = { f: () => number; between: (a: number, b: number) => number; int: (a: number, b: number) => number; pick: <T>(xs: readonly T[]) => T; chance: (p: number) => boolean };
export type RawLayer = { type: string; name?: string; params: Record<string, unknown>; blend?: string; opacity?: number };
export type RawEffect = { type: string; params: Record<string, unknown> };
type Pal = { colors: { c: string; a: number; w: number }[]; blend: number; loop: boolean };

/** The colours a paint is drawn with. From chosen colours, every one is a tone of them. */
export type Colours = {
  /** A weighted palette of the colours (fresh order each call); `byLight` keeps them dark to light. */
  pal: (o?: { loop?: boolean; byLight?: boolean }) => Pal;
  /** A palette of the given colours with even weights. */
  palOf: (hexes: string[]) => Pal;
  /** The colours as gradient stops, each with its share. */
  stops: () => { at: number; color: string; a: number }[];
  hexes: string[];
  /** A light tint and a deep shade of the colours, the most colourful one, and a near-white for snow and light. */
  light: string;
  dark: string;
  accent: string;
  glow: string;
  /** Lighter tints of every colour, for petals, sparkles and the like. */
  tints: string[];
  /** Whether the colours were chosen (then nothing may add a hue of its own, such as emoji or a hue cycle). */
  chosen: boolean;
};

type Tempo = 'slow' | 'mid' | 'fast';
type W<T> = [number, T][];
type Overlay = 'snow' | 'flakes' | 'leaves' | 'petals' | 'embers' | 'bubbles' | 'rain' | 'sparkles' | 'glints' | 'stars' | 'shine' | 'rays' | 'hearts' | 'notes' | 'fireflies';
type Effect = 'grain' | 'vignette' | 'glow' | 'gloss' | 'cylinder' | 'bevel' | 'chroma' | 'scanlines' | 'lightLeak' | 'haze' | 'ripple' | 'hue';
type VibeDef = {
  palettes: string[][];
  tempo: Tempo;
  durations: number[];
  bases: W<Base>;
  /** Chance of a second field blended over the base, and the blends it may use. */
  second: number;
  blends: string[];
  overlays: W<Overlay>;
  overlayCount: W<number>;
  effects: W<Effect>;
  effectCount: W<number>;
};

const COUNT_SOME: W<number> = [[2, 0], [5, 1], [3, 2]];
const VIBE_DEFS: Record<Exclude<Vibe, 'any'>, VibeDef> = {
  chill: {
    palettes: [['#2b3a55', '#5b7db1', '#9ec5e8', '#d7e9f7', '#7fb7a4'], ['#3d405b', '#81b29a', '#f2cc8f', '#e07a5f', '#f4f1de'], ['#22304a', '#4f6d8f', '#8fb3c9', '#c9dde8'], ['#5e548e', '#9f86c0', '#be95c4', '#e0b1cb']],
    tempo: 'slow', durations: [4, 5, 6],
    bases: [[3, 'ink'], [3, 'mesh'], [2, 'clouds'], [2, 'silk'], [2, 'lava'], [1, 'gas'], [1, 'caustics'], [1, 'aurora']],
    second: 0.4, blends: ['softlight', 'screen'],
    overlays: [[2, 'sparkles'], [1, 'stars'], [1, 'bubbles'], [1, 'shine']], overlayCount: [[4, 0], [4, 1], [1, 2]],
    effects: [[2, 'grain'], [2, 'vignette'], [1, 'glow'], [1, 'gloss']], effectCount: COUNT_SOME,
  },
  dreamy: {
    palettes: [['#cdb4db', '#ffc8dd', '#ffafcc', '#bde0fe', '#a2d2ff'], ['#e2c2ff', '#c2e9fb', '#fbc2eb', '#fff1c1'], ['#b8c0ff', '#e7c6ff', '#ffd6ff', '#c8b6ff']],
    tempo: 'slow', durations: [4, 5, 6],
    bases: [[3, 'mesh'], [2, 'ink'], [2, 'gas'], [2, 'silk'], [2, 'clouds'], [1, 'lava'], [1, 'cells']],
    second: 0.45, blends: ['screen', 'softlight'],
    overlays: [[3, 'sparkles'], [2, 'bubbles'], [2, 'petals'], [1, 'stars'], [1, 'shine']], overlayCount: [[2, 0], [5, 1], [3, 2]],
    effects: [[3, 'glow'], [2, 'gloss'], [1, 'lightLeak']], effectCount: COUNT_SOME,
  },
  winter: {
    palettes: [['#0b1f3a', '#1f4e79', '#6fa8dc', '#cfe2f3', '#ffffff'], ['#16213e', '#0f3460', '#a2d2ff', '#e7f6ff'], ['#2c3e50', '#7f8c9d', '#bdc3c7', '#ecf0f1', '#85c1e9'], ['#14325c', '#5e9fd6', '#bfe3ff', '#eef8ff', '#9ab8d8']],
    tempo: 'slow', durations: [4, 5, 6],
    bases: [[3, 'cells'], [3, 'aurora'], [2, 'clouds'], [2, 'silk'], [1, 'molten'], [1, 'gas'], [1, 'ink']],
    second: 0.3, blends: ['screen', 'softlight'],
    overlays: [[5, 'snow'], [4, 'flakes'], [2, 'sparkles'], [2, 'glints'], [1, 'shine']], overlayCount: [[5, 1], [4, 2], [1, 3]],
    effects: [[2, 'glow'], [2, 'gloss'], [1, 'vignette'], [1, 'grain']], effectCount: COUNT_SOME,
  },
  spring: {
    palettes: [['#ffd6e0', '#ffb3c6', '#b8e0d2', '#d6eadf', '#fff1b6'], ['#f7a8c4', '#fbe7a1', '#a8d8b9', '#9cc5f0'], ['#e8a0bf', '#ba90c6', '#c0dbea', '#fdf4f5'], ['#9bd770', '#f9e07f', '#ffb7c5', '#ffffff']],
    tempo: 'mid', durations: [3, 4, 5],
    bases: [[3, 'mesh'], [2, 'clouds'], [2, 'silk'], [2, 'ink'], [1, 'cells'], [1, 'caustics'], [1, 'lava']],
    second: 0.35, blends: ['softlight', 'screen'],
    overlays: [[6, 'petals'], [2, 'sparkles'], [1, 'bubbles'], [1, 'rays']], overlayCount: [[5, 1], [4, 2]],
    effects: [[2, 'gloss'], [2, 'glow'], [1, 'lightLeak']], effectCount: COUNT_SOME,
  },
  summer: {
    palettes: [['#ff7b54', '#ffb26b', '#ffd56b', '#3fc1c9', '#0f8b8d'], ['#00a8e8', '#7fdbda', '#fce38a', '#f38181'], ['#ff5e5b', '#ffed66', '#00cecb', '#fffffc'], ['#f9c74f', '#f9844a', '#43aa8b', '#4d908e', '#90be6d']],
    tempo: 'mid', durations: [2, 3, 4],
    bases: [[4, 'caustics'], [2, 'plasma'], [2, 'waves'], [2, 'mesh'], [1, 'lava'], [1, 'molten'], [1, 'ink']],
    second: 0.35, blends: ['screen', 'overlay'],
    overlays: [[3, 'rays'], [2, 'shine'], [2, 'bubbles'], [2, 'glints'], [1, 'sparkles']], overlayCount: COUNT_SOME,
    effects: [[2, 'gloss'], [1, 'haze'], [2, 'lightLeak'], [1, 'glow']], effectCount: COUNT_SOME,
  },
  autumn: {
    palettes: [['#5c1a0b', '#a63a12', '#d9692b', '#f2a541', '#f6d07a'], ['#3e2418', '#8c3b1b', '#c4622d', '#e8a33d', '#7a5c2e'], ['#6b2d1f', '#b5451b', '#e07b39', '#d9b26f', '#4f5d2f'], ['#7f2704', '#d94801', '#fd8d3c', '#fdd0a2', '#8c6d31']],
    tempo: 'mid', durations: [3, 4, 5],
    bases: [[2, 'ink'], [2, 'marble'], [2, 'silk'], [2, 'clouds'], [2, 'mesh'], [1, 'smoke'], [1, 'lava']],
    second: 0.35, blends: ['softlight', 'overlay'],
    overlays: [[6, 'leaves'], [1, 'embers'], [1, 'shine'], [1, 'rays']], overlayCount: [[6, 1], [3, 2]],
    effects: [[3, 'lightLeak'], [2, 'grain'], [2, 'vignette'], [1, 'glow']], effectCount: COUNT_SOME,
  },
  night: {
    palettes: [['#0b0c2a', '#1b1f5c', '#3a3f9e', '#8d8ce8', '#e0d9ff'], ['#050816', '#141b41', '#306bac', '#6f9ceb', '#98b9f2'], ['#0d1b2a', '#1b263b', '#415a77', '#778da9', '#e0e1dd']],
    tempo: 'slow', durations: [4, 5, 6],
    bases: [[3, 'gas'], [3, 'aurora'], [2, 'clouds'], [1, 'ink'], [1, 'smoke'], [1, 'cells']],
    second: 0.3, blends: ['screen'],
    overlays: [[5, 'stars'], [2, 'sparkles'], [2, 'fireflies']], overlayCount: [[2, 0], [6, 1], [2, 2]],
    effects: [[2, 'glow'], [2, 'vignette'], [1, 'grain']], effectCount: COUNT_SOME,
  },
  galaxy: {
    palettes: [['#0d0221', '#261447', '#7b2cbf', '#c77dff', '#ff9de2'], ['#03001c', '#301e67', '#5b8fb9', '#b6eada'], ['#10002b', '#3c096c', '#9d4edd', '#e0aaff', '#ff6d00']],
    tempo: 'slow', durations: [4, 5, 6],
    bases: [[4, 'gas'], [2, 'ink'], [2, 'clouds'], [1, 'aurora'], [1, 'smoke']],
    second: 0.4, blends: ['screen'],
    overlays: [[5, 'stars'], [3, 'sparkles'], [1, 'glints']], overlayCount: [[5, 1], [4, 2]],
    effects: [[3, 'glow'], [2, 'vignette'], [1, 'grain']], effectCount: COUNT_SOME,
  },
  ocean: {
    palettes: [['#03256c', '#2541b2', '#1768ac', '#06bee1', '#a9f0ff'], ['#012a4a', '#014f86', '#2a6f97', '#61a5c2', '#a9d6e5'], ['#004e64', '#00a5cf', '#9fffcb', '#25a18e']],
    tempo: 'mid', durations: [3, 4, 5],
    bases: [[4, 'caustics'], [2, 'waves'], [2, 'silk'], [2, 'ink'], [1, 'clouds'], [1, 'cells']],
    second: 0.35, blends: ['screen', 'softlight'],
    overlays: [[4, 'bubbles'], [2, 'glints'], [1, 'shine'], [1, 'rays']], overlayCount: COUNT_SOME,
    effects: [[2, 'gloss'], [1, 'ripple'], [1, 'glow'], [1, 'vignette']], effectCount: COUNT_SOME,
  },
  forest: {
    palettes: [['#0b2014', '#1e4d2b', '#3e7c3a', '#8fbf6a', '#e3f2c1'], ['#283618', '#606c38', '#a3b18a', '#dda15e', '#fefae0'], ['#1b4332', '#2d6a4f', '#52b788', '#b7e4c7', '#f6fff8']],
    tempo: 'slow', durations: [4, 5, 6],
    bases: [[3, 'clouds'], [2, 'ink'], [2, 'silk'], [1, 'marble'], [1, 'cells'], [1, 'aurora'], [1, 'mesh']],
    second: 0.35, blends: ['softlight', 'screen'],
    overlays: [[3, 'fireflies'], [2, 'leaves'], [2, 'rays'], [1, 'sparkles']], overlayCount: [[2, 0], [6, 1], [2, 2]],
    effects: [[2, 'vignette'], [1, 'glow'], [1, 'grain'], [1, 'lightLeak']], effectCount: COUNT_SOME,
  },
  storm: {
    palettes: [['#0b0f19', '#1f2a3a', '#3c4f66', '#7d8ea3', '#c9d6e3'], ['#14121f', '#2e2a45', '#5a5a85', '#a3a3d1'], ['#101418', '#2b3640', '#56687a', '#9fb1c2']],
    tempo: 'fast', durations: [2, 3, 4],
    bases: [[4, 'storm'], [3, 'smoke'], [3, 'clouds'], [1, 'gas'], [1, 'ink']],
    second: 0.3, blends: ['screen', 'softlight'],
    overlays: [[5, 'rain'], [1, 'glints']], overlayCount: [[2, 0], [7, 1]],
    effects: [[2, 'vignette'], [1, 'grain'], [1, 'glow']], effectCount: COUNT_SOME,
  },
  fire: {
    palettes: [['#1a0000', '#7a0a00', '#d62300', '#ff7a00', '#ffd23f'], ['#2b0504', '#a4161a', '#e5383b', '#fb8b24', '#ffe169'], ['#3d0c02', '#9d0208', '#dc2f02', '#f48c06', '#ffba08']],
    tempo: 'fast', durations: [2, 3],
    bases: [[3, 'lava'], [3, 'smoke'], [2, 'ink'], [2, 'clouds'], [1, 'gas'], [1, 'plasma'], [1, 'molten']],
    second: 0.4, blends: ['screen', 'overlay'],
    overlays: [[6, 'embers'], [1, 'glints'], [1, 'sparkles']], overlayCount: [[2, 0], [6, 1], [2, 2]],
    effects: [[3, 'glow'], [2, 'haze'], [1, 'vignette']], effectCount: COUNT_SOME,
  },
  neon: {
    palettes: [['#ff00a0', '#00f0ff', '#7a00ff', '#00ff85', '#120024'], ['#ff2079', '#440bd4', '#04005e', '#e92efb', '#00e5ff'], ['#39ff14', '#ff073a', '#0ff0fc', '#bc13fe', '#0a0a1a']],
    tempo: 'fast', durations: [2, 3],
    bases: [[3, 'plasma'], [3, 'smoke'], [2, 'cells'], [2, 'ink'], [1, 'lava'], [1, 'waves'], [1, 'conic']],
    second: 0.45, blends: ['screen', 'overlay'],
    overlays: [[2, 'glints'], [2, 'sparkles'], [1, 'shine'], [1, 'stars']], overlayCount: COUNT_SOME,
    effects: [[4, 'glow'], [2, 'chroma'], [1, 'scanlines'], [1, 'hue']], effectCount: [[1, 0], [5, 1], [4, 2]],
  },
  candy: {
    palettes: [['#ff8fab', '#ffc2d1', '#a0e7e5', '#b4f8c8', '#fbe7c6'], ['#ff6fb5', '#ffd36e', '#8be8ff', '#c39bff'], ['#f72585', '#ff9ec7', '#fff3b0', '#80ffdb']],
    tempo: 'fast', durations: [2, 3],
    bases: [[3, 'lava'], [3, 'mesh'], [2, 'plasma'], [2, 'cells'], [1, 'stripes'], [1, 'ink']],
    second: 0.3, blends: ['screen', 'softlight'],
    overlays: [[3, 'hearts'], [3, 'sparkles'], [2, 'bubbles'], [1, 'shine']], overlayCount: [[2, 0], [5, 1], [3, 2]],
    effects: [[3, 'gloss'], [2, 'cylinder'], [1, 'glow'], [1, 'hue']], effectCount: COUNT_SOME,
  },
  retro: {
    palettes: [['#2b1055', '#d53a9d', '#ff9a00', '#ffd319', '#00c2ff'], ['#f4a259', '#5b8e7d', '#bc4b51', '#f4e285', '#8cb369'], ['#ff6b35', '#f7c59f', '#efefd0', '#004e89', '#1a659e']],
    tempo: 'mid', durations: [2, 3, 4],
    bases: [[2, 'plasma'], [2, 'waves'], [2, 'stripes'], [2, 'lava'], [1, 'conic'], [1, 'smoke'], [1, 'radial']],
    second: 0.25, blends: ['overlay', 'softlight'],
    overlays: [[1, 'notes'], [1, 'shine'], [1, 'stars']], overlayCount: [[5, 0], [4, 1]],
    effects: [[3, 'scanlines'], [2, 'grain'], [2, 'chroma'], [1, 'vignette']], effectCount: [[1, 0], [5, 1], [4, 2]],
  },
  luxury: {
    palettes: [['#1c1c1c', '#4a3b1a', '#b08d3a', '#e6c66e', '#fff4cc'], ['#0f0f12', '#4b4f58', '#a7adb6', '#e3e6ea', '#ffffff'], ['#2a1a14', '#7a4a33', '#c48a63', '#f0c9a8', '#fff1e6'], ['#101820', '#3a2c5a', '#8e7cc3', '#d9cfff']],
    tempo: 'slow', durations: [3, 4, 5],
    bases: [[6, 'molten'], [3, 'marble'], [2, 'silk'], [1, 'cells']],
    second: 0.2, blends: ['softlight'],
    overlays: [[4, 'shine'], [3, 'glints'], [2, 'sparkles']], overlayCount: [[3, 0], [5, 1], [2, 2]],
    effects: [[3, 'gloss'], [2, 'cylinder'], [1, 'bevel'], [1, 'vignette']], effectCount: COUNT_SOME,
  },
};
/** Fields that work as a second layer blended into the base. */
const SECOND: W<Base> = [[3, 'ink'], [3, 'clouds'], [2, 'smoke'], [2, 'gas'], [2, 'caustics'], [1, 'silk'], [1, 'plasma']];
const GRADIENTS = new Set<Base>(['linear', 'radial', 'conic', 'stripes', 'waves']);

const wpick = <T>(r: Rand, xs: W<T>): T => {
  const tot = xs.reduce((s, x) => s + x[0], 0);
  let k = r.f() * tot;
  for (const [w, v] of xs) if ((k -= w) < 0) return v;
  return xs[xs.length - 1][1];
};
const rd = (v: number, step = 0.01) => Math.round(v / step) * step;
const seed = (r: Rand) => r.int(1, 999);

/** The palettes a vibe draws random colours from. */
export function vibePalette(vibe: Exclude<Vibe, 'any'>, r: Rand): string[] {
  return r.pick(VIBE_DEFS[vibe].palettes);
}
/** A concrete vibe ('any' becomes one at random). */
export const pickVibe = (vibe: Vibe, r: Rand): Exclude<Vibe, 'any'> => (vibe === 'any' ? r.pick(VIBES.slice(1) as Exclude<Vibe, 'any'>[]) : vibe);

// ---- base layers ----
type Sp = () => number;
type Made = { layers: RawLayer[]; effects: RawEffect[] };
const one = (l: RawLayer, effects: RawEffect[] = []): Made => ({ layers: [l], effects });
// Gradients bend and churn with a flow warp on top, so they change shape instead of only sliding.
const bend = (r: Rand, sp: Sp): RawEffect => ({ type: 'flowwarp', params: { amp: rd(r.between(3, 7), 0.5), steps: 1, sx: r.int(2, 4), sy: 1, oct: 2, flow: rd(r.between(0.5, 1), 0.05), speed: sp(), seed: seed(r) } });

function base(b: Base, r: Rand, C: Colours, sp: Sp): Made {
  switch (b) {
    case 'molten':
      return one({ type: 'molten', params: { stops: C.pal({ byLight: true }), sx: r.int(2, 4), sy: 2, melt: rd(r.between(0.6, 1.3), 0.05), bump: rd(r.between(0.6, 1.1), 0.05), shine: rd(r.between(0.5, 0.85)), light: r.int(0, 359), evolve: rd(r.between(0.4, 0.8), 0.05), speed: sp(), seed: seed(r) } });
    case 'ink':
      return one({ type: 'ink', params: { stops: C.pal(), sx: r.int(2, 5), sy: 1, warp: rd(r.between(1.6, 3.6), 0.1), contrast: rd(r.between(1, 1.6), 0.05), evolve: rd(r.between(0.4, 0.9), 0.05), speed: sp(), seed: seed(r) } });
    case 'lava':
      return one({ type: 'lavaLamp', params: { stops: C.pal(), bg: C.dark, bgAlpha: 1, count: r.int(6, 14), size: rd(r.between(0.24, 0.4)), goo: rd(r.between(0.1, 0.3)), glow: rd(r.between(0.2, 0.6)), speed: sp(), seed: seed(r) } });
    case 'cells':
      return one({ type: 'livingCells', params: { stops: C.pal(), mode: r.pick(['glass', 'crystal', 'bubbles']), edgeColor: C.light, edge: rd(r.between(0.03, 0.08), 0.005), cx: r.int(8, 18), cy: r.int(2, 4), wobble: rd(r.between(0.2, 0.4)), speed: sp(), shift: 0, seed: seed(r) } });
    case 'caustics':
      return one({ type: 'liveCaustics', params: { stops: C.pal({ byLight: true }), lightColor: C.glow, sx: r.int(4, 8), sy: 2, sharp: rd(r.between(3, 7), 0.5), intensity: rd(r.between(0.7, 1.1), 0.05), evolve: rd(r.between(0.5, 0.9), 0.05), speed: sp(), seed: seed(r) } });
    case 'gas':
      return one({ type: 'gasCloud', params: { stops: C.pal({ byLight: true }), sx: r.int(3, 6), sy: 2, warp: rd(r.between(0.8, 1.8), 0.05), glow: rd(r.between(0.9, 1.3), 0.05), dark: rd(r.between(0.2, 0.6)), evolve: rd(r.between(0.4, 0.8), 0.05), speed: sp(), seed: seed(r) } });
    case 'clouds':
      return one({ type: 'clouds', params: { stops: C.pal({ byLight: true }), sx: r.int(3, 7), sy: 2, oct: 4, contrast: rd(r.between(1, 1.5), 0.05), flow: rd(r.between(0.5, 1), 0.05), speed: sp(), drift: 0, seed: seed(r) } });
    case 'smoke':
      return one({ type: 'smoke', params: { stops: C.pal({ byLight: true }), sx: r.int(4, 8), sy: 2, oct: 4, contrast: rd(r.between(1.2, 1.9), 0.05), flow: rd(r.between(0.5, 1), 0.05), speed: sp(), drift: 0, seed: seed(r) } });
    case 'silk':
      return one({ type: 'silk', params: { stops: C.pal(), sx: r.int(3, 5), sy: 1, warp: rd(r.between(1.2, 2.4), 0.05), flow: rd(r.between(0.5, 1), 0.05), speed: sp(), sheen: rd(r.between(0.25, 0.55)), seed: seed(r) } });
    case 'marble':
      return one({ type: 'marble', params: { stops: C.pal({ byLight: true }), veins: rd(r.between(2, 4), 0.5), turb: rd(r.between(1.8, 3.2), 0.1), sx: r.int(3, 5), sy: 2, flow: rd(r.between(0.5, 1), 0.05), speed: sp(), seed: seed(r) } });
    case 'mesh':
      return one({ type: 'mesh', params: { stops: C.pal(), soft: rd(r.between(1.6, 3), 0.1), move: rd(r.between(0.25, 0.45)), speed: sp(), seed: seed(r) } });
    case 'plasma':
      return one({ type: 'plasma', params: { stops: C.pal({ loop: true }), freq: rd(r.between(1.5, 3), 0.25), cycles: r.pick([1, 1.5, 2]), speed: sp(), shift: 0 } });
    case 'aurora':
      return { layers: [{ type: 'aurora', params: { stops: C.pal(), height: rd(r.between(0.5, 0.75)), intensity: rd(r.between(1.2, 1.7), 0.05), speed: sp(), seed: seed(r) } }, { type: 'solid', params: { color: C.dark } }].reverse(), effects: [] };
    case 'storm':
      return one({ type: 'thunderstorm', params: { stops: C.pal({ byLight: true }), flashColor: C.glow, flashes: r.int(1, 2), bolt: rd(r.between(0.4, 0.8)), churn: rd(r.between(0.5, 1)), speed: sp(), seed: seed(r) } });
    case 'waves':
      return one({ type: 'waves', params: { stops: C.pal(), count: rd(r.between(1.5, 3), 0.5), amp: rd(r.between(0.08, 0.2)), freq: r.int(2, 3), speed: sp(), flow: 0, mirror: true } }, [bend(r, sp)]);
    case 'linear':
      return one({ type: 'linear', params: { stops: C.stops(), angle: r.pick([0, 45, 90, 135, 160, 180]), count: r.pick([1, 1, 2]), speed: sp(), mirror: true } }, [bend(r, sp)]);
    case 'radial':
      return one({ type: 'radial', params: { stops: C.stops(), cx: rd(r.between(0.3, 0.7)), cy: 0.5, count: r.pick([1, 2]), speed: sp(), mirror: true } }, [bend(r, sp)]);
    case 'conic':
      return one({ type: 'conic', params: { stops: C.stops(), cx: rd(r.between(0.3, 0.7)), cy: 0.5, count: r.pick([1, 2]), speed: sp(), mirror: true } }, [bend(r, sp)]);
    case 'stripes':
      return one({ type: 'linear', name: 'Stripes', params: { stops: C.stops(), angle: r.pick([20, 30, 45, 60, 120]), count: r.int(3, 6), speed: sp(), mirror: false } }, [bend(r, sp)]);
  }
}

// ---- overlays ----
function overlay(o: Overlay, r: Rand, C: Colours, sp: Sp): RawLayer {
  const lightPal = (n = 3) => C.palOf(C.tints.slice(0, n).concat(C.light));
  switch (o) {
    case 'snow':
      return { type: 'particles', name: 'Snow', params: { mode: 'snow', color: C.glow, cell: r.int(9, 14), density: rd(r.between(0.3, 0.55)), size: rd(r.between(1.2, 2), 0.1), speed: sp(), wind: 0, seed: seed(r) }, blend: 'screen' };
    case 'flakes':
      return { type: 'glyph', name: 'Snowflakes', params: { text: r.pick(['❄', '❄❅', '❅❆']), fill: 'solid', pal: C.palOf([C.glow]), layout: 'scatter', count: r.int(6, 12), spread: 1.1, size: 0.3, sizeVar: 0.5, motion: 'fall', mspeed: sp(), spin: r.chance(0.5) ? sp() : 0, glow: 0.35, glowColor: C.light, seed: seed(r) }, opacity: 0.9 };
    case 'leaves':
      return { type: 'glyph', name: 'Leaves', params: { text: !C.chosen && r.chance(0.6) ? '🍂🍁' : '❦❧', fill: 'mixed', pal: C.palOf([C.accent, ...C.tints.slice(0, 2)]), layout: 'scatter', count: r.int(6, 10), spread: 1.1, size: 0.32, sizeVar: 0.45, motion: r.pick(['fall', 'fall', 'wander']), mspeed: sp(), spin: sp(), outline: 0.06, outlineColor: C.dark, glow: 0, seed: seed(r) } };
    case 'petals':
      return { type: 'glyph', name: 'Petals', params: { text: !C.chosen && r.chance(0.4) ? '🌸' : r.pick(['✿', '❀', '✿❀']), fill: 'mixed', pal: lightPal(), layout: 'scatter', count: r.int(8, 14), spread: 1.1, size: 0.26, sizeVar: 0.5, motion: r.pick(['fall', 'wander']), mspeed: sp(), spin: sp(), outline: 0.05, outlineColor: C.dark, glow: 0.2, glowColor: C.light, seed: seed(r) } };
    case 'embers':
      return { type: 'risingEmbers', name: 'Embers', params: { stops: C.pal({ byLight: true }), bgAlpha: 0, cell: r.int(9, 14), density: rd(r.between(0.3, 0.55)), size: rd(r.between(1.1, 1.7), 0.1), sway: rd(r.between(0.3, 0.7)), speed: sp(), seed: seed(r) }, blend: 'add' };
    case 'bubbles':
      return { type: 'particles', name: 'Bubbles', params: { mode: 'bubbles', color: C.light, cell: r.int(10, 16), density: rd(r.between(0.25, 0.45)), size: rd(r.between(1.4, 2.4), 0.1), speed: sp(), wind: 0, seed: seed(r) }, blend: 'screen', opacity: 0.85 };
    case 'rain':
      return { type: 'particles', name: 'Rain', params: { mode: 'rain', color: C.light, cell: r.int(6, 10), density: rd(r.between(0.45, 0.7)), size: rd(r.between(1, 1.6), 0.1), speed: sp(), wind: 0, seed: seed(r) }, blend: 'screen', opacity: 0.8 };
    case 'sparkles':
      return { type: 'sparkles', params: { color: C.glow, density: rd(r.between(0.15, 0.35)), size: rd(r.between(1.8, 3), 0.1), twinkle: r.int(2, 3), seed: seed(r) }, blend: 'add', opacity: 0.9 };
    case 'glints':
      return { type: 'glints', params: { color: C.glow, density: rd(r.between(0.12, 0.25)), rate: r.int(2, 4), seed: seed(r) }, blend: 'add', opacity: rd(r.between(0.55, 0.75)) };
    case 'stars':
      return { type: 'stars', params: { color: C.glow, density: rd(r.between(0.3, 0.5)), speed: sp(), twinkle: 2, seed: seed(r) }, blend: 'screen' };
    case 'shine':
      return { type: 'shine', params: { color: C.glow, angle: r.int(55, 75), width: rd(r.between(0.08, 0.14)), hold: rd(r.between(0.4, 0.55)), intensity: rd(r.between(0.6, 0.85)), double: r.chance(0.2) }, blend: 'screen' };
    case 'rays':
      return { type: 'rays', params: { color: C.light, count: r.int(8, 16), intensity: rd(r.between(0.3, 0.45)), speed: sp() }, blend: 'screen', opacity: 0.8 };
    case 'hearts':
      return { type: 'shape', name: 'Shapes', params: { kind: r.pick(['heart', 'star', 'sparkle', 'heart']), fill: 'mixed', pal: lightPal(4), layout: 'scatter', count: r.int(6, 10), spread: 1.1, size: 0.3, sizeVar: 0.4, motion: r.pick(['rise', 'bounce', 'wander']), mspeed: sp(), glow: 0.3, glowColor: C.light, seed: seed(r) } };
    case 'notes':
      return { type: 'glyph', name: 'Notes', params: { text: '♪♫', fill: 'solid', pal: C.palOf([C.light]), layout: 'scatter', count: r.int(5, 9), spread: 1.1, size: 0.3, sizeVar: 0.4, motion: 'rise', mspeed: sp(), spin: 0, glow: 0.3, glowColor: C.accent, seed: seed(r) }, opacity: 0.85 };
    case 'fireflies':
      return { type: 'sparkles', name: 'Fireflies', params: { color: C.glow, density: rd(r.between(0.12, 0.25)), size: rd(r.between(1.6, 2.4), 0.1), rays: false, twinkle: r.int(1, 2), variety: 0.5, seed: seed(r) }, blend: 'add' };
  }
}

// ---- effects ----
const GROUP: Record<Effect, string> = { grain: 'tex', scanlines: 'tex', chroma: 'tex', vignette: 'dark', glow: 'glow', gloss: 'light', cylinder: 'light', bevel: 'light', lightLeak: 'colour', hue: 'colour', haze: 'warp', ripple: 'warp' };
function effect(e: Effect, r: Rand, C: Colours, sp: Sp): RawEffect {
  switch (e) {
    case 'grain': return { type: 'grain', params: { amount: rd(r.between(0.04, 0.07)) } };
    case 'vignette': return { type: 'vignette', params: { amount: rd(r.between(0.2, 0.35)), size: 0.8 } };
    case 'glow': return { type: 'glow', params: { threshold: rd(r.between(0.55, 0.72)), radius: 2, strength: rd(r.between(0.5, 0.8), 0.05) } };
    case 'gloss': return { type: 'gloss', params: { strength: rd(r.between(0.2, 0.35)), curve: 0.15, soft: 0.04 } };
    case 'cylinder': return { type: 'cylinder', params: { axis: 'h', strength: rd(r.between(0.3, 0.45)), hi: rd(r.between(0.35, 0.55)), pos: 0.28, width: 0.08 } };
    case 'bevel': return { type: 'bevel', params: { strength: 0.5, depth: 3, spin: 0, soft: 1 } };
    case 'chroma': return { type: 'chroma', params: { offset: rd(r.between(0.8, 1.5), 0.1), angle: 0, wobble: 0 } };
    case 'scanlines': return { type: 'scanlines', params: { spacing: 3, dark: rd(r.between(0.18, 0.3)), speed: 0 } };
    case 'lightLeak': return { type: 'lightLeak', params: { stops: C.palOf(C.tints), count: r.int(2, 3), strength: rd(r.between(0.3, 0.45)), speed: sp(), seed: seed(r) } };
    case 'haze': return { type: 'haze', params: { amount: rd(r.between(0.8, 1.6), 0.1), scale: 6, speed: sp() } };
    case 'ripple': return { type: 'ripple', params: { cx: 0.5, cy: 0.5, waves: r.int(5, 8), amp: rd(r.between(1, 2), 0.1), speed: sp() } };
    case 'hue': return { type: 'hue', params: { deg: 0, cycles: 1 } };
  }
}

/** Whole speeds from the range, at the vibe's tempo (calm vibes keep to the slow end). */
function speeds(range: [number, number], tempo: Tempo, r: Rand): Sp {
  const lo = Math.min(range[0], range[1]), hi = Math.max(range[0], range[1]), span = hi - lo;
  const [a, b] = tempo === 'slow' ? [lo, lo + Math.floor(span / 3)] : tempo === 'fast' ? [lo + Math.ceil(span / 2), hi] : [lo, hi];
  return () => r.int(a, b) * (r.chance(0.5) ? 1 : -1);
}

export type Composed = { layers: RawLayer[]; effects: RawEffect[]; duration: number; shadows: EngineShadow[]; vibe: Exclude<Vibe, 'any'>; base: Base };

/**
 * An animated paint's layers and effects for a vibe and colours. `style` forces the base layer
 * ('any' lets the vibe pick it).
 */
export function compose(opts: { vibe: Vibe; style: Base | 'any'; speed: [number, number]; colours: Colours }, r: Rand): Composed {
  const vibe = pickVibe(opts.vibe, r);
  const V = VIBE_DEFS[vibe], C = opts.colours, sp = speeds(opts.speed, V.tempo, r);
  const b = opts.style !== 'any' ? opts.style : wpick(r, V.bases);
  const made = base(b, r, C, sp);
  const layers = [...made.layers], effects = [...made.effects];
  // a second field blended in, for depth and colour play
  if (!GRADIENTS.has(b) && r.chance(V.second)) {
    const pool = SECOND.filter(([, s]) => s !== b);
    const extra = base(wpick(r, pool), r, C, sp).layers.at(-1)!;
    layers.push({ ...extra, blend: r.pick(V.blends), opacity: rd(r.between(0.3, 0.55)) });
  }
  // overlays, each kind once
  const n = wpick(r, V.overlayCount);
  let pool = V.overlays.slice();
  for (let i = 0; i < n && pool.length; i++) {
    const o = wpick(r, pool);
    pool = pool.filter(([, x]) => x !== o);
    layers.push(overlay(o, r, C, sp));
  }
  // effects, one per group; a hue cycle would bring in hues the chosen colours don't have
  const used = new Set<string>(effects.map((e) => (e.type === 'flowwarp' ? 'warp' : '')));
  const m = wpick(r, V.effectCount);
  for (let i = 0; i < m; i++) {
    const avail = V.effects.filter(([, e]) => !used.has(GROUP[e]) && !(C.chosen && e === 'hue'));
    if (!avail.length) break;
    const e = wpick(r, avail);
    used.add(GROUP[e]);
    effects.push(effect(e, r, C, sp));
  }
  return { layers, effects, duration: r.pick(V.durations), shadows: [], vibe, base: b };
}
