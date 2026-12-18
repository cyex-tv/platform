import { describe, expect, it } from 'vitest';
import PL from './engine/index.js';
import { defaultSettings, generate, type Generated } from './generator';
import { decodeHistory, encodeHistory, KEPT_BYTES, type KeptEntry } from './history';

const made = (type: 'static' | 'animated', seed: number): Generated => generate({ ...defaultSettings(), type, mode: 'random', seed }, PL);

describe('the kept generator history', () => {
  it('reads back what it wrote, newest first, locks included', () => {
    const entries: KeptEntry[] = [
      { g: made('static', 11), locked: true },
      { g: made('animated', 12), locked: false },
    ];
    expect(decodeHistory(encodeHistory(entries))).toEqual(entries);
  });

  it('keeps 50 random animated paints within what the API takes', () => {
    const entries = Array.from({ length: 50 }, (_, i) => ({ g: made('animated', 1000 + i), locked: false }));
    const text = encodeHistory(entries);
    expect(new TextEncoder().encode(text).length).toBeLessThanOrEqual(KEPT_BYTES);
    expect(decodeHistory(text).length).toBeGreaterThan(0);
  });

  it('drops the oldest unlocked entries first when it is too big', () => {
    const big = (seed: number) => ({ ...made('static', seed), settings: { ...defaultSettings(), pad: 'x'.repeat(60_000) } }) as unknown as Generated;
    // Six of about 60 KB: four fit. The oldest is locked, so the two oldest unlocked ones go.
    const entries: KeptEntry[] = [1, 2, 3, 4, 5, 6].map((seed) => ({ g: big(seed), locked: seed === 6 }));
    const kept = decodeHistory(encodeHistory(entries)).map((e) => e.g.seed);
    expect(kept).toEqual([1, 2, 3, 6]);
  });

  it('leaves out entries it cannot read', () => {
    const good = { g: made('static', 7), locked: false };
    const text = JSON.stringify([{ g: { type: 'static', seed: 'x' } }, 5, null, good, { g: { type: 'animated', seed: 1, settings: {}, doc: {} } }]);
    expect(decodeHistory(text)).toEqual([good]);
    expect(decodeHistory('not json')).toEqual([]);
    expect(decodeHistory('{}')).toEqual([]);
  });
});
