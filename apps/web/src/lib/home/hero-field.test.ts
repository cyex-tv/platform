import { describe, expect, it } from 'vitest';
import { FIELD } from './hero-field';

// The copy sits left of centre in the middle band, the logo right of centre: near pieces stay out
// of both (far ones sink into the fog and may pass behind).
const inCopy = (x: number, y: number) => x > -0.85 && x < -0.05 && y > -0.5 && y < 0.5;
const inLogo = (x: number, y: number) => x > 0.15 && x < 0.85 && y > -0.6 && y < 0.6;

describe('the hero backdrop', () => {
  it('keeps every piece inside the hero, in front of the far plane', () => {
    for (const p of FIELD) {
      expect(Math.abs(p.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(p.y)).toBeLessThanOrEqual(1);
      expect(p.z).toBeLessThanOrEqual(2);
      expect(p.z).toBeGreaterThanOrEqual(-80);
    }
  });

  it('never puts a near piece behind the headline or the logo', () => {
    for (const p of FIELD.filter((f) => f.z > -50)) expect(inCopy(p.x, p.y) || inLogo(p.x, p.y)).toBe(false);
  });

  it('lights only a couple of pieces, like the logo lights one bar of three', () => {
    expect(FIELD.filter((p) => p.kind === 'lit').length).toBe(2);
  });
});
