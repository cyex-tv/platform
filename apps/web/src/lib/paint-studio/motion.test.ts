import { describe, expect, it } from 'vitest';
import PL from './engine/index.js';
import type { AnimDoc, Engine } from './engine/index.js';
import { defaultSettings, generate, type GenSettings } from './generator';
import { BASES, VIBES } from './vibes';

const E = PL as unknown as Engine & { LAYERS: Record<string, { draw?: unknown }> };
const settings = (o: Partial<GenSettings> = {}): GenSettings => ({ ...defaultSettings(), type: 'animated', ...o });
const seeds = (n: number) => Array.from({ length: n }, (_, i) => 7 + i * 53);

// Frames are rendered without a canvas: only the per-pixel layers (no shapes, text or sprites).
globalThis.ImageData ??= class {
  data: Uint8ClampedArray;
  constructor(public width: number, public height: number) {
    this.data = new Uint8ClampedArray(width * height * 4);
  }
} as unknown as typeof ImageData;

function frames(doc: AnimDoc, w = 64, h = 16): Uint8ClampedArray[] {
  const d = { ...doc, width: w, height: h };
  const cp = E.Engine.compile(d), n = E.Engine.frameCount(d);
  return Array.from({ length: n }, (_, f) => E.Engine.renderFrame(cp, f).data);
}
const diff = (a: Uint8ClampedArray, b: Uint8ClampedArray) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s += Math.abs(a[i] - b[i]);
  return s / a.length;
};
const one = (type: string, params: Record<string, unknown> = {}) => {
  const doc = E.Engine.blankDoc();
  doc.layers.push(E.Engine.newLayer(type, { params }));
  return doc;
};

describe('layers that change shape', () => {
  // Liquid metal and the other noise layers used to slide one picture round in a circle; now the
  // picture itself changes. A slide keeps the picture's histogram; a change of shape doesn't.
  const EVOLVING = ['molten', 'ink', 'lavaLamp', 'livingCells', 'liveCaustics', 'gasCloud', 'clouds', 'smoke', 'marble', 'silk', 'liquid', 'topo', 'aurora'];

  it('loop without a seam and keep moving', () => {
    for (const id of EVOLVING) {
      const f = frames(one(id));
      let step = 0;
      for (let i = 1; i < f.length; i++) step += diff(f[i], f[i - 1]);
      step /= f.length - 1;
      expect(step, id).toBeGreaterThan(0.5);
      // the last frame leads into the first like any other step
      expect(diff(f[f.length - 1], f[0]), id).toBeLessThan(step * 2.5 + 1);
      expect(diff(f[0], f[f.length >> 1]), id).toBeGreaterThan(step);
    }
  });

  it('change the picture instead of moving it: no shift of frame 0 matches the middle frame', () => {
    for (const id of ['molten', 'liquid', 'clouds', 'ink']) {
      const w = 64, h = 16, f = frames(one(id), w, h), a = f[0], b = f[f.length >> 1];
      let best = Infinity;
      for (let dy = -4; dy <= 4; dy++)
        for (let dx = -16; dx <= 16; dx++) {
          let s = 0, n = 0;
          for (let y = 4; y < h - 4; y++)
            for (let x = 16; x < w - 16; x++) {
              const i = (y * w + x) * 4, j = ((y + dy) * w + (x + dx)) * 4;
              for (let k = 0; k < 3; k++) s += Math.abs(a[j + k] - b[i + k]);
              n += 3;
            }
          best = Math.min(best, s / n);
        }
      expect(best, id).toBeGreaterThan(4);
    }
  });
});

describe('vibes', () => {
  it('make documents the engine keeps whole, for every vibe and base, from colours and at random', () => {
    for (const vibe of VIBES)
      for (const mode of ['colours', 'random'] as const)
        for (const seed of seeds(6)) {
          const g = generate(settings({ vibe, mode, seed }), E);
          if (g.type !== 'animated') throw new Error();
          expect(E.Engine.sanitizeDoc(g.doc).dropped).toBe(0);
          expect(() => E.Engine.compile({ ...g.doc, width: 32, height: 8 })).not.toThrow();
        }
    for (const style of BASES) {
      const g = generate(settings({ style, seed: 99 }), E);
      if (g.type !== 'animated') throw new Error();
      expect(E.Engine.sanitizeDoc(g.doc).dropped).toBe(0);
    }
  });

  it('layer more than one thing: overlays and effects come with most paints', () => {
    let layered = 0;
    const all = seeds(60);
    for (const seed of all) {
      const g = generate(settings({ seed }), E);
      if (g.type !== 'animated') throw new Error();
      if (g.doc.layers.length + g.doc.effects.length > 1) layered++;
    }
    expect(layered / all.length).toBeGreaterThan(0.75);
  });

  it('follow their theme: winter brings snow, autumn leaves, spring petals, fire embers', () => {
    const has = (vibe: GenSettings['vibe'], test: (types: string[], names: string[]) => boolean) => {
      let n = 0;
      for (const seed of seeds(30)) {
        const g = generate(settings({ vibe, seed }), E);
        if (g.type !== 'animated') throw new Error();
        if (test(g.doc.layers.map((l) => l.type), g.doc.layers.map((l) => l.name ?? ''))) n++;
      }
      return n / 30;
    };
    expect(has('winter', (_, n) => n.includes('Snow') || n.includes('Snowflakes'))).toBeGreaterThan(0.6);
    expect(has('autumn', (_, n) => n.includes('Leaves'))).toBeGreaterThan(0.6);
    expect(has('spring', (_, n) => n.includes('Petals'))).toBeGreaterThan(0.6);
    expect(has('fire', (t) => t.includes('risingEmbers'))).toBeGreaterThan(0.5);
  });

  it('keep chosen colours: no emoji and no hue cycle from colours', () => {
    for (const vibe of VIBES)
      for (const seed of seeds(8)) {
        const g = generate(settings({ vibe, seed }), E);
        if (g.type !== 'animated') throw new Error();
        expect(g.doc.effects.some((e) => e.type === 'hue')).toBe(false);
        for (const l of g.doc.layers) if (typeof l.params.text === 'string') expect(l.params.text).not.toMatch(/\p{Emoji_Presentation}|\uFE0F/u); // colour emoji keep their own colours
      }
  });

  it('read under a name at random: neither too dark nor too light', () => {
    for (const vibe of ['night', 'winter', 'candy', 'luxury'] as const)
      for (const seed of seeds(4)) {
        const g = generate(settings({ vibe, mode: 'random', seed }), E);
        if (g.type !== 'animated') throw new Error();
        const m = E.Surprise.measure(g.doc);
        if (!m) continue; // shapes and text need a canvas here
        expect(m.luma).toBeGreaterThan(0.15);
        expect(m.luma).toBeLessThan(0.97);
      }
  });
});
