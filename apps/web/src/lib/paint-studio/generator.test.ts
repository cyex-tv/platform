import { describe, expect, it } from 'vitest';
import PL from './engine/index.js';
import type { Engine } from './engine/index.js';
import { validatePaint, blankPaint } from './format';
import {
  cleanSettings,
  defaultSettings,
  generate,
  GEN,
  hexToHsl,
  normaliseWeights,
  parseSeed,
  percentages,
  ramp,
  rampShares,
  speedKeys,
  type GenSettings,
  type Generated,
} from './generator';

const E = PL as unknown as Engine;
const GREEN = '#2FBF71';
const BLUE = '#2F6BFF';
const settings = (o: Partial<GenSettings> = {}): GenSettings => ({ ...defaultSettings(), ...o });
const seeds = (n: number) => Array.from({ length: n }, (_, i) => 1 + i * 37);

/** Hue distance in degrees on the colour wheel. */
const hueGap = (a: number, b: number) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));
/** The input colour a colour is a tone of: the one with the nearest hue. */
const nearest = (hex: string, inputs: string[]) => {
  const h = hexToHsl(hex)[0];
  return inputs.map((c, i) => ({ i, d: hueGap(h, hexToHsl(c)[0]) })).sort((a, b) => a.d - b.d)[0];
};
/** Every colour a generated paint draws with. */
function coloursOf(g: Generated): string[] {
  if (g.type === 'static') return g.look.stops.map((s) => s.color);
  const out: string[] = [];
  for (const l of g.doc.layers) {
    const st = l.params.stops as { color: string }[] | { colors: { c: string }[] } | undefined;
    if (Array.isArray(st)) out.push(...st.map((s) => s.color));
    else if (st?.colors) out.push(...st.colors.map((c) => c.c));
  }
  return out;
}
/** Share of the gradient length per input colour, measured from the stops themselves. */
function stopShares(stops: { at: number; color: string }[], inputs: string[]): number[] {
  const src = stops.map((s) => nearest(s.color, inputs).i);
  const max = stops[stops.length - 1].at; // a repeating tile ends before 1
  const scaled = stops.map((s) => ({ ...s, at: s.at / max }));
  return rampShares({ stops: scaled, sources: src }, inputs.length);
}

describe('weights', () => {
  it('normalises to fractions that sum to 1', () => {
    expect(normaliseWeights([80, 20])).toEqual([0.8, 0.2]);
    expect(normaliseWeights([40, 10])).toEqual([0.8, 0.2]);
    expect(normaliseWeights([0, 0, 0])).toEqual([1 / 3, 1 / 3, 1 / 3]);
    expect(normaliseWeights([-5, 50])).toEqual([0, 1]);
    expect(normaliseWeights([])).toEqual([]);
  });
  it('shows whole percentages that sum to exactly 100', () => {
    expect(percentages([80, 20])).toEqual([80, 20]);
    expect(percentages([1, 1, 1])).toEqual([34, 33, 33]);
    expect(percentages([50, 50, 50, 0])).toEqual([34, 33, 33, 0]);
    for (const w of [[7, 13, 29], [100, 1], [3, 3, 3, 3, 3]]) expect(percentages(w).reduce((a, b) => a + b, 0)).toBe(100);
  });
});

describe('seeds', () => {
  it('reads typed seeds', () => {
    expect(parseSeed('4821')).toBe(4821);
    expect(parseSeed('482.100')).toBe(482100);
    expect(parseSeed('0')).toBeNull();
    expect(parseSeed('abc')).toBeNull();
    expect(parseSeed(String(GEN.seedMax + 1))).toBeNull();
  });
  it('gives the same paint for the same seed and settings, and another for another seed', () => {
    for (const type of ['static', 'animated'] as const) {
      for (const mode of ['colours', 'random'] as const) {
        const a = generate(settings({ type, mode, seed: 4242 }), E);
        const b = generate(settings({ type, mode, seed: 4242 }), E);
        const c = generate(settings({ type, mode, seed: 4243 }), E);
        const strip = (g: Generated) => JSON.stringify(g.type === 'static' ? g.look : { ...g.doc, layers: g.doc.layers.map((l) => ({ ...l, id: '' })), effects: g.doc.effects.map((e) => ({ ...e, id: '' })) });
        expect(strip(a)).toBe(strip(b));
        expect(strip(a)).not.toBe(strip(c));
      }
    }
  });
  // A seed someone wrote down has to give the same paint after any release. These are kept in a
  // snapshot file: a change to the generator that moves them fails here and has to be meant.
  it('keeps giving the same paint for a seed from release to release', () => {
    const strip = (g: Generated) => (g.type === 'static' ? g.look : { ...g.doc, layers: g.doc.layers.map((l) => ({ ...l, id: '' })), effects: g.doc.effects.map((e) => ({ ...e, id: '' })) });
    for (const type of ['static', 'animated'] as const) {
      for (const mode of ['colours', 'random'] as const) expect(strip(generate(settings({ type, mode, seed: 838292 }), E))).toMatchSnapshot(`${type} ${mode} 838292`);
    }
  });
});

