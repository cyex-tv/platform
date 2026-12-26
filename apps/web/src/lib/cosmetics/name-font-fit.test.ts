import { describe, expect, it } from 'vitest';
import { evenFit } from './name-font.svelte';

// "cyexbot" in a plain font and in one with tall loops and long tails, as measured.
const plain = [{ up: 0.71, down: 0.16 }, { up: 0.55, down: 0 }] as const;
const text = { whole: { up: 0.74, down: 0.2 }, small: { up: 0.53, down: 0 } };
const loops = [{ up: 1.05, down: 0.5 }, { up: 0.53, down: 0 }] as const;

describe('the size of a name in a list of fonts', () => {
  it('lies between equally tall small letters and an equally tall whole name', () => {
    const a = evenFit(...plain, text, 7).size, b = evenFit(...loops, text, 7).size;
    expect(b).toBeLessThan(a * (0.55 / 0.53)); // smaller than with equal small letters
    expect(b).toBeGreaterThan(a * (0.87 / 1.55)); // larger than with an equal whole name
  });

  it('is the size of the text around it for a font just like it', () => {
    expect(evenFit(text.whole, text.small, text, 7).size).toBeCloseTo(18);
  });

  it('puts the letters in the middle of the line', () => {
    const { size, shift } = evenFit(...loops, text, 7);
    expect(shift + 0.36 * size - ((1.05 - 0.5) / 2) * size).toBeCloseTo(0);
  });

  it('draws longer names smaller by the same share in every font', () => {
    const share = (f: typeof plain | typeof loops) => evenFit(f[0], f[1], text, 20).size / evenFit(f[0], f[1], text, 7).size;
    expect(share(plain)).toBeLessThan(1);
    expect(share(plain)).toBeCloseTo(share(loops));
  });
});
