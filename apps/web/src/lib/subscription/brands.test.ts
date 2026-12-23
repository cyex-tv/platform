// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { OUTLINES, runs } from './brands';

describe('the logos’ outlines', () => {
  it('have their openings: the X one, Discord two eyes, GitHub none (its cat is cut in from the edge)', () => {
    expect(runs(OUTLINES.x, 1)).toHaveLength(2);
    expect(runs(OUTLINES.discord, 1)).toHaveLength(3);
    expect(runs(OUTLINES.github, 1)).toHaveLength(1);
  });

  it('are whole steps, centred on the origin with y up', () => {
    for (const path of Object.values(OUTLINES)) {
      for (const run of runs(path, 1)) {
        expect(run[0].to).toBe('M');
        for (const { to, at } of run) {
          expect(at).toHaveLength(to === 'C' ? 6 : 2);
          for (const n of at) expect(Math.abs(n)).toBeLessThanOrEqual(12.5);
        }
      }
    }
    // GitHub's disc starts at its top.
    const [x, y] = runs(OUTLINES.github, 1)[0][0].at;
    expect(x).toBeCloseTo(0);
    expect(y).toBeGreaterThan(11);
  });
});