describe('from colours', () => {
  const two = [{ hex: GREEN, weight: 80 }, { hex: BLUE, weight: 20 }];

  it('gives each colour its share of the ramp exactly', () => {
    for (const seed of seeds(40)) {
      const rp = ramp(two, { softness: 70, variation: 40, maxStops: 10 }, seed);
      const [g, b] = rampShares(rp, 2);
      expect(g).toBeCloseTo(0.8, 3);
      expect(b).toBeCloseTo(0.2, 3);
    }
  });

  it('80% green and 20% blue: green holds about 80% of every static gradient', () => {
    for (const style of ['linear', 'radial', 'stripes', 'any'] as const) {
      let total = 0;
      for (const seed of seeds(60)) {
        const g = generate(settings({ type: 'static', colours: two, style, seed }));
        if (g.type !== 'static') throw new Error();
        const [green] = stopShares(g.look.stops, [GREEN, BLUE]);
        expect(Math.abs(green - 0.8)).toBeLessThan(0.02);
        total += green;
      }
      expect(total / 60).toBeCloseTo(0.8, 2);
    }
  });

  it('80% green and 20% blue: green holds about 80% of every animated base layer', () => {
    for (const seed of seeds(60)) {
      const g = generate(settings({ type: 'animated', colours: two, seed }), E);
      if (g.type !== 'animated') throw new Error();
      // the base layer: the first one drawn with the colours (an aurora sits on a plain colour of its own)
      const st = g.doc.layers.find((l) => l.params.stops)!.params.stops as { at: number; color: string }[] | { colors: { c: string; w: number }[] };
      let green: number;
      if (Array.isArray(st)) green = stopShares(st, [GREEN, BLUE])[0];
      else {
        const tot = st.colors.reduce((s, c) => s + c.w, 0);
        green = st.colors.filter((c) => nearest(c.c, [GREEN, BLUE]).i === 0).reduce((s, c) => s + c.w, 0) / tot;
      }
      expect(Math.abs(green - 0.8)).toBeLessThan(0.02);
    }
  });

  it('never leaves the chosen hues (tones only)', () => {
    const three = [{ hex: '#E0402F', weight: 50 }, { hex: GREEN, weight: 30 }, { hex: '#8F5BFF', weight: 20 }];
    const inputs = three.map((c) => c.hex);
    for (const type of ['static', 'animated'] as const) {
      for (const seed of seeds(50)) {
        const g = generate(settings({ type, colours: three, variation: 100, seed }), E);
        for (const c of coloursOf(g)) expect(nearest(c, inputs).d).toBeLessThanOrEqual(GEN.toneHue + 1.5);
      }
    }
  });

  it('uses the exact colours with no variation', () => {
    for (const seed of seeds(20)) {
      const g = generate(settings({ type: 'static', variation: 0, seed }));
      for (const c of coloursOf(g)) expect([GREEN, BLUE]).toContain(c);
    }
  });

  it('makes valid static paints within the stop limit, for one to five colours', () => {
    const palette = ['#FF0000', '#00FF00', '#0000FF', '#FFFF00', '#FF00FF'];
    for (let n = 1; n <= 5; n++) {
      for (const seed of seeds(30)) {
        const colours = palette.slice(0, n).map((hex, i) => ({ hex, weight: 10 + i * 15 }));
        const g = generate(settings({ type: 'static', colours, seed }));
        if (g.type !== 'static') throw new Error();
        expect(validatePaint({ ...blankPaint(), name: 'Gen', ...g.look })).toEqual([]);
      }
    }
  });

  it('keeps a colour with weight 0 out', () => {
    const g = generate(settings({ type: 'static', colours: [{ hex: GREEN, weight: 100 }, { hex: BLUE, weight: 0 }], variation: 0, seed: 9 }));
    // one colour left: a gradient of its own tones
    for (const c of coloursOf(g)) expect(nearest(c, [GREEN, BLUE]).i).toBe(0);
  });
});

describe('animated', () => {
  it('moves every layer inside the speed range, from colours and at random', () => {
    for (const mode of ['colours', 'random'] as const) {
      for (const [lo, hi] of [[1, 1], [2, 4], [5, 6]] as [number, number][]) {
        for (const seed of seeds(25)) {
          const g = generate(settings({ type: 'animated', mode, speed: [lo, hi], seed }), E);
          if (g.type !== 'animated') throw new Error();
          let moving = 0;
          for (const item of [...g.doc.layers, ...g.doc.effects]) {
            for (const k of speedKeys(E, item.type)) {
              const v = Math.abs(Number(item.params[k]));
              if (v === 0) continue;
              moving++;
              expect(v).toBeGreaterThanOrEqual(lo);
              expect(v).toBeLessThanOrEqual(hi);
            }
          }
          if (mode === 'colours') expect(moving).toBeGreaterThan(0);
        }
      }
    }
  });

  it('is a document the engine keeps whole', () => {
    for (const seed of seeds(20)) {
      const g = generate(settings({ type: 'animated', seed }), E);
      if (g.type !== 'animated') throw new Error();
      const { dropped } = E.Engine.sanitizeDoc(g.doc);
      expect(dropped).toBe(0);
      expect(g.doc.layers.length).toBeGreaterThan(0);
      expect(() => E.Engine.compile({ ...g.doc, width: 32, height: 8 })).not.toThrow();
    }
  });
});

describe('settings', () => {
  it('cleans what a person can type', () => {
    const s = cleanSettings(settings({ colours: Array.from({ length: 8 }, () => ({ hex: 'abc', weight: 140 })), speed: [9, 0], seed: -3 }));
    expect(s.colours).toHaveLength(GEN.coloursMax);
    expect(s.colours[0]).toEqual({ hex: '#AABBCC', weight: 100 });
    expect(s.speed).toEqual([1, 6]);
    expect(s.seed).toBe(1);
  });
  it('needs the engine only for random paints', () => {
    expect(() => generate(settings({ mode: 'colours' }))).not.toThrow();
    expect(() => generate(settings({ mode: 'random' }))).toThrow();
  });
});
